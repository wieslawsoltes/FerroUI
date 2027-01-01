//! Native FerroUI desktop GUI setup wizard (`ferroui-setup-ui`).
//!
//! Dogfoods FerroUI (`ferroui-view` `rsx!` + signals + OS-matched themes) while
//! delegating 100% of setup state, probes, remediation, and config persistence to
//! `ferroui-setup-core`.

#![forbid(unsafe_code)]

use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::styling::{IStyle, ThemeVariant};
use ferroui_setup_core::config::{config_file_path, GlobalConfig};
use ferroui_setup_core::env::SystemProbeEnv;
use ferroui_setup_core::probes::{ProbeStatus, TargetFilter};
use ferroui_setup_core::remediation::{execute_plans, ExecutionOptions};
use ferroui_setup_core::wizard::{WizardState, WizardStep};
use ferroui_view::prelude::*;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// Options passed to `ferroui-setup-ui` by `ferroui setup` or directly by the user.
#[derive(Debug, Clone, Default)]
pub struct SetupUiOptions {
    pub dry_run: bool,
    pub targets: Vec<TargetFilter>,
}

/// Select the OS-matched FerroUI theme style (`WinUITheme` on Windows, `MacOSTheme` on macOS,
/// `FluentTheme` on Linux/other).
pub fn host_theme_style() -> Rc<dyn IStyle> {
    if cfg!(target_os = "macos") {
        ferroui_themes_macos::MacOSTheme::new().as_style()
    } else if cfg!(target_os = "windows") {
        ferroui_themes_winui::WinUITheme::new().as_style()
    } else {
        ferroui_themes_fluent::FluentTheme::new().as_style()
    }
}

/// Human-readable summary of the current wizard step for reactive display.
pub fn format_step_body(state: &WizardState, status_msg: &str) -> String {
    match state.step {
        WizardStep::WelcomeTargets => {
            let targets = state
                .selected_targets
                .iter()
                .map(|t| t.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "Welcome to FerroUI!\n\nSelected targets: {targets}\n\
                 Click 'Next' to scan your local toolchains, SDKs, and rendering prerequisites."
            )
        }
        WizardStep::EnvironmentScan => match &state.last_report {
            Some(rep) => {
                let mut lines = vec![format!(
                    "Host: {}/{} · {} ok, {} warn, {} fail, {} skip",
                    rep.host_os, rep.host_arch, rep.summary.pass, rep.summary.warn, rep.summary.fail, rep.summary.skip
                )];
                for p in rep.probes.iter().take(12) {
                    lines.push(format!("[{}] {} — {}", p.status.badge(), p.id, p.details));
                }
                if rep.probes.len() > 12 {
                    lines.push(format!("... and {} more check(s)", rep.probes.len() - 12));
                }
                lines.join("\n")
            }
            None => "Click 'Scan Environment' to run parallel diagnostics.".to_string(),
        },
        WizardStep::InstallDependencies => {
            if state.pending_plans.is_empty() {
                "All required checks passed — no missing dependencies to install.".to_string()
            } else {
                let mut lines = vec![format!("{} remediation plan(s) ready:", state.pending_plans.len())];
                for p in &state.pending_plans {
                    lines.push(format!("• [{}] {}", p.probe_id, p.summary));
                }
                if !status_msg.is_empty() {
                    lines.push(String::new());
                    lines.push(status_msg.to_string());
                }
                lines.join("\n")
            }
        }
        WizardStep::GlobalDefaults => format!(
            "Author: {} <{}>\nBundle ID Prefix: {}\nTemplate: {}\nTheme: {}\nRenderer: {}\nDependency Mode: {}\nCompiler Cache: {}",
            if state.config.author.name.is_empty() { "(unset)" } else { &state.config.author.name },
            if state.config.author.email.is_empty() { "(unset)" } else { &state.config.author.email },
            state.config.defaults.bundle_id_prefix,
            state.config.defaults.template,
            state.config.defaults.theme,
            state.config.defaults.renderer,
            state.config.defaults.dependency_mode,
            state.config.defaults.compiler_cache,
        ),
        WizardStep::AdvancedSetup => format!(
            "Optional Advanced Configuration (zero plaintext secrets stored in config.toml):\n\
             • Cross-compile backend: {} (Docker enabled: {})\n\
             • macOS notarytool profile: {}\n\
             • Linux GPG key ID: {}",
            state.config.cross.preferred_backend,
            state.config.cross.docker_enabled,
            if state.config.signing.macos_notary_profile.is_empty() {
                "(none)"
            } else {
                &state.config.signing.macos_notary_profile
            },
            if state.config.signing.linux_gpg_key_id.is_empty() {
                "(none)"
            } else {
                &state.config.signing.linux_gpg_key_id
            }
        ),
        WizardStep::Summary => {
            let saved = state
                .saved_config_path
                .as_deref()
                .unwrap_or("(click Save & Finish to persist config.toml)");
            format!(
                "Configuration path: {saved}\n\nNext command to create your first project:\n  {}\n\n{}",
                state.recommended_init_command(),
                status_msg
            )
        }
    }
}

/// Build the reactive 6-step FerroUI setup wizard view backed by `WizardState`.
pub fn setup_wizard_view(initial_state: WizardState, dry_run: bool) -> Element {
    let shared = Arc::new(Mutex::new(initial_state));
    let step_sig = signal(WizardStep::WelcomeTargets);
    let body_sig = signal({
        let st = shared.lock().unwrap();
        format_step_body(&st, "")
    });
    let status_sig = signal(String::new());
    let dark_sig = signal(false);

    let shared_prev = Arc::clone(&shared);
    let on_prev = move |_: &RoutedEventArgs| {
        let mut st = shared_prev.lock().unwrap();
        st.step = st.step.prev();
        step_sig.set(st.step);
        body_sig.set(format_step_body(&st, &status_sig.get()));
    };

    let shared_next = Arc::clone(&shared);
    let on_next = move |_: &RoutedEventArgs| {
        let mut st = shared_next.lock().unwrap();
        let next_step = st.step.next();
        st.step = next_step;
        if next_step == WizardStep::EnvironmentScan && st.last_report.is_none() {
            let env = SystemProbeEnv::from_current_dir();
            st.run_scan(&env);
        }
        step_sig.set(st.step);
        body_sig.set(format_step_body(&st, &status_sig.get()));
    };

    let shared_action = Arc::clone(&shared);
    let on_primary_action = move |_: &RoutedEventArgs| {
        let mut st = shared_action.lock().unwrap();
        match st.step {
            WizardStep::EnvironmentScan => {
                let env = SystemProbeEnv::from_current_dir();
                st.run_scan(&env);
                status_sig.set("Environment scan refreshed.".into());
            }
            WizardStep::InstallDependencies => {
                let plans = st.pending_plans.clone();
                let cfg = st.config.clone();
                let env = SystemProbeEnv::from_current_dir();
                let summary = execute_plans(
                    &plans,
                    &env,
                    &cfg,
                    &ExecutionOptions {
                        dry_run,
                        include_warnings: false,
                        verify_after_step: !dry_run,
                    },
                    |_| {},
                );
                let msg = format!(
                    "Remediation finished: {} attempted, {} succeeded, {} failed{}",
                    summary.attempted,
                    summary.succeeded,
                    summary.failed,
                    if dry_run { " (dry-run)" } else { "" }
                );
                status_sig.set(msg);
                st.run_scan(&env);
            }
            WizardStep::Summary => {
                if !dry_run {
                    match st.save_config(&config_file_path()) {
                        Ok(()) => status_sig.set("Saved config.toml successfully.".into()),
                        Err(err) => status_sig.set(format!("Save failed: {err}")),
                    }
                } else {
                    status_sig.set("Dry-run mode: config.toml left untouched.".into());
                }
            }
            _ => {
                st.step = st.step.next();
                step_sig.set(st.step);
            }
        }
        body_sig.set(format_step_body(&st, &status_sig.get()));
    };

    let on_toggle_theme = move |_: &RoutedEventArgs| {
        let next_dark = !dark_sig.get();
        dark_sig.set(next_dark);
        if let Some(app) = ferroui_controls::Application::current() {
            app.set_requested_theme_variant(if next_dark {
                Some(ThemeVariant::dark())
            } else {
                Some(ThemeVariant::light())
            });
        }
    };

    rsx! {
        StackPanel { spacing: 14.0, margin: 24.0,
            StackPanel { orientation: Orientation::Horizontal, spacing: 12.0,
                TextBlock {
                    text: move || format!("FerroUI Guided Setup — Step {}/6: {}", step_sig.get().index() + 1, step_sig.get().title()),
                    font_size: 20.0
                }
                Button { on_click: on_toggle_theme,
                    TextBlock { text: move || if dark_sig.get() { "Light Mode" } else { "Dark Mode" } }
                }
            }
            Border { padding: 14.0,
                TextBlock { text: move || body_sig.get() }
            }
            TextBlock { text: move || status_sig.get() }
            StackPanel { orientation: Orientation::Horizontal, horizontal_alignment: HorizontalAlignment::Right, spacing: 10.0,
                Button { on_click: on_prev,
                    TextBlock { text: "Back" }
                }
                Button { on_click: on_primary_action,
                    TextBlock {
                        text: move || match step_sig.get() {
                            WizardStep::EnvironmentScan => "Re-Scan",
                            WizardStep::InstallDependencies => "Run Remediation",
                            WizardStep::Summary => "Save & Finish",
                            _ => "Continue",
                        }
                    }
                }
                Button { on_click: on_next,
                    TextBlock { text: "Next" }
                }
            }
        }
    }
}

/// Launch the native FerroUI setup wizard desktop window.
pub fn launch_setup_ui(options: SetupUiOptions) {
    let cfg = GlobalConfig::load_default().unwrap_or_default();
    let mut state = WizardState::new(cfg);
    if !options.targets.is_empty() {
        state.selected_targets = options.targets;
    }
    let dry_run = options.dry_run;
    launch_themed(
        host_theme_style,
        move || {
            window()
                .title("FerroUI Guided Setup")
                .width(780.0)
                .height(520.0)
                .child(setup_wizard_view(state.clone(), dry_run))
                .into()
        },
        |_| {},
    );
}

/// Count how many failing probes exist in a wizard state's latest report (for UI badge helpers).
pub fn failing_probe_count(state: &WizardState) -> usize {
    state
        .last_report
        .as_ref()
        .map(|r| r.probes.iter().filter(|p| p.status == ProbeStatus::Fail).count())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_ui_renders_all_six_wizard_steps_headlessly() {
        let mut state = WizardState::new(GlobalConfig::default());
        for step in WizardStep::ALL {
            state.step = step;
            let text = format_step_body(&state, "ok");
            assert!(!text.is_empty());
        }
        assert_eq!(failing_probe_count(&state), 0);
        // Construct the declarative Element tree headlessly (no GPU / display required).
        let _tree = setup_wizard_view(state, true);
    }
}
