//! Workspace and FerroUI repository discovery helpers.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::json;

/// Discovered layout of the active Cargo workspace and FerroUI checkout.
#[derive(Debug, Clone)]
pub struct WorkspaceInfo {
    pub workspace_root: PathBuf,
    pub target_directory: PathBuf,
    /// Path to the FerroUI repository (either `workspace_root` itself or `<workspace_root>/FerroUI`).
    pub ferroui_root: Option<PathBuf>,
    /// True when the active workspace is the FerroUI repository itself.
    pub is_ferroui_repo: bool,
    /// Names of workspace member packages discovered via `cargo metadata --no-deps`.
    pub member_packages: Vec<String>,
}

/// Pinned versions read from FerroUI's `Cargo.toml` and `scripts/browser/setup.sh`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FerroPins {
    pub rust_msrv: Option<String>,
    pub browser_rust: Option<String>,
    pub emsdk: Option<String>,
    pub wasm_bindgen: Option<String>,
}

impl WorkspaceInfo {
    /// Discover workspace root, target directory, member packages, and FerroUI checkout.
    pub fn discover(start_dir: &Path) -> Result<Self, String> {
        let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
        let output = Command::new(&cargo)
            .args(["metadata", "--no-deps", "--format-version", "1"])
            .current_dir(start_dir)
            .output()
            .map_err(|e| format!("failed to run `{cargo} metadata`: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("`{cargo} metadata` failed: {}", stderr.trim()));
        }
        let text = String::from_utf8(output.stdout)
            .map_err(|e| format!("`cargo metadata` returned invalid UTF-8: {e}"))?;
        parse_metadata_json(&text)
    }

    /// Return user application crates eligible for split-incremental compilation.
    ///
    /// In downstream app workspaces (where FerroUI is a submodule or crates.io dependency),
    /// all workspace member crates are app crates and benefit from `incremental=true` while
    /// FerroUI and registry crates stay `incremental=false` (100% sccache-cacheable).
    ///
    /// Inside the FerroUI repository itself, enabling incremental on all 160+ framework crates
    /// would defeat sccache; callers can opt specific crates in via `--incremental-pkg`.
    pub fn default_incremental_packages(&self) -> Vec<String> {
        if self.is_ferroui_repo {
            return Vec::new();
        }
        self.member_packages.clone()
    }

    /// Locate the pinned versions from FerroUI's `Cargo.toml` and `scripts/browser/setup.sh`.
    pub fn read_pins(&self) -> FerroPins {
        let Some(ferroui) = &self.ferroui_root else {
            return FerroPins::default();
        };
        read_pins_from_dir(ferroui)
    }
}

pub fn parse_metadata_json(metadata_json: &str) -> Result<WorkspaceInfo, String> {
    let root = json::parse(metadata_json)?;
    let workspace_root = root
        .get("workspace_root")
        .and_then(|v| v.as_str())
        .map(PathBuf::from)
        .ok_or_else(|| "cargo metadata missing `workspace_root`".to_string())?;
    let target_directory = env::var_os("CARGO_TARGET_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| root.get("target_directory").and_then(|v| v.as_str()).map(PathBuf::from))
        .unwrap_or_else(|| workspace_root.join("target"));

    let mut member_packages = Vec::new();
    if let Some(packages) = root.get("packages").and_then(|v| v.as_array()) {
        for pkg in packages {
            if let Some(name) = pkg.get("name").and_then(|v| v.as_str()) {
                member_packages.push(name.to_string());
            }
        }
    }
    member_packages.sort();
    member_packages.dedup();

    let (ferroui_root, is_ferroui_repo) = detect_ferroui_root(&workspace_root);
    Ok(WorkspaceInfo { workspace_root, target_directory, ferroui_root, is_ferroui_repo, member_packages })
}

pub fn detect_ferroui_root(workspace_root: &Path) -> (Option<PathBuf>, bool) {
    if is_ferroui_checkout(workspace_root) {
        return (Some(workspace_root.to_path_buf()), true);
    }
    let submodule = workspace_root.join("FerroUI");
    if is_ferroui_checkout(&submodule) {
        return (Some(submodule), false);
    }
    if let Ok(explicit) = env::var("FERROUI_ROOT") {
        let path = PathBuf::from(explicit);
        if is_ferroui_checkout(&path) {
            return (Some(path), false);
        }
    }
    (None, false)
}

fn is_ferroui_checkout(dir: &Path) -> bool {
    dir.join("src/FerroUI.Base/Cargo.toml").is_file() && dir.join("scripts/build-browser.sh").is_file()
}

pub fn read_pins_from_dir(ferroui_root: &Path) -> FerroPins {
    let mut pins = FerroPins::default();
    if let Ok(manifest) = fs::read_to_string(ferroui_root.join("Cargo.toml")) {
        pins.rust_msrv = extract_quoted_value(&manifest, "rust-version = ");
        pins.wasm_bindgen = extract_quoted_value(&manifest, "wasm-bindgen = ")
            .map(|v| v.trim_start_matches('=').to_string());
    }
    if let Ok(setup_sh) = fs::read_to_string(ferroui_root.join("scripts/browser/setup.sh")) {
        pins.emsdk = extract_quoted_value(&setup_sh, "EMSDK_VERSION=");
        pins.browser_rust = extract_quoted_value(&setup_sh, "RUST_VERSION=");
    }
    pins
}

fn extract_quoted_value(text: &str, prefix: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            if let Some(stripped) = rest.strip_prefix('"') {
                if let Some(end) = stripped.find('"') {
                    return Some(stripped[..end].to_string());
                }
            }
        }
    }
    None
}

/// Default user-global directory for cached browser toolchain (`emsdk`, `wasm-bindgen`, `env.sh`).
pub fn default_browser_tools_dir() -> PathBuf {
    if let Ok(explicit) = env::var("FERROUI_BROWSER_TOOLS") {
        if !explicit.is_empty() {
            return PathBuf::from(explicit);
        }
    }
    if cfg!(target_os = "macos") {
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home).join("Library/Caches/ferroui/browser-tools");
        }
    } else if cfg!(windows) {
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("ferroui").join("browser-tools");
        }
    } else {
        if let Ok(xdg) = env::var("XDG_CACHE_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("ferroui/browser-tools");
            }
        }
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home).join(".cache/ferroui/browser-tools");
        }
    }
    PathBuf::from(".tools")
}

/// Search common locations for an existing browser tools directory containing `env.sh`.
pub fn locate_browser_tools_dir(explicit: Option<&Path>, ferroui_root: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = explicit {
        return Some(dir.to_path_buf());
    }
    let global = default_browser_tools_dir();
    if global.join("env.sh").is_file() {
        return Some(global);
    }
    if let Some(home) = env::var_os("HOME") {
        let ci_style = PathBuf::from(home).join("browser-tools");
        if ci_style.join("env.sh").is_file() {
            return Some(ci_style);
        }
    }
    if let Some(ferroui) = ferroui_root {
        let repo_local = ferroui.join(".tools");
        if repo_local.join("env.sh").is_file() {
            return Some(repo_local);
        }
    }
    None
}

/// Find an executable on `PATH`.
pub fn find_on_path(program: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(program);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat"] {
                let with_ext = dir.join(format!("{program}.{ext}"));
                if with_ext.is_file() {
                    return Some(with_ext);
                }
            }
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}
