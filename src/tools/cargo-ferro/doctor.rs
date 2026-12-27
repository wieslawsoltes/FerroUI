//! `cargo ferro doctor` and `cargo ferro setup` diagnostics and provisioning.

use std::collections::BTreeMap;
use std::env;
use std::fs;
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

use crate::json::JsonValue;
use crate::sccache::format_shell_invocation;
use crate::workspace::{
    default_browser_tools_dir, find_on_path, locate_browser_tools_dir, FerroPins, WorkspaceInfo,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    Warn,
    Missing,
}

impl CheckStatus {
    pub fn label(self) -> &'static str {
        match self {
            CheckStatus::Ok => "ok",
            CheckStatus::Warn => "warn",
            CheckStatus::Missing => "missing",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub name: String,
    pub status: CheckStatus,
    pub detail: String,
    pub hint: Option<String>,
}

pub fn run_doctor(ws: Option<&WorkspaceInfo>, args: &[String]) -> Result<u8, String> {
    let mut json_mode = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json_mode = true,
            "-h" | "--help" => {
                println!("Usage: cargo ferro doctor [--json]");
                return Ok(0);
            }
            other => return Err(format!("unknown option for `doctor`: {other}")),
        }
    }

    let pins = ws.map(WorkspaceInfo::read_pins).unwrap_or_default();
    let diagnostics = collect_diagnostics(ws, &pins);

    if json_mode {
        let mut root = BTreeMap::new();
        root.insert("ok".to_string(), JsonValue::Bool(diagnostics.iter().all(|d| d.status != CheckStatus::Missing)));
        let items = diagnostics
            .iter()
            .map(|d| {
                let mut obj = BTreeMap::new();
                obj.insert("name".to_string(), JsonValue::String(d.name.clone()));
                obj.insert("status".to_string(), JsonValue::String(d.status.label().to_string()));
                obj.insert("detail".to_string(), JsonValue::String(d.detail.clone()));
                if let Some(hint) = &d.hint {
                    obj.insert("hint".to_string(), JsonValue::String(hint.clone()));
                }
                JsonValue::Object(obj)
            })
            .collect();
        root.insert("checks".to_string(), JsonValue::Array(items));
        println!("{}", JsonValue::Object(root).to_pretty_string());
    } else {
        println!("FerroUI environment check");
        println!("=========================");
        for d in &diagnostics {
            println!("  [{:<7}] {:<20} {}", d.status.label(), d.name, d.detail);
            if let Some(hint) = &d.hint {
                println!("            hint: {hint}");
            }
        }
    }

    let any_missing = diagnostics.iter().any(|d| d.status == CheckStatus::Missing);
    Ok(if any_missing { 1 } else { 0 })
}

pub fn collect_diagnostics(ws: Option<&WorkspaceInfo>, pins: &FerroPins) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    out.push(check_rustc(pins));
    out.push(check_cargo());
    out.push(check_sccache());
    out.push(check_tool(
        "cmake",
        &["--version"],
        "needed for native C/C++ dependencies (e.g. ProGPU)",
        platform_install_hint("cmake"),
    ));
    out.push(check_tool(
        "ninja",
        &["--version"],
        "needed for fast native C/C++ builds",
        platform_install_hint("ninja"),
    ));
    out.push(check_platform_toolchain());
    out.push(check_browser_toolchain(ws, pins));
    if let Some(ws) = ws {
        out.push(check_workspace(ws));
        out.push(check_android_apk_vrooom_guardrail(&ws.workspace_root));
    }
    out
}

fn check_rustc(pins: &FerroPins) -> Diagnostic {
    match command_first_line("rustc", &["--version"]) {
        Some(ver) => {
            let mut detail = ver.clone();
            let mut status = CheckStatus::Ok;
            let mut hint = None;
            if let Some(msrv) = &pins.rust_msrv {
                if let (Some(actual), Some(required)) = (parse_minor(&ver), parse_minor(msrv)) {
                    if actual < required {
                        status = CheckStatus::Warn;
                        hint = Some(format!("upgrade Rust to at least {msrv} (`rustup update stable`)"));
                    }
                }
                detail.push_str(&format!(" (workspace MSRV {msrv})"));
            }
            Diagnostic { name: "rustc".to_string(), status, detail, hint }
        }
        None => Diagnostic {
            name: "rustc".to_string(),
            status: CheckStatus::Missing,
            detail: "not found on PATH".to_string(),
            hint: Some("install Rust via https://rustup.rs".to_string()),
        },
    }
}

fn check_cargo() -> Diagnostic {
    match command_first_line("cargo", &["--version"]) {
        Some(ver) => Diagnostic { name: "cargo".to_string(), status: CheckStatus::Ok, detail: ver, hint: None },
        None => Diagnostic {
            name: "cargo".to_string(),
            status: CheckStatus::Missing,
            detail: "not found on PATH".to_string(),
            hint: Some("install Rust/Cargo via https://rustup.rs".to_string()),
        },
    }
}

fn check_sccache() -> Diagnostic {
    match find_on_path("sccache") {
        Some(path) => {
            let ver = command_first_line(&path.display().to_string(), &["--version"])
                .unwrap_or_else(|| path.display().to_string());
            let dir_note = env::var("SCCACHE_DIR")
                .map(|d| format!("; SCCACHE_DIR={d}"))
                .unwrap_or_default();
            Diagnostic {
                name: "sccache".to_string(),
                status: CheckStatus::Ok,
                detail: format!("{ver}{dir_note}"),
                hint: None,
            }
        }
        None => Diagnostic {
            name: "sccache".to_string(),
            status: CheckStatus::Warn,
            detail: "not installed (worktree/branch compilation caching disabled)".to_string(),
            hint: Some(platform_install_hint("sccache").to_string()),
        },
    }
}

fn check_tool(name: &str, args: &[&str], purpose: &str, install: &str) -> Diagnostic {
    match command_first_line(name, args) {
        Some(ver) => Diagnostic { name: name.to_string(), status: CheckStatus::Ok, detail: ver, hint: None },
        None => Diagnostic {
            name: name.to_string(),
            status: CheckStatus::Warn,
            detail: format!("not found ({purpose})"),
            hint: Some(install.to_string()),
        },
    }
}

fn check_platform_toolchain() -> Diagnostic {
    if cfg!(target_os = "macos") {
        match command_first_line("xcode-select", &["-p"]) {
            Some(path) => Diagnostic {
                name: "platform-sdk".to_string(),
                status: CheckStatus::Ok,
                detail: format!("Xcode CLT at {path}"),
                hint: None,
            },
            None => Diagnostic {
                name: "platform-sdk".to_string(),
                status: CheckStatus::Missing,
                detail: "Xcode Command Line Tools not configured".to_string(),
                hint: Some("run `xcode-select --install`".to_string()),
            },
        }
    } else if cfg!(target_os = "linux") {
        let has_pkg = find_on_path("pkg-config").is_some();
        let has_fc = has_pkg && pkg_config_exists("fontconfig");
        let has_ft = has_pkg && pkg_config_exists("freetype2");
        if has_fc && has_ft {
            Diagnostic {
                name: "platform-sdk".to_string(),
                status: CheckStatus::Ok,
                detail: "pkg-config, fontconfig and freetype2 headers found".to_string(),
                hint: None,
            }
        } else {
            Diagnostic {
                name: "platform-sdk".to_string(),
                status: CheckStatus::Warn,
                detail: "missing Linux font/X11 development headers (fontconfig / freetype2)".to_string(),
                hint: Some("install `pkg-config libfontconfig1-dev libfreetype6-dev`".to_string()),
            }
        }
    } else if cfg!(windows) {
        let has_cl = find_on_path("cl").is_some() || find_on_path("clang-cl").is_some();
        Diagnostic {
            name: "platform-sdk".to_string(),
            status: if has_cl { CheckStatus::Ok } else { CheckStatus::Warn },
            detail: if has_cl {
                "MSVC/clang-cl compiler found on PATH".to_string()
            } else {
                "MSVC compiler not on PATH (run from a Visual Studio Developer shell for native builds)".to_string()
            },
            hint: if has_cl { None } else { Some("install Visual Studio C++ Build Tools".to_string()) },
        }
    } else {
        Diagnostic {
            name: "platform-sdk".to_string(),
            status: CheckStatus::Ok,
            detail: env::consts::OS.to_string(),
            hint: None,
        }
    }
}

fn check_browser_toolchain(ws: Option<&WorkspaceInfo>, pins: &FerroPins) -> Diagnostic {
    let ferroui = ws.and_then(|w| w.ferroui_root.as_deref());
    let tools_dir = locate_browser_tools_dir(None, ferroui);
    let pinned_desc = format!(
        "emsdk={}, rust={}, wasm-bindgen={}",
        pins.emsdk.as_deref().unwrap_or("?"),
        pins.browser_rust.as_deref().unwrap_or("?"),
        pins.wasm_bindgen.as_deref().unwrap_or("?"),
    );

    if let Some(dir) = tools_dir {
        let mut status = CheckStatus::Ok;
        let mut detail = format!("cached at {} ({pinned_desc})", dir.display());
        let mut hint = None;
        let wb_path = dir.join("bin/wasm-bindgen");
        if let (Some(expected), Some(actual_line)) = (
            pins.wasm_bindgen.as_deref(),
            command_first_line(&wb_path.display().to_string(), &["--version"]),
        ) {
            let actual = actual_line.split_whitespace().nth(1).unwrap_or("");
            if actual != expected {
                status = CheckStatus::Warn;
                detail = format!(
                    "cached at {}, but wasm-bindgen is {actual} (expected {expected})",
                    dir.display()
                );
                hint = Some("run `cargo ferro setup --browser` to update the cached browser toolchain".to_string());
            }
        }
        Diagnostic { name: "browser-toolchain".to_string(), status, detail, hint }
    } else {
        Diagnostic {
            name: "browser-toolchain".to_string(),
            status: CheckStatus::Warn,
            detail: format!("not installed (optional unless building --target web; {pinned_desc})"),
            hint: Some("run `cargo ferro setup --browser` to install into the user cache directory".to_string()),
        }
    }
}

fn check_workspace(ws: &WorkspaceInfo) -> Diagnostic {
    if ws.is_ferroui_repo {
        return Diagnostic {
            name: "workspace".to_string(),
            status: CheckStatus::Ok,
            detail: format!("FerroUI repository at {} ({} crates)", ws.workspace_root.display(), ws.member_packages.len()),
            hint: None,
        };
    }
    let Some(ferroui) = &ws.ferroui_root else {
        return Diagnostic {
            name: "workspace".to_string(),
            status: CheckStatus::Ok,
            detail: format!("workspace at {} ({} members)", ws.workspace_root.display(), ws.member_packages.len()),
            hint: None,
        };
    };

    let config_path = ws.workspace_root.join(".cargo/config.toml");
    let includes_ferroui = fs::read_to_string(&config_path)
        .map(|text| text.contains("FerroUI/.cargo/config.toml"))
        .unwrap_or(false);
    if includes_ferroui {
        Diagnostic {
            name: "workspace".to_string(),
            status: CheckStatus::Ok,
            detail: format!(
                "app workspace at {} with FerroUI submodule at {} ({} app crates)",
                ws.workspace_root.display(),
                ferroui.display(),
                ws.member_packages.len()
            ),
            hint: None,
        }
    } else {
        Diagnostic {
            name: "workspace".to_string(),
            status: CheckStatus::Warn,
            detail: format!(
                "app workspace at {} with FerroUI submodule, but .cargo/config.toml does not include FerroUI/.cargo/config.toml",
                ws.workspace_root.display()
            ),
            hint: Some("add `include = [\"../FerroUI/.cargo/config.toml\"]` to `.cargo/config.toml`".to_string()),
        }
    }
}

pub fn run_setup(ws: Option<&WorkspaceInfo>, args: &[String]) -> Result<u8, String> {
    let mut browser = false;
    let mut threads = false;
    let mut dry_run = false;
    let mut tools_dir: Option<PathBuf> = None;

    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--browser" | "--web" => browser = true,
            "--threads" => {
                browser = true;
                threads = true;
            }
            "--dry-run" => dry_run = true,
            "--tools-dir" => {
                let value = iter.next().ok_or_else(|| "--tools-dir requires a path".to_string())?;
                tools_dir = Some(PathBuf::from(value));
            }
            "-h" | "--help" => {
                println!(
                    "Usage: cargo ferro setup [--browser] [--threads] [--tools-dir <DIR>] [--dry-run]\n\n\
                     Installs the pinned FerroUI browser toolchain into the user cache directory\n\
                     (default: {}) instead of a repo-local `.tools/` directory.",
                    default_browser_tools_dir().display()
                );
                return Ok(0);
            }
            other => return Err(format!("unknown option for `setup`: {other}")),
        }
    }

    if !browser {
        println!("Hint: pass `--browser` (and optionally `--threads`) to install the pinned Emscripten/wasm-bindgen toolchain.");
        println!("Default browser tools cache: {}", default_browser_tools_dir().display());
        if find_on_path("sccache").is_none() {
            println!("Install sccache for worktree-safe caching: {}", platform_install_hint("sccache"));
        }
        return Ok(0);
    }

    let ferroui = ws
        .and_then(|w| w.ferroui_root.as_deref())
        .ok_or_else(|| "cannot locate FerroUI checkout (`./FerroUI` or `FERROUI_ROOT`) for scripts/browser/setup.sh".to_string())?;
    let script = ferroui.join("scripts/browser/setup.sh");
    if !script.is_file() {
        return Err(format!("missing browser setup script at {}", script.display()));
    }

    let target_dir = tools_dir.unwrap_or_else(default_browser_tools_dir);
    let mut cmd_args = Vec::new();
    if threads {
        cmd_args.push("--threads".to_string());
    }
    cmd_args.push(target_dir.display().to_string());

    if dry_run {
        println!("{}", format_shell_invocation(&[], &script.display().to_string(), &cmd_args));
        return Ok(0);
    }

    let status = Command::new(&script)
        .args(&cmd_args)
        .status()
        .map_err(|e| format!("failed to run {}: {e}", script.display()))?;
    Ok(status.code().unwrap_or(1) as u8)
}

fn command_first_line(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()?.lines().next().map(|s| s.trim().to_string())
}

fn pkg_config_exists(pkg: &str) -> bool {
    Command::new("pkg-config")
        .args(["--exists", pkg])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn parse_minor(version_text: &str) -> Option<(u32, u32)> {
    for token in version_text.split_whitespace() {
        let mut parts = token.split('.');
        if let (Some(maj), Some(min)) = (parts.next(), parts.next()) {
            if let (Ok(major), Ok(minor)) = (maj.parse::<u32>(), min.parse::<u32>()) {
                return Some((major, minor));
            }
        }
    }
    None
}

fn platform_install_hint(tool: &str) -> &'static str {
    if cfg!(target_os = "macos") {
        match tool {
            "sccache" => "brew install sccache",
            "cmake" => "brew install cmake",
            "ninja" => "brew install ninja",
            _ => "install via Homebrew",
        }
    } else if cfg!(windows) {
        match tool {
            "sccache" => "winget install Mozilla.sccache (or scoop install sccache)",
            "cmake" => "winget install Kitware.CMake",
            "ninja" => "winget install Ninja-build.Ninja",
            _ => "install via winget or scoop",
        }
    } else {
        match tool {
            "sccache" => "cargo install sccache --locked (or download a release binary)",
            "cmake" => "sudo apt-get install -y cmake",
            "ninja" => "sudo apt-get install -y ninja-build",
            _ => "install via your distribution package manager",
        }
    }
}

/// Returns `true` if `file_name` is a Google VROOOM shared library that must not be bundled
/// inside a retail Android APK (`untrusted_app` SELinux denies `execmem` / `PROT_EXEC` JIT pages).
pub fn is_forbidden_android_apk_vrooom_library(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    lower == "vulkan.vrooom.so" || lower == "libvulkan_vrooom.so"
}

fn scan_android_jni_libs_for_vrooom(dir: &std::path::Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if path.is_dir() {
            if matches!(name_str.as_ref(), "target" | ".git" | "node_modules" | "artifacts" | "third_party") {
                continue;
            }
            scan_android_jni_libs_for_vrooom(&path, found);
        } else if is_forbidden_android_apk_vrooom_library(&name_str) {
            let normalized = path.to_string_lossy().replace('\\', "/");
            if normalized.contains("jniLibs") || normalized.contains("/android/") || normalized.contains("/Android/") {
                found.push(path);
            }
        }
    }
}

/// Checks that no Google VROOOM shared library (`vulkan.vrooom.so` / `libvulkan_vrooom.so`) is
/// staged inside Android APK `jniLibs` directories under `root` (#2487).
pub fn check_android_apk_vrooom_guardrail(root: &std::path::Path) -> Diagnostic {
    let mut violations = Vec::new();
    for candidate in ["src", "samples", "android"] {
        let dir = root.join(candidate);
        if dir.is_dir() {
            scan_android_jni_libs_for_vrooom(&dir, &mut violations);
        }
    }
    if violations.is_empty() {
        Diagnostic {
            name: "android-apk-vrooom".to_string(),
            status: CheckStatus::Ok,
            detail: "no forbidden vulkan.vrooom.so / libvulkan_vrooom.so staged in Android APK jniLibs".to_string(),
            hint: None,
        }
    } else {
        let joined = violations
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        Diagnostic {
            name: "android-apk-vrooom".to_string(),
            status: CheckStatus::Missing,
            detail: format!("forbidden VROOOM library staged for retail Android APK: {joined}"),
            hint: Some(
                "Remove vulkan.vrooom.so / libvulkan_vrooom.so from APK jniLibs; Android 12+ untrusted_app \
                 SELinux blocks execmem JIT pages. Install VROOOM only as /vendor/lib64/hw/vulkan.vrooom.so SP-HAL."
                    .to_string(),
            ),
        }
    }
}

/// Expose `Path` import cleanly for tests.
#[cfg(test)]
pub(crate) fn _check_path_helper(p: &Path) -> bool {
    p.exists()
}

#[cfg(test)]
mod vrooom_guardrail_tests {
    use super::*;

    #[test]
    fn rejects_vrooom_in_android_jnilibs_and_allows_clean_tree() {
        let base = env::temp_dir().join(format!("cargo-ferro-vrooom-guard-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let jni = base.join("samples/Demo/android/jniLibs/arm64-v8a");
        fs::create_dir_all(&jni).unwrap();
        assert_eq!(check_android_apk_vrooom_guardrail(&base).status, CheckStatus::Ok);

        fs::write(jni.join("vulkan.vrooom.so"), b"\x7fELF").unwrap();
        let diag = check_android_apk_vrooom_guardrail(&base);
        assert_eq!(diag.status, CheckStatus::Missing);
        assert!(diag.detail.contains("vulkan.vrooom.so"));

        let _ = fs::remove_dir_all(&base);
    }
}
