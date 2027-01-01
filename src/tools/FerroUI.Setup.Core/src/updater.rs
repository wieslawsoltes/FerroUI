//! Hardened CLI self-updater (`ferroui update`) with:
//! - `stable` / `nightly` channel pinning & manifest resolution
//! - HTTPS-only downloads with manual redirect state machine that:
//!   1. Rejects HTTPS -> HTTP downgrades unconditionally
//!   2. Strips `Authorization`, `Proxy-Authorization`, and `Cookie` headers across origin changes
//!   3. Enforces a maximum hop limit (10)
//! - Pure-Rust SHA-256 checksum AND Ed25519/Minisign signature verification
//! - Silent downgrade protection (refuses downgrades unless `--allow-downgrade` or explicit `--version`)
//! - Managed package-manager detection (Homebrew, Nix, Scoop, Winget, Cargo)
//! - Cross-platform atomic binary swap (Unix same-FS `rename()`, Windows `.exe.old` dance + startup cleanup).

use crate::crypto::{
    constant_time_eq, extract_binary_from_tar_gz, extract_binary_from_zip, sha256_hex,
    verify_release_signature,
};
use crate::pins::SemVer;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Maximum redirects allowed per HTTP fetch.
pub const MAX_REDIRECTS: usize = 10;

/// Default official release manifest URL template (`stable` or `nightly`).
pub const DEFAULT_MANIFEST_BASE: &str =
    "https://github.com/wieslawsoltes/FerroUI/releases/latest/download";

/// Official FerroUI CLI release signing public key (overrideable for testing / custom mirrors).
pub const DEFAULT_RELEASE_PUBLIC_KEY: &str =
    "ed25519:11qYAYKxCrfVS/7TyWQHOg7hcvPapiMlrwIaaPcHURo=";

/// Update release channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateChannel {
    Stable,
    Nightly,
}

impl UpdateChannel {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "stable" => Ok(Self::Stable),
            "nightly" => Ok(Self::Nightly),
            other => Err(format!("unknown update channel `{other}` (expected: stable or nightly)")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Nightly => "nightly",
        }
    }

    pub fn default_manifest_url(self) -> String {
        match self {
            Self::Stable => format!("{DEFAULT_MANIFEST_BASE}/ferroui-cli-stable.json"),
            Self::Nightly => {
                "https://github.com/wieslawsoltes/FerroUI/releases/download/cli-nightly/ferroui-cli-nightly.json"
                    .to_string()
            }
        }
    }
}

/// Release manifest JSON describing artifacts for all supported platforms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseManifest {
    pub schema_version: u32,
    pub channel: String,
    pub version: String,
    pub published_at: String,
    pub artifacts: BTreeMap<String, ReleaseArtifact>,
}

/// Single platform binary/archive artifact in a release manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseArtifact {
    pub url: String,
    pub sha256: String,
    pub signature: String,
    /// `"tar.gz"`, `"zip"`, or `"bin"`.
    pub format: String,
}

/// Managed package-manager installation detected from the running executable path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagedInstallKind {
    Homebrew,
    Nix,
    Scoop,
    Winget,
    Cargo,
}

impl ManagedInstallKind {
    pub fn upgrade_command(self) -> &'static str {
        match self {
            Self::Homebrew => "brew upgrade ferroui",
            Self::Nix => "nix profile upgrade ferroui (or update your Nix flake)",
            Self::Scoop => "scoop update ferroui",
            Self::Winget => "winget upgrade FerroUI.CLI",
            Self::Cargo => "cargo install ferroui-cli --locked --force",
        }
    }

    pub fn is_immutable_store(self) -> bool {
        matches!(self, Self::Nix)
    }
}

/// Detect whether `exe_path` belongs to a managed package store.
pub fn detect_managed_install(exe_path: &Path) -> Option<ManagedInstallKind> {
    let norm = exe_path.to_string_lossy().replace('\\', "/");
    let lower = norm.to_ascii_lowercase();
    if norm.starts_with("/nix/store/") || norm.contains("/.nix-profile/") {
        return Some(ManagedInstallKind::Nix);
    }
    if norm.starts_with("/opt/homebrew/")
        || norm.starts_with("/usr/local/Cellar/")
        || norm.contains("/linuxbrew/")
    {
        return Some(ManagedInstallKind::Homebrew);
    }
    if lower.contains("/scoop/apps/") || lower.contains("/scoop/shims/") {
        return Some(ManagedInstallKind::Scoop);
    }
    if lower.contains("/microsoft/winget/packages/") || lower.contains("/windowsapps/") {
        return Some(ManagedInstallKind::Winget);
    }
    if lower.contains("/.cargo/bin/") {
        return Some(ManagedInstallKind::Cargo);
    }
    None
}

/// Single HTTP request without automatic redirect following.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
}

/// Single HTTP response returned by `HttpTransport`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Pluggable HTTP transport with automatic redirects disabled so the core engine
/// enforces HTTPS-only and cross-origin credential stripping itself.
pub trait HttpTransport {
    fn send_no_redirect(&self, req: &HttpRequest) -> Result<HttpResponse, String>;
}

/// Production HTTPS transport backed by the OS-bundled `curl` binary (`--proto =https --max-redirs 0`),
/// supplying headers via stdin (`--config -`) so credentials never appear in process arguments.
#[derive(Debug, Default, Clone)]
pub struct CurlHttpTransport;

impl HttpTransport for CurlHttpTransport {
    fn send_no_redirect(&self, req: &HttpRequest) -> Result<HttpResponse, String> {
        if !req.url.starts_with("https://") {
            return Err(format!("refusing non-HTTPS URL: `{}`", req.url));
        }
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).map_err(|e| format!("rng error: {e}"))?;
        let hex: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
        let hdr_path = std::env::temp_dir().join(format!("ferroui-curl-hdr-{hex}.txt"));

        let mut child = Command::new("curl")
            .args([
                "--silent",
                "--show-error",
                "--proto",
                "=https",
                "--max-redirs",
                "0",
                "--connect-timeout",
                "15",
                "--max-time",
                "120",
                "--dump-header",
                &hdr_path.display().to_string(),
                "--config",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("failed to launch curl: {e}"))?;

        if let Some(mut stdin) = child.stdin.take() {
            writeln!(stdin, "url = \"{}\"", escape_curl_cfg(&req.url))
                .map_err(|e| format!("failed writing curl config: {e}"))?;
            writeln!(stdin, "user-agent = \"ferroui-cli/{}\"", env!("CARGO_PKG_VERSION"))
                .map_err(|e| format!("failed writing curl config: {e}"))?;
            for (k, v) in &req.headers {
                writeln!(stdin, "header = \"{}: {}\"", escape_curl_cfg(k), escape_curl_cfg(v))
                    .map_err(|e| format!("failed writing curl header: {e}"))?;
            }
        }

        let output = child
            .wait_with_output()
            .map_err(|e| format!("failed waiting for curl: {e}"))?;
        let hdr_text = fs::read_to_string(&hdr_path).unwrap_or_default();
        let _ = fs::remove_file(&hdr_path);

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("HTTPS fetch failed for {}: {}", req.url, stderr.trim()));
        }

        let (status, headers) = parse_http_headers(&hdr_text)?;
        Ok(HttpResponse {
            status,
            headers,
            body: output.stdout,
        })
    }
}

fn escape_curl_cfg(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn parse_http_headers(raw: &str) -> Result<(u16, Vec<(String, String)>), String> {
    let mut status = 0u16;
    let mut headers = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.starts_with("HTTP/") {
            headers.clear();
            status = trimmed
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or(0);
        } else if let Some((k, v)) = trimmed.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    if status == 0 {
        return Err("missing HTTP status line from response headers".into());
    }
    Ok((status, headers))
}

/// Parsed URL origin (`scheme`, lowercase `host`, effective `port`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlOrigin {
    pub scheme: String,
    pub host: String,
    pub port: u16,
}

/// Parse an absolute URL into its `(scheme, host, port)` origin.
pub fn parse_url_origin(url: &str) -> Result<UrlOrigin, String> {
    let Some((scheme_raw, rest)) = url.split_once("://") else {
        return Err(format!("invalid URL (missing scheme): `{url}`"));
    };
    let scheme = scheme_raw.to_ascii_lowercase();
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    if host_port.is_empty() {
        return Err(format!("invalid URL (missing host): `{url}`"));
    }
    let default_port = match scheme.as_str() {
        "https" => 443,
        "http" => 80,
        _ => return Err(format!("unsupported URL scheme `{scheme}`")),
    };
    let (host, port) = if host_port.starts_with('[') {
        // IPv6 literal
        let end = host_port
            .find(']')
            .ok_or_else(|| format!("invalid IPv6 host in URL `{url}`"))?;
        let h = host_port[..=end].to_ascii_lowercase();
        let p = host_port[end + 1..]
            .strip_prefix(':')
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(default_port);
        (h, p)
    } else if let Some((h, p_str)) = host_port.rsplit_once(':') {
        let p = p_str
            .parse::<u16>()
            .map_err(|_| format!("invalid port in URL `{url}`"))?;
        (h.to_ascii_lowercase(), p)
    } else {
        (host_port.to_ascii_lowercase(), default_port)
    };
    Ok(UrlOrigin { scheme, host, port })
}

fn resolve_redirect_url(current_url: &str, location: &str) -> Result<String, String> {
    let loc = location.trim();
    if loc.starts_with("http://") || loc.starts_with("https://") {
        return Ok(loc.to_string());
    }
    let origin = parse_url_origin(current_url)?;
    let host_part = if (origin.scheme == "https" && origin.port == 443)
        || (origin.scheme == "http" && origin.port == 80)
    {
        origin.host
    } else {
        format!("{}:{}", origin.host, origin.port)
    };
    if loc.starts_with("//") {
        return Ok(format!("{}:{}", origin.scheme, loc));
    }
    if loc.starts_with('/') {
        return Ok(format!("{}://{}{}", origin.scheme, host_part, loc));
    }
    let base_prefix = current_url.rsplit_once('/').map(|(b, _)| b).unwrap_or(current_url);
    Ok(format!("{base_prefix}/{loc}"))
}

fn is_sensitive_header(name: &str) -> bool {
    name.eq_ignore_ascii_case("authorization")
        || name.eq_ignore_ascii_case("proxy-authorization")
        || name.eq_ignore_ascii_case("cookie")
}

/// Fetch a URL strictly over HTTPS with hardened redirect handling:
/// - Rejects any non-HTTPS URL or HTTPS -> HTTP downgrade
/// - Strips `Authorization`, `Proxy-Authorization`, and `Cookie` headers whenever the origin
///   `(scheme, host, port)` changes across a redirect
/// - Caps redirect hops at `MAX_REDIRECTS`.
pub fn fetch_with_safe_redirects(
    transport: &dyn HttpTransport,
    initial_url: &str,
    initial_headers: &[(String, String)],
) -> Result<Vec<u8>, String> {
    let mut current_url = initial_url.to_string();
    let mut headers: Vec<(String, String)> = initial_headers.to_vec();

    for hop in 0..=MAX_REDIRECTS {
        let origin = parse_url_origin(&current_url)?;
        if origin.scheme != "https" {
            return Err(format!(
                "refusing insecure non-HTTPS URL (or HTTPS downgrade) at hop {hop}: `{current_url}`"
            ));
        }

        let resp = transport.send_no_redirect(&HttpRequest {
            url: current_url.clone(),
            headers: headers.clone(),
        })?;

        if matches!(resp.status, 301 | 302 | 303 | 307 | 308) {
            if hop == MAX_REDIRECTS {
                return Err(format!("too many HTTP redirects (exceeded {MAX_REDIRECTS})"));
            }
            let loc = resp
                .header("location")
                .ok_or_else(|| format!("redirect {} missing Location header", resp.status))?;
            let next_url = resolve_redirect_url(&current_url, loc)?;
            let next_origin = parse_url_origin(&next_url)?;
            if next_origin.scheme != "https" {
                return Err(format!(
                    "refusing HTTPS downgrade redirect from `{current_url}` to `{next_url}`"
                ));
            }
            if next_origin != origin {
                headers.retain(|(k, _)| !is_sensitive_header(k));
            }
            current_url = next_url;
            continue;
        }

        if (200..300).contains(&resp.status) {
            return Ok(resp.body);
        }
        return Err(format!(
            "HTTP request to `{current_url}` failed with status {}",
            resp.status
        ));
    }
    Err("redirect loop terminated unexpectedly".into())
}

/// Platform key in `ReleaseManifest.artifacts` (e.g. `aarch64-apple-darwin`).
pub fn current_target_triple() -> String {
    let arch = std::env::consts::ARCH;
    let os = match std::env::consts::OS {
        "macos" => "apple-darwin",
        "windows" => "pc-windows-msvc",
        "linux" => "unknown-linux-gnu",
        other => other,
    };
    format!("{arch}-{os}")
}

/// Options for `ferroui update`.
#[derive(Debug, Clone)]
pub struct UpdateOptions {
    pub channel: UpdateChannel,
    pub target_version: Option<String>,
    pub allow_downgrade: bool,
    pub force: bool,
    pub check_only: bool,
    pub manifest_url: Option<String>,
    pub public_key: Option<String>,
    pub current_version: String,
    pub target_triple: String,
    pub current_exe: PathBuf,
}

/// Structured result of an update check or apply operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateOutcome {
    pub current_version: String,
    pub latest_version: String,
    pub channel: String,
    pub update_available: bool,
    pub applied: bool,
    pub managed_install: Option<ManagedInstallKind>,
    pub message: String,
}

/// Execute `ferroui update` (check or apply) with full cryptographic verification & atomic swap.
pub fn run_update(
    transport: &dyn HttpTransport,
    options: &UpdateOptions,
    request_headers: &[(String, String)],
) -> Result<UpdateOutcome, String> {
    if let Some(managed) = detect_managed_install(&options.current_exe) {
        if managed.is_immutable_store() || (!options.force && !options.check_only) {
            return Ok(UpdateOutcome {
                current_version: options.current_version.clone(),
                latest_version: options.current_version.clone(),
                channel: options.channel.as_str().into(),
                update_available: false,
                applied: false,
                managed_install: Some(managed),
                message: format!(
                    "ferroui is managed by {:?}. Upgrade using: `{}`",
                    managed,
                    managed.upgrade_command()
                ),
            });
        }
    }

    let manifest_url = options
        .manifest_url
        .clone()
        .unwrap_or_else(|| options.channel.default_manifest_url());
    let manifest_bytes = fetch_with_safe_redirects(transport, &manifest_url, request_headers)?;
    let manifest: ReleaseManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| format!("invalid release manifest JSON: {e}"))?;

    let target_ver_str = options
        .target_version
        .as_deref()
        .unwrap_or(&manifest.version);
    let current_sv = SemVer::parse_exact(&options.current_version)
        .ok_or_else(|| format!("invalid current version `{}`", options.current_version))?;
    let candidate_sv = SemVer::parse_exact(target_ver_str)
        .ok_or_else(|| format!("invalid manifest version `{target_ver_str}`"))?;

    if candidate_sv < current_sv && !options.allow_downgrade && options.target_version.is_none() {
        return Err(format!(
            "refusing silent downgrade from {} to {} (pass `--allow-downgrade` or `--version {}` explicitly)",
            current_sv, candidate_sv, target_ver_str
        ));
    }

    let update_available = candidate_sv != current_sv;
    if !update_available && !options.force {
        return Ok(UpdateOutcome {
            current_version: options.current_version.clone(),
            latest_version: manifest.version,
            channel: options.channel.as_str().into(),
            update_available: false,
            applied: false,
            managed_install: None,
            message: format!("ferroui {} is already up to date", options.current_version),
        });
    }

    if options.check_only {
        return Ok(UpdateOutcome {
            current_version: options.current_version.clone(),
            latest_version: manifest.version.clone(),
            channel: options.channel.as_str().into(),
            update_available,
            applied: false,
            managed_install: None,
            message: format!(
                "Update available on `{}` channel: {} -> {}",
                options.channel.as_str(),
                options.current_version,
                manifest.version
            ),
        });
    }

    let artifact = manifest
        .artifacts
        .get(&options.target_triple)
        .ok_or_else(|| {
            format!(
                "release {} has no prebuilt artifact for target `{}`",
                manifest.version, options.target_triple
            )
        })?;

    let payload = fetch_with_safe_redirects(transport, &artifact.url, request_headers)?;

    // 1. Verify SHA-256 digest in constant time.
    let actual_sha = sha256_hex(&payload);
    let expected_sha = artifact.sha256.trim().to_ascii_lowercase();
    if !constant_time_eq(actual_sha.as_bytes(), expected_sha.as_bytes()) {
        return Err(format!(
            "SHA-256 checksum mismatch for {} (expected {expected_sha}, got {actual_sha}); aborting without modifying installed binary",
            artifact.url
        ));
    }

    // 2. Verify cryptographic signature (Ed25519 or Minisign).
    let pubkey = options
        .public_key
        .as_deref()
        .unwrap_or(DEFAULT_RELEASE_PUBLIC_KEY);
    verify_release_signature(pubkey, &artifact.signature, &payload).map_err(|e| {
        format!("cryptographic signature verification failed ({e}); aborting without modifying installed binary")
    })?;

    // 3. Extract binary safely (ZipSlip/TarSlip guarded).
    let binary_bytes = match artifact.format.as_str() {
        "bin" => payload,
        "tar.gz" | "tgz" => extract_binary_from_tar_gz(&payload, &["ferroui", "ferroui.exe"])?,
        "zip" => extract_binary_from_zip(&payload, &["ferroui.exe", "ferroui"])?,
        other => return Err(format!("unsupported release artifact format `{other}`")),
    };

    // 4. Atomic cross-platform replacement.
    atomic_replace_binary(&options.current_exe, &binary_bytes)?;

    Ok(UpdateOutcome {
        current_version: options.current_version.clone(),
        latest_version: manifest.version.clone(),
        channel: options.channel.as_str().into(),
        update_available: true,
        applied: true,
        managed_install: None,
        message: format!(
            "Updated ferroui {} -> {} ({})",
            options.current_version,
            manifest.version,
            options.channel.as_str()
        ),
    })
}

/// Atomically replace `target_exe` with `new_bytes`:
/// - Unix: stage temp file in same directory, set `0o755`, atomic `rename()` over target.
/// - Windows: stage temp file, rename locked running `.exe` to `.exe.old`, move new binary in place.
pub fn atomic_replace_binary(target_exe: &Path, new_bytes: &[u8]) -> Result<(), String> {
    let parent = target_exe
        .parent()
        .ok_or_else(|| format!("invalid executable path: {}", target_exe.display()))?;
    let name = target_exe
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("ferroui");

    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce).map_err(|e| format!("rng error: {e}"))?;
    let hex: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    let staged = parent.join(format!(".{name}.{hex}.staged"));

    fs::write(&staged, new_bytes)
        .map_err(|e| format!("failed to write staged binary {}: {e}", staged.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&staged, perms)
            .map_err(|e| format!("failed to chmod staged binary: {e}"))?;
        if let Err(e) = fs::rename(&staged, target_exe) {
            let _ = fs::remove_file(&staged);
            return Err(format!("failed to atomically replace {}: {e}", target_exe.display()));
        }
    }

    #[cfg(windows)]
    {
        let backup = parent.join(format!("{name}.old"));
        if backup.exists() {
            let _ = fs::remove_file(&backup);
        }
        if target_exe.exists() {
            if let Err(e) = fs::rename(target_exe, &backup) {
                let _ = fs::remove_file(&staged);
                return Err(format!(
                    "failed to move running executable to {}: {e}",
                    backup.display()
                ));
            }
        }
        if let Err(e) = fs::rename(&staged, target_exe) {
            // Attempt rollback if final swap failed.
            let _ = fs::rename(&backup, target_exe);
            let _ = fs::remove_file(&staged);
            return Err(format!("failed to place updated binary {}: {e}", target_exe.display()));
        }
    }

    Ok(())
}

/// Clean up leftover `<exe>.old` binary left behind after a Windows self-update.
pub fn cleanup_stale_old_binary(current_exe: &Path) {
    if let (Some(parent), Some(name)) = (
        current_exe.parent(),
        current_exe.file_name().and_then(|s| s.to_str()),
    ) {
        let old = parent.join(format!("{name}.old"));
        if old.is_file() {
            let _ = fs::remove_file(&old);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::base64_encode;
    use std::cell::RefCell;

    struct MockTransport {
        responses: BTreeMap<String, HttpResponse>,
        seen_requests: RefCell<Vec<HttpRequest>>,
    }

    impl HttpTransport for MockTransport {
        fn send_no_redirect(&self, req: &HttpRequest) -> Result<HttpResponse, String> {
            self.seen_requests.borrow_mut().push(req.clone());
            self.responses
                .get(&req.url)
                .cloned()
                .ok_or_else(|| format!("unexpected URL: {}", req.url))
        }
    }

    fn hex_decode(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn redirects_strip_credentials_cross_origin_and_reject_https_downgrade() {
        let mut responses = BTreeMap::new();
        responses.insert(
            "https://api.example.com/release".into(),
            HttpResponse {
                status: 302,
                headers: vec![("Location".into(), "https://cdn.other.org/bin".into())],
                body: vec![],
            },
        );
        responses.insert(
            "https://cdn.other.org/bin".into(),
            HttpResponse {
                status: 200,
                headers: vec![],
                body: b"payload".to_vec(),
            },
        );
        let mock = MockTransport {
            responses,
            seen_requests: RefCell::new(Vec::new()),
        };

        let hdrs = vec![
            ("Authorization".into(), "Bearer secret-token".into()),
            ("Cookie".into(), "sid=abc".into()),
            ("Accept".into(), "application/octet-stream".into()),
        ];
        let body = fetch_with_safe_redirects(&mock, "https://api.example.com/release", &hdrs).unwrap();
        assert_eq!(body, b"payload");
        let seen = mock.seen_requests.borrow();
        assert_eq!(seen.len(), 2);
        // Hop 0 had Authorization & Cookie; hop 1 to different host MUST have stripped both!
        assert!(seen[0].headers.iter().any(|(k, _)| k == "Authorization"));
        assert!(!seen[1].headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("authorization")));
        assert!(!seen[1].headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("cookie")));
        assert!(seen[1].headers.iter().any(|(k, _)| k == "Accept"));

        // HTTPS -> HTTP downgrade MUST fail.
        let mut dg_resps = BTreeMap::new();
        dg_resps.insert(
            "https://api.example.com/downgrade".into(),
            HttpResponse {
                status: 302,
                headers: vec![("Location".into(), "http://cdn.other.org/bin".into())],
                body: vec![],
            },
        );
        let dg_mock = MockTransport {
            responses: dg_resps,
            seen_requests: RefCell::new(Vec::new()),
        };
        let err = fetch_with_safe_redirects(&dg_mock, "https://api.example.com/downgrade", &hdrs)
            .unwrap_err();
        assert!(err.contains("downgrade"));
    }

    #[test]
    fn managed_install_detection_and_tampered_checksum_rejection() {
        assert_eq!(
            detect_managed_install(Path::new("/opt/homebrew/bin/ferroui")),
            Some(ManagedInstallKind::Homebrew)
        );
        assert_eq!(
            detect_managed_install(Path::new("/nix/store/abc-ferroui/bin/ferroui")),
            Some(ManagedInstallKind::Nix)
        );
        assert_eq!(
            detect_managed_install(Path::new("C:\\Users\\user\\scoop\\shims\\ferroui.exe")),
            Some(ManagedInstallKind::Scoop)
        );
        assert_eq!(
            detect_managed_install(Path::new("/home/user/.local/bin/ferroui")),
            None
        );

        // Full signed update test using RFC 8032 vector 2 (1-byte payload [0x72])
        let pk2 = hex_decode("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c");
        let sig2 = hex_decode(
            "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da\
             085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00",
        );
        let payload = vec![0x72u8];
        let good_sha = sha256_hex(&payload);
        let pk_str = format!("ed25519:{}", base64_encode(&pk2));
        let sig_str = format!("ed25519:{}", base64_encode(&sig2));

        let mut artifacts = BTreeMap::new();
        artifacts.insert(
            "aarch64-apple-darwin".into(),
            ReleaseArtifact {
                url: "https://releases.ferroui.com/ferroui.bin".into(),
                sha256: good_sha.clone(),
                signature: sig_str.clone(),
                format: "bin".into(),
            },
        );
        let manifest = ReleaseManifest {
            schema_version: 1,
            channel: "stable".into(),
            version: "0.8.0".into(),
            published_at: "2027-01-01T00:00:00Z".into(),
            artifacts,
        };
        let manifest_json = serde_json::to_vec(&manifest).unwrap();

        let tmp = std::env::temp_dir().join(format!("ferroui-upd-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let exe = tmp.join("ferroui");
        fs::write(&exe, b"old-binary").unwrap();

        // 1. Tampered payload fails checksum and leaves old-binary untouched.
        let mut bad_resps = BTreeMap::new();
        bad_resps.insert(
            "https://releases.ferroui.com/stable.json".into(),
            HttpResponse { status: 200, headers: vec![], body: manifest_json.clone() },
        );
        bad_resps.insert(
            "https://releases.ferroui.com/ferroui.bin".into(),
            HttpResponse { status: 200, headers: vec![], body: vec![0x00] },
        );
        let bad_mock = MockTransport { responses: bad_resps, seen_requests: RefCell::new(Vec::new()) };
        let opts = UpdateOptions {
            channel: UpdateChannel::Stable,
            target_version: None,
            allow_downgrade: false,
            force: false,
            check_only: false,
            manifest_url: Some("https://releases.ferroui.com/stable.json".into()),
            public_key: Some(pk_str.clone()),
            current_version: "0.7.0".into(),
            target_triple: "aarch64-apple-darwin".into(),
            current_exe: exe.clone(),
        };
        assert!(run_update(&bad_mock, &opts, &[]).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"old-binary");

        // 2. Valid checksum + valid Ed25519 signature atomically swaps binary!
        let mut good_resps = BTreeMap::new();
        good_resps.insert(
            "https://releases.ferroui.com/stable.json".into(),
            HttpResponse { status: 200, headers: vec![], body: manifest_json },
        );
        good_resps.insert(
            "https://releases.ferroui.com/ferroui.bin".into(),
            HttpResponse { status: 200, headers: vec![], body: payload.clone() },
        );
        let good_mock = MockTransport { responses: good_resps, seen_requests: RefCell::new(Vec::new()) };
        let outcome = run_update(&good_mock, &opts, &[]).unwrap();
        assert!(outcome.applied);
        assert_eq!(fs::read(&exe).unwrap(), payload);

        // 3. Silent downgrade refused.
        let mut dg_opts = opts.clone();
        dg_opts.current_version = "0.9.0".into();
        assert!(run_update(&good_mock, &dg_opts, &[]).is_err());

        let _ = fs::remove_dir_all(&tmp);
    }
}
