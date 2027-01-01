//! Shared 6-step setup wizard state machine (`ferroui setup`) consumed identically by:
//! 1. Native FerroUI GUI (`ferroui-setup-ui`)
//! 2. Embedded loopback Browser UI (`ferroui setup --browser`)
//! 3. Interactive Terminal TUI (`ferroui setup --cli`)

use crate::config::GlobalConfig;
use crate::env::ProbeEnv;
use crate::probes::{run_doctor, DoctorOptions, DoctorReport, TargetFilter};
use crate::remediation::{collect_plans, RemediationPlan};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Presentation frontend for `ferroui setup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WizardFrontend {
    Gui,
    Browser,
    Cli,
}

/// Ordered 6 steps shared by Native GUI, Local Browser UI, and Terminal TUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WizardStep {
    WelcomeTargets = 0,
    EnvironmentScan = 1,
    InstallDependencies = 2,
    GlobalDefaults = 3,
    AdvancedSetup = 4,
    Summary = 5,
}

impl WizardStep {
    pub const ALL: [WizardStep; 6] = [
        Self::WelcomeTargets,
        Self::EnvironmentScan,
        Self::InstallDependencies,
        Self::GlobalDefaults,
        Self::AdvancedSetup,
        Self::Summary,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::WelcomeTargets => "Welcome & Targets",
            Self::EnvironmentScan => "Environment Scan",
            Self::InstallDependencies => "Install Dependencies",
            Self::GlobalDefaults => "Global Defaults",
            Self::AdvancedSetup => "Cross-Compile & Signing",
            Self::Summary => "Summary & Launch",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::WelcomeTargets => Self::EnvironmentScan,
            Self::EnvironmentScan => Self::InstallDependencies,
            Self::InstallDependencies => Self::GlobalDefaults,
            Self::GlobalDefaults => Self::AdvancedSetup,
            Self::AdvancedSetup => Self::Summary,
            Self::Summary => Self::Summary,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::WelcomeTargets => Self::WelcomeTargets,
            Self::EnvironmentScan => Self::WelcomeTargets,
            Self::InstallDependencies => Self::EnvironmentScan,
            Self::GlobalDefaults => Self::InstallDependencies,
            Self::AdvancedSetup => Self::GlobalDefaults,
            Self::Summary => Self::AdvancedSetup,
        }
    }
}

/// Complete mutable wizard state synchronized across all 3 frontends.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WizardState {
    pub step: WizardStep,
    pub selected_targets: Vec<TargetFilter>,
    pub include_interop: bool,
    pub include_cross: bool,
    pub include_signing: bool,
    pub config: GlobalConfig,
    pub last_report: Option<DoctorReport>,
    pub pending_plans: Vec<RemediationPlan>,
    pub saved_config_path: Option<String>,
}

impl WizardState {
    pub fn new(config: GlobalConfig) -> Self {
        let mut selected_targets = Vec::new();
        for t in &config.defaults.targets {
            if let Ok(parsed) = TargetFilter::parse(t) {
                selected_targets.push(parsed);
            }
        }
        if selected_targets.is_empty() {
            selected_targets.push(TargetFilter::Desktop);
        }
        Self {
            step: WizardStep::WelcomeTargets,
            selected_targets,
            include_interop: false,
            include_cross: config.cross.docker_enabled,
            include_signing: false,
            config,
            last_report: None,
            pending_plans: Vec::new(),
            saved_config_path: None,
        }
    }

    /// Run `ferroui doctor` for the currently selected targets and compute remediation plans.
    pub fn run_scan(&mut self, env: &dyn ProbeEnv) -> &DoctorReport {
        let opts = DoctorOptions {
            targets: self.selected_targets.clone(),
            check_interop: self.include_interop,
            check_cross: self.include_cross,
            check_signing: self.include_signing,
            ..DoctorOptions::default()
        };
        let report = run_doctor(env, &self.config, &opts);
        self.pending_plans = collect_plans(&report, false);
        self.last_report = Some(report);
        self.last_report.as_ref().unwrap()
    }

    /// Sync selected targets into `config.defaults.targets` and persist atomically.
    pub fn save_config(&mut self, path: &Path) -> Result<(), String> {
        self.config.defaults.targets = self
            .selected_targets
            .iter()
            .map(|t| t.as_str().to_string())
            .collect();
        self.config.save_to(path)?;
        self.saved_config_path = Some(path.display().to_string());
        Ok(())
    }

    /// Ready-to-run `ferroui init` command reflecting the chosen global defaults.
    pub fn recommended_init_command(&self) -> String {
        format!(
            "ferroui init my-app --template {} --theme {} --renderer {} --mode {}",
            self.config.defaults.template,
            self.config.defaults.theme,
            self.config.defaults.renderer,
            self.config.defaults.dependency_mode
        )
    }
}

/// Discover a companion `ferroui-setup-ui` executable next to `current_exe` or on `PATH`.
pub fn find_companion_gui_binary(env: &dyn ProbeEnv, current_exe: Option<&Path>) -> Option<PathBuf> {
    let bin_name = if env.os() == "windows" {
        "ferroui-setup-ui.exe"
    } else {
        "ferroui-setup-ui"
    };
    if let Some(exe) = current_exe {
        if let Some(parent) = exe.parent() {
            let sibling = parent.join(bin_name);
            if env.is_file(&sibling) {
                return Some(sibling);
            }
        }
    }
    env.find_on_path("ferroui-setup-ui")
}

/// Determine whether the current session is headless / SSH / CI without a local desktop GUI.
pub fn is_headless_or_ssh(env: &dyn ProbeEnv) -> bool {
    if env.env_var("SSH_CONNECTION").is_some()
        || env.env_var("SSH_TTY").is_some()
        || env.env_var("CI").is_some()
    {
        return true;
    }
    if env.os() == "linux"
        && env.env_var("DISPLAY").is_none()
        && env.env_var("WAYLAND_DISPLAY").is_none()
    {
        return true;
    }
    false
}

/// Resolve the presentation frontend in exact priority order:
/// 1. Explicit CLI flag (`--gui` / `--browser` / `--cli`)
/// 2. `--non-interactive` -> `Cli`
/// 3. Native FerroUI GUI (`ferroui-setup-ui`) if desktop graphical session + companion binary exist
/// 4. Local Browser Wizard (`127.0.0.1`) if desktop graphical session exists
/// 5. Interactive Terminal TUI (`Cli`) fallback on SSH / headless / containers.
pub fn resolve_frontend(
    env: &dyn ProbeEnv,
    explicit: Option<WizardFrontend>,
    non_interactive: bool,
    current_exe: Option<&Path>,
) -> WizardFrontend {
    if non_interactive {
        return WizardFrontend::Cli;
    }
    if let Some(choice) = explicit {
        return choice;
    }
    if is_headless_or_ssh(env) {
        return WizardFrontend::Cli;
    }
    if find_companion_gui_binary(env, current_exe).is_some() {
        return WizardFrontend::Gui;
    }
    WizardFrontend::Browser
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::MockProbeEnv;

    #[test]
    fn resolves_frontend_with_graceful_fallback() {
        // SSH / headless falls back to CLI
        let ssh = MockProbeEnv::new("linux", "x86_64").with_env("SSH_CONNECTION", "1.2.3.4 22");
        assert_eq!(resolve_frontend(&ssh, None, false, None), WizardFrontend::Cli);

        // Headless Linux without DISPLAY/WAYLAND_DISPLAY falls back to CLI
        let headless_linux = MockProbeEnv::new("linux", "x86_64");
        assert_eq!(resolve_frontend(&headless_linux, None, false, None), WizardFrontend::Cli);

        // Desktop Linux with DISPLAY but no ferroui-setup-ui binary falls back to Browser
        let desktop_no_gui = MockProbeEnv::new("linux", "x86_64").with_env("DISPLAY", ":0");
        assert_eq!(resolve_frontend(&desktop_no_gui, None, false, None), WizardFrontend::Browser);

        // Desktop macOS with companion ferroui-setup-ui binary picks Native GUI
        let mac_gui = MockProbeEnv::new("macos", "aarch64")
            .with_file("/usr/local/bin/ferroui-setup-ui", "bin");
        assert_eq!(
            resolve_frontend(&mac_gui, None, false, Some(Path::new("/usr/local/bin/ferroui"))),
            WizardFrontend::Gui
        );

        // Non-interactive always resolves to CLI
        assert_eq!(
            resolve_frontend(&mac_gui, Some(WizardFrontend::Gui), true, None),
            WizardFrontend::Cli
        );
    }

    #[test]
    fn wizard_step_progression_and_summary_command() {
        let mut s = WizardState::new(GlobalConfig::default());
        assert_eq!(s.step, WizardStep::WelcomeTargets);
        s.step = s.step.next();
        assert_eq!(s.step, WizardStep::EnvironmentScan);
        s.step = s.step.prev();
        assert_eq!(s.step, WizardStep::WelcomeTargets);
        assert!(s.recommended_init_command().contains("ferroui init my-app"));
    }
}
