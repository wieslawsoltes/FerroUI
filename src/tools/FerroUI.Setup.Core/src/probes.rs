//! Parallel diagnostic probe engine for `ferroui doctor`.
//!
//! Covers:
//! - System & Workspace feature auto-detection (`Cargo.toml` / `ferroui.toml`)
//! - Rust toolchain (`rustc >= 1.101`, `cargo`, `rustup`)
//! - Native build tools (C++ compiler, CMake, Ninja, Python 3, optional `--check-network`)
//! - Desktop platforms (macOS, Windows, Linux with `#![forbid(unsafe_code)]` safe `ldconfig` + multiarch checks)
//! - Optional accelerators (`sccache`, `lld`/`mold`, `cargo-ferro`)
//! - Mobile targets (iOS Xcode/SDK/Simulators/targets, Android SDK/NDK `28.2.13676358`/build-tools/`ANDROID_NDK` guard/VROOOM guardrail)
//! - Browser/WASM (Rust `1.101.0`, `wasm32-unknown-emscripten`, `wasm32-unknown-unknown`, Emscripten `6.0.10`, `wasm-bindgen-cli`, threaded nightly)
//! - Renderers (`skia`, `vello`, `vello-hybrid`, `vello-gpu`, `progpu`, `progpu-rust`, `quartz`, `d2d`)
//! - Interop (`--interop`: C/C++, .NET SDK, Go, Python)
//! - Cross-compilation (`--cross`: Docker/Podman/binfmt, `cargo-zigbuild`, `cargo-xwin`, `cross`, `zig`)
//! - Code signing (`--signing`: macOS Keychain/`notarytool`, Windows `signtool`/`osslsigncode`, Linux GPG, Android keystore, Apple provisioning)
//! - Sanitized Markdown (`--markdown`) and JSON (`--json`) report export.

use crate::config::GlobalConfig;
use crate::env::ProbeEnv;
use crate::pins::{version_satisfies_min, SemVer, ToolchainPins};
use crate::remediation::{
    detect_package_manager, ManagedTool, PackageManager, RemediationAction, RemediationPlan,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Default timeout per external probe command.
pub const DEFAULT_PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// Grouping category displayed by `ferroui doctor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeCategory {
    System,
    RustToolchain,
    NativeBuildTools,
    DesktopPlatform,
    GpuAndWindowing,
    OptionalAccelerators,
    MobileIos,
    MobileAndroid,
    BrowserWasm,
    Renderer,
    Interop,
    CrossCompilation,
    CodeSigning,
}

impl ProbeCategory {
    pub fn display_title(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::RustToolchain => "Rust Toolchain",
            Self::NativeBuildTools => "Native Build Tools",
            Self::DesktopPlatform => "Desktop Platform",
            Self::GpuAndWindowing => "GPU & Windowing",
            Self::OptionalAccelerators => "Optional Accelerators",
            Self::MobileIos => "iOS Target",
            Self::MobileAndroid => "Android Target",
            Self::BrowserWasm => "Browser / WASM Target",
            Self::Renderer => "Renderer Backend",
            Self::Interop => "Language Interop",
            Self::CrossCompilation => "Cross-Compilation",
            Self::CodeSigning => "Code Signing",
        }
    }
}

/// Outcome of an individual probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeStatus {
    Pass,
    Warn,
    Fail,
    Skip,
}

impl ProbeStatus {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Pass => "OK",
            Self::Warn => "WARN",
            Self::Fail => "FAIL",
            Self::Skip => "SKIP",
        }
    }
}

/// Target filter for `ferroui doctor --target <...>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TargetFilter {
    All,
    Desktop,
    MacOs,
    Windows,
    Linux,
    Ios,
    Android,
    Browser,
    Headless,
}

impl TargetFilter {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "all" => Ok(Self::All),
            "desktop" => Ok(Self::Desktop),
            "macos" | "darwin" => Ok(Self::MacOs),
            "windows" | "win32" | "win" => Ok(Self::Windows),
            "linux" => Ok(Self::Linux),
            "ios" => Ok(Self::Ios),
            "android" => Ok(Self::Android),
            "browser" | "web" | "wasm" => Ok(Self::Browser),
            "headless" => Ok(Self::Headless),
            other => Err(format!(
                "unknown target `{other}` (expected: all, desktop, macos, windows, linux, ios, android, browser, headless)"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Desktop => "desktop",
            Self::MacOs => "macos",
            Self::Windows => "windows",
            Self::Linux => "linux",
            Self::Ios => "ios",
            Self::Android => "android",
            Self::Browser => "browser",
            Self::Headless => "headless",
        }
    }
}

/// Renderer backend filter for `ferroui doctor --renderer <...>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RendererKind {
    Skia,
    Vello,
    VelloHybrid,
    VelloGpu,
    ProGpu,
    ProGpuRust,
    Quartz,
    D2d,
}

impl RendererKind {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "skia" => Ok(Self::Skia),
            "vello" | "vello-cpu" => Ok(Self::Vello),
            "vello-hybrid" => Ok(Self::VelloHybrid),
            "vello-gpu" => Ok(Self::VelloGpu),
            "progpu" => Ok(Self::ProGpu),
            "progpu-rust" => Ok(Self::ProGpuRust),
            "quartz" => Ok(Self::Quartz),
            "d2d" | "direct2d" => Ok(Self::D2d),
            other => Err(format!(
                "unknown renderer `{other}` (expected: skia, vello, vello-hybrid, vello-gpu, progpu, progpu-rust, quartz, d2d)"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Skia => "skia",
            Self::Vello => "vello",
            Self::VelloHybrid => "vello-hybrid",
            Self::VelloGpu => "vello-gpu",
            Self::ProGpu => "progpu",
            Self::ProGpuRust => "progpu-rust",
            Self::Quartz => "quartz",
            Self::D2d => "d2d",
        }
    }
}

/// Structured result returned by each probe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeReport {
    pub id: String,
    pub category: ProbeCategory,
    pub status: ProbeStatus,
    pub detected_version: Option<String>,
    pub expected_requirement: Option<String>,
    pub details: String,
    pub remediation: Option<RemediationPlan>,
    pub duration_ms: u64,
}

/// Features and targets automatically inferred from the current directory's `Cargo.toml` / `ferroui.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceDetection {
    pub manifest_path: Option<String>,
    pub project_manifest: Option<String>,
    pub is_ferroui_repo: bool,
    pub detected_features: Vec<String>,
    pub inferred_targets: Vec<TargetFilter>,
    pub inferred_renderers: Vec<RendererKind>,
}

/// Options controlling `ferroui doctor`.
#[derive(Debug, Clone, Default)]
pub struct DoctorOptions {
    pub targets: Vec<TargetFilter>,
    pub renderers: Vec<RendererKind>,
    pub check_interop: bool,
    pub check_signing: bool,
    pub check_cross: bool,
    pub check_network: bool,
    pub strict: bool,
    pub timeout: Option<Duration>,
}

/// Aggregate pass/warn/fail/skip counts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorSummary {
    pub pass: usize,
    pub warn: usize,
    pub fail: usize,
    pub skip: usize,
    pub total_duration_ms: u64,
    pub ok: bool,
}

/// Complete machine-readable diagnostic report emitted by `ferroui doctor --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub schema_version: u32,
    pub cli_version: String,
    pub host_os: String,
    pub host_arch: String,
    pub pins: ToolchainPins,
    pub workspace: WorkspaceDetection,
    pub probes: Vec<ProbeReport>,
    pub summary: DoctorSummary,
}

impl DoctorReport {
    /// Exit code following CLI specification (`0` ok, `1` failure or warning under `--strict`).
    pub fn exit_code(&self, strict: bool) -> u8 {
        if self.summary.fail > 0 || (strict && self.summary.warn > 0) {
            1
        } else {
            0
        }
    }

    /// Serialize to formatted JSON conforming to `docs/cli-doctor-schema.json`.
    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("JSON serialization error: {e}"))
    }

    /// Export a sanitized, collapsible GitHub-flavored Markdown report for issue templates.
    pub fn to_redacted_markdown(&self, env: &dyn ProbeEnv) -> String {
        let mut raw = String::new();
        raw.push_str("<details>\n<summary>ferroui doctor output</summary>\n\n");
        raw.push_str(&format!(
            "- **CLI Version:** `{}`\n- **Host:** `{}` (`{}`)\n- **Pinned Rust MSRV:** `{}` (Browser `{}`, Emscripten `{}`, wasm-bindgen `{}`)\n- **Summary:** {} pass, {} warn, {} fail, {} skip ({} ms)\n\n",
            self.cli_version,
            self.host_os,
            self.host_arch,
            self.pins.rust_msrv,
            self.pins.browser_rust,
            self.pins.emsdk,
            self.pins.wasm_bindgen,
            self.summary.pass,
            self.summary.warn,
            self.summary.fail,
            self.summary.skip,
            self.summary.total_duration_ms
        ));
        raw.push_str("| Status | Category | Check | Detected | Details |\n");
        raw.push_str("| --- | --- | --- | --- | --- |\n");
        for p in &self.probes {
            let det = p.detected_version.as_deref().unwrap_or("-");
            let details = p.details.replace('|', "\\|").replace('\n', " ");
            raw.push_str(&format!(
                "| `{}` | {} | `{}` | `{}` | {} |\n",
                p.status.badge(),
                p.category.display_title(),
                p.id,
                det.replace('|', "\\|"),
                details
            ));
        }
        raw.push_str("\n</details>\n");
        redact_sensitive_text(&raw, env)
    }

    /// Render a human-readable terminal report grouped by section.
    pub fn to_pretty_text(&self, use_color: bool, verbose: bool) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "FerroUI Doctor ({} · {}/{})\n",
            self.cli_version, self.host_os, self.host_arch
        ));
        out.push_str("============================================================\n");

        let mut categories: Vec<ProbeCategory> = self.probes.iter().map(|p| p.category).collect();
        categories.sort();
        categories.dedup();

        for cat in categories {
            out.push_str(&format!("\n{}\n", cat.display_title()));
            for p in self.probes.iter().filter(|p| p.category == cat) {
                let badge = format_badge(p.status, use_color);
                let ver_suffix = p
                    .detected_version
                    .as_deref()
                    .map(|v| format!(" [{v}]"))
                    .unwrap_or_default();
                let dur_suffix = if verbose {
                    format!(" ({}ms)", p.duration_ms)
                } else {
                    String::new()
                };
                out.push_str(&format!(
                    "  {badge} {:<28} {}{}{}\n",
                    p.id, p.details, ver_suffix, dur_suffix
                ));
                if let Some(rem) = &p.remediation {
                    if p.status != ProbeStatus::Pass && p.status != ProbeStatus::Skip {
                        out.push_str(&format!("         fix: {}\n", rem.summary));
                        for cmd in rem.preview_commands() {
                            out.push_str(&format!("              $ {cmd}\n"));
                        }
                    }
                }
            }
        }

        out.push_str(&format!(
            "\nSummary: {} ok, {} warn, {} fail, {} skip ({} ms)\n",
            self.summary.pass,
            self.summary.warn,
            self.summary.fail,
            self.summary.skip,
            self.summary.total_duration_ms
        ));
        if self.summary.fail > 0 {
            out.push_str("Next step: run `ferroui doctor --fix` or `ferroui setup` to resolve failed checks.\n");
        }
        out
    }
}

fn format_badge(status: ProbeStatus, use_color: bool) -> String {
    if !use_color {
        return format!("[{:<4}]", status.badge());
    }
    match status {
        ProbeStatus::Pass => "\x1b[32m[OK  ]\x1b[0m".to_string(),
        ProbeStatus::Warn => "\x1b[33m[WARN]\x1b[0m".to_string(),
        ProbeStatus::Fail => "\x1b[31m[FAIL]\x1b[0m".to_string(),
        ProbeStatus::Skip => "\x1b[90m[SKIP]\x1b[0m".to_string(),
    }
}

/// Redact home usernames, secret env values, tokens, and 40-hex/64-hex signing fingerprints.
pub fn redact_sensitive_text(input: &str, env: &dyn ProbeEnv) -> String {
    let mut s = input.to_string();

    for key in ["HOME", "USERPROFILE"] {
        if let Some(home) = env.env_var(key) {
            if home.len() >= 3 {
                s = s.replace(&home, "<HOME>");
            }
        }
    }
    for key in ["USER", "USERNAME", "LOGNAME"] {
        if let Some(user) = env.env_var(key) {
            if user.len() >= 2 {
                s = s.replace(&format!("/Users/{user}"), "/Users/<USER>");
                s = s.replace(&format!("/home/{user}"), "/home/<USER>");
                s = s.replace(&format!("\\Users\\{user}"), "\\Users\\<USER>");
            }
        }
    }
    // Redact known secret env var values if they ever appeared in output.
    for secret_key in [
        "GITHUB_TOKEN",
        "GH_TOKEN",
        "CARGO_REGISTRY_TOKEN",
        "APPLE_API_KEY",
        "APPLE_PASSWORD",
        "ANDROID_KEYSTORE_PASSWORD",
        "SIGNING_PASSWORD",
    ] {
        if let Some(val) = env.env_var(secret_key) {
            if val.len() >= 4 {
                s = s.replace(&val, "<REDACTED>");
            }
        }
    }
    // Redact GitHub / bearer token prefixes (`ghp_`, `gho_`, `github_pat_`).
    for prefix in ["ghp_", "gho_", "ghu_", "ghs_", "github_pat_"] {
        s = redact_prefixed_token(&s, prefix);
    }
    // Redact 40-char (SHA-1) or 64-char (SHA-256) hex certificate fingerprints.
    s = redact_hex_fingerprints(&s);
    s
}

fn redact_prefixed_token(input: &str, prefix: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find(prefix) {
        out.push_str(&rest[..idx]);
        out.push_str("<REDACTED_TOKEN>");
        let after = &rest[idx + prefix.len()..];
        let skip = after
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
            .count();
        rest = &after[skip..];
    }
    out.push_str(rest);
    out
}

fn redact_hex_fingerprints(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_hexdigit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                i += 1;
            }
            let len = i - start;
            let before_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
            let after_ok = i == bytes.len() || !bytes[i].is_ascii_alphanumeric();
            if before_ok && after_ok && (len == 40 || len == 64) {
                out.push_str("<REDACTED_FINGERPRINT>");
            } else {
                out.push_str(&input[start..i]);
            }
        } else {
            let ch = input[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Inspect `Cargo.toml` and `ferroui.toml` in `cwd` (or ancestors) to infer active features & targets.
pub fn detect_workspace(env: &dyn ProbeEnv) -> WorkspaceDetection {
    let cwd = env.current_dir();
    let mut det = WorkspaceDetection::default();

    // Locate nearest Cargo.toml
    let mut cargo_toml_path = None;
    for anc in cwd.ancestors() {
        let cand = anc.join("Cargo.toml");
        if env.is_file(&cand) {
            cargo_toml_path = Some(cand);
            break;
        }
    }
    if let Some(manifest_path) = cargo_toml_path {
        det.manifest_path = Some(manifest_path.display().to_string());
        if let Some(root) = manifest_path.parent() {
            if env.is_file(&root.join("src/FerroUI.Base/Cargo.toml"))
                && env.is_file(&root.join("scripts/browser/setup.sh"))
            {
                det.is_ferroui_repo = true;
            }
            let ferroui_toml = root.join("ferroui.toml");
            if env.is_file(&ferroui_toml) {
                det.project_manifest = Some(ferroui_toml.display().to_string());
                if let Some(ft) = env.read_to_string(&ferroui_toml) {
                    infer_from_text(&ft, &mut det);
                }
            }
        }
        if let Some(content) = env.read_to_string(&manifest_path) {
            infer_from_text(&content, &mut det);
        }
    }
    det.detected_features.sort();
    det.detected_features.dedup();
    det.inferred_targets.sort();
    det.inferred_targets.dedup();
    det.inferred_renderers.sort();
    det.inferred_renderers.dedup();
    det
}

fn infer_from_text(content: &str, det: &mut WorkspaceDetection) {
    let feature_keywords = [
        "vello",
        "vello-hybrid",
        "vello-gpu",
        "progpu",
        "progpu-rust",
        "browser",
        "browser-vello",
        "winui-xaml",
        "media3d",
        "devtools",
        "vulkan",
        "graphite-vulkan",
        "android",
        "ios",
        "headless",
        "quartz",
        "direct2d",
        "xaml",
    ];
    for kw in feature_keywords {
        let quoted = format!("\"{kw}\"");
        let crate_kw = format!("ferroui-{kw}");
        if content.contains(&quoted) || content.contains(&crate_kw) {
            det.detected_features.push(kw.to_string());
        }
    }
    if det.detected_features.iter().any(|f| f == "browser" || f == "browser-vello")
        || content.contains("wasm32-unknown-emscripten")
    {
        det.inferred_targets.push(TargetFilter::Browser);
    }
    if det.detected_features.iter().any(|f| f == "android")
        || content.contains("aarch64-linux-android")
    {
        det.inferred_targets.push(TargetFilter::Android);
    }
    if det.detected_features.iter().any(|f| f == "ios")
        || content.contains("aarch64-apple-ios")
    {
        det.inferred_targets.push(TargetFilter::Ios);
    }
    if det.detected_features.iter().any(|f| f == "progpu") {
        det.inferred_renderers.push(RendererKind::ProGpu);
    }
    if det.detected_features.iter().any(|f| f == "progpu-rust") {
        det.inferred_renderers.push(RendererKind::ProGpuRust);
    }
    if det.detected_features.iter().any(|f| f == "vello-gpu") {
        det.inferred_renderers.push(RendererKind::VelloGpu);
    } else if det.detected_features.iter().any(|f| f == "vello-hybrid") {
        det.inferred_renderers.push(RendererKind::VelloHybrid);
    } else if det.detected_features.iter().any(|f| f == "vello") {
        det.inferred_renderers.push(RendererKind::Vello);
    }
}

/// Trait implemented by each diagnostic check.
pub trait Probe: Send + Sync {
    fn id(&self) -> &'static str;
    fn run(&self, ctx: &ProbeContext<'_>) -> ProbeReport;
}

/// Immutable context shared across all concurrent probes.
pub struct ProbeContext<'a> {
    pub env: &'a dyn ProbeEnv,
    pub pins: &'a ToolchainPins,
    pub config: &'a GlobalConfig,
    pub workspace: &'a WorkspaceDetection,
    pub options: &'a DoctorOptions,
    pub timeout: Duration,
}

/// Run the full `ferroui doctor` suite in parallel across worker threads.
pub fn run_doctor(
    env: &dyn ProbeEnv,
    config: &GlobalConfig,
    options: &DoctorOptions,
) -> DoctorReport {
    let overall_start = Instant::now();
    let workspace = detect_workspace(env);
    let explicit_repo = if config.toolchains.ferroui_repo_path.is_empty() {
        None
    } else {
        Some(PathBuf::from(&config.toolchains.ferroui_repo_path))
    };
    let pins = ToolchainPins::discover(&env.current_dir(), explicit_repo.as_deref());
    let timeout = options.timeout.unwrap_or(DEFAULT_PROBE_TIMEOUT);

    // Resolve active targets: explicit CLI flags > workspace auto-detected targets + host desktop.
    let mut active_targets: BTreeSet<TargetFilter> = BTreeSet::new();
    if options.targets.is_empty() {
        active_targets.insert(TargetFilter::Desktop);
        if !workspace.is_ferroui_repo {
            for t in &workspace.inferred_targets {
                active_targets.insert(*t);
            }
        }
    } else {
        for &t in &options.targets {
            if t == TargetFilter::All {
                active_targets.insert(TargetFilter::Desktop);
                active_targets.insert(TargetFilter::Ios);
                active_targets.insert(TargetFilter::Android);
                active_targets.insert(TargetFilter::Browser);
                active_targets.insert(TargetFilter::Headless);
            } else {
                active_targets.insert(t);
            }
        }
    }

    let mut active_renderers: BTreeSet<RendererKind> = options.renderers.iter().copied().collect();
    if active_renderers.is_empty() && !workspace.is_ferroui_repo {
        for &r in &workspace.inferred_renderers {
            active_renderers.insert(r);
        }
    }

    let ctx = ProbeContext {
        env,
        pins: &pins,
        config,
        workspace: &workspace,
        options,
        timeout,
    };

    // Assemble ordered probe jobs.
    type ProbeFn = Box<dyn Fn(&ProbeContext<'_>) -> ProbeReport + Send + Sync>;
    let mut jobs: Vec<ProbeFn> = Vec::new();

    // System & workspace
    jobs.push(Box::new(probe_system_host));
    jobs.push(Box::new(probe_workspace_context));

    // Rust toolchain
    jobs.push(Box::new(probe_rustc));
    jobs.push(Box::new(probe_cargo));
    jobs.push(Box::new(probe_rustup));

    // Native build tools
    jobs.push(Box::new(probe_cpp_compiler));
    jobs.push(Box::new(probe_cmake));
    jobs.push(Box::new(probe_ninja));
    jobs.push(Box::new(probe_python3));
    if options.check_network {
        jobs.push(Box::new(probe_skia_network));
    }

    // Desktop platform probes
    let check_macos = active_targets.contains(&TargetFilter::MacOs)
        || (active_targets.contains(&TargetFilter::Desktop) && env.os() == "macos");
    let check_windows = active_targets.contains(&TargetFilter::Windows)
        || (active_targets.contains(&TargetFilter::Desktop) && env.os() == "windows");
    let check_linux = active_targets.contains(&TargetFilter::Linux)
        || (active_targets.contains(&TargetFilter::Desktop) && env.os() == "linux");

    if check_macos {
        jobs.push(Box::new(probe_macos_version));
        jobs.push(Box::new(probe_macos_clt));
        jobs.push(Box::new(probe_macos_metal));
    }
    if check_windows {
        jobs.push(Box::new(probe_windows_msvc));
        jobs.push(Box::new(probe_windows_libclang));
        jobs.push(Box::new(probe_windows_vulkan_and_winui));
    }
    if check_linux {
        jobs.push(Box::new(probe_linux_pkg_config));
        jobs.push(Box::new(probe_linux_fontconfig_freetype));
        jobs.push(Box::new(probe_linux_runtime_libs));
    }
    if active_targets.contains(&TargetFilter::Headless) {
        jobs.push(Box::new(probe_headless_target));
    }

    // Optional accelerators
    jobs.push(Box::new(probe_sccache));
    jobs.push(Box::new(probe_fast_linker));

    // Mobile: iOS
    if active_targets.contains(&TargetFilter::Ios) {
        jobs.push(Box::new(probe_ios_xcode_and_sdks));
        jobs.push(Box::new(probe_ios_rust_targets));
        jobs.push(Box::new(probe_ios_codesign));
    }

    // Mobile: Android
    if active_targets.contains(&TargetFilter::Android) {
        jobs.push(Box::new(probe_android_sdk_and_ndk));
        jobs.push(Box::new(probe_android_build_tools));
        jobs.push(Box::new(probe_android_rust_targets));
        jobs.push(Box::new(probe_android_vrooom_guardrail));
    }

    // Browser / WASM
    if active_targets.contains(&TargetFilter::Browser) {
        jobs.push(Box::new(probe_browser_rust_targets));
        jobs.push(Box::new(probe_browser_emscripten));
        jobs.push(Box::new(probe_browser_wasm_bindgen));
        jobs.push(Box::new(probe_browser_threaded_nightly));
    }

    // Renderers
    for renderer in active_renderers {
        jobs.push(Box::new(move |c| probe_renderer(c, renderer)));
    }

    // Interop
    if options.check_interop {
        jobs.push(Box::new(probe_interop_dotnet));
        jobs.push(Box::new(probe_interop_go));
        jobs.push(Box::new(probe_interop_python));
    }

    // Cross-compilation
    if options.check_cross {
        jobs.push(Box::new(probe_cross_docker_podman));
        jobs.push(Box::new(probe_cross_rust_tools));
    }

    // Code signing
    if options.check_signing {
        jobs.push(Box::new(probe_signing_macos));
        jobs.push(Box::new(probe_signing_windows));
        jobs.push(Box::new(probe_signing_linux_gpg));
        jobs.push(Box::new(probe_signing_mobile));
    }

    // Execute all probes concurrently while preserving deterministic output order.
    let probes: Vec<ProbeReport> = std::thread::scope(|s| {
        let handles: Vec<_> = jobs
            .iter()
            .map(|job| {
                let ctx_ref = &ctx;
                s.spawn(move || {
                    let t0 = Instant::now();
                    let mut rep = job(ctx_ref);
                    rep.duration_ms = t0.elapsed().as_millis() as u64;
                    rep
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    let mut summary = DoctorSummary {
        total_duration_ms: overall_start.elapsed().as_millis() as u64,
        ..DoctorSummary::default()
    };
    for p in &probes {
        match p.status {
            ProbeStatus::Pass => summary.pass += 1,
            ProbeStatus::Warn => summary.warn += 1,
            ProbeStatus::Fail => summary.fail += 1,
            ProbeStatus::Skip => summary.skip += 1,
        }
    }
    summary.ok = summary.fail == 0 && (!options.strict || summary.warn == 0);

    DoctorReport {
        schema_version: 1,
        cli_version: env!("CARGO_PKG_VERSION").to_string(),
        host_os: env.os().to_string(),
        host_arch: env.arch().to_string(),
        pins,
        workspace,
        probes,
        summary,
    }
}

/// Re-run a single probe by ID (used for post-remediation verification).
pub fn run_single_probe(
    env: &dyn ProbeEnv,
    config: &GlobalConfig,
    probe_id: &str,
) -> Option<ProbeReport> {
    let opts = DoctorOptions {
        targets: vec![TargetFilter::All],
        check_interop: true,
        check_signing: true,
        check_cross: true,
        ..DoctorOptions::default()
    };
    let report = run_doctor(env, config, &opts);
    report.probes.into_iter().find(|p| p.id == probe_id)
}

// ---------------------------------------------------------------------------
// Individual Probes
// ---------------------------------------------------------------------------

fn probe_system_host(ctx: &ProbeContext<'_>) -> ProbeReport {
    ProbeReport {
        id: "system.host".into(),
        category: ProbeCategory::System,
        status: ProbeStatus::Pass,
        detected_version: Some(format!("{}/{}", ctx.env.os(), ctx.env.arch())),
        expected_requirement: None,
        details: format!("Host platform {} ({})", ctx.env.os(), ctx.env.arch()),
        remediation: None,
        duration_ms: 0,
    }
}

fn probe_workspace_context(ctx: &ProbeContext<'_>) -> ProbeReport {
    let ws = ctx.workspace;
    let details = if ws.is_ferroui_repo {
        "Inside FerroUI workspace checkout (dynamic pins loaded)".to_string()
    } else if let Some(m) = &ws.manifest_path {
        if ws.detected_features.is_empty() {
            format!("Cargo project detected ({m})")
        } else {
            format!(
                "Cargo project detected ({m}); features: {}",
                ws.detected_features.join(", ")
            )
        }
    } else {
        "No Cargo.toml in current directory (using built-in FerroUI pins)".to_string()
    };
    ProbeReport {
        id: "system.workspace".into(),
        category: ProbeCategory::System,
        status: ProbeStatus::Pass,
        detected_version: Some(ctx.pins.ferroui_version.clone()),
        expected_requirement: None,
        details,
        remediation: None,
        duration_ms: 0,
    }
}

fn probe_rustc(ctx: &ProbeContext<'_>) -> ProbeReport {
    let req = format!(">= {}", ctx.pins.rust_msrv);
    match ctx.env.run_command("rustc", &["--version"], ctx.timeout) {
        Some(out) if out.success() => {
            let line = out.first_line().unwrap_or_default();
            let ver = SemVer::parse_from_text(&line).map(|v| v.to_string());
            if version_satisfies_min(&line, &ctx.pins.rust_msrv) {
                ProbeReport {
                    id: "rust.rustc".into(),
                    category: ProbeCategory::RustToolchain,
                    status: ProbeStatus::Pass,
                    detected_version: ver,
                    expected_requirement: Some(req),
                    details: line,
                    remediation: None,
                    duration_ms: 0,
                }
            } else {
                ProbeReport {
                    id: "rust.rustc".into(),
                    category: ProbeCategory::RustToolchain,
                    status: ProbeStatus::Fail,
                    detected_version: ver,
                    expected_requirement: Some(req),
                    details: format!("{line} is older than required Rust {}", ctx.pins.rust_msrv),
                    remediation: Some(RemediationPlan::single(
                        "rust.rustc",
                        format!("Install Rust {}", ctx.pins.browser_rust),
                        RemediationAction::RustupToolchainInstall {
                            channel: ctx.pins.browser_rust.clone(),
                        },
                    )),
                    duration_ms: 0,
                }
            }
        }
        _ => ProbeReport {
            id: "rust.rustc".into(),
            category: ProbeCategory::RustToolchain,
            status: ProbeStatus::Fail,
            detected_version: None,
            expected_requirement: Some(req),
            details: "rustc not found on PATH".into(),
            remediation: Some(RemediationPlan::single(
                "rust.rustc",
                "Install Rust via rustup (https://rustup.rs)",
                RemediationAction::ExternalPrompt {
                    title: "Install Rustup".into(),
                    url: "https://rustup.rs".into(),
                    instructions: "Install rustup and ensure ~/.cargo/bin is on PATH.".into(),
                },
            )),
            duration_ms: 0,
        },
    }
}

fn probe_cargo(ctx: &ProbeContext<'_>) -> ProbeReport {
    match ctx.env.run_command("cargo", &["--version"], ctx.timeout) {
        Some(out) if out.success() => {
            let line = out.first_line().unwrap_or_default();
            ProbeReport {
                id: "rust.cargo".into(),
                category: ProbeCategory::RustToolchain,
                status: ProbeStatus::Pass,
                detected_version: SemVer::parse_from_text(&line).map(|v| v.to_string()),
                expected_requirement: None,
                details: line,
                remediation: None,
                duration_ms: 0,
            }
        }
        _ => ProbeReport {
            id: "rust.cargo".into(),
            category: ProbeCategory::RustToolchain,
            status: ProbeStatus::Fail,
            detected_version: None,
            expected_requirement: None,
            details: "cargo not found on PATH".into(),
            remediation: Some(RemediationPlan::single(
                "rust.cargo",
                "Install Rust & Cargo via rustup",
                RemediationAction::ExternalPrompt {
                    title: "Install Cargo via rustup".into(),
                    url: "https://rustup.rs".into(),
                    instructions: "Run rustup installer from https://rustup.rs.".into(),
                },
            )),
            duration_ms: 0,
        },
    }
}

fn probe_rustup(ctx: &ProbeContext<'_>) -> ProbeReport {
    match ctx.env.run_command("rustup", &["show", "active-toolchain"], ctx.timeout) {
        Some(out) if out.success() => {
            let active = out.first_line().unwrap_or_default();
            ProbeReport {
                id: "rust.rustup".into(),
                category: ProbeCategory::RustToolchain,
                status: ProbeStatus::Pass,
                detected_version: Some(active.clone()),
                expected_requirement: None,
                details: format!("Active toolchain: {active}"),
                remediation: None,
                duration_ms: 0,
            }
        }
        _ => ProbeReport {
            id: "rust.rustup".into(),
            category: ProbeCategory::RustToolchain,
            status: ProbeStatus::Warn,
            detected_version: None,
            expected_requirement: None,
            details: "rustup not found (needed to auto-install mobile/WASM targets)".into(),
            remediation: Some(RemediationPlan::single(
                "rust.rustup",
                "Install rustup for cross-target toolchain management",
                RemediationAction::ExternalPrompt {
                    title: "Install rustup".into(),
                    url: "https://rustup.rs".into(),
                    instructions: "Install rustup from https://rustup.rs.".into(),
                },
            )),
            duration_ms: 0,
        },
    }
}

fn detect_windows_vswhere_msvc(ctx: &ProbeContext<'_>) -> Option<String> {
    let vswhere = Path::new(r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe");
    let vs_out = if ctx.env.is_file(vswhere) {
        ctx.env.run_command(
            &vswhere.display().to_string(),
            &[
                "-latest",
                "-products",
                "*",
                "-requires",
                "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                "-property",
                "installationVersion",
            ],
            ctx.timeout,
        )
    } else {
        ctx.env.run_command(
            "vswhere.exe",
            &["-latest", "-products", "*", "-property", "installationVersion"],
            ctx.timeout,
        )
    };
    vs_out
        .filter(|o| o.success())
        .and_then(|o| o.first_line())
        .filter(|v| !v.is_empty())
}

fn probe_cpp_compiler(ctx: &ProbeContext<'_>) -> ProbeReport {
    let candidates: &[(&str, &[&str])] = match ctx.env.os() {
        "windows" => &[("cl", &[]), ("clang++", &["--version"]), ("g++", &["--version"])],
        _ => &[("clang++", &["--version"]), ("g++", &["--version"]), ("c++", &["--version"])],
    };
    for (bin, args) in candidates {
        if ctx.env.find_on_path(bin).is_some() {
            let ver = ctx
                .env
                .run_command(bin, args, ctx.timeout)
                .and_then(|o| o.first_line());
            return ProbeReport {
                id: "native.cpp_compiler".into(),
                category: ProbeCategory::NativeBuildTools,
                status: ProbeStatus::Pass,
                detected_version: ver.clone(),
                expected_requirement: Some("C++17 compiler (for HarfBuzz / native crates)".into()),
                details: format!("Found `{bin}`{}", ver.map(|v| format!(": {v}")).unwrap_or_default()),
                remediation: None,
                duration_ms: 0,
            };
        }
    }
    if ctx.env.os() == "windows" {
        if let Some(ver) = detect_windows_vswhere_msvc(ctx) {
            return ProbeReport {
                id: "native.cpp_compiler".into(),
                category: ProbeCategory::NativeBuildTools,
                status: ProbeStatus::Pass,
                detected_version: Some(format!("MSVC {ver}")),
                expected_requirement: Some("C++17 compiler (for HarfBuzz / native crates)".into()),
                details: format!("Visual Studio C++ Build Tools {ver} detected via vswhere (auto-located by cargo/cc)"),
                remediation: None,
                duration_ms: 0,
            };
        }
        if ctx.env.env_var("VCToolsInstallDir").is_some() {
            return ProbeReport {
                id: "native.cpp_compiler".into(),
                category: ProbeCategory::NativeBuildTools,
                status: ProbeStatus::Pass,
                detected_version: Some("MSVC".into()),
                expected_requirement: Some("C++17 compiler (for HarfBuzz / native crates)".into()),
                details: "MSVC C++ toolchain active via VCToolsInstallDir".into(),
                remediation: None,
                duration_ms: 0,
            };
        }
    }
    let rem = match ctx.env.os() {
        "macos" => RemediationPlan::single(
            "native.cpp_compiler",
            "Install Xcode Command Line Tools (`xcode-select --install`)",
            RemediationAction::ExternalPrompt {
                title: "Install Xcode Command Line Tools".into(),
                url: "https://developer.apple.com/xcode/".into(),
                instructions: "Run `xcode-select --install` in Terminal.".into(),
            },
        ),
        "windows" => RemediationPlan::single(
            "native.cpp_compiler",
            "Install Visual Studio C++ Build Tools via winget",
            RemediationAction::SystemPackageInstall {
                manager: PackageManager::Winget,
                packages: vec!["Microsoft.VisualStudio.2022.BuildTools".into()],
                requires_elevation: false,
            },
        ),
        _ => {
            let mgr = detect_package_manager(ctx.env);
            let pkgs = match mgr {
                PackageManager::Apt => vec!["build-essential".into()],
                PackageManager::Dnf => vec!["gcc-c++".into()],
                PackageManager::Pacman => vec!["base-devel".into()],
                PackageManager::Zypper => vec!["gcc-c++".into()],
                _ => vec!["clang".into()],
            };
            RemediationPlan::single(
                "native.cpp_compiler",
                "Install C++ compiler toolchain",
                RemediationAction::SystemPackageInstall {
                    manager: mgr,
                    packages: pkgs,
                    requires_elevation: true,
                },
            )
        }
    };
    ProbeReport {
        id: "native.cpp_compiler".into(),
        category: ProbeCategory::NativeBuildTools,
        status: ProbeStatus::Fail,
        detected_version: None,
        expected_requirement: Some("C++17 compiler".into()),
        details: "No C++ compiler found on PATH (required for HarfBuzz)".into(),
        remediation: Some(rem),
        duration_ms: 0,
    }
}

fn probe_cmake(ctx: &ProbeContext<'_>) -> ProbeReport {
    match ctx.env.run_command("cmake", &["--version"], ctx.timeout) {
        Some(out) if out.success() => ProbeReport {
            id: "native.cmake".into(),
            category: ProbeCategory::NativeBuildTools,
            status: ProbeStatus::Pass,
            detected_version: out.first_line().and_then(|l| SemVer::parse_from_text(&l).map(|v| v.to_string())),
            expected_requirement: None,
            details: out.first_line().unwrap_or_else(|| "cmake available".into()),
            remediation: None,
            duration_ms: 0,
        },
        _ => {
            let mgr = detect_package_manager(ctx.env);
            let pkg = match mgr {
                PackageManager::Winget => "Kitware.CMake",
                _ => "cmake",
            };
            ProbeReport {
                id: "native.cmake".into(),
                category: ProbeCategory::NativeBuildTools,
                status: ProbeStatus::Warn,
                detected_version: None,
                expected_requirement: None,
                details: "cmake not found (optional unless building native C/C++ crates such as ProGPU)".into(),
                remediation: Some(RemediationPlan::single(
                    "native.cmake",
                    "Install CMake",
                    RemediationAction::SystemPackageInstall {
                        manager: mgr,
                        packages: vec![pkg.into()],
                        requires_elevation: matches!(
                            mgr,
                            PackageManager::Apt | PackageManager::Dnf | PackageManager::Pacman | PackageManager::Zypper
                        ),
                    },
                )),
                duration_ms: 0,
            }
        }
    }
}

fn probe_ninja(ctx: &ProbeContext<'_>) -> ProbeReport {
    match ctx.env.run_command("ninja", &["--version"], ctx.timeout) {
        Some(out) if out.success() => ProbeReport {
            id: "native.ninja".into(),
            category: ProbeCategory::NativeBuildTools,
            status: ProbeStatus::Pass,
            detected_version: out.first_line(),
            expected_requirement: None,
            details: format!("ninja {}", out.first_line().unwrap_or_default()),
            remediation: None,
            duration_ms: 0,
        },
        _ => {
            let mgr = detect_package_manager(ctx.env);
            let pkg = match mgr {
                PackageManager::Apt | PackageManager::Dnf => "ninja-build",
                PackageManager::Winget => "Ninja-build.Ninja",
                _ => "ninja",
            };
            ProbeReport {
                id: "native.ninja".into(),
                category: ProbeCategory::NativeBuildTools,
                status: ProbeStatus::Warn,
                detected_version: None,
                expected_requirement: None,
                details: "ninja not found (needed if Skia or C++ dependencies build from source)".into(),
                remediation: Some(RemediationPlan::single(
                    "native.ninja",
                    "Install Ninja build tool",
                    RemediationAction::SystemPackageInstall {
                        manager: mgr,
                        packages: vec![pkg.into()],
                        requires_elevation: matches!(
                            mgr,
                            PackageManager::Apt | PackageManager::Dnf | PackageManager::Pacman | PackageManager::Zypper
                        ),
                    },
                )),
                duration_ms: 0,
            }
        }
    }
}

fn probe_python3(ctx: &ProbeContext<'_>) -> ProbeReport {
    let bin = if ctx.env.find_on_path("python3").is_some() {
        "python3"
    } else {
        "python"
    };
    match ctx.env.run_command(bin, &["--version"], ctx.timeout) {
        Some(out) if out.success() => ProbeReport {
            id: "native.python3".into(),
            category: ProbeCategory::NativeBuildTools,
            status: ProbeStatus::Pass,
            detected_version: out.first_line().and_then(|l| SemVer::parse_from_text(&l).map(|v| v.to_string())),
            expected_requirement: None,
            details: out.first_line().unwrap_or_else(|| "python3 available".into()),
            remediation: None,
            duration_ms: 0,
        },
        _ => ProbeReport {
            id: "native.python3".into(),
            category: ProbeCategory::NativeBuildTools,
            status: ProbeStatus::Warn,
            detected_version: None,
            expected_requirement: None,
            details: "python3 not found (needed for Skia source builds and Emscripten SDK)".into(),
            remediation: None,
            duration_ms: 0,
        },
    }
}

fn probe_skia_network(ctx: &ProbeContext<'_>) -> ProbeReport {
    let proxy = ctx
        .env
        .env_var("HTTPS_PROXY")
        .or_else(|| ctx.env.env_var("https_proxy"));
    match ctx.env.run_command(
        "curl",
        &["-fsSI", "--max-time", "4", "https://github.com/rust-skia/skia-binaries/releases"],
        ctx.timeout,
    ) {
        Some(out) if out.success() => ProbeReport {
            id: "native.skia_network".into(),
            category: ProbeCategory::NativeBuildTools,
            status: ProbeStatus::Pass,
            detected_version: proxy.map(|p| format!("proxy={p}")),
            expected_requirement: None,
            details: "Prebuilt Skia binary mirror reachable over HTTPS".into(),
            remediation: None,
            duration_ms: 0,
        },
        _ => ProbeReport {
            id: "native.skia_network".into(),
            category: ProbeCategory::NativeBuildTools,
            status: ProbeStatus::Warn,
            detected_version: proxy,
            expected_requirement: None,
            details: "Could not reach prebuilt Skia releases over HTTPS (check network or HTTPS_PROXY)".into(),
            remediation: None,
            duration_ms: 0,
        },
    }
}

fn probe_macos_version(ctx: &ProbeContext<'_>) -> ProbeReport {
    if ctx.env.os() != "macos" {
        return skipped_probe("desktop.macos.version", ProbeCategory::DesktopPlatform, "Not running on macOS");
    }
    match ctx.env.run_command("sw_vers", &["-productVersion"], ctx.timeout) {
        Some(out) if out.success() => {
            let ver = out.first_line().unwrap_or_default();
            let ok = version_satisfies_min(&ver, "11.0");
            ProbeReport {
                id: "desktop.macos.version".into(),
                category: ProbeCategory::DesktopPlatform,
                status: if ok { ProbeStatus::Pass } else { ProbeStatus::Fail },
                detected_version: Some(ver.clone()),
                expected_requirement: Some(">= 11.0".into()),
                details: format!("macOS {ver}"),
                remediation: None,
                duration_ms: 0,
            }
        }
        _ => ProbeReport {
            id: "desktop.macos.version".into(),
            category: ProbeCategory::DesktopPlatform,
            status: ProbeStatus::Warn,
            detected_version: None,
            expected_requirement: Some(">= 11.0".into()),
            details: "Unable to query macOS version via sw_vers".into(),
            remediation: None,
            duration_ms: 0,
        },
    }
}

fn probe_macos_clt(ctx: &ProbeContext<'_>) -> ProbeReport {
    if ctx.env.os() != "macos" {
        return skipped_probe("desktop.macos.clt", ProbeCategory::DesktopPlatform, "Not running on macOS");
    }
    match ctx.env.run_command("xcode-select", &["-p"], ctx.timeout) {
        Some(out) if out.success() => {
            let dev_dir = out.first_line().unwrap_or_default();
            ProbeReport {
                id: "desktop.macos.clt".into(),
                category: ProbeCategory::DesktopPlatform,
                status: ProbeStatus::Pass,
                detected_version: Some(dev_dir.clone()),
                expected_requirement: Some("Xcode Command Line Tools".into()),
                details: format!("Developer tools at {dev_dir}"),
                remediation: None,
                duration_ms: 0,
            }
        }
        _ => ProbeReport {
            id: "desktop.macos.clt".into(),
            category: ProbeCategory::DesktopPlatform,
            status: ProbeStatus::Fail,
            detected_version: None,
            expected_requirement: Some("Xcode Command Line Tools".into()),
            details: "Xcode Command Line Tools not configured (`xcode-select -p` failed)".into(),
            remediation: Some(RemediationPlan::single(
                "desktop.macos.clt",
                "Install Xcode Command Line Tools",
                RemediationAction::ExternalPrompt {
                    title: "Install Xcode Command Line Tools".into(),
                    url: "https://developer.apple.com/xcode/".into(),
                    instructions: "Run `xcode-select --install` and accept the license.".into(),
                },
            )),
            duration_ms: 0,
        },
    }
}

fn probe_macos_metal(ctx: &ProbeContext<'_>) -> ProbeReport {
    if ctx.env.os() != "macos" {
        return skipped_probe("gpu.macos.metal", ProbeCategory::GpuAndWindowing, "Not running on macOS");
    }
    match ctx.env.run_command("system_profiler", &["SPDisplaysDataType"], ctx.timeout) {
        Some(out) if out.success() && out.stdout.contains("Metal") => ProbeReport {
            id: "gpu.macos.metal".into(),
            category: ProbeCategory::GpuAndWindowing,
            status: ProbeStatus::Pass,
            detected_version: Some("Metal".into()),
            expected_requirement: None,
            details: "Metal GPU available (preferred over legacy OpenGL on macOS)".into(),
            remediation: None,
            duration_ms: 0,
        },
        _ => ProbeReport {
            id: "gpu.macos.metal".into(),
            category: ProbeCategory::GpuAndWindowing,
            status: ProbeStatus::Warn,
            detected_version: None,
            expected_requirement: None,
            details: "Could not verify Metal GPU via system_profiler (headless/CI macOS runner)".into(),
            remediation: None,
            duration_ms: 0,
        },
    }
}

fn probe_windows_msvc(ctx: &ProbeContext<'_>) -> ProbeReport {
    if ctx.env.os() != "windows" {
        return skipped_probe("desktop.windows.msvc", ProbeCategory::DesktopPlatform, "Not running on Windows");
    }
    let vswhere = Path::new(r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe");
    let vs_out = if ctx.env.is_file(vswhere) {
        ctx.env.run_command(
            &vswhere.display().to_string(),
            &["-latest", "-products", "*", "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "-property", "installationVersion"],
            ctx.timeout,
        )
    } else {
        ctx.env.run_command(
            "vswhere.exe",
            &["-latest", "-products", "*", "-property", "installationVersion"],
            ctx.timeout,
        )
    };

    if let Some(out) = vs_out {
        if out.success() {
            if let Some(ver) = out.first_line() {
                if !ver.is_empty() {
                    return ProbeReport {
                        id: "desktop.windows.msvc".into(),
                        category: ProbeCategory::DesktopPlatform,
                        status: ProbeStatus::Pass,
                        detected_version: Some(ver.clone()),
                        expected_requirement: Some("MSVC Build Tools + Windows SDK".into()),
                        details: format!("Visual Studio / MSVC Build Tools {ver} detected ({})", ctx.env.arch()),
                        remediation: None,
                        duration_ms: 0,
                    };
                }
            }
        }
    }
    if ctx.env.find_on_path("cl").is_some() || ctx.env.env_var("VCToolsInstallDir").is_some() {
        return ProbeReport {
            id: "desktop.windows.msvc".into(),
            category: ProbeCategory::DesktopPlatform,
            status: ProbeStatus::Pass,
            detected_version: Some("cl.exe".into()),
            expected_requirement: Some("MSVC Build Tools + Windows SDK".into()),
            details: "MSVC compiler active in environment".into(),
            remediation: None,
            duration_ms: 0,
        };
    }
    ProbeReport {
        id: "desktop.windows.msvc".into(),
        category: ProbeCategory::DesktopPlatform,
        status: ProbeStatus::Fail,
        detected_version: None,
        expected_requirement: Some("Visual Studio / MSVC C++ Build Tools".into()),
        details: "MSVC C++ Build Tools not detected via vswhere.exe or PATH".into(),
        remediation: Some(RemediationPlan::single(
            "desktop.windows.msvc",
            "Install Visual Studio 2022 Build Tools with C++ workload",
            RemediationAction::SystemPackageInstall {
                manager: PackageManager::Winget,
                packages: vec!["Microsoft.VisualStudio.2022.BuildTools".into()],
                requires_elevation: false,
            },
        )),
        duration_ms: 0,
    }
}

fn probe_windows_libclang(ctx: &ProbeContext<'_>) -> ProbeReport {
    if ctx.env.os() != "windows" {
        return skipped_probe("desktop.windows.libclang", ProbeCategory::DesktopPlatform, "Not running on Windows");
    }
    let libclang_env = ctx.env.env_var("LIBCLANG_PATH");
    let default_llvm = Path::new(r"C:\Program Files\LLVM\bin\libclang.dll");
    let has_clang = libclang_env.is_some()
        || ctx.env.is_file(default_llvm)
        || ctx.env.find_on_path("clang").is_some();
    if has_clang {
        ProbeReport {
            id: "desktop.windows.libclang".into(),
            category: ProbeCategory::DesktopPlatform,
            status: ProbeStatus::Pass,
            detected_version: libclang_env.or_else(|| Some("LLVM/libclang".into())),
            expected_requirement: Some("libclang (for ANGLE bindings)".into()),
            details: "LLVM/libclang detected for Windows ANGLE feature".into(),
            remediation: None,
            duration_ms: 0,
        }
    } else {
        ProbeReport {
            id: "desktop.windows.libclang".into(),
            category: ProbeCategory::DesktopPlatform,
            status: ProbeStatus::Warn,
            detected_version: None,
            expected_requirement: Some("LLVM / LIBCLANG_PATH".into()),
            details: "libclang / LIBCLANG_PATH not found (required for default Windows ANGLE feature)".into(),
            remediation: Some(RemediationPlan::single(
                "desktop.windows.libclang",
                "Install LLVM (`winget install LLVM.LLVM`) and set LIBCLANG_PATH",
                RemediationAction::SystemPackageInstall {
                    manager: PackageManager::Winget,
                    packages: vec!["LLVM.LLVM".into()],
                    requires_elevation: false,
                },
            )),
            duration_ms: 0,
        }
    }
}

fn probe_windows_vulkan_and_winui(ctx: &ProbeContext<'_>) -> ProbeReport {
    if ctx.env.os() != "windows" {
        return skipped_probe("gpu.windows.vulkan_winui", ProbeCategory::GpuAndWindowing, "Not running on Windows");
    }
    let has_vulkan_sdk = ctx.env.env_var("VULKAN_SDK").is_some();
    let wants_vulkan = ctx.workspace.detected_features.iter().any(|f| f == "vulkan");
    let wants_winui = ctx.workspace.detected_features.iter().any(|f| f == "winui-xaml");
    let mut notes = Vec::new();
    if has_vulkan_sdk {
        notes.push("Vulkan SDK configured (note: `--features vulkan` compiles Skia from source)".to_string());
    } else if wants_vulkan {
        notes.push("Vulkan feature detected but VULKAN_SDK is unset".to_string());
    } else {
        notes.push("Direct3D/ANGLE default ready; Vulkan SDK optional".to_string());
    }
    if wants_winui {
        notes.push("WinUI 3 hosting requires Windows App SDK 1.6 runtime + bootstrap library".to_string());
    }
    ProbeReport {
        id: "gpu.windows.vulkan_winui".into(),
        category: ProbeCategory::GpuAndWindowing,
        status: if wants_vulkan && !has_vulkan_sdk {
            ProbeStatus::Warn
        } else {
            ProbeStatus::Pass
        },
        detected_version: ctx.env.env_var("VULKAN_SDK"),
        expected_requirement: None,
        details: notes.join("; "),
        remediation: None,
        duration_ms: 0,
    }
}

fn probe_linux_pkg_config(ctx: &ProbeContext<'_>) -> ProbeReport {
    if ctx.env.os() != "linux" {
        return skipped_probe("desktop.linux.pkg_config", ProbeCategory::DesktopPlatform, "Not running on Linux");
    }
    match ctx.env.run_command("pkg-config", &["--version"], ctx.timeout) {
        Some(out) if out.success() => ProbeReport {
            id: "desktop.linux.pkg_config".into(),
            category: ProbeCategory::DesktopPlatform,
            status: ProbeStatus::Pass,
            detected_version: out.first_line(),
            expected_requirement: Some("pkg-config".into()),
            details: format!("pkg-config {}", out.first_line().unwrap_or_default()),
            remediation: None,
            duration_ms: 0,
        },
        _ => {
            let mgr = detect_package_manager(ctx.env);
            let pkg = match mgr {
                PackageManager::Dnf => "pkgconf-pkg-config",
                PackageManager::Pacman => "pkgconf",
                _ => "pkg-config",
            };
            ProbeReport {
                id: "desktop.linux.pkg_config".into(),
                category: ProbeCategory::DesktopPlatform,
                status: ProbeStatus::Fail,
                detected_version: None,
                expected_requirement: Some("pkg-config".into()),
                details: "pkg-config not found (required to locate fontconfig and freetype2)".into(),
                remediation: Some(RemediationPlan::single(
                    "desktop.linux.pkg_config",
                    "Install pkg-config",
                    RemediationAction::SystemPackageInstall {
                        manager: mgr,
                        packages: vec![pkg.into()],
                        requires_elevation: true,
                    },
                )),
                duration_ms: 0,
            }
        }
    }
}

fn probe_linux_fontconfig_freetype(ctx: &ProbeContext<'_>) -> ProbeReport {
    if ctx.env.os() != "linux" {
        return skipped_probe("desktop.linux.font_headers", ProbeCategory::DesktopPlatform, "Not running on Linux");
    }
    let has_fc = ctx
        .env
        .run_command("pkg-config", &["--exists", "fontconfig"], ctx.timeout)
        .map(|o| o.success())
        .unwrap_or(false);
    let has_ft = ctx
        .env
        .run_command("pkg-config", &["--exists", "freetype2"], ctx.timeout)
        .map(|o| o.success())
        .unwrap_or(false);
    if has_fc && has_ft {
        let fc_ver = ctx
            .env
            .run_command("pkg-config", &["--modversion", "fontconfig"], ctx.timeout)
            .and_then(|o| o.first_line())
            .unwrap_or_else(|| "ok".into());
        let ft_ver = ctx
            .env
            .run_command("pkg-config", &["--modversion", "freetype2"], ctx.timeout)
            .and_then(|o| o.first_line())
            .unwrap_or_else(|| "ok".into());
        return ProbeReport {
            id: "desktop.linux.font_headers".into(),
            category: ProbeCategory::DesktopPlatform,
            status: ProbeStatus::Pass,
            detected_version: Some(format!("fontconfig {fc_ver}, freetype2 {ft_ver}")),
            expected_requirement: Some("fontconfig + freetype2 dev headers".into()),
            details: "fontconfig and freetype2 development headers installed".into(),
            remediation: None,
            duration_ms: 0,
        };
    }

    let mut missing = Vec::new();
    if !has_fc {
        missing.push("fontconfig");
    }
    if !has_ft {
        missing.push("freetype2");
    }
    let mgr = detect_package_manager(ctx.env);
    let pkgs = match mgr {
        PackageManager::Apt => vec!["libfontconfig1-dev".into(), "libfreetype6-dev".into()],
        PackageManager::Dnf | PackageManager::Zypper => {
            vec!["fontconfig-devel".into(), "freetype-devel".into()]
        }
        PackageManager::Pacman => vec!["fontconfig".into(), "freetype2".into()],
        _ => vec!["libfontconfig1-dev".into(), "libfreetype6-dev".into()],
    };
    ProbeReport {
        id: "desktop.linux.font_headers".into(),
        category: ProbeCategory::DesktopPlatform,
        status: ProbeStatus::Fail,
        detected_version: None,
        expected_requirement: Some("fontconfig + freetype2 dev headers".into()),
        details: format!("Missing link-time Linux development headers: {}", missing.join(", ")),
        remediation: Some(RemediationPlan::single(
            "desktop.linux.font_headers",
            format!("Install {} development packages", missing.join(" & ")),
            RemediationAction::SystemPackageInstall {
                manager: mgr,
                packages: pkgs,
                requires_elevation: true,
            },
        )),
        duration_ms: 0,
    }
}

/// `#![forbid(unsafe_code)]`-safe Linux shared library discovery via `ldconfig -p` + multiarch dirs.
fn probe_linux_runtime_libs(ctx: &ProbeContext<'_>) -> ProbeReport {
    if ctx.env.os() != "linux" {
        return skipped_probe("gpu.linux.runtime_libs", ProbeCategory::GpuAndWindowing, "Not running on Linux");
    }
    let ldconfig_text = ctx
        .env
        .run_command("ldconfig", &["-p"], ctx.timeout)
        .filter(|o| o.success())
        .map(|o| o.stdout)
        .or_else(|| {
            ctx.env
                .run_command("/sbin/ldconfig", &["-p"], ctx.timeout)
                .filter(|o| o.success())
                .map(|o| o.stdout)
        })
        .unwrap_or_default();

    let search_dirs = linux_lib_search_dirs(ctx.env);
    let check_lib = |soname_prefix: &str| -> bool {
        if ldconfig_text.contains(soname_prefix) {
            return true;
        }
        for dir in &search_dirs {
            for entry in ctx.env.list_dir(dir) {
                if entry.starts_with(soname_prefix) {
                    return true;
                }
            }
        }
        false
    };

    let groups: &[(&str, &[&str])] = &[
        ("X11", &["libX11.so"]),
        ("Wayland", &["libwayland-client.so", "libxkbcommon.so"]),
        ("GTK/GLib", &["libgtk-3.so", "libglib-2.0.so"]),
        ("EGL/GL", &["libEGL.so", "libGL.so"]),
        ("Vulkan", &["libvulkan.so.1"]),
        ("FB/DRM", &["libinput.so", "libdrm.so", "libgbm.so"]),
    ];

    let mut present = Vec::new();
    let mut absent = Vec::new();
    for (label, libs) in groups {
        if libs.iter().any(|l| check_lib(l)) {
            present.push(*label);
        } else {
            absent.push(*label);
        }
    }

    let has_windowing = present.contains(&"X11") || present.contains(&"Wayland");
    let status = if has_windowing {
        ProbeStatus::Pass
    } else {
        ProbeStatus::Warn
    };
    ProbeReport {
        id: "gpu.linux.runtime_libs".into(),
        category: ProbeCategory::GpuAndWindowing,
        status,
        detected_version: Some(present.join(", ")),
        expected_requirement: Some("X11 or Wayland + EGL/Vulkan runtime libraries".into()),
        details: if absent.is_empty() {
            format!("All runtime libraries detected: {}", present.join(", "))
        } else {
            format!(
                "Present: {}; absent (optional): {}",
                if present.is_empty() { "none".into() } else { present.join(", ") },
                absent.join(", ")
            )
        },
        remediation: None,
        duration_ms: 0,
    }
}

fn linux_lib_search_dirs(env: &dyn ProbeEnv) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(ld) = env.env_var("LD_LIBRARY_PATH") {
        for part in ld.split(':') {
            if !part.is_empty() {
                dirs.push(PathBuf::from(part));
            }
        }
    }
    for std_dir in [
        "/usr/lib",
        "/usr/lib64",
        "/lib",
        "/lib64",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
    ] {
        dirs.push(PathBuf::from(std_dir));
    }
    dirs
}

fn probe_headless_target(_ctx: &ProbeContext<'_>) -> ProbeReport {
    ProbeReport {
        id: "target.headless".into(),
        category: ProbeCategory::GpuAndWindowing,
        status: ProbeStatus::Pass,
        detected_version: Some("software/headless".into()),
        expected_requirement: None,
        details: "Headless software target requires no display server".into(),
        remediation: None,
        duration_ms: 0,
    }
}

fn probe_sccache(ctx: &ProbeContext<'_>) -> ProbeReport {
    match ctx.env.run_command("sccache", &["--version"], ctx.timeout) {
        Some(out) if out.success() => ProbeReport {
            id: "accel.sccache".into(),
            category: ProbeCategory::OptionalAccelerators,
            status: ProbeStatus::Pass,
            detected_version: out.first_line(),
            expected_requirement: None,
            details: format!("sccache available ({})", out.first_line().unwrap_or_default()),
            remediation: None,
            duration_ms: 0,
        },
        _ => ProbeReport {
            id: "accel.sccache".into(),
            category: ProbeCategory::OptionalAccelerators,
            status: ProbeStatus::Warn,
            detected_version: None,
            expected_requirement: None,
            details: "sccache not installed (recommended for fast worktree/CI rebuilds)".into(),
            remediation: Some(RemediationPlan::single(
                "accel.sccache",
                "Install sccache via cargo",
                RemediationAction::CargoInstall {
                    crate_name: "sccache".into(),
                    version: None,
                    locked: true,
                    root: None,
                },
            )),
            duration_ms: 0,
        },
    }
}

fn probe_fast_linker(ctx: &ProbeContext<'_>) -> ProbeReport {
    let found = ["mold", "lld", "ld.lld", "rust-lld"]
        .into_iter()
        .find(|bin| ctx.env.find_on_path(bin).is_some());
    match found {
        Some(bin) => ProbeReport {
            id: "accel.fast_linker".into(),
            category: ProbeCategory::OptionalAccelerators,
            status: ProbeStatus::Pass,
            detected_version: Some(bin.into()),
            expected_requirement: None,
            details: format!("Fast linker `{bin}` available"),
            remediation: None,
            duration_ms: 0,
        },
        None => ProbeReport {
            id: "accel.fast_linker".into(),
            category: ProbeCategory::OptionalAccelerators,
            status: ProbeStatus::Pass,
            detected_version: Some("system-ld".into()),
            expected_requirement: None,
            details: "Using system linker (install `lld` or `mold` for faster link times)".into(),
            remediation: None,
            duration_ms: 0,
        },
    }
}

// ---------------------------------------------------------------------------
// Mobile: iOS
// ---------------------------------------------------------------------------

fn probe_ios_xcode_and_sdks(ctx: &ProbeContext<'_>) -> ProbeReport {
    if ctx.env.os() != "macos" {
        return skipped_probe("ios.xcode", ProbeCategory::MobileIos, "iOS builds require a macOS host");
    }
    let iphoneos = ctx
        .env
        .run_command("xcrun", &["--sdk", "iphoneos", "--show-sdk-path"], ctx.timeout)
        .filter(|o| o.success())
        .and_then(|o| o.first_line());
    let sim = ctx
        .env
        .run_command("xcrun", &["--sdk", "iphonesimulator", "--show-sdk-path"], ctx.timeout)
        .filter(|o| o.success())
        .and_then(|o| o.first_line());
    let runtimes = ctx
        .env
        .run_command("xcrun", &["simctl", "list", "runtimes"], ctx.timeout)
        .filter(|o| o.success())
        .map(|o| o.stdout.lines().filter(|l| l.contains("iOS")).count())
        .unwrap_or(0);

    if let (Some(_dev_sdk), Some(_sim_sdk)) = (iphoneos, sim) {
        ProbeReport {
            id: "ios.xcode".into(),
            category: ProbeCategory::MobileIos,
            status: ProbeStatus::Pass,
            detected_version: Some(format!("{runtimes} iOS sim runtime(s)")),
            expected_requirement: Some("Full Xcode + iOS SDKs".into()),
            details: format!("Xcode iphoneos + iphonesimulator SDKs found ({runtimes} simulator runtime(s))"),
            remediation: None,
            duration_ms: 0,
        }
    } else {
        ProbeReport {
            id: "ios.xcode".into(),
            category: ProbeCategory::MobileIos,
            status: ProbeStatus::Fail,
            detected_version: None,
            expected_requirement: Some("Full Xcode + iOS SDKs".into()),
            details: "Full Xcode with iOS SDK not found (`xcrun --sdk iphoneos --show-sdk-path` failed)".into(),
            remediation: Some(RemediationPlan::single(
                "ios.xcode",
                "Install full Xcode from the App Store and select it with `xcode-select`",
                RemediationAction::ExternalPrompt {
                    title: "Install Xcode".into(),
                    url: "https://developer.apple.com/xcode/".into(),
                    instructions: "Install Xcode, then run `sudo xcode-select -s /Applications/Xcode.app/Contents/Developer`.".into(),
                },
            )),
            duration_ms: 0,
        }
    }
}

fn probe_ios_rust_targets(ctx: &ProbeContext<'_>) -> ProbeReport {
    if ctx.env.os() != "macos" {
        return skipped_probe("ios.rust_targets", ProbeCategory::MobileIos, "iOS builds require a macOS host");
    }
    let installed = installed_rustup_targets(ctx, None);
    let required = ["aarch64-apple-ios", "aarch64-apple-ios-sim"];
    let missing: Vec<&str> = required
        .into_iter()
        .filter(|t| !installed.iter().any(|i| i == t))
        .collect();
    if missing.is_empty() {
        ProbeReport {
            id: "ios.rust_targets".into(),
            category: ProbeCategory::MobileIos,
            status: ProbeStatus::Pass,
            detected_version: Some(required.join(", ")),
            expected_requirement: Some(required.join(", ")),
            details: "iOS device and simulator Rust targets installed".into(),
            remediation: None,
            duration_ms: 0,
        }
    } else {
        let actions = missing
            .iter()
            .map(|t| RemediationAction::RustupTargetAdd {
                target: (*t).to_string(),
                toolchain: None,
            })
            .collect();
        ProbeReport {
            id: "ios.rust_targets".into(),
            category: ProbeCategory::MobileIos,
            status: ProbeStatus::Fail,
            detected_version: None,
            expected_requirement: Some(required.join(", ")),
            details: format!("Missing Rust iOS targets: {}", missing.join(", ")),
            remediation: Some(RemediationPlan {
                probe_id: "ios.rust_targets".into(),
                summary: format!("Add Rust targets: {}", missing.join(", ")),
                actions,
            }),
            duration_ms: 0,
        }
    }
}

fn probe_ios_codesign(ctx: &ProbeContext<'_>) -> ProbeReport {
    if ctx.env.os() != "macos" {
        return skipped_probe("ios.codesign", ProbeCategory::MobileIos, "iOS signing requires macOS");
    }
    match ctx
        .env
        .run_command("security", &["find-identity", "-v", "-p", "codesigning"], ctx.timeout)
    {
        Some(out) if out.success() => {
            let count = out
                .stdout
                .lines()
                .filter(|l| l.contains("Apple Development") || l.contains("Apple Distribution"))
                .count();
            if count > 0 {
                ProbeReport {
                    id: "ios.codesign".into(),
                    category: ProbeCategory::MobileIos,
                    status: ProbeStatus::Pass,
                    detected_version: Some(format!("{count} Apple signing identity(ies)")),
                    expected_requirement: None,
                    details: format!("Found {count} Apple code-signing identity(ies) for device builds"),
                    remediation: None,
                    duration_ms: 0,
                }
            } else {
                ProbeReport {
                    id: "ios.codesign".into(),
                    category: ProbeCategory::MobileIos,
                    status: ProbeStatus::Warn,
                    detected_version: Some("0 identities".into()),
                    expected_requirement: None,
                    details: "No Apple Development signing identity found (Simulator ad-hoc builds still work)".into(),
                    remediation: None,
                    duration_ms: 0,
                }
            }
        }
        _ => ProbeReport {
            id: "ios.codesign".into(),
            category: ProbeCategory::MobileIos,
            status: ProbeStatus::Warn,
            detected_version: None,
            expected_requirement: None,
            details: "Unable to query macOS Keychain signing identities".into(),
            remediation: None,
            duration_ms: 0,
        },
    }
}

// ---------------------------------------------------------------------------
// Mobile: Android
// ---------------------------------------------------------------------------

fn resolve_android_sdk(ctx: &ProbeContext<'_>) -> Option<PathBuf> {
    if !ctx.config.toolchains.android_sdk.is_empty() {
        return Some(PathBuf::from(&ctx.config.toolchains.android_sdk));
    }
    ctx.env
        .env_var("ANDROID_HOME")
        .or_else(|| ctx.env.env_var("ANDROID_SDK_ROOT"))
        .map(PathBuf::from)
}

fn probe_android_sdk_and_ndk(ctx: &ProbeContext<'_>) -> ProbeReport {
    let Some(sdk) = resolve_android_sdk(ctx) else {
        return ProbeReport {
            id: "android.sdk_ndk".into(),
            category: ProbeCategory::MobileAndroid,
            status: ProbeStatus::Fail,
            detected_version: None,
            expected_requirement: Some(format!("ANDROID_HOME + NDK {}", ctx.pins.android_ndk)),
            details: "ANDROID_HOME / ANDROID_SDK_ROOT is not set".into(),
            remediation: Some(RemediationPlan::single(
                "android.sdk_ndk",
                "Install Android command-line tools and set ANDROID_HOME",
                RemediationAction::ManagedToolInstall {
                    tool: ManagedTool::AndroidCmdlineTools,
                    version: ctx.pins.android_ndk.clone(),
                    target_dir: None,
                },
            )),
            duration_ms: 0,
        };
    };

    let ndk_dir = if !ctx.config.toolchains.android_ndk.is_empty() {
        PathBuf::from(&ctx.config.toolchains.android_ndk)
    } else if let Some(h) = ctx.env.env_var("ANDROID_NDK_HOME") {
        PathBuf::from(h)
    } else {
        sdk.join("ndk").join(&ctx.pins.android_ndk)
    };

    let exported_android_ndk = ctx.env.env_var("ANDROID_NDK").is_some();
    if !ctx.env.is_dir(&ndk_dir) {
        return ProbeReport {
            id: "android.sdk_ndk".into(),
            category: ProbeCategory::MobileAndroid,
            status: ProbeStatus::Fail,
            detected_version: Some(sdk.display().to_string()),
            expected_requirement: Some(format!("NDK {}", ctx.pins.android_ndk)),
            details: format!("Android NDK {} not found at {}", ctx.pins.android_ndk, ndk_dir.display()),
            remediation: Some(RemediationPlan::single(
                "android.sdk_ndk",
                format!("Install Android NDK {}", ctx.pins.android_ndk),
                RemediationAction::ExternalPrompt {
                    title: format!("Install Android NDK {}", ctx.pins.android_ndk),
                    url: "https://developer.android.com/studio/command-line/sdkmanager".into(),
                    instructions: format!(
                        "Run `sdkmanager --sdk_root=\"{}\" \"ndk;{}\"`.",
                        sdk.display(),
                        ctx.pins.android_ndk
                    ),
                },
            )),
            duration_ms: 0,
        };
    }

    if exported_android_ndk {
        return ProbeReport {
            id: "android.sdk_ndk".into(),
            category: ProbeCategory::MobileAndroid,
            status: ProbeStatus::Warn,
            detected_version: Some(ctx.pins.android_ndk.clone()),
            expected_requirement: Some(format!("NDK {} (ANDROID_NDK unset)", ctx.pins.android_ndk)),
            details: "Android SDK/NDK found, but `ANDROID_NDK` is exported (unset it so skia-bindings uses prebuilt binaries instead of building Skia from source)".into(),
            remediation: None,
            duration_ms: 0,
        };
    }

    ProbeReport {
        id: "android.sdk_ndk".into(),
        category: ProbeCategory::MobileAndroid,
        status: ProbeStatus::Pass,
        detected_version: Some(ctx.pins.android_ndk.clone()),
        expected_requirement: Some(format!("NDK {} (API >= {})", ctx.pins.android_ndk, ctx.pins.android_api_level)),
        details: format!("Android SDK and NDK {} verified", ctx.pins.android_ndk),
        remediation: None,
        duration_ms: 0,
    }
}

fn probe_android_build_tools(ctx: &ProbeContext<'_>) -> ProbeReport {
    let Some(sdk) = resolve_android_sdk(ctx) else {
        return skipped_probe("android.build_tools", ProbeCategory::MobileAndroid, "ANDROID_HOME not set");
    };
    let bt_dir = sdk.join("build-tools").join(&ctx.pins.android_build_tools);
    let platform_jar = sdk
        .join("platforms")
        .join(&ctx.pins.android_platform)
        .join("android.jar");
    let has_bt = ctx.env.is_dir(&bt_dir);
    let has_jar = ctx.env.is_file(&platform_jar);
    let has_javac = ctx.env.find_on_path("javac").is_some();

    let mut missing = Vec::new();
    if !has_bt {
        missing.push(format!("build-tools;{}", ctx.pins.android_build_tools));
    }
    if !has_jar {
        missing.push(format!("platforms;{}", ctx.pins.android_platform));
    }
    if !has_javac {
        missing.push("javac (JDK)".into());
    }

    if missing.is_empty() {
        ProbeReport {
            id: "android.build_tools".into(),
            category: ProbeCategory::MobileAndroid,
            status: ProbeStatus::Pass,
            detected_version: Some(format!("{}, {}", ctx.pins.android_build_tools, ctx.pins.android_platform)),
            expected_requirement: Some(format!(
                "build-tools {} + {} + javac",
                ctx.pins.android_build_tools, ctx.pins.android_platform
            )),
            details: "Gradle-free Android packaging tools (aapt2, apksigner, zipalign, d8, javac) ready".into(),
            remediation: None,
            duration_ms: 0,
        }
    } else {
        ProbeReport {
            id: "android.build_tools".into(),
            category: ProbeCategory::MobileAndroid,
            status: ProbeStatus::Fail,
            detected_version: None,
            expected_requirement: Some(format!(
                "build-tools {} + {} + javac",
                ctx.pins.android_build_tools, ctx.pins.android_platform
            )),
            details: format!("Missing Android packaging components: {}", missing.join(", ")),
            remediation: Some(RemediationPlan::single(
                "android.build_tools",
                "Install Android build-tools, platform SDK, and JDK",
                RemediationAction::ExternalPrompt {
                    title: "Install Android SDK build-tools & platform".into(),
                    url: "https://developer.android.com/studio/command-line/sdkmanager".into(),
                    instructions: format!(
                        "Run `sdkmanager --sdk_root=\"{}\" \"build-tools;{}\" \"platforms;{}\"` and ensure `javac` is on PATH.",
                        sdk.display(),
                        ctx.pins.android_build_tools,
                        ctx.pins.android_platform
                    ),
                },
            )),
            duration_ms: 0,
        }
    }
}

fn probe_android_rust_targets(ctx: &ProbeContext<'_>) -> ProbeReport {
    let installed = installed_rustup_targets(ctx, None);
    let required = "aarch64-linux-android";
    if installed.iter().any(|t| t == required) {
        ProbeReport {
            id: "android.rust_targets".into(),
            category: ProbeCategory::MobileAndroid,
            status: ProbeStatus::Pass,
            detected_version: Some(required.into()),
            expected_requirement: Some(required.into()),
            details: format!("Rust target `{required}` installed"),
            remediation: None,
            duration_ms: 0,
        }
    } else {
        ProbeReport {
            id: "android.rust_targets".into(),
            category: ProbeCategory::MobileAndroid,
            status: ProbeStatus::Fail,
            detected_version: None,
            expected_requirement: Some(required.into()),
            details: format!("Rust target `{required}` is not installed"),
            remediation: Some(RemediationPlan::single(
                "android.rust_targets",
                format!("Add Rust target `{required}`"),
                RemediationAction::RustupTargetAdd {
                    target: required.into(),
                    toolchain: None,
                },
            )),
            duration_ms: 0,
        }
    }
}

/// Checks that forbidden `vulkan.vrooom.so` / `libvulkan_vrooom.so` libraries are not staged
/// inside retail Android APK `jniLibs` directories.
fn probe_android_vrooom_guardrail(ctx: &ProbeContext<'_>) -> ProbeReport {
    let root = ctx.env.current_dir();
    let mut violations = Vec::new();
    for top in ["src", "samples", "android"] {
        let dir = root.join(top);
        if ctx.env.is_dir(&dir) {
            scan_vrooom_dir(ctx.env, &dir, &mut violations);
        }
    }
    if violations.is_empty() {
        ProbeReport {
            id: "android.vrooom_guardrail".into(),
            category: ProbeCategory::MobileAndroid,
            status: ProbeStatus::Pass,
            detected_version: None,
            expected_requirement: None,
            details: "No forbidden vulkan.vrooom.so / libvulkan_vrooom.so staged in Android jniLibs".into(),
            remediation: None,
            duration_ms: 0,
        }
    } else {
        ProbeReport {
            id: "android.vrooom_guardrail".into(),
            category: ProbeCategory::MobileAndroid,
            status: ProbeStatus::Fail,
            detected_version: None,
            expected_requirement: None,
            details: format!(
                "Forbidden VROOOM library staged in Android APK jniLibs: {}",
                violations.join(", ")
            ),
            remediation: Some(RemediationPlan::single(
                "android.vrooom_guardrail",
                "Remove vulkan.vrooom.so / libvulkan_vrooom.so from APK jniLibs",
                RemediationAction::ExternalPrompt {
                    title: "Remove forbidden VROOOM APK binary".into(),
                    url: "https://github.com/wieslawsoltes/FerroUI".into(),
                    instructions: "Android 12+ untrusted_app SELinux blocks execmem JIT pages. Install VROOOM only as /vendor/lib64/hw/vulkan.vrooom.so SP-HAL.".into(),
                },
            )),
            duration_ms: 0,
        }
    }
}

fn scan_vrooom_dir(env: &dyn ProbeEnv, dir: &Path, found: &mut Vec<String>) {
    for name in env.list_dir(dir) {
        if matches!(
            name.as_str(),
            "target" | ".git" | "node_modules" | "artifacts" | "third_party"
        ) {
            continue;
        }
        let child = dir.join(&name);
        if env.is_dir(&child) {
            scan_vrooom_dir(env, &child, found);
        } else {
            let lower = name.to_ascii_lowercase();
            if lower == "vulkan.vrooom.so" || lower == "libvulkan_vrooom.so" {
                let norm = child.display().to_string().replace('\\', "/");
                if norm.contains("jniLibs") || norm.contains("/android/") || norm.contains("/Android/") {
                    found.push(norm);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Browser / WASM
// ---------------------------------------------------------------------------

fn probe_browser_rust_targets(ctx: &ProbeContext<'_>) -> ProbeReport {
    let required = ["wasm32-unknown-emscripten", "wasm32-unknown-unknown"];
    let installed = installed_rustup_targets(ctx, Some(&ctx.pins.browser_rust));
    let fallback_installed = if installed.is_empty() {
        installed_rustup_targets(ctx, None)
    } else {
        installed
    };
    let missing: Vec<&str> = required
        .into_iter()
        .filter(|t| !fallback_installed.iter().any(|i| i == t))
        .collect();

    if missing.is_empty() {
        ProbeReport {
            id: "browser.rust_targets".into(),
            category: ProbeCategory::BrowserWasm,
            status: ProbeStatus::Pass,
            detected_version: Some(ctx.pins.browser_rust.clone()),
            expected_requirement: Some(format!("Rust {} + wasm32 targets", ctx.pins.browser_rust)),
            details: "wasm32-unknown-emscripten and wasm32-unknown-unknown installed".into(),
            remediation: None,
            duration_ms: 0,
        }
    } else {
        let mut actions = vec![RemediationAction::RustupToolchainInstall {
            channel: ctx.pins.browser_rust.clone(),
        }];
        for t in &missing {
            actions.push(RemediationAction::RustupTargetAdd {
                target: (*t).to_string(),
                toolchain: Some(ctx.pins.browser_rust.clone()),
            });
        }
        ProbeReport {
            id: "browser.rust_targets".into(),
            category: ProbeCategory::BrowserWasm,
            status: ProbeStatus::Fail,
            detected_version: None,
            expected_requirement: Some(format!("Rust {} + {}", ctx.pins.browser_rust, required.join(", "))),
            details: format!("Missing browser Rust targets: {}", missing.join(", ")),
            remediation: Some(RemediationPlan {
                probe_id: "browser.rust_targets".into(),
                summary: format!("Install Rust {} and WASM targets", ctx.pins.browser_rust),
                actions,
            }),
            duration_ms: 0,
        }
    }
}

fn probe_browser_emscripten(ctx: &ProbeContext<'_>) -> ProbeReport {
    let emcc_out = ctx
        .env
        .run_command("emcc", &["--version"], ctx.timeout)
        .filter(|o| o.success());
    if let Some(out) = emcc_out {
        let line = out.first_line().unwrap_or_default();
        let ver = SemVer::parse_from_text(&line).map(|v| v.to_string());
        let matches = ver.as_deref() == Some(ctx.pins.emsdk.as_str());
        return ProbeReport {
            id: "browser.emscripten".into(),
            category: ProbeCategory::BrowserWasm,
            status: if matches { ProbeStatus::Pass } else { ProbeStatus::Warn },
            detected_version: ver.clone(),
            expected_requirement: Some(ctx.pins.emsdk.clone()),
            details: if matches {
                format!("Emscripten {} matches pinned version", ctx.pins.emsdk)
            } else {
                format!(
                    "Emscripten {} found (pinned version is {})",
                    ver.as_deref().unwrap_or(&line),
                    ctx.pins.emsdk
                )
            },
            remediation: if matches {
                None
            } else {
                Some(RemediationPlan::single(
                    "browser.emscripten",
                    format!("Install pinned Emscripten SDK {}", ctx.pins.emsdk),
                    RemediationAction::ManagedToolInstall {
                        tool: ManagedTool::Emsdk,
                        version: ctx.pins.emsdk.clone(),
                        target_dir: None,
                    },
                ))
            },
            duration_ms: 0,
        };
    }

    // Also check cached FerroUI browser tools directories.
    if let Some(tools_dir) = find_cached_browser_tools(ctx) {
        return ProbeReport {
            id: "browser.emscripten".into(),
            category: ProbeCategory::BrowserWasm,
            status: ProbeStatus::Pass,
            detected_version: Some(format!("cached ({})", ctx.pins.emsdk)),
            expected_requirement: Some(ctx.pins.emsdk.clone()),
            details: format!("Cached Emscripten tools at {}", tools_dir.display()),
            remediation: None,
            duration_ms: 0,
        };
    }

    ProbeReport {
        id: "browser.emscripten".into(),
        category: ProbeCategory::BrowserWasm,
        status: ProbeStatus::Fail,
        detected_version: None,
        expected_requirement: Some(ctx.pins.emsdk.clone()),
        details: format!("Emscripten (emcc {}) not found on PATH or in browser-tools cache", ctx.pins.emsdk),
        remediation: Some(RemediationPlan::single(
            "browser.emscripten",
            format!("Install pinned Emscripten SDK {}", ctx.pins.emsdk),
            RemediationAction::ManagedToolInstall {
                tool: ManagedTool::Emsdk,
                version: ctx.pins.emsdk.clone(),
                target_dir: None,
            },
        )),
        duration_ms: 0,
    }
}

fn probe_browser_wasm_bindgen(ctx: &ProbeContext<'_>) -> ProbeReport {
    let out = ctx
        .env
        .run_command("wasm-bindgen", &["--version"], ctx.timeout)
        .filter(|o| o.success());
    if let Some(out) = out {
        let line = out.first_line().unwrap_or_default();
        let ver = line.split_whitespace().nth(1).unwrap_or("").to_string();
        if ver == ctx.pins.wasm_bindgen {
            return ProbeReport {
                id: "browser.wasm_bindgen".into(),
                category: ProbeCategory::BrowserWasm,
                status: ProbeStatus::Pass,
                detected_version: Some(ver),
                expected_requirement: Some(ctx.pins.wasm_bindgen.clone()),
                details: format!("wasm-bindgen {} matches workspace pin", ctx.pins.wasm_bindgen),
                remediation: None,
                duration_ms: 0,
            };
        }
        return ProbeReport {
            id: "browser.wasm_bindgen".into(),
            category: ProbeCategory::BrowserWasm,
            status: ProbeStatus::Fail,
            detected_version: Some(ver.clone()),
            expected_requirement: Some(ctx.pins.wasm_bindgen.clone()),
            details: format!("wasm-bindgen {ver} does not match pinned {}", ctx.pins.wasm_bindgen),
            remediation: Some(RemediationPlan::single(
                "browser.wasm_bindgen",
                format!("Install wasm-bindgen-cli {}", ctx.pins.wasm_bindgen),
                RemediationAction::CargoInstall {
                    crate_name: "wasm-bindgen-cli".into(),
                    version: Some(ctx.pins.wasm_bindgen.clone()),
                    locked: true,
                    root: None,
                },
            )),
            duration_ms: 0,
        };
    }

    ProbeReport {
        id: "browser.wasm_bindgen".into(),
        category: ProbeCategory::BrowserWasm,
        status: ProbeStatus::Fail,
        detected_version: None,
        expected_requirement: Some(ctx.pins.wasm_bindgen.clone()),
        details: format!("wasm-bindgen-cli {} not found", ctx.pins.wasm_bindgen),
        remediation: Some(RemediationPlan::single(
            "browser.wasm_bindgen",
            format!("Install pinned wasm-bindgen-cli {}", ctx.pins.wasm_bindgen),
            RemediationAction::CargoInstall {
                crate_name: "wasm-bindgen-cli".into(),
                version: Some(ctx.pins.wasm_bindgen.clone()),
                locked: true,
                root: None,
            },
        )),
        duration_ms: 0,
    }
}

fn probe_browser_threaded_nightly(ctx: &ProbeContext<'_>) -> ProbeReport {
    let toolchains = ctx
        .env
        .run_command("rustup", &["toolchain", "list"], ctx.timeout)
        .filter(|o| o.success())
        .map(|o| o.stdout)
        .unwrap_or_default();
    let has_nightly = toolchains.contains(&ctx.pins.browser_nightly);
    let has_rust_src = has_nightly
        && ctx
            .env
            .run_command(
                "rustup",
                &["component", "list", "--installed", "--toolchain", &ctx.pins.browser_nightly],
                ctx.timeout,
            )
            .filter(|o| o.success())
            .map(|o| o.stdout.contains("rust-src"))
            .unwrap_or(false);

    if has_nightly && has_rust_src {
        ProbeReport {
            id: "browser.threaded_nightly".into(),
            category: ProbeCategory::BrowserWasm,
            status: ProbeStatus::Pass,
            detected_version: Some(ctx.pins.browser_nightly.clone()),
            expected_requirement: Some(format!("{} + rust-src", ctx.pins.browser_nightly)),
            details: "Pinned threaded WASM nightly + rust-src installed".into(),
            remediation: None,
            duration_ms: 0,
        }
    } else {
        ProbeReport {
            id: "browser.threaded_nightly".into(),
            category: ProbeCategory::BrowserWasm,
            status: ProbeStatus::Warn,
            detected_version: None,
            expected_requirement: Some(format!("{} + rust-src", ctx.pins.browser_nightly)),
            details: format!(
                "Optional threaded WASM toolchain ({} + rust-src) not installed",
                ctx.pins.browser_nightly
            ),
            remediation: Some(RemediationPlan {
                probe_id: "browser.threaded_nightly".into(),
                summary: format!("Install {} with rust-src and wasm32-unknown-emscripten", ctx.pins.browser_nightly),
                actions: vec![
                    RemediationAction::RustupToolchainInstall {
                        channel: ctx.pins.browser_nightly.clone(),
                    },
                    RemediationAction::RustupComponentAdd {
                        component: "rust-src".into(),
                        toolchain: Some(ctx.pins.browser_nightly.clone()),
                    },
                    RemediationAction::RustupTargetAdd {
                        target: "wasm32-unknown-emscripten".into(),
                        toolchain: Some(ctx.pins.browser_nightly.clone()),
                    },
                ],
            }),
            duration_ms: 0,
        }
    }
}

fn find_cached_browser_tools(ctx: &ProbeContext<'_>) -> Option<PathBuf> {
    if !ctx.config.toolchains.emsdk.is_empty() {
        let p = PathBuf::from(&ctx.config.toolchains.emsdk);
        if ctx.env.is_dir(&p) {
            return Some(p);
        }
    }
    if let Some(explicit) = ctx.env.env_var("FERROUI_BROWSER_TOOLS") {
        let p = PathBuf::from(explicit);
        if ctx.env.is_file(&p.join("env.sh")) {
            return Some(p);
        }
    }
    if let Some(home) = ctx.env.env_var("HOME") {
        let candidates = [
            PathBuf::from(&home).join("Library/Caches/ferroui/browser-tools"),
            PathBuf::from(&home).join(".cache/ferroui/browser-tools"),
            PathBuf::from(&home).join("browser-tools"),
        ];
        for c in candidates {
            if ctx.env.is_file(&c.join("env.sh")) {
                return Some(c);
            }
        }
    }
    if let Some(repo) = &ctx.pins.source_repo {
        let local = repo.join(".tools");
        if ctx.env.is_file(&local.join("env.sh")) {
            return Some(local);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Renderer & Interop Probes
// ---------------------------------------------------------------------------

fn probe_renderer(ctx: &ProbeContext<'_>, renderer: RendererKind) -> ProbeReport {
    let id = format!("renderer.{}", renderer.as_str().replace('-', "_"));
    match renderer {
        RendererKind::Skia => ProbeReport {
            id,
            category: ProbeCategory::Renderer,
            status: ProbeStatus::Pass,
            detected_version: Some("skia-safe".into()),
            expected_requirement: Some("Prebuilt Skia archive or C++/Python/Ninja".into()),
            details: "Skia renderer supported (downloads prebuilt binary on first build)".into(),
            remediation: None,
            duration_ms: 0,
        },
        RendererKind::Vello | RendererKind::VelloHybrid | RendererKind::VelloGpu => ProbeReport {
            id,
            category: ProbeCategory::Renderer,
            status: ProbeStatus::Pass,
            detected_version: Some(renderer.as_str().into()),
            expected_requirement: Some("Pure Rust (no Skia required)".into()),
            details: format!("{} pure-Rust renderer ready", renderer.as_str()),
            remediation: None,
            duration_ms: 0,
        },
        RendererKind::ProGpu => {
            let has_cmake = ctx.env.find_on_path("cmake").is_some();
            ProbeReport {
                id,
                category: ProbeCategory::Renderer,
                status: if has_cmake { ProbeStatus::Pass } else { ProbeStatus::Warn },
                detected_version: Some("progpu".into()),
                expected_requirement: Some("WebGPU/Dawn + CMake".into()),
                details: if has_cmake {
                    "ProGPU WebGPU renderer prerequisites satisfied".into()
                } else {
                    "ProGPU selected: install CMake for native C/C++ Dawn bridge builds".into()
                },
                remediation: None,
                duration_ms: 0,
            }
        }
        RendererKind::ProGpuRust => ProbeReport {
            id,
            category: ProbeCategory::Renderer,
            status: ProbeStatus::Pass,
            detected_version: Some("progpu-rust".into()),
            expected_requirement: Some("wgpu pure-Rust WebGPU".into()),
            details: "ProGPU Rust renderer ready (pure-Rust wgpu backend)".into(),
            remediation: None,
            duration_ms: 0,
        },
        RendererKind::Quartz => {
            let ok = ctx.env.os() == "macos";
            ProbeReport {
                id,
                category: ProbeCategory::Renderer,
                status: if ok { ProbeStatus::Pass } else { ProbeStatus::Fail },
                detected_version: if ok { Some("CoreGraphics".into()) } else { None },
                expected_requirement: Some("macOS host".into()),
                details: if ok {
                    "Quartz CoreGraphics renderer available on macOS".into()
                } else {
                    "Quartz renderer requires macOS".into()
                },
                remediation: None,
                duration_ms: 0,
            }
        }
        RendererKind::D2d => {
            let ok = ctx.env.os() == "windows";
            ProbeReport {
                id,
                category: ProbeCategory::Renderer,
                status: if ok { ProbeStatus::Pass } else { ProbeStatus::Fail },
                detected_version: if ok { Some("Direct2D".into()) } else { None },
                expected_requirement: Some("Windows host".into()),
                details: if ok {
                    "Direct2D / DirectWrite renderer available on Windows".into()
                } else {
                    "Direct2D renderer requires Windows".into()
                },
                remediation: None,
                duration_ms: 0,
            }
        }
    }
}

fn probe_interop_dotnet(ctx: &ProbeContext<'_>) -> ProbeReport {
    match ctx.env.run_command("dotnet", &["--version"], ctx.timeout) {
        Some(out) if out.success() => ProbeReport {
            id: "interop.dotnet".into(),
            category: ProbeCategory::Interop,
            status: ProbeStatus::Pass,
            detected_version: out.first_line(),
            expected_requirement: Some(".NET 8/9/10/11 SDK".into()),
            details: format!(".NET SDK {}", out.first_line().unwrap_or_default()),
            remediation: None,
            duration_ms: 0,
        },
        _ => ProbeReport {
            id: "interop.dotnet".into(),
            category: ProbeCategory::Interop,
            status: ProbeStatus::Warn,
            detected_version: None,
            expected_requirement: Some(".NET SDK".into()),
            details: "dotnet SDK not found (optional; needed for FerroUI.DotNet C# bindings)".into(),
            remediation: None,
            duration_ms: 0,
        },
    }
}

fn probe_interop_go(ctx: &ProbeContext<'_>) -> ProbeReport {
    match ctx.env.run_command("go", &["version"], ctx.timeout) {
        Some(out) if out.success() => ProbeReport {
            id: "interop.go".into(),
            category: ProbeCategory::Interop,
            status: ProbeStatus::Pass,
            detected_version: out.first_line(),
            expected_requirement: None,
            details: out.first_line().unwrap_or_else(|| "go available".into()),
            remediation: None,
            duration_ms: 0,
        },
        _ => ProbeReport {
            id: "interop.go".into(),
            category: ProbeCategory::Interop,
            status: ProbeStatus::Warn,
            detected_version: None,
            expected_requirement: None,
            details: "go toolchain not found (optional; needed for Go C ABI bindings)".into(),
            remediation: None,
            duration_ms: 0,
        },
    }
}

fn probe_interop_python(ctx: &ProbeContext<'_>) -> ProbeReport {
    let bin = if ctx.env.find_on_path("python3").is_some() {
        "python3"
    } else {
        "python"
    };
    match ctx.env.run_command(bin, &["--version"], ctx.timeout) {
        Some(out) if out.success() => ProbeReport {
            id: "interop.python".into(),
            category: ProbeCategory::Interop,
            status: ProbeStatus::Pass,
            detected_version: out.first_line(),
            expected_requirement: None,
            details: out.first_line().unwrap_or_else(|| "python available".into()),
            remediation: None,
            duration_ms: 0,
        },
        _ => ProbeReport {
            id: "interop.python".into(),
            category: ProbeCategory::Interop,
            status: ProbeStatus::Warn,
            detected_version: None,
            expected_requirement: None,
            details: "python3 not found (optional; needed for Python C ABI bindings)".into(),
            remediation: None,
            duration_ms: 0,
        },
    }
}

// ---------------------------------------------------------------------------
// Cross-Compilation & Code-Signing Probes (Sub-Issue 6)
// ---------------------------------------------------------------------------

fn probe_cross_docker_podman(ctx: &ProbeContext<'_>) -> ProbeReport {
    for engine in ["docker", "podman"] {
        if let Some(out) = ctx.env.run_command(engine, &["info", "--format", "{{.ServerVersion}}"], ctx.timeout) {
            if out.success() {
                let ver = out.first_line().unwrap_or_else(|| "running".into());
                let has_binfmt = ctx.env.is_dir(Path::new("/proc/sys/fs/binfmt_misc"))
                    || ctx.env.os() == "macos"
                    || ctx.env.os() == "windows";
                return ProbeReport {
                    id: "cross.container_engine".into(),
                    category: ProbeCategory::CrossCompilation,
                    status: ProbeStatus::Pass,
                    detected_version: Some(format!("{engine} {ver}")),
                    expected_requirement: None,
                    details: format!(
                        "{engine} daemon healthy (binfmt/QEMU emulation: {})",
                        if has_binfmt { "available" } else { "unverified" }
                    ),
                    remediation: None,
                    duration_ms: 0,
                };
            }
        }
    }
    ProbeReport {
        id: "cross.container_engine".into(),
        category: ProbeCategory::CrossCompilation,
        status: ProbeStatus::Warn,
        detected_version: None,
        expected_requirement: None,
        details: "Neither Docker nor Podman daemon is running (optional for container cross-builds)".into(),
        remediation: None,
        duration_ms: 0,
    }
}

fn probe_cross_rust_tools(ctx: &ProbeContext<'_>) -> ProbeReport {
    let mut found = Vec::new();
    for tool in ["cargo-zigbuild", "cargo-xwin", "cross", "zig"] {
        if ctx.env.find_on_path(tool).is_some() {
            found.push(tool);
        }
    }
    if found.is_empty() {
        ProbeReport {
            id: "cross.rust_helpers".into(),
            category: ProbeCategory::CrossCompilation,
            status: ProbeStatus::Warn,
            detected_version: None,
            expected_requirement: None,
            details: format!(
                "No Rust cross-compilers found (preferred in config: `{}`; install `cargo-zigbuild`, `cargo-xwin`, or `cross`)",
                ctx.config.cross.preferred_backend
            ),
            remediation: Some(RemediationPlan::single(
                "cross.rust_helpers",
                "Install cargo-zigbuild",
                RemediationAction::CargoInstall {
                    crate_name: "cargo-zigbuild".into(),
                    version: None,
                    locked: true,
                    root: None,
                },
            )),
            duration_ms: 0,
        }
    } else {
        ProbeReport {
            id: "cross.rust_helpers".into(),
            category: ProbeCategory::CrossCompilation,
            status: ProbeStatus::Pass,
            detected_version: Some(found.join(", ")),
            expected_requirement: None,
            details: format!(
                "Found cross-compile tools: {} (preferred: {})",
                found.join(", "),
                ctx.config.cross.preferred_backend
            ),
            remediation: None,
            duration_ms: 0,
        }
    }
}

fn probe_signing_macos(ctx: &ProbeContext<'_>) -> ProbeReport {
    if ctx.env.os() != "macos" {
        return skipped_probe("signing.macos", ProbeCategory::CodeSigning, "macOS signing runs on macOS");
    }
    let id_out = ctx
        .env
        .run_command("security", &["find-identity", "-v", "-p", "codesigning"], ctx.timeout);
    let notary_ok = ctx
        .env
        .run_command("xcrun", &["notarytool", "--version"], ctx.timeout)
        .map(|o| o.success())
        .unwrap_or(false);

    let mut notes = Vec::new();
    let mut has_valid_identity = false;
    if let Some(out) = id_out.filter(|o| o.success()) {
        let valid_count = out
            .stdout
            .lines()
            .filter(|l| l.contains("Developer ID Application") || l.contains("Apple Development"))
            .count();
        has_valid_identity = valid_count > 0;
        notes.push(format!("{valid_count} valid macOS signing identity(ies)"));
    } else {
        notes.push("could not query macOS Keychain".into());
    }
    if !ctx.config.signing.macos_notary_profile.is_empty() {
        notes.push(format!(
            "notarytool profile `{}` configured (notarytool: {})",
            ctx.config.signing.macos_notary_profile,
            if notary_ok { "present" } else { "missing" }
        ));
    }
    ProbeReport {
        id: "signing.macos".into(),
        category: ProbeCategory::CodeSigning,
        status: if has_valid_identity { ProbeStatus::Pass } else { ProbeStatus::Warn },
        detected_version: if notary_ok { Some("notarytool".into()) } else { None },
        expected_requirement: None,
        details: notes.join("; "),
        remediation: None,
        duration_ms: 0,
    }
}

fn probe_signing_windows(ctx: &ProbeContext<'_>) -> ProbeReport {
    let tool = ["signtool.exe", "signtool", "osslsigncode"]
        .into_iter()
        .find(|t| ctx.env.find_on_path(t).is_some());
    match tool {
        Some(t) => ProbeReport {
            id: "signing.windows".into(),
            category: ProbeCategory::CodeSigning,
            status: ProbeStatus::Pass,
            detected_version: Some(t.into()),
            expected_requirement: None,
            details: format!("Windows code-signing tool `{t}` detected"),
            remediation: None,
            duration_ms: 0,
        },
        None => ProbeReport {
            id: "signing.windows".into(),
            category: ProbeCategory::CodeSigning,
            status: if ctx.env.os() == "windows" { ProbeStatus::Warn } else { ProbeStatus::Skip },
            detected_version: None,
            expected_requirement: None,
            details: "signtool / osslsigncode not found on PATH".into(),
            remediation: None,
            duration_ms: 0,
        },
    }
}

fn probe_signing_linux_gpg(ctx: &ProbeContext<'_>) -> ProbeReport {
    match ctx.env.run_command("gpg", &["--list-secret-keys", "--keyid-format", "LONG"], ctx.timeout) {
        Some(out) if out.success() => {
            let count = out.stdout.lines().filter(|l| l.starts_with("sec")).count();
            ProbeReport {
                id: "signing.linux_gpg".into(),
                category: ProbeCategory::CodeSigning,
                status: if count > 0 { ProbeStatus::Pass } else { ProbeStatus::Warn },
                detected_version: Some(format!("{count} secret key(s)")),
                expected_requirement: None,
                details: format!("GPG available with {count} secret signing key(s)"),
                remediation: None,
                duration_ms: 0,
            }
        }
        _ => ProbeReport {
            id: "signing.linux_gpg".into(),
            category: ProbeCategory::CodeSigning,
            status: ProbeStatus::Warn,
            detected_version: None,
            expected_requirement: None,
            details: "gpg not found (optional for signing .deb/.rpm/AppImage packages)".into(),
            remediation: None,
            duration_ms: 0,
        },
    }
}

fn probe_signing_mobile(ctx: &ProbeContext<'_>) -> ProbeReport {
    let ks = &ctx.config.signing.android_keystore_path;
    let prov = &ctx.config.signing.apple_provisioning_dir;
    if ks.is_empty() && prov.is_empty() {
        return ProbeReport {
            id: "signing.mobile".into(),
            category: ProbeCategory::CodeSigning,
            status: ProbeStatus::Skip,
            detected_version: None,
            expected_requirement: None,
            details: "No Android keystore or Apple provisioning directory configured in config.toml".into(),
            remediation: None,
            duration_ms: 0,
        };
    }
    let mut issues = Vec::new();
    if !ks.is_empty() && !ctx.env.is_file(Path::new(ks)) {
        issues.push(format!("Android keystore not found at {ks}"));
    }
    if !prov.is_empty() && !ctx.env.is_dir(Path::new(prov)) {
        issues.push(format!("Apple provisioning dir not found at {prov}"));
    }
    ProbeReport {
        id: "signing.mobile".into(),
        category: ProbeCategory::CodeSigning,
        status: if issues.is_empty() { ProbeStatus::Pass } else { ProbeStatus::Fail },
        detected_version: None,
        expected_requirement: None,
        details: if issues.is_empty() {
            "Configured mobile signing paths exist (passwords resolved at sign-time from env/keychain)".into()
        } else {
            issues.join("; ")
        },
        remediation: None,
        duration_ms: 0,
    }
}

fn installed_rustup_targets(ctx: &ProbeContext<'_>, toolchain: Option<&str>) -> Vec<String> {
    let args: Vec<&str> = match toolchain {
        Some(tc) => vec!["target", "list", "--installed", "--toolchain", tc],
        None => vec!["target", "list", "--installed"],
    };
    ctx.env
        .run_command("rustup", &args, ctx.timeout)
        .filter(|o| o.success())
        .map(|o| {
            o.stdout
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn skipped_probe(id: &str, category: ProbeCategory, reason: &str) -> ProbeReport {
    ProbeReport {
        id: id.into(),
        category,
        status: ProbeStatus::Skip,
        detected_version: None,
        expected_requirement: None,
        details: reason.into(),
        remediation: None,
        duration_ms: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::MockProbeEnv;

    #[test]
    fn linux_mock_catches_missing_font_headers_and_passes_when_installed() {
        let bare = MockProbeEnv::new("linux", "x86_64")
            .with_bin("g++", "/usr/bin/g++")
            .with_bin("apt-get", "/usr/bin/apt-get")
            .with_cmd("rustc", &["--version"], 0, "rustc 1.101.0 (abc 2026-12-30)", "")
            .with_cmd("cargo", &["--version"], 0, "cargo 1.101.0", "")
            .with_cmd("rustup", &["show", "active-toolchain"], 0, "1.101.0-x86_64-unknown-linux-gnu", "")
            .with_cmd("g++", &["--version"], 0, "g++ 13.2.0", "")
            .with_cmd("pkg-config", &["--version"], 0, "1.8.1", "")
            .with_cmd("pkg-config", &["--exists", "fontconfig"], 1, "", "")
            .with_cmd("pkg-config", &["--exists", "freetype2"], 1, "", "");

        let opts = DoctorOptions {
            targets: vec![TargetFilter::Linux],
            ..DoctorOptions::default()
        };
        let rep = run_doctor(&bare, &GlobalConfig::default(), &opts);
        assert_eq!(rep.exit_code(false), 1);
        let font_probe = rep.probes.iter().find(|p| p.id == "desktop.linux.font_headers").unwrap();
        assert_eq!(font_probe.status, ProbeStatus::Fail);
        assert!(font_probe.remediation.is_some());

        // Now mark fontconfig/freetype2 and X11 runtime libs present.
        let fixed = bare
            .with_cmd("pkg-config", &["--exists", "fontconfig"], 0, "", "")
            .with_cmd("pkg-config", &["--exists", "freetype2"], 0, "", "")
            .with_cmd("pkg-config", &["--modversion", "fontconfig"], 0, "2.15.0", "")
            .with_cmd("pkg-config", &["--modversion", "freetype2"], 0, "26.1.20", "")
            .with_cmd("ldconfig", &["-p"], 0, "libX11.so.6 (libc6,x86-64)\nlibvulkan.so.1\n", "");
        let rep2 = run_doctor(&fixed, &GlobalConfig::default(), &opts);
        assert_eq!(rep2.exit_code(false), 0);
        let font_ok = rep2.probes.iter().find(|p| p.id == "desktop.linux.font_headers").unwrap();
        assert_eq!(font_ok.status, ProbeStatus::Pass);
    }

    #[test]
    fn windows_and_macos_and_mobile_browser_probes_mock_cleanly() {
        let win = MockProbeEnv::new("windows", "x86_64")
            .with_env("LIBCLANG_PATH", "C:\\Program Files\\LLVM\\bin")
            .with_cmd("rustc", &["--version"], 0, "rustc 1.101.0", "")
            .with_cmd("cargo", &["--version"], 0, "cargo 1.101.0", "")
            .with_cmd("vswhere.exe", &["-latest", "-products", "*", "-property", "installationVersion"], 0, "17.12.0", "");
        let rep_win = run_doctor(
            &win,
            &GlobalConfig::default(),
            &DoctorOptions { targets: vec![TargetFilter::Windows], ..DoctorOptions::default() },
        );
        assert_eq!(rep_win.probes.iter().find(|p| p.id == "native.cpp_compiler").unwrap().status, ProbeStatus::Pass);
        assert_eq!(rep_win.probes.iter().find(|p| p.id == "desktop.windows.msvc").unwrap().status, ProbeStatus::Pass);
        assert_eq!(rep_win.probes.iter().find(|p| p.id == "desktop.windows.libclang").unwrap().status, ProbeStatus::Pass);
        assert_eq!(rep_win.exit_code(false), 0);

        // Android ANDROID_NDK warning & VROOOM guardrail
        let android = MockProbeEnv::new("macos", "aarch64")
            .with_env("ANDROID_HOME", "/sdk")
            .with_env("ANDROID_NDK", "/sdk/ndk/28.2.13676358")
            .with_dir("/sdk/ndk/28.2.13676358", &["toolchains"])
            .with_dir("/workspace/samples/App/android/jniLibs/arm64-v8a", &["vulkan.vrooom.so"])
            .with_file("/workspace/samples/App/android/jniLibs/arm64-v8a/vulkan.vrooom.so", "ELF")
            .with_dir("/workspace/samples", &["App"])
            .with_dir("/workspace/samples/App", &["android"])
            .with_dir("/workspace/samples/App/android", &["jniLibs"])
            .with_dir("/workspace/samples/App/android/jniLibs", &["arm64-v8a"]);
        let rep_and = run_doctor(
            &android,
            &GlobalConfig::default(),
            &DoctorOptions { targets: vec![TargetFilter::Android], ..DoctorOptions::default() },
        );
        assert_eq!(rep_and.probes.iter().find(|p| p.id == "android.sdk_ndk").unwrap().status, ProbeStatus::Warn);
        assert_eq!(rep_and.probes.iter().find(|p| p.id == "android.vrooom_guardrail").unwrap().status, ProbeStatus::Fail);
    }

    #[test]
    fn markdown_export_redacts_usernames_tokens_and_fingerprints() {
        let synthetic_tok = format!("{}{}", "ghp_", "SyntheticToken1234567890");
        let env = MockProbeEnv::new("macos", "aarch64")
            .with_env("HOME", "/Users/tester")
            .with_env("USER", "tester")
            .with_env("GITHUB_TOKEN", &synthetic_tok);
        let raw = format!(
            "Path /Users/tester/dev token {synthetic_tok} fp 0123456789abcdef0123456789abcdef01234567 end"
        );
        let redacted = redact_sensitive_text(&raw, &env);
        assert!(!redacted.contains("tester"));
        assert!(!redacted.contains("SyntheticToken"));
        assert!(!redacted.contains("0123456789abcdef0123456789abcdef01234567"));
        assert!(redacted.contains("<HOME>"));
        assert!(redacted.contains("<REDACTED_FINGERPRINT>"));
    }

    #[test]
    fn workspace_detection_skips_irrelevant_targets_for_desktop_only_project() {
        let env = MockProbeEnv::new("linux", "x86_64")
            .with_file("/workspace/Cargo.toml", "[package]\nname=\"demo\"\n[dependencies]\nferroui = { version = \"=0.7.0\", features = [\"vello\"] }\n");
        let det = detect_workspace(&env);
        assert!(det.detected_features.contains(&"vello".to_string()));
        assert!(det.inferred_targets.is_empty());
        assert_eq!(det.inferred_renderers, vec![RendererKind::Vello]);
    }
}
