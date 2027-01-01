//! Dynamic FerroUI toolchain pins and semantic version comparison.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};

/// Compiled-in default Rust MSRV matching root `Cargo.toml`.
pub const DEFAULT_RUST_MSRV: &str = "1.101";
/// Compiled-in default Rust version pinned for Browser/WASM builds (`scripts/browser/setup.sh`).
pub const DEFAULT_BROWSER_RUST: &str = "1.101.0";
/// Compiled-in default nightly toolchain pinned for threaded WASM builds (`--threads`).
pub const DEFAULT_BROWSER_NIGHTLY: &str = "nightly-2026-12-30";
/// Compiled-in default Emscripten SDK version (`scripts/browser/setup.sh`).
pub const DEFAULT_EMSDK_VERSION: &str = "6.0.10";
/// Compiled-in default `wasm-bindgen-cli` version (`Cargo.toml`).
pub const DEFAULT_WASM_BINDGEN_VERSION: &str = "0.2.129";
/// Compiled-in default Android NDK version (`scripts/android/env.sh`).
pub const DEFAULT_ANDROID_NDK_VERSION: &str = "28.2.13676358";
/// Compiled-in default Android build-tools version (`scripts/android/env.sh`).
pub const DEFAULT_ANDROID_BUILD_TOOLS_VERSION: &str = "36.0.0";
/// Compiled-in default Android platform (`scripts/android/env.sh`).
pub const DEFAULT_ANDROID_PLATFORM: &str = "android-36";
/// Compiled-in default Android minimum native API level (`scripts/android/env.sh`).
pub const DEFAULT_ANDROID_API_LEVEL: u32 = 26;
/// Current workspace FerroUI crate version.
pub const FERROUI_CRATE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Resolved toolchain pins for a FerroUI environment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolchainPins {
    pub rust_msrv: String,
    pub browser_rust: String,
    pub browser_nightly: String,
    pub emsdk: String,
    pub wasm_bindgen: String,
    pub android_ndk: String,
    pub android_build_tools: String,
    pub android_platform: String,
    pub android_api_level: u32,
    pub ferroui_version: String,
    pub source_repo: Option<PathBuf>,
}

impl Default for ToolchainPins {
    fn default() -> Self {
        Self {
            rust_msrv: DEFAULT_RUST_MSRV.to_string(),
            browser_rust: DEFAULT_BROWSER_RUST.to_string(),
            browser_nightly: DEFAULT_BROWSER_NIGHTLY.to_string(),
            emsdk: DEFAULT_EMSDK_VERSION.to_string(),
            wasm_bindgen: DEFAULT_WASM_BINDGEN_VERSION.to_string(),
            android_ndk: DEFAULT_ANDROID_NDK_VERSION.to_string(),
            android_build_tools: DEFAULT_ANDROID_BUILD_TOOLS_VERSION.to_string(),
            android_platform: DEFAULT_ANDROID_PLATFORM.to_string(),
            android_api_level: DEFAULT_ANDROID_API_LEVEL,
            ferroui_version: FERROUI_CRATE_VERSION.to_string(),
            source_repo: None,
        }
    }
}

impl ToolchainPins {
    /// Discover pins from a FerroUI repository root if available, falling back
    /// to compiled-in defaults matching FerroUI `main`.
    pub fn from_ferroui_root(ferroui_root: &Path) -> Self {
        let mut pins = Self::default();
        if !is_ferroui_checkout(ferroui_root) {
            return pins;
        }
        pins.source_repo = Some(ferroui_root.to_path_buf());

        if let Ok(manifest) = fs::read_to_string(ferroui_root.join("Cargo.toml")) {
            if let Some(msrv) = extract_quoted_value(&manifest, "rust-version = ") {
                pins.rust_msrv = msrv;
            }
            if let Some(wb) = extract_quoted_value(&manifest, "wasm-bindgen = ") {
                pins.wasm_bindgen = wb.trim_start_matches('=').to_string();
            }
            if let Some(ver) = extract_workspace_package_version(&manifest) {
                pins.ferroui_version = ver;
            }
        }
        if let Ok(setup_sh) = fs::read_to_string(ferroui_root.join("scripts/browser/setup.sh")) {
            if let Some(v) = extract_quoted_value(&setup_sh, "EMSDK_VERSION=") {
                pins.emsdk = v;
            }
            if let Some(v) = extract_quoted_value(&setup_sh, "RUST_VERSION=") {
                pins.browser_rust = v;
            }
            if let Some(v) = extract_quoted_value(&setup_sh, "RUST_NIGHTLY=") {
                pins.browser_nightly = v;
            }
        }
        if let Ok(android_env) = fs::read_to_string(ferroui_root.join("scripts/android/env.sh")) {
            if let Some(v) = extract_quoted_value(&android_env, "FERROUI_ANDROID_NDK_VERSION=") {
                pins.android_ndk = v;
            }
            if let Some(v) =
                extract_quoted_value(&android_env, "FERROUI_ANDROID_BUILD_TOOLS_VERSION=")
            {
                pins.android_build_tools = v;
            }
            if let Some(v) = extract_quoted_value(&android_env, "FERROUI_ANDROID_PLATFORM=") {
                pins.android_platform = v;
            }
            if let Some(api) = extract_android_api_default(&android_env) {
                pins.android_api_level = api;
            }
        }
        pins
    }

    /// Discover a FerroUI checkout starting from `cwd` (either `cwd` itself, an ancestor,
    /// `./FerroUI`, or an explicit override path).
    pub fn discover(start_dir: &Path, explicit_repo: Option<&Path>) -> Self {
        if let Some(repo) = explicit_repo {
            if is_ferroui_checkout(repo) {
                return Self::from_ferroui_root(repo);
            }
        }
        if let Some(root) = find_ferroui_checkout(start_dir) {
            return Self::from_ferroui_root(&root);
        }
        Self::default()
    }
}

/// Returns `true` when `dir` is the root of a FerroUI git checkout.
pub fn is_ferroui_checkout(dir: &Path) -> bool {
    dir.join("src/FerroUI.Base/Cargo.toml").is_file()
        && dir.join("scripts/browser/setup.sh").is_file()
}

/// Walk `start_dir` and ancestors looking for either a FerroUI repository checkout
/// or a `<dir>/FerroUI` git submodule checkout.
pub fn find_ferroui_checkout(start_dir: &Path) -> Option<PathBuf> {
    for ancestor in start_dir.ancestors() {
        if is_ferroui_checkout(ancestor) {
            return Some(ancestor.to_path_buf());
        }
        let sub = ancestor.join("FerroUI");
        if is_ferroui_checkout(&sub) {
            return Some(sub);
        }
    }
    None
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

fn extract_workspace_package_version(manifest: &str) -> Option<String> {
    let mut in_section = false;
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_section = trimmed == "[workspace.package]";
            continue;
        }
        if in_section {
            if let Some(v) = extract_quoted_value(trimmed, "version = ") {
                return Some(v);
            }
        }
    }
    None
}

fn extract_android_api_default(text: &str) -> Option<u32> {
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(idx) = trimmed.find("FERROUI_ANDROID_API:=") {
            let rest = &trimmed[idx + "FERROUI_ANDROID_API:=".len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(v) = digits.parse::<u32>() {
                return Some(v);
            }
        }
    }
    None
}

/// Parsed semantic version supporting optional prerelease tag (`0.7.0-preview.1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub pre: Option<String>,
}

impl SemVer {
    /// Parse a version string such as `"1.101"`, `"1.101.0"`, `"v0.7.0-preview.1"`,
    /// or a full tool banner like `"rustc 1.101.0 (abcd 2026-12-01)"`.
    pub fn parse_from_text(text: &str) -> Option<Self> {
        for raw in text.split(|c: char| c.is_whitespace() || c == ',' || c == '(' || c == ')') {
            let token = raw.trim_start_matches(['v', 'V', '=']);
            if let Some(v) = Self::parse_exact(token) {
                return Some(v);
            }
        }
        None
    }

    /// Parse a single version token strictly (`major.minor[.patch][-pre][+build]`).
    pub fn parse_exact(token: &str) -> Option<Self> {
        let without_build = token.split('+').next()?;
        let (core, pre) = match without_build.split_once('-') {
            Some((c, p)) if !p.is_empty() => (c, Some(p.to_string())),
            Some(_) => return None,
            None => (without_build, None),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u32>().ok()?;
        let minor = parts.next()?.parse::<u32>().ok()?;
        let patch = match parts.next() {
            Some(p) => p.parse::<u32>().ok()?,
            None => 0,
        };
        if parts.next().is_some() {
            return None;
        }
        Some(Self { major, minor, patch, pre })
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => compare_prerelease(a, b),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl std::fmt::Display for SemVer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(pre) = &self.pre {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let mut ai = a.split('.');
    let mut bi = b.split('.');
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(sa), Some(sb)) => {
                let ord = match (sa.parse::<u64>(), sb.parse::<u64>()) {
                    (Ok(na), Ok(nb)) => na.cmp(&nb),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => sa.cmp(sb),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

/// Compare two version strings using SemVer rules.
pub fn version_satisfies_min(actual: &str, required_min: &str) -> bool {
    match (SemVer::parse_from_text(actual), SemVer::parse_from_text(required_min)) {
        (Some(a), Some(r)) => a >= r,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_ordering_handles_prerelease_and_banners() {
        let v1 = SemVer::parse_from_text("rustc 1.101.0 (abc 2026-12-30)").unwrap();
        let min = SemVer::parse_exact("1.101").unwrap();
        assert!(v1 >= min);
        assert!(SemVer::parse_exact("0.7.0").unwrap() > SemVer::parse_exact("0.7.0-preview.2").unwrap());
        assert!(
            SemVer::parse_exact("0.7.0-preview.10").unwrap()
                > SemVer::parse_exact("0.7.0-preview.2").unwrap()
        );
        assert!(version_satisfies_min("rustc 1.102.0", "1.101"));
        assert!(!version_satisfies_min("rustc 1.89.0", "1.101"));
    }

    #[test]
    fn reads_pins_from_workspace_checkout() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).unwrap();
        let pins = ToolchainPins::from_ferroui_root(repo_root);
        assert_eq!(pins.rust_msrv, DEFAULT_RUST_MSRV);
        assert_eq!(pins.emsdk, DEFAULT_EMSDK_VERSION);
        assert_eq!(pins.android_ndk, DEFAULT_ANDROID_NDK_VERSION);
        assert_eq!(pins.android_api_level, DEFAULT_ANDROID_API_LEVEL);
        assert!(pins.source_repo.is_some());
    }
}
