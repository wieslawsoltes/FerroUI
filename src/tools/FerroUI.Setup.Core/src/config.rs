//! Cross-platform global user configuration store (`config.toml`).
//!
//! Features:
//! - OS-native XDG / Application Support / `%APPDATA%` location, overridable via `FERROUI_CONFIG_DIR`.
//! - `schema_version = 1` validation.
//! - Atomic replacement via temp file in the same directory + `rename`.
//! - Preserves unknown keys, custom sections, and comments across round-trips.
//! - Strictly rejects plaintext secret values (private key PEM blocks, raw password keys).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Supported configuration schema version.
pub const CONFIG_SCHEMA_VERSION: u32 = 1;

/// Author metadata hydrated into `ferroui init`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorConfig {
    pub name: String,
    pub email: String,
    pub organization: String,
}

/// Project scaffolding defaults hydrated into `ferroui init`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefaultsConfig {
    pub bundle_id_prefix: String,
    pub template: String,
    pub theme: String,
    pub renderer: String,
    pub targets: Vec<String>,
    /// `"crates"` or `"submodule"`.
    pub dependency_mode: String,
    /// `"none"` or `"sccache"`.
    pub compiler_cache: String,
}

impl Default for DefaultsConfig {
    fn default() -> Self {
        Self {
            bundle_id_prefix: "com.example".to_string(),
            template: "rsx".to_string(),
            theme: "fluent".to_string(),
            renderer: "progpu".to_string(),
            targets: vec!["desktop".to_string()],
            dependency_mode: "crates".to_string(),
            compiler_cache: "none".to_string(),
        }
    }
}

/// Custom toolchain directory overrides.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolchainsConfig {
    pub android_sdk: String,
    pub android_ndk: String,
    pub emsdk: String,
    pub ferroui_repo_path: String,
}

/// Optional cross-compilation tooling preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossConfig {
    pub docker_enabled: bool,
    /// `"docker"`, `"zig"`, or `"cross"`.
    pub preferred_backend: String,
}

impl Default for CrossConfig {
    fn default() -> Self {
        Self {
            docker_enabled: false,
            preferred_backend: "zig".to_string(),
        }
    }
}

/// Code-signing profile references (ONLY identifiers, profile names, or env var names —
/// NEVER plaintext private keys or passwords).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SigningConfig {
    pub macos_identity: String,
    pub macos_team_id: String,
    pub macos_notary_profile: String,
    pub windows_cert_thumbprint: String,
    pub windows_signing_provider: String,
    pub linux_gpg_key_id: String,
    pub android_keystore_path: String,
    pub android_key_alias: String,
    pub android_password_env: String,
    pub apple_provisioning_dir: String,
}

/// CLI behavior settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliConfig {
    /// `"stable"` or `"nightly"`.
    pub update_channel: String,
    pub check_updates_on_run: bool,
    /// Strictly disabled by default.
    pub telemetry: bool,
}

impl Default for CliConfig {
    fn default() -> Self {
        Self {
            update_channel: "stable".to_string(),
            check_updates_on_run: false,
            telemetry: false,
        }
    }
}

/// Complete FerroUI global CLI configuration (`config.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalConfig {
    pub schema_version: u32,
    pub author: AuthorConfig,
    pub defaults: DefaultsConfig,
    pub toolchains: ToolchainsConfig,
    pub cross: CrossConfig,
    pub signing: SigningConfig,
    pub cli: CliConfig,
    /// Unknown `(section, key) -> raw TOML value` pairs preserved across edits.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, String>,
}

impl Default for GlobalConfig {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            author: AuthorConfig::default(),
            defaults: DefaultsConfig::default(),
            toolchains: ToolchainsConfig::default(),
            cross: CrossConfig::default(),
            signing: SigningConfig::default(),
            cli: CliConfig::default(),
            extra: BTreeMap::new(),
        }
    }
}

/// Resolve the directory holding `config.toml` following OS-native conventions.
pub fn config_dir() -> PathBuf {
    if let Ok(override_dir) = env::var("FERROUI_CONFIG_DIR") {
        if !override_dir.trim().is_empty() {
            return PathBuf::from(override_dir);
        }
    }
    config_dir_for_os(
        env::consts::OS,
        env::var("XDG_CONFIG_HOME").ok().as_deref(),
        env::var("HOME").ok().as_deref(),
        env::var("APPDATA").ok().as_deref(),
    )
}

/// Deterministic OS-specific config directory helper (mockable for unit tests).
pub fn config_dir_for_os(
    os: &str,
    xdg_config_home: Option<&str>,
    home: Option<&str>,
    appdata: Option<&str>,
) -> PathBuf {
    match os {
        "macos" => {
            if let Some(h) = home.filter(|s| !s.is_empty()) {
                return PathBuf::from(h).join("Library/Application Support/ferroui");
            }
            PathBuf::from(".ferroui")
        }
        "windows" => {
            if let Some(app) = appdata.filter(|s| !s.is_empty()) {
                return PathBuf::from(app).join("ferroui");
            }
            if let Some(h) = home.filter(|s| !s.is_empty()) {
                return PathBuf::from(h).join("AppData/Roaming/ferroui");
            }
            PathBuf::from(".ferroui")
        }
        _ => {
            if let Some(xdg) = xdg_config_home.filter(|s| !s.is_empty()) {
                return PathBuf::from(xdg).join("ferroui");
            }
            if let Some(h) = home.filter(|s| !s.is_empty()) {
                return PathBuf::from(h).join(".config/ferroui");
            }
            PathBuf::from(".ferroui")
        }
    }
}

/// Full path to `config.toml`.
pub fn config_file_path() -> PathBuf {
    config_dir().join("config.toml")
}

/// Rejects storing private keys or raw secret passwords inside `config.toml`.
pub fn validate_no_plaintext_secret(key: &str, value: &str) -> Result<(), String> {
    let lower_key = key.to_ascii_lowercase();
    let forbidden_key = (lower_key.contains("password")
        || lower_key.contains("passphrase")
        || lower_key.contains("secret")
        || lower_key.contains("private_key")
        || lower_key.contains("token"))
        && !lower_key.ends_with("_env")
        && !lower_key.ends_with("_profile")
        && !lower_key.ends_with("_keychain");
    if forbidden_key {
        return Err(format!(
            "refusing to store plaintext secret under `{key}` in config.toml; \
             store an OS keychain profile name or `*_env` environment variable name instead"
        ));
    }
    if value.contains("-----BEGIN ") && value.contains("PRIVATE KEY-----") {
        return Err(
            "refusing to store private key material in config.toml; use OS keychain or environment variables"
                .to_string(),
        );
    }
    Ok(())
}

impl GlobalConfig {
    /// Load configuration from `path`, returning defaults when the file does not exist.
    pub fn load_from(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        Self::from_toml_str(&text)
    }

    /// Load configuration from the default OS path.
    pub fn load_default() -> Result<Self, String> {
        Self::load_from(&config_file_path())
    }

    /// Parse `config.toml` preserving unknown keys.
    pub fn from_toml_str(text: &str) -> Result<Self, String> {
        let mut cfg = Self::default();
        let mut section = String::new();
        for (idx, raw_line) in text.lines().enumerate() {
            let line = strip_inline_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].trim().to_string();
                continue;
            }
            let Some((raw_k, raw_v)) = line.split_once('=') else {
                return Err(format!("invalid TOML syntax on line {}: `{raw_line}`", idx + 1));
            };
            let key = raw_k.trim();
            let val = raw_v.trim();
            let full_key = if section.is_empty() {
                key.to_string()
            } else {
                format!("{section}.{key}")
            };

            if full_key == "schema_version" {
                let version = val
                    .parse::<u32>()
                    .map_err(|_| format!("invalid schema_version `{val}`"))?;
                if version == 0 || version > CONFIG_SCHEMA_VERSION {
                    return Err(format!(
                        "unsupported config schema_version {version} (max supported: {CONFIG_SCHEMA_VERSION})"
                    ));
                }
                cfg.schema_version = version;
                continue;
            }

            if !cfg.apply_known_toml_entry(&full_key, val)? {
                cfg.extra.insert(full_key, val.to_string());
            }
        }
        Ok(cfg)
    }

    /// Save atomically to `path`, preserving existing comments and unknown keys.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        self.validate_secrets()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
        }
        let existing = fs::read_to_string(path).ok();
        let rendered = self.to_toml_string_preserving(existing.as_deref());
        atomic_write(path, rendered.as_bytes())
    }

    /// Save atomically to the default OS path.
    pub fn save_default(&self) -> Result<(), String> {
        self.save_to(&config_file_path())
    }

    /// Verify no known or extra field contains plaintext secret material.
    pub fn validate_secrets(&self) -> Result<(), String> {
        for (k, v) in self.list_entries() {
            validate_no_plaintext_secret(&k, &v)?;
        }
        for (k, v) in &self.extra {
            validate_no_plaintext_secret(k, v)?;
        }
        Ok(())
    }

    /// Look up a dotted key (e.g. `defaults.theme`, `author.name`, `cli.update_channel`).
    pub fn get_key(&self, key: &str) -> Option<String> {
        match key {
            "schema_version" => Some(self.schema_version.to_string()),
            "author.name" => Some(self.author.name.clone()),
            "author.email" => Some(self.author.email.clone()),
            "author.organization" => Some(self.author.organization.clone()),
            "defaults.bundle_id_prefix" => Some(self.defaults.bundle_id_prefix.clone()),
            "defaults.template" => Some(self.defaults.template.clone()),
            "defaults.theme" => Some(self.defaults.theme.clone()),
            "defaults.renderer" => Some(self.defaults.renderer.clone()),
            "defaults.targets" => Some(self.defaults.targets.join(",")),
            "defaults.dependency_mode" => Some(self.defaults.dependency_mode.clone()),
            "defaults.compiler_cache" => Some(self.defaults.compiler_cache.clone()),
            "toolchains.android_sdk" => Some(self.toolchains.android_sdk.clone()),
            "toolchains.android_ndk" => Some(self.toolchains.android_ndk.clone()),
            "toolchains.emsdk" => Some(self.toolchains.emsdk.clone()),
            "toolchains.ferroui_repo_path" => Some(self.toolchains.ferroui_repo_path.clone()),
            "cross.docker_enabled" => Some(self.cross.docker_enabled.to_string()),
            "cross.preferred_backend" => Some(self.cross.preferred_backend.clone()),
            "signing.macos_identity" => Some(self.signing.macos_identity.clone()),
            "signing.macos_team_id" => Some(self.signing.macos_team_id.clone()),
            "signing.macos_notary_profile" => Some(self.signing.macos_notary_profile.clone()),
            "signing.windows_cert_thumbprint" => Some(self.signing.windows_cert_thumbprint.clone()),
            "signing.windows_signing_provider" => {
                Some(self.signing.windows_signing_provider.clone())
            }
            "signing.linux_gpg_key_id" => Some(self.signing.linux_gpg_key_id.clone()),
            "signing.android_keystore_path" => Some(self.signing.android_keystore_path.clone()),
            "signing.android_key_alias" => Some(self.signing.android_key_alias.clone()),
            "signing.android_password_env" => Some(self.signing.android_password_env.clone()),
            "signing.apple_provisioning_dir" => Some(self.signing.apple_provisioning_dir.clone()),
            "cli.update_channel" => Some(self.cli.update_channel.clone()),
            "cli.check_updates_on_run" => Some(self.cli.check_updates_on_run.to_string()),
            "cli.telemetry" => Some(self.cli.telemetry.to_string()),
            other => self.extra.get(other).map(|raw| unquote_toml_str(raw)),
        }
    }

    /// Set a dotted key from a plain user string value (validated).
    pub fn set_key(&mut self, key: &str, value: &str) -> Result<(), String> {
        validate_no_plaintext_secret(key, value)?;
        match key {
            "author.name" => self.author.name = value.to_string(),
            "author.email" => self.author.email = value.to_string(),
            "author.organization" => self.author.organization = value.to_string(),
            "defaults.bundle_id_prefix" => self.defaults.bundle_id_prefix = value.to_string(),
            "defaults.template" => self.defaults.template = value.to_string(),
            "defaults.theme" => self.defaults.theme = value.to_string(),
            "defaults.renderer" => self.defaults.renderer = value.to_string(),
            "defaults.targets" => {
                self.defaults.targets = value
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "defaults.dependency_mode" => {
                if !matches!(value, "crates" | "submodule") {
                    return Err(format!(
                        "invalid defaults.dependency_mode `{value}` (expected `crates` or `submodule`)"
                    ));
                }
                self.defaults.dependency_mode = value.to_string();
            }
            "defaults.compiler_cache" => {
                if !matches!(value, "none" | "sccache") {
                    return Err(format!(
                        "invalid defaults.compiler_cache `{value}` (expected `none` or `sccache`)"
                    ));
                }
                self.defaults.compiler_cache = value.to_string();
            }
            "toolchains.android_sdk" => self.toolchains.android_sdk = value.to_string(),
            "toolchains.android_ndk" => self.toolchains.android_ndk = value.to_string(),
            "toolchains.emsdk" => self.toolchains.emsdk = value.to_string(),
            "toolchains.ferroui_repo_path" => self.toolchains.ferroui_repo_path = value.to_string(),
            "cross.docker_enabled" => self.cross.docker_enabled = parse_bool_strict(value)?,
            "cross.preferred_backend" => {
                if !matches!(value, "docker" | "zig" | "cross") {
                    return Err(format!(
                        "invalid cross.preferred_backend `{value}` (expected `docker`, `zig`, or `cross`)"
                    ));
                }
                self.cross.preferred_backend = value.to_string();
            }
            "signing.macos_identity" => self.signing.macos_identity = value.to_string(),
            "signing.macos_team_id" => self.signing.macos_team_id = value.to_string(),
            "signing.macos_notary_profile" => self.signing.macos_notary_profile = value.to_string(),
            "signing.windows_cert_thumbprint" => {
                self.signing.windows_cert_thumbprint = value.to_string();
            }
            "signing.windows_signing_provider" => {
                self.signing.windows_signing_provider = value.to_string();
            }
            "signing.linux_gpg_key_id" => self.signing.linux_gpg_key_id = value.to_string(),
            "signing.android_keystore_path" => {
                self.signing.android_keystore_path = value.to_string();
            }
            "signing.android_key_alias" => self.signing.android_key_alias = value.to_string(),
            "signing.android_password_env" => self.signing.android_password_env = value.to_string(),
            "signing.apple_provisioning_dir" => {
                self.signing.apple_provisioning_dir = value.to_string();
            }
            "cli.update_channel" => {
                if !matches!(value, "stable" | "nightly") {
                    return Err(format!(
                        "invalid cli.update_channel `{value}` (expected `stable` or `nightly`)"
                    ));
                }
                self.cli.update_channel = value.to_string();
            }
            "cli.check_updates_on_run" => {
                self.cli.check_updates_on_run = parse_bool_strict(value)?;
            }
            "cli.telemetry" => self.cli.telemetry = parse_bool_strict(value)?,
            "schema_version" => {
                return Err("`schema_version` is managed automatically and cannot be edited".into());
            }
            other => {
                if !other.contains('.') {
                    return Err(format!(
                        "unknown config key `{other}` (use dotted `section.key` form)"
                    ));
                }
                self.extra.insert(other.to_string(), format_toml_str(value));
            }
        }
        Ok(())
    }

    /// Return all known and unknown keys in sorted order.
    pub fn list_entries(&self) -> Vec<(String, String)> {
        let mut out = vec![
            ("schema_version".into(), self.schema_version.to_string()),
            ("author.name".into(), self.author.name.clone()),
            ("author.email".into(), self.author.email.clone()),
            ("author.organization".into(), self.author.organization.clone()),
            ("defaults.bundle_id_prefix".into(), self.defaults.bundle_id_prefix.clone()),
            ("defaults.template".into(), self.defaults.template.clone()),
            ("defaults.theme".into(), self.defaults.theme.clone()),
            ("defaults.renderer".into(), self.defaults.renderer.clone()),
            ("defaults.targets".into(), self.defaults.targets.join(",")),
            ("defaults.dependency_mode".into(), self.defaults.dependency_mode.clone()),
            ("defaults.compiler_cache".into(), self.defaults.compiler_cache.clone()),
            ("toolchains.android_sdk".into(), self.toolchains.android_sdk.clone()),
            ("toolchains.android_ndk".into(), self.toolchains.android_ndk.clone()),
            ("toolchains.emsdk".into(), self.toolchains.emsdk.clone()),
            ("toolchains.ferroui_repo_path".into(), self.toolchains.ferroui_repo_path.clone()),
            ("cross.docker_enabled".into(), self.cross.docker_enabled.to_string()),
            ("cross.preferred_backend".into(), self.cross.preferred_backend.clone()),
            ("signing.macos_identity".into(), self.signing.macos_identity.clone()),
            ("signing.macos_team_id".into(), self.signing.macos_team_id.clone()),
            ("signing.macos_notary_profile".into(), self.signing.macos_notary_profile.clone()),
            ("signing.windows_cert_thumbprint".into(), self.signing.windows_cert_thumbprint.clone()),
            ("signing.windows_signing_provider".into(), self.signing.windows_signing_provider.clone()),
            ("signing.linux_gpg_key_id".into(), self.signing.linux_gpg_key_id.clone()),
            ("signing.android_keystore_path".into(), self.signing.android_keystore_path.clone()),
            ("signing.android_key_alias".into(), self.signing.android_key_alias.clone()),
            ("signing.android_password_env".into(), self.signing.android_password_env.clone()),
            ("signing.apple_provisioning_dir".into(), self.signing.apple_provisioning_dir.clone()),
            ("cli.update_channel".into(), self.cli.update_channel.clone()),
            ("cli.check_updates_on_run".into(), self.cli.check_updates_on_run.to_string()),
            ("cli.telemetry".into(), self.cli.telemetry.to_string()),
        ];
        for (k, v) in &self.extra {
            out.push((k.clone(), unquote_toml_str(v)));
        }
        out
    }

    fn apply_known_toml_entry(&mut self, full_key: &str, raw_val: &str) -> Result<bool, String> {
        match full_key {
            "author.name" => self.author.name = parse_toml_string(raw_val)?,
            "author.email" => self.author.email = parse_toml_string(raw_val)?,
            "author.organization" => self.author.organization = parse_toml_string(raw_val)?,
            "defaults.bundle_id_prefix" => {
                self.defaults.bundle_id_prefix = parse_toml_string(raw_val)?;
            }
            "defaults.template" => self.defaults.template = parse_toml_string(raw_val)?,
            "defaults.theme" => self.defaults.theme = parse_toml_string(raw_val)?,
            "defaults.renderer" => self.defaults.renderer = parse_toml_string(raw_val)?,
            "defaults.targets" => self.defaults.targets = parse_toml_string_array(raw_val)?,
            "defaults.dependency_mode" => {
                self.defaults.dependency_mode = parse_toml_string(raw_val)?;
            }
            "defaults.compiler_cache" => {
                self.defaults.compiler_cache = parse_toml_string(raw_val)?;
            }
            "toolchains.android_sdk" => self.toolchains.android_sdk = parse_toml_string(raw_val)?,
            "toolchains.android_ndk" => self.toolchains.android_ndk = parse_toml_string(raw_val)?,
            "toolchains.emsdk" => self.toolchains.emsdk = parse_toml_string(raw_val)?,
            "toolchains.ferroui_repo_path" => {
                self.toolchains.ferroui_repo_path = parse_toml_string(raw_val)?;
            }
            "cross.docker_enabled" => self.cross.docker_enabled = parse_bool_strict(raw_val)?,
            "cross.preferred_backend" => {
                self.cross.preferred_backend = parse_toml_string(raw_val)?;
            }
            "signing.macos_identity" => self.signing.macos_identity = parse_toml_string(raw_val)?,
            "signing.macos_team_id" => self.signing.macos_team_id = parse_toml_string(raw_val)?,
            "signing.macos_notary_profile" => {
                self.signing.macos_notary_profile = parse_toml_string(raw_val)?;
            }
            "signing.windows_cert_thumbprint" => {
                self.signing.windows_cert_thumbprint = parse_toml_string(raw_val)?;
            }
            "signing.windows_signing_provider" => {
                self.signing.windows_signing_provider = parse_toml_string(raw_val)?;
            }
            "signing.linux_gpg_key_id" => {
                self.signing.linux_gpg_key_id = parse_toml_string(raw_val)?;
            }
            "signing.android_keystore_path" => {
                self.signing.android_keystore_path = parse_toml_string(raw_val)?;
            }
            "signing.android_key_alias" => {
                self.signing.android_key_alias = parse_toml_string(raw_val)?;
            }
            "signing.android_password_env" => {
                self.signing.android_password_env = parse_toml_string(raw_val)?;
            }
            "signing.apple_provisioning_dir" => {
                self.signing.apple_provisioning_dir = parse_toml_string(raw_val)?;
            }
            "cli.update_channel" => self.cli.update_channel = parse_toml_string(raw_val)?,
            "cli.check_updates_on_run" => {
                self.cli.check_updates_on_run = parse_bool_strict(raw_val)?;
            }
            "cli.telemetry" => self.cli.telemetry = parse_bool_strict(raw_val)?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn known_toml_map(&self) -> BTreeMap<String, String> {
        let mut m = BTreeMap::new();
        m.insert("schema_version".into(), self.schema_version.to_string());
        m.insert("author.name".into(), format_toml_str(&self.author.name));
        m.insert("author.email".into(), format_toml_str(&self.author.email));
        m.insert("author.organization".into(), format_toml_str(&self.author.organization));
        m.insert(
            "defaults.bundle_id_prefix".into(),
            format_toml_str(&self.defaults.bundle_id_prefix),
        );
        m.insert("defaults.template".into(), format_toml_str(&self.defaults.template));
        m.insert("defaults.theme".into(), format_toml_str(&self.defaults.theme));
        m.insert("defaults.renderer".into(), format_toml_str(&self.defaults.renderer));
        m.insert("defaults.targets".into(), format_toml_str_array(&self.defaults.targets));
        m.insert(
            "defaults.dependency_mode".into(),
            format_toml_str(&self.defaults.dependency_mode),
        );
        m.insert(
            "defaults.compiler_cache".into(),
            format_toml_str(&self.defaults.compiler_cache),
        );
        m.insert("toolchains.android_sdk".into(), format_toml_str(&self.toolchains.android_sdk));
        m.insert("toolchains.android_ndk".into(), format_toml_str(&self.toolchains.android_ndk));
        m.insert("toolchains.emsdk".into(), format_toml_str(&self.toolchains.emsdk));
        m.insert(
            "toolchains.ferroui_repo_path".into(),
            format_toml_str(&self.toolchains.ferroui_repo_path),
        );
        m.insert("cross.docker_enabled".into(), self.cross.docker_enabled.to_string());
        m.insert(
            "cross.preferred_backend".into(),
            format_toml_str(&self.cross.preferred_backend),
        );
        m.insert("signing.macos_identity".into(), format_toml_str(&self.signing.macos_identity));
        m.insert("signing.macos_team_id".into(), format_toml_str(&self.signing.macos_team_id));
        m.insert(
            "signing.macos_notary_profile".into(),
            format_toml_str(&self.signing.macos_notary_profile),
        );
        m.insert(
            "signing.windows_cert_thumbprint".into(),
            format_toml_str(&self.signing.windows_cert_thumbprint),
        );
        m.insert(
            "signing.windows_signing_provider".into(),
            format_toml_str(&self.signing.windows_signing_provider),
        );
        m.insert("signing.linux_gpg_key_id".into(), format_toml_str(&self.signing.linux_gpg_key_id));
        m.insert(
            "signing.android_keystore_path".into(),
            format_toml_str(&self.signing.android_keystore_path),
        );
        m.insert(
            "signing.android_key_alias".into(),
            format_toml_str(&self.signing.android_key_alias),
        );
        m.insert(
            "signing.android_password_env".into(),
            format_toml_str(&self.signing.android_password_env),
        );
        m.insert(
            "signing.apple_provisioning_dir".into(),
            format_toml_str(&self.signing.apple_provisioning_dir),
        );
        m.insert("cli.update_channel".into(), format_toml_str(&self.cli.update_channel));
        m.insert("cli.check_updates_on_run".into(), self.cli.check_updates_on_run.to_string());
        m.insert("cli.telemetry".into(), self.cli.telemetry.to_string());
        for (k, v) in &self.extra {
            m.insert(k.clone(), v.clone());
        }
        m
    }

    /// Render to TOML, preserving comments and unknown keys when an existing file is provided.
    pub fn to_toml_string_preserving(&self, existing: Option<&str>) -> String {
        if existing.is_none() {
            return self.to_fresh_toml();
        }
        let existing_text = existing.unwrap();
        let desired = self.known_toml_map();
        let mut written = std::collections::BTreeSet::new();
        let mut out_lines = Vec::new();
        let mut section = String::new();

        for raw_line in existing_text.lines() {
            let trimmed = strip_inline_comment(raw_line).trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                // Flush any newly added keys belonging to the section we are leaving.
                append_missing_for_section(&section, &desired, &mut written, &mut out_lines);
                section = trimmed[1..trimmed.len() - 1].trim().to_string();
                out_lines.push(raw_line.to_string());
                continue;
            }
            if let Some((raw_k, _)) = trimmed.split_once('=') {
                let key = raw_k.trim();
                let full_key = if section.is_empty() {
                    key.to_string()
                } else {
                    format!("{section}.{key}")
                };
                if let Some(new_val) = desired.get(&full_key) {
                    let comment_suffix = extract_inline_comment(raw_line);
                    if comment_suffix.is_empty() {
                        out_lines.push(format!("{key} = {new_val}"));
                    } else {
                        out_lines.push(format!("{key} = {new_val} {comment_suffix}"));
                    }
                    written.insert(full_key);
                    continue;
                }
            }
            out_lines.push(raw_line.to_string());
        }
        append_missing_for_section(&section, &desired, &mut written, &mut out_lines);

        // Append any missing sections at the end in deterministic order.
        let mut remaining_by_section: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        for (full_key, val) in &desired {
            if written.contains(full_key) {
                continue;
            }
            match full_key.split_once('.') {
                Some((sec, k)) => remaining_by_section
                    .entry(sec.to_string())
                    .or_default()
                    .push((k.to_string(), val.clone())),
                None => remaining_by_section
                    .entry(String::new())
                    .or_default()
                    .push((full_key.clone(), val.clone())),
            }
        }
        for (sec, entries) in remaining_by_section {
            if !sec.is_empty() {
                if !out_lines.is_empty() && !out_lines.last().unwrap().is_empty() {
                    out_lines.push(String::new());
                }
                out_lines.push(format!("[{sec}]"));
            }
            for (k, v) in entries {
                out_lines.push(format!("{k} = {v}"));
            }
        }

        let mut s = out_lines.join("\n");
        if !s.ends_with('\n') {
            s.push('\n');
        }
        s
    }

    fn to_fresh_toml(&self) -> String {
        let mut s = String::new();
        s.push_str("# FerroUI CLI global configuration\n");
        s.push_str("# Managed by `ferroui setup` and `ferroui config`. Never store plaintext secrets here.\n");
        s.push_str(&format!("schema_version = {}\n\n", self.schema_version));

        s.push_str("[author]\n");
        s.push_str(&format!("name = {}\n", format_toml_str(&self.author.name)));
        s.push_str(&format!("email = {}\n", format_toml_str(&self.author.email)));
        s.push_str(&format!("organization = {}\n\n", format_toml_str(&self.author.organization)));

        s.push_str("[defaults]\n");
        s.push_str(&format!(
            "bundle_id_prefix = {}\n",
            format_toml_str(&self.defaults.bundle_id_prefix)
        ));
        s.push_str(&format!("template = {}\n", format_toml_str(&self.defaults.template)));
        s.push_str(&format!("theme = {}\n", format_toml_str(&self.defaults.theme)));
        s.push_str(&format!("renderer = {}\n", format_toml_str(&self.defaults.renderer)));
        s.push_str(&format!("targets = {}\n", format_toml_str_array(&self.defaults.targets)));
        s.push_str(&format!(
            "dependency_mode = {}\n",
            format_toml_str(&self.defaults.dependency_mode)
        ));
        s.push_str(&format!(
            "compiler_cache = {}\n\n",
            format_toml_str(&self.defaults.compiler_cache)
        ));

        s.push_str("[toolchains]\n");
        s.push_str(&format!("android_sdk = {}\n", format_toml_str(&self.toolchains.android_sdk)));
        s.push_str(&format!("android_ndk = {}\n", format_toml_str(&self.toolchains.android_ndk)));
        s.push_str(&format!("emsdk = {}\n", format_toml_str(&self.toolchains.emsdk)));
        s.push_str(&format!(
            "ferroui_repo_path = {}\n\n",
            format_toml_str(&self.toolchains.ferroui_repo_path)
        ));

        s.push_str("[cross]\n");
        s.push_str(&format!("docker_enabled = {}\n", self.cross.docker_enabled));
        s.push_str(&format!(
            "preferred_backend = {}\n\n",
            format_toml_str(&self.cross.preferred_backend)
        ));

        s.push_str("[signing]\n");
        s.push_str(&format!("macos_identity = {}\n", format_toml_str(&self.signing.macos_identity)));
        s.push_str(&format!("macos_team_id = {}\n", format_toml_str(&self.signing.macos_team_id)));
        s.push_str(&format!(
            "macos_notary_profile = {}\n",
            format_toml_str(&self.signing.macos_notary_profile)
        ));
        s.push_str(&format!(
            "windows_cert_thumbprint = {}\n",
            format_toml_str(&self.signing.windows_cert_thumbprint)
        ));
        s.push_str(&format!(
            "windows_signing_provider = {}\n",
            format_toml_str(&self.signing.windows_signing_provider)
        ));
        s.push_str(&format!(
            "linux_gpg_key_id = {}\n",
            format_toml_str(&self.signing.linux_gpg_key_id)
        ));
        s.push_str(&format!(
            "android_keystore_path = {}\n",
            format_toml_str(&self.signing.android_keystore_path)
        ));
        s.push_str(&format!(
            "android_key_alias = {}\n",
            format_toml_str(&self.signing.android_key_alias)
        ));
        s.push_str(&format!(
            "android_password_env = {}\n",
            format_toml_str(&self.signing.android_password_env)
        ));
        s.push_str(&format!(
            "apple_provisioning_dir = {}\n\n",
            format_toml_str(&self.signing.apple_provisioning_dir)
        ));

        s.push_str("[cli]\n");
        s.push_str(&format!("update_channel = {}\n", format_toml_str(&self.cli.update_channel)));
        s.push_str(&format!("check_updates_on_run = {}\n", self.cli.check_updates_on_run));
        s.push_str(&format!("telemetry = {}\n", self.cli.telemetry));

        if !self.extra.is_empty() {
            let mut by_sec: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
            for (k, v) in &self.extra {
                if let Some((sec, name)) = k.split_once('.') {
                    by_sec.entry(sec.to_string()).or_default().push((name.to_string(), v.clone()));
                }
            }
            for (sec, items) in by_sec {
                s.push_str(&format!("\n[{sec}]\n"));
                for (name, val) in items {
                    s.push_str(&format!("{name} = {val}\n"));
                }
            }
        }
        s
    }
}

fn append_missing_for_section(
    section: &str,
    desired: &BTreeMap<String, String>,
    written: &mut std::collections::BTreeSet<String>,
    out_lines: &mut Vec<String>,
) {
    if section.is_empty() {
        return;
    }
    let prefix = format!("{section}.");
    for (full_key, val) in desired {
        if let Some(local_key) = full_key.strip_prefix(&prefix) {
            if !local_key.contains('.') && !written.contains(full_key) {
                out_lines.push(format!("{local_key} = {val}"));
                written.insert(full_key.clone());
            }
        }
    }
}

/// Write `bytes` atomically via a sibling temporary file + rename.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("config.toml");
    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce).map_err(|e| format!("random generation failed: {e}"))?;
    let hex_nonce: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    let tmp_path = parent.join(format!(".{file_name}.{hex_nonce}.tmp"));
    fs::write(&tmp_path, bytes)
        .map_err(|e| format!("failed to write temporary file {}: {e}", tmp_path.display()))?;
    #[cfg(windows)]
    {
        if path.exists() {
            let _ = fs::remove_file(path);
        }
    }
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("failed to atomically replace {}: {e}", path.display()));
    }
    Ok(())
}

fn strip_inline_comment(line: &str) -> &str {
    let mut in_quotes = false;
    let mut escape = false;
    for (i, ch) in line.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escape = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch == '#' && !in_quotes {
            return &line[..i];
        }
    }
    line
}

fn extract_inline_comment(line: &str) -> &str {
    let prefix = strip_inline_comment(line);
    line[prefix.len()..].trim()
}

fn parse_bool_strict(raw: &str) -> Result<bool, String> {
    match raw.trim() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(format!("expected boolean (`true` or `false`), got `{other}`")),
    }
}

fn parse_toml_string(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(ch);
            }
        }
        Ok(out)
    } else if trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2 {
        Ok(trimmed[1..trimmed.len() - 1].to_string())
    } else {
        Err(format!("expected TOML string, got `{trimmed}`"))
    }
}

fn unquote_toml_str(raw: &str) -> String {
    parse_toml_string(raw).unwrap_or_else(|_| raw.trim().to_string())
}

fn parse_toml_string_array(raw: &str) -> Result<Vec<String>, String> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('[') || !trimmed.ends_with(']') {
        return Err(format!("expected TOML array, got `{trimmed}`"));
    }
    let inner = trimmed[1..trimmed.len() - 1].trim();
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut escape = false;
    for ch in inner.chars() {
        if escape {
            cur.push(ch);
            escape = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            cur.push(ch);
            escape = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            cur.push(ch);
        } else if ch == ',' && !in_quotes {
            let item = cur.trim();
            if !item.is_empty() {
                out.push(parse_toml_string(item)?);
            }
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    let last = cur.trim();
    if !last.is_empty() {
        out.push(parse_toml_string(last)?);
    }
    Ok(out)
}

fn format_toml_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn format_toml_str_array(items: &[String]) -> String {
    let joined = items
        .iter()
        .map(|i| format_toml_str(i))
        .collect::<Vec<_>>()
        .join(", ");
    format!("[{joined}]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_config_paths_match_platform_conventions() {
        assert_eq!(
            config_dir_for_os("linux", Some("/xdg"), Some("/home/user"), None),
            PathBuf::from("/xdg/ferroui")
        );
        assert_eq!(
            config_dir_for_os("linux", None, Some("/home/user"), None),
            PathBuf::from("/home/user/.config/ferroui")
        );
        assert_eq!(
            config_dir_for_os("macos", None, Some("/Users/user"), None),
            PathBuf::from("/Users/user/Library/Application Support/ferroui")
        );
        assert_eq!(
            config_dir_for_os("windows", None, Some("C:\\Users\\user"), Some("C:\\Users\\user\\AppData\\Roaming")),
            PathBuf::from("C:\\Users\\user\\AppData\\Roaming").join("ferroui")
        );
    }

    #[test]
    fn preserves_unknown_keys_and_comments_on_atomic_save() {
        let dir = env::temp_dir().join(format!("ferroui-cfg-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");
        fs::create_dir_all(&dir).unwrap();
        let initial = "\
# user custom comment
schema_version = 1

[defaults]
theme = \"fluent\" # keep my comment
custom_future_flag = \"enabled\"

[custom_section]
team_mirror = \"https://internal.example\"
";
        fs::write(&path, initial).unwrap();

        let mut cfg = GlobalConfig::load_from(&path).unwrap();
        assert_eq!(cfg.defaults.theme, "fluent");
        assert_eq!(cfg.get_key("defaults.custom_future_flag").as_deref(), Some("enabled"));
        assert_eq!(
            cfg.get_key("custom_section.team_mirror").as_deref(),
            Some("https://internal.example")
        );

        cfg.set_key("defaults.theme", "winui3").unwrap();
        cfg.save_to(&path).unwrap();

        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains("# user custom comment"));
        assert!(saved.contains("# keep my comment"));
        assert!(saved.contains("custom_future_flag = \"enabled\""));
        assert!(saved.contains("[custom_section]"));
        assert!(saved.contains("theme = \"winui3\""));

        let reloaded = GlobalConfig::load_from(&path).unwrap();
        assert_eq!(reloaded.defaults.theme, "winui3");
        assert_eq!(reloaded.get_key("defaults.custom_future_flag").as_deref(), Some("enabled"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_unsupported_schema_and_plaintext_secrets() {
        assert!(GlobalConfig::from_toml_str("schema_version = 99\n").is_err());
        let mut cfg = GlobalConfig::default();
        assert!(cfg.set_key("signing.android_keystore_password", "hunter2").is_err());
        assert!(cfg
            .set_key(
                "signing.macos_identity",
                "-----BEGIN RSA PRIVATE KEY-----\nabc\n-----END RSA PRIVATE KEY-----"
            )
            .is_err());
        // Env var names and keychain profile names are allowed.
        assert!(cfg.set_key("signing.android_password_env", "MY_KEYSTORE_PW").is_ok());
        assert!(cfg.set_key("signing.macos_notary_profile", "ferroui-notary").is_ok());
    }
}
