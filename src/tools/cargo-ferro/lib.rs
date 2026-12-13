//! Thin transparent Cargo wrapper for FerroUI applications and workspace development.
//!
//! Invoked either as a Cargo subcommand (`cargo ferro <subcommand> ...`) or directly
//! (`cargo-ferro <subcommand> ...`). Always wraps standard `cargo` and FerroUI's browser
//! build scripts with `--dry-run` and `--verbose` visibility so IDEs, `rust-analyzer`, and
//! custom CI scripts stay 100% compatible.

#![forbid(unsafe_code)]

pub mod coherence;
pub mod commands;
pub mod doctor;
pub mod json;
pub mod sccache;
pub mod workspace;

use std::env;

use crate::commands::{execute_cargo_command, parse_cargo_command, CargoAction};
use crate::workspace::WorkspaceInfo;

const HELP: &str = "\
cargo-ferro — thin cache-coherent Cargo wrapper for FerroUI

USAGE:
    cargo ferro <COMMAND> [OPTIONS] [-- CARGO_ARGS...]

COMMANDS:
    doctor      Check Rust, sccache, native SDKs, browser toolchain, and workspace wiring
    setup       Provision the pinned browser toolchain into a user-global cache directory
    coherence   Verify zero Cargo feature-unification splits across multi-target graphs
    test        Run `cargo test` with worktree-safe sccache and split incremental compilation
    check       Run `cargo check` with worktree-safe sccache and split incremental compilation
    run         Run a desktop (`--target desktop`) or web (`--target web --serve`) app
    build       Build a desktop (`--target desktop`) or web (`--target web`) target

COMMON WRAPPER FLAGS (for test / check / run / build):
    --dry-run                Print exact env vars and command without executing
    -v, --verbose            Print exact env vars and command before executing
    --no-sccache             Do not wrap rustc with sccache
    --no-split-incremental   Keep workspace crates non-incremental (pure CI cache population)
    --incremental-pkg <PKG>  Enable incremental compilation for a specific crate (repeatable)
    --build-tools            Compose FerroUI's `.cargo/build-tools.toml` scanner profile
    --fast-debug             Pass `profile.{dev,test}.debug=0` for faster linking
    --step <ARGS>            (`test` only) Run multiple test invocations with identical flags
";

/// Normalize argv when invoked by Cargo (`cargo ferro <subcommand>` passes `"ferro"` as arg 0).
pub fn normalize_args(args: &[String]) -> &[String] {
    if args.first().map(String::as_str) == Some("ferro") {
        &args[1..]
    } else {
        args
    }
}

pub fn run(raw_args: &[String]) -> Result<u8, String> {
    let args = normalize_args(raw_args);
    let Some((cmd, rest)) = args.split_first() else {
        print!("{HELP}");
        return Ok(0);
    };

    match cmd.as_str() {
        "-h" | "--help" | "help" => {
            print!("{HELP}");
            Ok(0)
        }
        "-V" | "--version" => {
            println!("cargo-ferro {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        "doctor" => {
            let cwd = env::current_dir().map_err(|e| format!("cannot determine current directory: {e}"))?;
            let ws = WorkspaceInfo::discover(&cwd).ok();
            doctor::run_doctor(ws.as_ref(), rest)
        }
        "setup" => {
            let cwd = env::current_dir().map_err(|e| format!("cannot determine current directory: {e}"))?;
            let ws = WorkspaceInfo::discover(&cwd).ok();
            doctor::run_setup(ws.as_ref(), rest)
        }
        "coherence" => {
            let cwd = env::current_dir().map_err(|e| format!("cannot determine current directory: {e}"))?;
            let ws = WorkspaceInfo::discover(&cwd)?;
            coherence::run_coherence(&ws, rest)
        }
        "test" => run_action(CargoAction::Test, rest),
        "check" => run_action(CargoAction::Check, rest),
        "run" => run_action(CargoAction::Run, rest),
        "build" => run_action(CargoAction::Build, rest),
        other => Err(format!("unknown subcommand `{other}` (run `cargo ferro --help`)")),
    }
}

fn run_action(action: CargoAction, rest: &[String]) -> Result<u8, String> {
    if rest.first().map(String::as_str) == Some("--help") || rest.first().map(String::as_str) == Some("-h") {
        print!("{HELP}");
        return Ok(0);
    }
    let cwd = env::current_dir().map_err(|e| format!("cannot determine current directory: {e}"))?;
    let ws = WorkspaceInfo::discover(&cwd)?;
    let parsed = parse_cargo_command(action, rest)?;
    execute_cargo_command(&ws, &parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coherence::{
        check_host_preservation, check_single_root_unit, check_target_normal_coherence,
        check_wasm_neutrality, parse_group_spec, parse_tree_features,
    };
    use crate::commands::{split_shell_words, BuildTarget};
    use crate::doctor::parse_minor;
    use crate::sccache::{build_cargo_plan, format_shell_invocation, merge_basedirs, shell_quote, CacheOptions};
    use crate::workspace::{parse_metadata_json, read_pins_from_dir};
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};

    fn sample_app_workspace() -> WorkspaceInfo {
        WorkspaceInfo {
            workspace_root: PathBuf::from("/work/my-app"),
            target_directory: PathBuf::from("/work/my-app/target"),
            ferroui_root: Some(PathBuf::from("/work/my-app/FerroUI")),
            is_ferroui_repo: false,
            member_packages: vec![
                "my-app".to_string(),
                "my-app-browser".to_string(),
                "my-app-desktop".to_string(),
                "my-app-headless".to_string(),
            ],
        }
    }

    #[test]
    fn normalize_args_strips_cargo_subcommand_prefix() {
        let via_cargo = vec!["ferro".to_string(), "doctor".to_string(), "--json".to_string()];
        assert_eq!(normalize_args(&via_cargo), &["doctor", "--json"]);
        let direct = vec!["doctor".to_string()];
        assert_eq!(normalize_args(&direct), &["doctor"]);
    }

    #[test]
    fn json_roundtrip_and_escapes() {
        let src = r#"{"workspace_root":"/tmp/my \"app\"","packages":[{"name":"a"},{"name":"b"}],"n":42,"ok":true,"empty":[]}"#;
        let parsed = json::parse(src).expect("valid JSON");
        assert_eq!(parsed.get("workspace_root").and_then(|v| v.as_str()), Some("/tmp/my \"app\""));
        let pretty = parsed.to_pretty_string();
        let reparsed = json::parse(&pretty).expect("pretty JSON reparses");
        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn parse_metadata_extracts_members_and_root() {
        let meta = r#"{"workspace_root":"/tmp/app","target_directory":"/tmp/app/target","packages":[{"name":"zeta"},{"name":"alpha"},{"name":"alpha"}]}"#;
        let ws = parse_metadata_json(meta).expect("metadata parses");
        assert_eq!(ws.workspace_root, PathBuf::from("/tmp/app"));
        assert_eq!(ws.member_packages, vec!["alpha", "zeta"]);
        assert!(!ws.is_ferroui_repo);
    }

    #[test]
    fn sccache_plan_enables_worktree_basedirs_and_split_incremental_for_app_crates() {
        let ws = sample_app_workspace();
        let plan = build_cargo_plan(
            &ws,
            Some(Path::new("/usr/local/bin/sccache")),
            Some("/shared/extra:/work/my-app"),
            &CacheOptions::default(),
        );
        assert!(plan.sccache_active);
        let env_map: BTreeMap<&str, &str> = plan.env_vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert_eq!(env_map.get("RUSTC_WRAPPER"), Some(&"/usr/local/bin/sccache"));
        assert_eq!(
            env_map.get("SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS"),
            Some(&"CARGO_MANIFEST_DIR,CARGO_MANIFEST_PATH")
        );
        assert_eq!(env_map.get("SCCACHE_IGNORE_SERVER_IO_ERROR"), Some(&"1"));
        let basedirs = env_map.get("SCCACHE_BASEDIRS").copied().unwrap_or("");
        assert!(basedirs.contains("/work/my-app"));
        assert!(basedirs.contains("/work/my-app/target"));
        assert!(basedirs.contains("/work/my-app/FerroUI"));
        assert!(basedirs.contains("/shared/extra"));
        // Non-incremental globally, incremental per local app crate.
        assert!(plan.cargo_config_args.contains(&"profile.dev.incremental=false".to_string()));
        assert!(plan.cargo_config_args.contains(&"profile.test.incremental=false".to_string()));
        assert!(plan.cargo_config_args.contains(&"profile.dev.package.my-app.incremental=true".to_string()));
        assert!(plan.cargo_config_args.contains(&"profile.test.package.my-app.incremental=true".to_string()));
    }

    #[test]
    fn sccache_plan_keeps_ferroui_repo_non_incremental_unless_requested() {
        let mut ws = sample_app_workspace();
        ws.is_ferroui_repo = true;
        let plan = build_cargo_plan(&ws, Some(Path::new("/bin/sccache")), None, &CacheOptions::default());
        assert!(plan.cargo_config_args.contains(&"profile.dev.incremental=false".to_string()));
        assert!(!plan.cargo_config_args.iter().any(|a| a.contains(".package.")));

        let opts = CacheOptions {
            incremental_packages: vec!["ferroui-controls".to_string()],
            fast_debug: true,
            ..CacheOptions::default()
        };
        let plan_with_pkg = build_cargo_plan(&ws, Some(Path::new("/bin/sccache")), None, &opts);
        assert!(plan_with_pkg
            .cargo_config_args
            .contains(&"profile.dev.package.ferroui-controls.incremental=true".to_string()));
        assert!(plan_with_pkg.cargo_config_args.contains(&"profile.dev.debug=0".to_string()));
    }

    #[test]
    fn no_split_incremental_omits_per_package_overrides() {
        let ws = sample_app_workspace();
        let opts = CacheOptions { disable_split_incremental: true, ..CacheOptions::default() };
        let plan = build_cargo_plan(&ws, Some(Path::new("/bin/sccache")), None, &opts);
        assert!(plan.cargo_config_args.contains(&"profile.dev.incremental=false".to_string()));
        assert!(!plan.cargo_config_args.iter().any(|a| a.contains(".package.")));
    }

    #[test]
    fn merge_basedirs_deduplicates_entries() {
        let ws = sample_app_workspace();
        let merged = merge_basedirs(&ws, Some("/work/my-app:/work/my-app/target:/other"));
        let sep = if cfg!(windows) { ';' } else { ':' };
        let parts: Vec<&str> = merged.split(sep).collect();
        assert_eq!(parts, vec!["/work/my-app", "/work/my-app/target", "/work/my-app/FerroUI", "/other"]);
    }

    #[test]
    fn parse_cargo_command_distinguishes_web_target_from_rust_triple() {
        let web_args: Vec<String> = ["--target", "web", "--debug", "--brotli", "--dry-run"]
            .into_iter()
            .map(str::to_string)
            .collect();
        let parsed = parse_cargo_command(CargoAction::Build, &web_args).unwrap();
        assert_eq!(parsed.target, BuildTarget::Web);
        assert!(parsed.dry_run);
        assert_eq!(parsed.passthrough, vec!["--debug", "--brotli"]);

        let triple_args: Vec<String> = ["--target", "x86_64-unknown-linux-gnu", "--locked"]
            .into_iter()
            .map(str::to_string)
            .collect();
        let parsed = parse_cargo_command(CargoAction::Build, &triple_args).unwrap();
        assert_eq!(parsed.target, BuildTarget::Desktop);
        assert_eq!(parsed.passthrough, vec!["--target", "x86_64-unknown-linux-gnu", "--locked"]);
    }

    #[test]
    fn parse_test_steps_and_shell_quoting() {
        let args: Vec<String> = [
            "--dry-run",
            "--step",
            "-p my-app --lib",
            "--step",
            "-p my-headless --test e2e",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        let parsed = parse_cargo_command(CargoAction::Test, &args).unwrap();
        assert_eq!(
            parsed.test_steps,
            vec![
                vec!["-p", "my-app", "--lib"],
                vec!["-p", "my-headless", "--test", "e2e"],
            ]
        );
        assert_eq!(split_shell_words("-p 'my app' --features \"a b\""), vec!["-p", "my app", "--features", "a b"]);
        assert_eq!(shell_quote("profile.dev.incremental=false"), "profile.dev.incremental=false");
        assert_eq!(shell_quote("with space"), "'with space'");
        let preview = format_shell_invocation(
            &[("RUSTC_WRAPPER".to_string(), "/bin/sccache".to_string())],
            "cargo",
            &["test".to_string(), "--locked".to_string()],
        );
        assert!(preview.contains("export RUSTC_WRAPPER=/bin/sccache"));
        assert!(preview.contains("cargo test --locked"));
    }

    #[test]
    fn coherence_helpers_match_ci_semantics() {
        let parsed = parse_tree_features(
            "ferroui-base v0.7.0 (/repo/src/FerroUI.Base) || markup-functions\n\
             ferroui-base v0.7.0 (/repo/src/FerroUI.Base) || markup-functions (*)\n\
             ferroui-base v0.7.0 (/repo/src/FerroUI.Base) || markup-functions \x1b[33m\x1b[2m(*)\x1b[39m\x1b[22m\n\
             bitflags v2.13.2 || std\n\
             displaydoc v0.2.7 (proc-macro) || default,std\n",
        );
        assert_eq!(parsed.get("ferroui-base v0.7.0").unwrap().len(), 1);
        assert!(parsed.contains_key("displaydoc v0.2.7"));

        let subgraph: BTreeSet<String> = ["bitflags v2.13.2".to_string(), "syn v3.0.6".to_string()].into();
        let mut trees = BTreeMap::new();
        trees.insert(
            "app".to_string(),
            BTreeMap::from([
                ("bitflags v2.13.2".to_string(), BTreeSet::from(["".to_string()])),
                ("syn v3.0.6".to_string(), BTreeSet::from(["default,fold".to_string()])),
            ]),
        );
        trees.insert(
            "desktop".to_string(),
            BTreeMap::from([
                ("bitflags v2.13.2".to_string(), BTreeSet::from(["std".to_string()])),
                (
                    "syn v3.0.6".to_string(),
                    BTreeSet::from(["default,fold,full".to_string(), "default,full".to_string()]),
                ),
            ]),
        );
        assert_eq!(check_target_normal_coherence(&subgraph, &trees).len(), 2);
        assert_eq!(check_host_preservation(&subgraph, "app", &trees).len(), 2);

        let dual = BTreeMap::from([(
            "app".to_string(),
            BTreeMap::from([(
                "ferroui-base v0.7.0".to_string(),
                BTreeSet::from(["full-themes".to_string(), "markup-functions".to_string()]),
            )]),
        )]);
        assert_eq!(check_single_root_unit("ferroui-base", &dual).len(), 1);

        let wasm_bad = BTreeMap::from([
            ("bitflags v2.13.2".to_string(), BTreeSet::from(["std".to_string()])),
            ("percent-encoding v2.3.2".to_string(), BTreeSet::from(["alloc,default,std".to_string()])),
        ]);
        assert_eq!(check_wasm_neutrality(&wasm_bad).len(), 2);
        assert_eq!(parse_group_spec("app=a,b").unwrap(), ("app".to_string(), vec!["a".to_string(), "b".to_string()]));
    }

    #[test]
    fn reads_pins_from_this_repository() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).unwrap();
        let pins = read_pins_from_dir(repo_root);
        assert!(pins.rust_msrv.is_some());
        assert!(pins.emsdk.is_some());
        assert!(pins.wasm_bindgen.is_some());
        assert_eq!(parse_minor("rustc 1.99.0 (hash 2026-01-01)"), Some((1, 99)));
        assert!(doctor::_check_path_helper(repo_root));
    }
}
