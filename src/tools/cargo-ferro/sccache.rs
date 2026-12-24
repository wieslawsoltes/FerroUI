//! Worktree-safe `sccache` environment and split-incremental Cargo config builder.

use std::path::{Path, PathBuf};

use crate::workspace::WorkspaceInfo;

/// Options controlling cache and incremental compilation flags passed to Cargo.
#[derive(Debug, Clone, Default)]
pub struct CacheOptions {
    pub disable_sccache: bool,
    pub disable_split_incremental: bool,
    pub incremental_packages: Vec<String>,
    pub use_build_tools: bool,
    pub fast_debug: bool,
}

/// Environment overrides and Cargo `--config` flags synthesized for a command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CargoPlan {
    pub env_vars: Vec<(String, String)>,
    pub cargo_config_args: Vec<String>,
    pub sccache_active: bool,
}

/// Build the environment variables and Cargo `--config` arguments for cache-coherent builds.
///
/// When `sccache_path` is present and not disabled:
/// - Sets `RUSTC_WRAPPER` to `sccache`
/// - Sets `SCCACHE_BASEDIRS` to `<workspace>:<target>[:<ferroui>]` merged with any existing value,
///   enabling high sccache hit rates across Git worktrees and path dependencies
/// - Sets `SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS=CARGO_MANIFEST_DIR,CARGO_MANIFEST_PATH`
/// - Sets `SCCACHE_IGNORE_SERVER_IO_ERROR=1`
/// - Disables incremental compilation globally for `dev` and `test` profiles so all FerroUI and
///   third-party crates are 100% cacheable by sccache, while re-enabling incremental compilation
///   specifically for the user's own workspace crates (`--config profile.{dev,test}.package.<pkg>.incremental=true`).
pub fn build_cargo_plan(
    ws: &WorkspaceInfo,
    sccache_path: Option<&Path>,
    existing_basedirs: Option<&str>,
    options: &CacheOptions,
) -> CargoPlan {
    let mut plan = CargoPlan::default();

    if !options.disable_sccache {
        if let Some(sccache) = sccache_path {
            plan.sccache_active = true;
            plan.env_vars.push(("RUSTC_WRAPPER".to_string(), sccache.display().to_string()));
            let basedirs = merge_basedirs(ws, existing_basedirs);
            plan.env_vars.push(("SCCACHE_BASEDIRS".to_string(), basedirs));
            plan.env_vars.push((
                "SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS".to_string(),
                "CARGO_MANIFEST_DIR,CARGO_MANIFEST_PATH".to_string(),
            ));
            plan.env_vars.push(("SCCACHE_IGNORE_SERVER_IO_ERROR".to_string(), "1".to_string()));

            // Global non-incremental so all FerroUI & registry crates hit sccache.
            plan.cargo_config_args.push("--config".to_string());
            plan.cargo_config_args.push("profile.dev.incremental=false".to_string());
            plan.cargo_config_args.push("--config".to_string());
            plan.cargo_config_args.push("profile.test.incremental=false".to_string());

            // Split incremental: keep local app crates incremental for fast 1-3s edit loops.
            if !options.disable_split_incremental {
                let mut pkgs = if options.incremental_packages.is_empty() {
                    ws.default_incremental_packages()
                } else {
                    options.incremental_packages.clone()
                };
                pkgs.sort();
                pkgs.dedup();
                for pkg in pkgs {
                    if is_valid_package_name(&pkg) {
                        plan.cargo_config_args.push("--config".to_string());
                        plan.cargo_config_args.push(format!("profile.dev.package.{pkg}.incremental=true"));
                        plan.cargo_config_args.push("--config".to_string());
                        plan.cargo_config_args.push(format!("profile.test.package.{pkg}.incremental=true"));
                    }
                }
            }
        }
    }

    if options.use_build_tools {
        if let Some(ferroui) = &ws.ferroui_root {
            let build_tools = ferroui.join(".cargo/build-tools.toml");
            if build_tools.is_file() {
                plan.cargo_config_args.push("--config".to_string());
                plan.cargo_config_args.push(build_tools.display().to_string());
            }
        }
    }

    if options.fast_debug {
        plan.cargo_config_args.push("--config".to_string());
        plan.cargo_config_args.push("profile.dev.debug=0".to_string());
        plan.cargo_config_args.push("--config".to_string());
        plan.cargo_config_args.push("profile.test.debug=0".to_string());
    }

    plan
}

pub fn merge_basedirs(ws: &WorkspaceInfo, existing: Option<&str>) -> String {
    let sep = if cfg!(windows) { ';' } else { ':' };
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut push_unique = |path: PathBuf| {
        if !path.as_os_str().is_empty() && !dirs.contains(&path) {
            dirs.push(path);
        }
    };
    push_unique(ws.workspace_root.clone());
    push_unique(ws.target_directory.clone());
    if let Some(ferroui) = &ws.ferroui_root {
        push_unique(ferroui.clone());
    }
    if let Some(existing_str) = existing {
        for part in existing_str.split(sep) {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                push_unique(PathBuf::from(trimmed));
            }
        }
    }
    dirs.into_iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(&sep.to_string())
}

fn is_valid_package_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Format an environment + command invocation as copy-pasteable shell text for `--dry-run` / `--verbose`.
pub fn format_shell_invocation(env_vars: &[(String, String)], program: &str, args: &[String]) -> String {
    let mut lines = Vec::new();
    for (k, v) in env_vars {
        lines.push(format!("export {k}={}", shell_quote(v)));
    }
    let mut cmd = Vec::with_capacity(args.len() + 1);
    cmd.push(shell_quote(program));
    for arg in args {
        cmd.push(shell_quote(arg));
    }
    lines.push(cmd.join(" "));
    lines.join("\n")
}

pub fn shell_quote(s: &str) -> String {
    if !s.is_empty()
        && s.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_' | b':' | b'=' | b',' | b'+')
        })
    {
        return s.to_string();
    }
    let escaped = s.replace('\'', "'\"'\"'");
    format!("'{escaped}'")
}
