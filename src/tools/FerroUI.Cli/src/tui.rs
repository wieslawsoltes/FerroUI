//! Interactive terminal TUI and non-interactive CI runner for `ferroui setup --cli`.
//!
//! Drives the exact same 6-step `WizardState` state machine as the Native GUI
//! and Local Browser Wizard.

use ferroui_setup_core::config::config_file_path;
use ferroui_setup_core::env::ProbeEnv;
use ferroui_setup_core::probes::TargetFilter;
use ferroui_setup_core::remediation::{execute_plans, ExecutionOptions, RemediationEvent};
use ferroui_setup_core::wizard::{WizardState, WizardStep};
use std::io::{self, BufRead, Write};

/// Options for running the CLI/TUI setup wizard.
#[derive(Debug, Clone, Default)]
pub struct TuiSetupOptions {
    pub non_interactive: bool,
    pub dry_run: bool,
    pub auto_yes: bool,
}

/// Run the 6-step setup wizard in the terminal.
pub fn run_tui_setup(
    state: &mut WizardState,
    env: &dyn ProbeEnv,
    options: &TuiSetupOptions,
) -> Result<u8, String> {
    let config_path = config_file_path();
    println!("FerroUI Setup Wizard (Terminal Mode)");
    println!("============================================================");

    // Step 1: Welcome & Target Selection
    state.step = WizardStep::WelcomeTargets;
    println!(
        "\n[1/6] {} — Targets: {}",
        state.step.title(),
        state
            .selected_targets
            .iter()
            .map(|t| t.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    if !options.non_interactive {
        if let Some(input) = prompt_line(
            "Select targets (comma-separated: desktop,browser,android,ios,headless) [Enter to keep]: ",
        ) {
            if !input.is_empty() {
                let mut parsed = Vec::new();
                for tok in input.split(',') {
                    if let Ok(t) = TargetFilter::parse(tok) {
                        parsed.push(t);
                    }
                }
                if !parsed.is_empty() {
                    state.selected_targets = parsed;
                }
            }
        }
    }

    // Step 2: Live Environment Scan
    state.step = WizardStep::EnvironmentScan;
    println!("\n[2/6] {}", state.step.title());
    let report = state.run_scan(env).clone();
    print!("{}", report.to_pretty_text(true, false));

    // Step 3: Dependency Installation / Remediation
    state.step = WizardStep::InstallDependencies;
    println!("\n[3/6] {}", state.step.title());
    let plans = state.pending_plans.clone();
    if plans.is_empty() {
        println!("  All required checks passed; no installation actions needed.");
    } else {
        println!("  Planned remediation steps ({}):", plans.len());
        for plan in &plans {
            println!("  - [{}] {}", plan.probe_id, plan.summary);
            for cmd in plan.preview_commands() {
                println!("      $ {cmd}");
            }
        }
        let should_run = if options.dry_run {
            true
        } else if options.non_interactive || options.auto_yes {
            true
        } else {
            prompt_yes_no("Execute automated remediation steps now? [y/N]: ", false)
        };

        if should_run {
            let summary = execute_plans(
                &plans,
                env,
                &state.config,
                &ExecutionOptions {
                    dry_run: options.dry_run,
                    include_warnings: false,
                    verify_after_step: !options.dry_run,
                },
                print_remediation_event,
            );
            if !summary.manual_prompts.is_empty() {
                println!("  Manual follow-up steps:");
                for m in &summary.manual_prompts {
                    println!("    * {m}");
                }
            }
            if summary.failed > 0 && !options.dry_run {
                return Err(format!(
                    "{} remediation step(s) failed; re-run `ferroui doctor` to inspect details",
                    summary.failed
                ));
            }
        }
    }

    // Step 4: Global Defaults
    state.step = WizardStep::GlobalDefaults;
    println!("\n[4/6] {}", state.step.title());
    if !options.non_interactive {
        if let Some(v) = prompt_line(&format!("Author name [{}]: ", state.config.author.name)) {
            if !v.is_empty() {
                state.config.author.name = v;
            }
        }
        if let Some(v) = prompt_line(&format!("Author email [{}]: ", state.config.author.email)) {
            if !v.is_empty() {
                state.config.author.email = v;
            }
        }
        if let Some(v) = prompt_line(&format!(
            "Bundle ID prefix [{}]: ",
            state.config.defaults.bundle_id_prefix
        )) {
            if !v.is_empty() {
                state.config.defaults.bundle_id_prefix = v;
            }
        }
        if let Some(v) = prompt_line(&format!(
            "Default template (rsx/builders/xaml-mvvm/xaml-codebehind/cross-platform/control-lib) [{}]: ",
            state.config.defaults.template
        )) {
            if !v.is_empty() {
                state.config.defaults.template = v;
            }
        }
        if let Some(v) = prompt_line(&format!(
            "Default theme (fluent/winui3/material3/macos26/simple) [{}]: ",
            state.config.defaults.theme
        )) {
            if !v.is_empty() {
                state.config.defaults.theme = v;
            }
        }
        if let Some(v) = prompt_line(&format!(
            "Default renderer (skia/vello/vello-gpu/progpu/progpu-rust) [{}]: ",
            state.config.defaults.renderer
        )) {
            if !v.is_empty() {
                state.config.defaults.renderer = v;
            }
        }
    }

    // Step 5: Optional Advanced Setup (Cross-Compilation & Code Signing)
    state.step = WizardStep::AdvancedSetup;
    println!("\n[5/6] {} (optional)", state.step.title());
    if !options.non_interactive
        && prompt_yes_no("Configure optional cross-compilation / code-signing metadata? [y/N]: ", false)
    {
        if let Some(v) = prompt_line(&format!(
            "Preferred cross backend (docker/zig/cross) [{}]: ",
            state.config.cross.preferred_backend
        )) {
            if !v.is_empty() {
                let _ = state.config.set_key("cross.preferred_backend", &v);
            }
        }
        if let Some(v) = prompt_line(&format!(
            "macOS notarytool Keychain profile (profile name only, never password) [{}]: ",
            state.config.signing.macos_notary_profile
        )) {
            if !v.is_empty() {
                let _ = state.config.set_key("signing.macos_notary_profile", &v);
            }
        }
    }

    // Step 6: Summary & Save
    state.step = WizardStep::Summary;
    println!("\n[6/6] {}", state.step.title());
    if !options.dry_run {
        state.save_config(&config_path)?;
        println!("  Saved configuration to {}", config_path.display());
    } else {
        println!(
            "  Dry-run complete (no changes written; config path: {}).",
            config_path.display()
        );
    }
    println!("  Next step: {}", state.recommended_init_command());
    Ok(0)
}

pub fn print_remediation_event(ev: RemediationEvent) {
    match ev {
        RemediationEvent::StepStarted { step_index, total_steps, probe_id, command } => {
            println!("  [{}/{}] ({probe_id}) $ {command}", step_index + 1, total_steps);
        }
        RemediationEvent::StdoutLine { line } => println!("      {line}"),
        RemediationEvent::StderrLine { line } => eprintln!("      {line}"),
        RemediationEvent::ProgressPercent { .. } => {}
        RemediationEvent::StepSucceeded { probe_id, .. } => {
            println!("      [OK] {probe_id} step succeeded");
        }
        RemediationEvent::StepFailed { probe_id, error, .. } => {
            eprintln!("      [FAIL] {probe_id}: {error}");
        }
        RemediationEvent::VerificationPassed { probe_id } => {
            println!("      [VERIFIED] {probe_id} now passes");
        }
        RemediationEvent::VerificationFailed { probe_id, details, .. } => {
            eprintln!("      [WARN] {probe_id} re-check did not pass yet: {details}");
        }
    }
}

fn prompt_line(prompt: &str) -> Option<String> {
    print!("{prompt}");
    let _ = io::stdout().flush();
    let mut line = String::new();
    let stdin = io::stdin();
    let n = stdin.lock().read_line(&mut line).ok()?;
    if n == 0 {
        return None;
    }
    Some(line.trim().to_string())
}

fn prompt_yes_no(prompt: &str, default_yes: bool) -> bool {
    match prompt_line(prompt) {
        Some(s) if !s.is_empty() => matches!(s.to_ascii_lowercase().as_str(), "y" | "yes"),
        _ => default_yes,
    }
}
