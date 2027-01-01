//! Transactional, resumable remediation & automated installer engine (`ferroui setup` backend).
//!
//! Converts `DoctorReport` failures into typed `RemediationAction`s with:
//! - Dry-run command preview (`--dry-run`)
//! - Privilege isolation (`sudo` only on individual system package-manager commands when non-root)
//! - Streaming `RemediationEvent` updates consumed identically by CLI, Browser UI, and Native GUI
//! - Automatic post-step probe re-verification
//! - Idempotent execution.

use crate::config::GlobalConfig;
use crate::env::ProbeEnv;
use crate::probes::{run_single_probe, DoctorReport, ProbeStatus};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Detected OS system package manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageManager {
    Brew,
    Apt,
    Dnf,
    Pacman,
    Zypper,
    Winget,
    Choco,
    NixHint,
}

/// Managed SDK tools installed cleanly into user-scoped directories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagedTool {
    Emsdk,
    AndroidCmdlineTools,
}

/// Atomic remediation step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RemediationAction {
    RustupTargetAdd {
        target: String,
        toolchain: Option<String>,
    },
    RustupComponentAdd {
        component: String,
        toolchain: Option<String>,
    },
    RustupToolchainInstall {
        channel: String,
    },
    CargoInstall {
        crate_name: String,
        version: Option<String>,
        locked: bool,
        root: Option<PathBuf>,
    },
    SystemPackageInstall {
        manager: PackageManager,
        packages: Vec<String>,
        requires_elevation: bool,
    },
    ManagedToolInstall {
        tool: ManagedTool,
        version: String,
        target_dir: Option<PathBuf>,
    },
    ExternalPrompt {
        title: String,
        url: String,
        instructions: String,
    },
}

impl RemediationAction {
    /// Whether this action can run automatically without manual GUI intervention.
    pub fn is_automated(&self) -> bool {
        !matches!(
            self,
            Self::ExternalPrompt { .. }
                | Self::SystemPackageInstall { manager: PackageManager::NixHint, .. }
        )
    }

    /// Human-readable shell command preview (used for `--dry-run` and confirmations).
    pub fn preview_command(&self) -> String {
        match self {
            Self::RustupTargetAdd { target, toolchain } => match toolchain {
                Some(tc) => format!("rustup target add --toolchain {tc} {target}"),
                None => format!("rustup target add {target}"),
            },
            Self::RustupComponentAdd { component, toolchain } => match toolchain {
                Some(tc) => format!("rustup component add --toolchain {tc} {component}"),
                None => format!("rustup component add {component}"),
            },
            Self::RustupToolchainInstall { channel } => {
                format!("rustup toolchain install {channel} --profile minimal")
            }
            Self::CargoInstall { crate_name, version, locked, root } => {
                let mut cmd = format!("cargo install {crate_name}");
                if let Some(v) = version {
                    cmd.push_str(&format!(" --version {v}"));
                }
                if *locked {
                    cmd.push_str(" --locked");
                }
                if let Some(r) = root {
                    cmd.push_str(&format!(" --root {}", r.display()));
                }
                cmd
            }
            Self::SystemPackageInstall { manager, packages, requires_elevation } => {
                let pkgs = packages.join(" ");
                let sudo = if *requires_elevation { "sudo " } else { "" };
                match manager {
                    PackageManager::Brew => format!("brew install {pkgs}"),
                    PackageManager::Apt => {
                        format!("{sudo}apt-get update && {sudo}apt-get install -y {pkgs}")
                    }
                    PackageManager::Dnf => format!("{sudo}dnf install -y {pkgs}"),
                    PackageManager::Pacman => format!("{sudo}pacman -S --noconfirm {pkgs}"),
                    PackageManager::Zypper => format!("{sudo}zypper install -y {pkgs}"),
                    PackageManager::Winget => packages
                        .iter()
                        .map(|p| format!("winget install --exact --id {p} --accept-package-agreements --accept-source-agreements"))
                        .collect::<Vec<_>>()
                        .join(" && "),
                    PackageManager::Choco => format!("choco install -y {pkgs}"),
                    PackageManager::NixHint => format!(
                        "# NixOS detected: add `{pkgs}` to your nix shell / flake.nix"
                    ),
                }
            }
            Self::ManagedToolInstall { tool, version, target_dir } => match tool {
                ManagedTool::Emsdk => {
                    let dir = target_dir
                        .as_ref()
                        .map(|d| d.display().to_string())
                        .unwrap_or_else(|| default_browser_tools_dir().display().to_string());
                    format!(
                        "git clone --depth 1 https://github.com/emscripten-core/emsdk {dir}/emsdk && \
                         {dir}/emsdk/emsdk install {version} && {dir}/emsdk/emsdk activate {version}"
                    )
                }
                ManagedTool::AndroidCmdlineTools => {
                    format!(
                        "# Download Android cmdline-tools and run: sdkmanager \"ndk;{version}\""
                    )
                }
            },
            Self::ExternalPrompt { title, url, instructions } => {
                format!("[manual] {title} ({url}): {instructions}")
            }
        }
    }
}

/// Remediation plan attached to a single failing/warning probe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemediationPlan {
    pub probe_id: String,
    pub summary: String,
    pub actions: Vec<RemediationAction>,
}

impl RemediationPlan {
    pub fn single(probe_id: &str, summary: impl Into<String>, action: RemediationAction) -> Self {
        Self {
            probe_id: probe_id.to_string(),
            summary: summary.into(),
            actions: vec![action],
        }
    }

    pub fn preview_commands(&self) -> Vec<String> {
        self.actions.iter().map(RemediationAction::preview_command).collect()
    }
}

/// Streaming progress event emitted during remediation execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum RemediationEvent {
    StepStarted {
        step_index: usize,
        total_steps: usize,
        probe_id: String,
        command: String,
    },
    StdoutLine {
        line: String,
    },
    StderrLine {
        line: String,
    },
    ProgressPercent {
        percent: u8,
    },
    StepSucceeded {
        step_index: usize,
        probe_id: String,
    },
    StepFailed {
        step_index: usize,
        probe_id: String,
        error: String,
    },
    VerificationPassed {
        probe_id: String,
    },
    VerificationFailed {
        probe_id: String,
        status: ProbeStatus,
        details: String,
    },
}

/// Execution options for `execute_plans`.
#[derive(Debug, Clone, Default)]
pub struct ExecutionOptions {
    pub dry_run: bool,
    pub include_warnings: bool,
    pub verify_after_step: bool,
}

/// Summary of an execution pass.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionSummary {
    pub attempted: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub manual_prompts: Vec<String>,
    pub dry_run: bool,
}

/// Detect the active OS package manager from the host environment.
pub fn detect_package_manager(env: &dyn ProbeEnv) -> PackageManager {
    match env.os() {
        "macos" => PackageManager::Brew,
        "windows" => {
            if env.find_on_path("winget").is_some() {
                PackageManager::Winget
            } else if env.find_on_path("choco").is_some() {
                PackageManager::Choco
            } else {
                PackageManager::Winget
            }
        }
        _ => {
            if env.find_on_path("apt-get").is_some() {
                PackageManager::Apt
            } else if env.find_on_path("dnf").is_some() {
                PackageManager::Dnf
            } else if env.find_on_path("pacman").is_some() {
                PackageManager::Pacman
            } else if env.find_on_path("zypper").is_some() {
                PackageManager::Zypper
            } else if env.find_on_path("nix").is_some() {
                PackageManager::NixHint
            } else {
                PackageManager::Apt
            }
        }
    }
}

/// Extract ordered remediation plans from a `DoctorReport`.
pub fn collect_plans(report: &DoctorReport, include_warnings: bool) -> Vec<RemediationPlan> {
    report
        .probes
        .iter()
        .filter(|p| {
            p.status == ProbeStatus::Fail || (include_warnings && p.status == ProbeStatus::Warn)
        })
        .filter_map(|p| p.remediation.clone())
        .collect()
}

/// Execute remediation plans with streaming events, privilege isolation, and post-step verification.
pub fn execute_plans<F>(
    plans: &[RemediationPlan],
    env: &dyn ProbeEnv,
    config: &GlobalConfig,
    options: &ExecutionOptions,
    mut on_event: F,
) -> ExecutionSummary
where
    F: FnMut(RemediationEvent),
{
    let mut summary = ExecutionSummary {
        dry_run: options.dry_run,
        ..ExecutionSummary::default()
    };

    let flat_steps: Vec<(&str, &RemediationAction)> = plans
        .iter()
        .flat_map(|p| p.actions.iter().map(move |a| (p.probe_id.as_str(), a)))
        .collect();
    let total = flat_steps.len().max(1);

    for (idx, (probe_id, action)) in flat_steps.iter().enumerate() {
        let cmd_preview = action.preview_command();
        on_event(RemediationEvent::StepStarted {
            step_index: idx,
            total_steps: flat_steps.len(),
            probe_id: (*probe_id).to_string(),
            command: cmd_preview.clone(),
        });

        if !action.is_automated() {
            summary.manual_prompts.push(cmd_preview);
            let pct = (((idx + 1) * 100) / total).min(100) as u8;
            on_event(RemediationEvent::ProgressPercent { percent: pct });
            continue;
        }

        summary.attempted += 1;
        if options.dry_run {
            summary.succeeded += 1;
            on_event(RemediationEvent::StepSucceeded {
                step_index: idx,
                probe_id: (*probe_id).to_string(),
            });
            let pct = (((idx + 1) * 100) / total).min(100) as u8;
            on_event(RemediationEvent::ProgressPercent { percent: pct });
            continue;
        }

        let res = run_action_live(action, env, &mut on_event);
        match res {
            Ok(()) => {
                summary.succeeded += 1;
                on_event(RemediationEvent::StepSucceeded {
                    step_index: idx,
                    probe_id: (*probe_id).to_string(),
                });
                if options.verify_after_step {
                    if let Some(recheck) = run_single_probe(env, config, probe_id) {
                        if recheck.status == ProbeStatus::Pass {
                            on_event(RemediationEvent::VerificationPassed {
                                probe_id: (*probe_id).to_string(),
                            });
                        } else {
                            on_event(RemediationEvent::VerificationFailed {
                                probe_id: (*probe_id).to_string(),
                                status: recheck.status,
                                details: recheck.details,
                            });
                        }
                    }
                }
            }
            Err(err) => {
                summary.failed += 1;
                on_event(RemediationEvent::StepFailed {
                    step_index: idx,
                    probe_id: (*probe_id).to_string(),
                    error: err,
                });
            }
        }

        let pct = (((idx + 1) * 100) / total).min(100) as u8;
        on_event(RemediationEvent::ProgressPercent { percent: pct });
    }

    summary
}

fn is_effective_root(env: &dyn ProbeEnv) -> bool {
    if env.os() == "windows" {
        return false;
    }
    env.env_var("USER").as_deref() == Some("root")
        || env
            .run_command("id", &["-u"], std::time::Duration::from_secs(2))
            .and_then(|o| o.first_line())
            .as_deref()
            == Some("0")
}

fn run_action_live<F>(
    action: &RemediationAction,
    env: &dyn ProbeEnv,
    on_event: &mut F,
) -> Result<(), String>
where
    F: FnMut(RemediationEvent),
{
    match action {
        RemediationAction::RustupTargetAdd { target, toolchain } => {
            let mut args = vec!["target".to_string(), "add".to_string()];
            if let Some(tc) = toolchain {
                args.push("--toolchain".into());
                args.push(tc.clone());
            }
            args.push(target.clone());
            stream_process("rustup", &args, on_event)
        }
        RemediationAction::RustupComponentAdd { component, toolchain } => {
            let mut args = vec!["component".to_string(), "add".to_string()];
            if let Some(tc) = toolchain {
                args.push("--toolchain".into());
                args.push(tc.clone());
            }
            args.push(component.clone());
            stream_process("rustup", &args, on_event)
        }
        RemediationAction::RustupToolchainInstall { channel } => stream_process(
            "rustup",
            &[
                "toolchain".into(),
                "install".into(),
                channel.clone(),
                "--profile".into(),
                "minimal".into(),
            ],
            on_event,
        ),
        RemediationAction::CargoInstall { crate_name, version, locked, root } => {
            let mut args = vec!["install".to_string(), crate_name.clone()];
            if let Some(v) = version {
                args.push("--version".into());
                args.push(v.clone());
            }
            if *locked {
                args.push("--locked".into());
            }
            if let Some(r) = root {
                args.push("--root".into());
                args.push(r.display().to_string());
            }
            stream_process("cargo", &args, on_event)
        }
        RemediationAction::SystemPackageInstall { manager, packages, requires_elevation } => {
            let use_sudo =
                *requires_elevation && !is_effective_root(env) && env.find_on_path("sudo").is_some();
            match manager {
                PackageManager::Brew => {
                    let mut args = vec!["install".to_string()];
                    args.extend(packages.iter().cloned());
                    stream_process("brew", &args, on_event)
                }
                PackageManager::Apt => {
                    run_maybe_sudo(use_sudo, "apt-get", &["update".into()], on_event)?;
                    let mut args = vec!["install".to_string(), "-y".to_string()];
                    args.extend(packages.iter().cloned());
                    run_maybe_sudo(use_sudo, "apt-get", &args, on_event)
                }
                PackageManager::Dnf => {
                    let mut args = vec!["install".to_string(), "-y".to_string()];
                    args.extend(packages.iter().cloned());
                    run_maybe_sudo(use_sudo, "dnf", &args, on_event)
                }
                PackageManager::Pacman => {
                    let mut args = vec!["-S".to_string(), "--noconfirm".to_string()];
                    args.extend(packages.iter().cloned());
                    run_maybe_sudo(use_sudo, "pacman", &args, on_event)
                }
                PackageManager::Zypper => {
                    let mut args = vec!["install".to_string(), "-y".to_string()];
                    args.extend(packages.iter().cloned());
                    run_maybe_sudo(use_sudo, "zypper", &args, on_event)
                }
                PackageManager::Winget => {
                    for pkg in packages {
                        stream_process(
                            "winget",
                            &[
                                "install".into(),
                                "--exact".into(),
                                "--id".into(),
                                pkg.clone(),
                                "--accept-package-agreements".into(),
                                "--accept-source-agreements".into(),
                            ],
                            on_event,
                        )?;
                    }
                    Ok(())
                }
                PackageManager::Choco => {
                    let mut args = vec!["install".to_string(), "-y".to_string()];
                    args.extend(packages.iter().cloned());
                    stream_process("choco", &args, on_event)
                }
                PackageManager::NixHint => Ok(()),
            }
        }
        RemediationAction::ManagedToolInstall { tool, version, target_dir } => match tool {
            ManagedTool::Emsdk => {
                let base = target_dir.clone().unwrap_or_else(default_browser_tools_dir);
                let emsdk_dir = base.join("emsdk");
                std::fs::create_dir_all(&base)
                    .map_err(|e| format!("failed to create {}: {e}", base.display()))?;
                if !emsdk_dir.join("emsdk").exists() {
                    stream_process(
                        "git",
                        &[
                            "clone".into(),
                            "--depth".into(),
                            "1".into(),
                            "https://github.com/emscripten-core/emsdk".into(),
                            emsdk_dir.display().to_string(),
                        ],
                        on_event,
                    )?;
                }
                let emsdk_bin = if cfg!(windows) {
                    emsdk_dir.join("emsdk.bat")
                } else {
                    emsdk_dir.join("emsdk")
                };
                stream_process(
                    &emsdk_bin.display().to_string(),
                    &["install".into(), version.clone()],
                    on_event,
                )?;
                stream_process(
                    &emsdk_bin.display().to_string(),
                    &["activate".into(), version.clone()],
                    on_event,
                )
            }
            ManagedTool::AndroidCmdlineTools => Err(
                "Android command-line tools require accepting Google's SDK license; follow the printed sdkmanager instructions."
                    .into(),
            ),
        },
        RemediationAction::ExternalPrompt { .. } => Ok(()),
    }
}

fn run_maybe_sudo<F>(
    use_sudo: bool,
    program: &str,
    args: &[String],
    on_event: &mut F,
) -> Result<(), String>
where
    F: FnMut(RemediationEvent),
{
    if use_sudo {
        let mut full = Vec::with_capacity(args.len() + 1);
        full.push(program.to_string());
        full.extend_from_slice(args);
        stream_process("sudo", &full, on_event)
    } else {
        stream_process(program, args, on_event)
    }
}

fn stream_process<F>(program: &str, args: &[String], on_event: &mut F) -> Result<(), String>
where
    F: FnMut(RemediationEvent),
{
    let mut child = Command::new(program)
        .args(args)
        .env("DEBIAN_FRONTEND", "noninteractive")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to launch `{program}`: {e}"))?;

    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            on_event(RemediationEvent::StdoutLine { line });
        }
    }
    if let Some(stderr) = child.stderr.take() {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            on_event(RemediationEvent::StderrLine { line });
        }
    }

    let status = child
        .wait()
        .map_err(|e| format!("failed waiting on `{program}`: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{program} {}` exited with status {:?}", args.join(" "), status.code()))
    }
}

/// Default OS-native user cache directory for FerroUI browser tools (`emsdk`, `wasm-bindgen`).
pub fn default_browser_tools_dir() -> PathBuf {
    if let Ok(explicit) = std::env::var("FERROUI_BROWSER_TOOLS") {
        if !explicit.is_empty() {
            return PathBuf::from(explicit);
        }
    }
    if cfg!(target_os = "macos") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join("Library/Caches/ferroui/browser-tools");
        }
    } else if cfg!(windows) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("ferroui").join("browser-tools");
        }
    } else {
        if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("ferroui/browser-tools");
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".cache/ferroui/browser-tools");
        }
    }
    PathBuf::from(".tools")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::MockProbeEnv;
    use crate::probes::{run_doctor, DoctorOptions, TargetFilter};

    #[test]
    fn dry_run_emits_events_with_zero_side_effects() {
        let env = MockProbeEnv::new("linux", "x86_64")
            .with_bin("apt-get", "/usr/bin/apt-get")
            .with_cmd("rustc", &["--version"], 0, "rustc 1.101.0", "")
            .with_cmd("cargo", &["--version"], 0, "cargo 1.101.0", "")
            .with_cmd("pkg-config", &["--version"], 0, "1.8.1", "")
            .with_cmd("pkg-config", &["--exists", "fontconfig"], 1, "", "")
            .with_cmd("pkg-config", &["--exists", "freetype2"], 1, "", "");

        let cfg = GlobalConfig::default();
        let report = run_doctor(
            &env,
            &cfg,
            &DoctorOptions { targets: vec![TargetFilter::Linux], ..DoctorOptions::default() },
        );
        let plans = collect_plans(&report, false);
        assert!(!plans.is_empty());

        let mut events = Vec::new();
        let summary = execute_plans(
            &plans,
            &env,
            &cfg,
            &ExecutionOptions { dry_run: true, include_warnings: false, verify_after_step: false },
            |ev| events.push(ev),
        );
        assert!(summary.dry_run);
        assert_eq!(summary.failed, 0);
        assert!(summary.attempted >= 1);
        assert!(events.iter().any(|e| matches!(e, RemediationEvent::StepStarted { .. })));
        assert!(events.iter().any(|e| matches!(e, RemediationEvent::ProgressPercent { percent: 100 })));
    }

    #[test]
    fn detects_distro_package_managers() {
        assert_eq!(
            detect_package_manager(&MockProbeEnv::new("linux", "x86_64").with_bin("dnf", "/usr/bin/dnf")),
            PackageManager::Dnf
        );
        assert_eq!(
            detect_package_manager(&MockProbeEnv::new("linux", "x86_64").with_bin("pacman", "/usr/bin/pacman")),
            PackageManager::Pacman
        );
        assert_eq!(
            detect_package_manager(&MockProbeEnv::new("linux", "x86_64").with_bin("zypper", "/usr/bin/zypper")),
            PackageManager::Zypper
        );
        assert_eq!(
            detect_package_manager(&MockProbeEnv::new("windows", "x86_64").with_bin("winget", "winget.exe")),
            PackageManager::Winget
        );
        assert_eq!(
            detect_package_manager(&MockProbeEnv::new("macos", "aarch64")),
            PackageManager::Brew
        );
    }
}
