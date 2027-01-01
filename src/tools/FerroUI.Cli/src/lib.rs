//! Unified `ferroui` CLI parser and command dispatcher.
//!
//! Enforces `#![forbid(unsafe_code)]` with zero GUI/Skia/C++ dependencies.

#![forbid(unsafe_code)]

pub mod browser_wizard;
pub mod completions;
pub mod tui;

use ferroui_setup_core::config::{config_file_path, GlobalConfig};
use ferroui_setup_core::env::SystemProbeEnv;
use ferroui_setup_core::mcp::handle_jsonrpc_message;
use ferroui_setup_core::pins::find_ferroui_checkout;
use ferroui_setup_core::probes::{run_doctor, DoctorOptions, RendererKind, TargetFilter};
use ferroui_setup_core::remediation::{collect_plans, execute_plans, ExecutionOptions};
use ferroui_setup_core::scaffold::{
    add_item, scaffold_project, AddItemKind, DependencyMode, InitOptions, TemplateKind, ThemeKind,
};
use ferroui_setup_core::updater::{
    current_target_triple, run_update, CurlHttpTransport, UpdateChannel, UpdateOptions,
};
use ferroui_setup_core::wizard::{
    find_companion_gui_binary, resolve_frontend, WizardFrontend, WizardState,
};
use ferroui_setup_core::workspace_sync::sync_app_workspace;
use serde_json::{json, Value};
use std::env;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

const MAIN_HELP: &str = "\
ferroui — Unified FerroUI Developer CLI

USAGE:
    ferroui <COMMAND> [OPTIONS]

COMMANDS:
    doctor          Diagnose local toolchains, SDKs, renderers, cross-compile & signing
    setup           Run the 6-step guided setup wizard (Native GUI / Browser / Terminal)
    init            Scaffold a new FerroUI project hydrating saved global defaults
    add             Add a view, control, XAML item, or platform target to a project
    sync-workspace  Sync submodule Cargo.toml blocks (parity with sync-workspace.py)
    update          Check for and apply signed CLI updates (stable / nightly)
    config          Manage global config.toml (`get`, `set`, `list`, `path`, `reset`)
    completions     Generate shell completions (`bash`, `zsh`, `fish`, `powershell`)
    mcp             Start standalone zero-GUI stdio JSON-RPC 2.0 MCP server

OPTIONS:
    -h, --help      Print help information
    -V, --version   Print version information
";

/// Execute the `ferroui` CLI with arguments (excluding `argv[0]`).
pub fn run(args: &[String]) -> Result<u8, String> {
    let Some((cmd, rest)) = args.split_first() else {
        print!("{MAIN_HELP}");
        return Ok(0);
    };
    match cmd.as_str() {
        "-h" | "--help" | "help" => {
            print!("{MAIN_HELP}");
            Ok(0)
        }
        "-V" | "--version" => {
            println!("ferroui {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        "doctor" => cmd_doctor(rest),
        "setup" => cmd_setup(rest),
        "init" => cmd_init(rest),
        "add" => cmd_add(rest),
        "sync-workspace" => cmd_sync_workspace(rest),
        "update" => cmd_update(rest),
        "config" => cmd_config(rest),
        "completions" => cmd_completions(rest),
        "mcp" => cmd_mcp(rest),
        other => Err(format!("unknown command `{other}` (run `ferroui --help`)")),
    }
}

fn cmd_doctor(args: &[String]) -> Result<u8, String> {
    let mut opts = DoctorOptions::default();
    let mut json_out = false;
    let mut markdown_out = false;
    let mut copy_clip = false;
    let mut verbose = false;
    let mut fix = false;
    let mut dry_run = false;
    let mut yes = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "Usage: ferroui doctor [--target <all|desktop|macos|windows|linux|ios|android|browser|headless>] \
                     [--renderer <skia|vello|vello-hybrid|vello-gpu|progpu|progpu-rust|quartz|d2d>] \
                     [--interop] [--signing] [--cross] [--check-network] [--strict] \
                     [--json] [--markdown] [--copy] [--verbose] [--fix] [--dry-run] [--yes]"
                );
                return Ok(0);
            }
            "--target" => {
                i += 1;
                let v = args.get(i).ok_or("--target requires a value")?;
                for tok in v.split(',') {
                    opts.targets.push(TargetFilter::parse(tok)?);
                }
            }
            "--renderer" => {
                i += 1;
                let v = args.get(i).ok_or("--renderer requires a value")?;
                opts.renderers.push(RendererKind::parse(v)?);
            }
            "--interop" => opts.check_interop = true,
            "--signing" => opts.check_signing = true,
            "--cross" => opts.check_cross = true,
            "--check-network" => opts.check_network = true,
            "--strict" => opts.strict = true,
            "--json" => json_out = true,
            "--markdown" => markdown_out = true,
            "--copy" => copy_clip = true,
            "-v" | "--verbose" => verbose = true,
            "--fix" => fix = true,
            "--dry-run" => dry_run = true,
            "-y" | "--yes" => yes = true,
            other => return Err(format!("unknown option for `doctor`: {other}")),
        }
        i += 1;
    }

    let env = SystemProbeEnv::from_current_dir();
    let cfg = GlobalConfig::load_default().unwrap_or_default();
    let report = run_doctor(&env, &cfg, &opts);

    if json_out {
        println!("{}", report.to_json_pretty()?);
    } else if markdown_out {
        let md = report.to_redacted_markdown(&env);
        print!("{md}");
        if copy_clip {
            let _ = copy_to_clipboard(&md);
        }
    } else {
        let color = env::var("NO_COLOR").is_err();
        print!("{}", report.to_pretty_text(color, verbose));
        if copy_clip {
            let md = report.to_redacted_markdown(&env);
            let _ = copy_to_clipboard(&md);
        }
    }

    if fix {
        let plans = collect_plans(&report, false);
        if plans.is_empty() {
            if !json_out {
                println!("Nothing to fix.");
            }
            return Ok(report.exit_code(opts.strict));
        }
        if !yes && !dry_run {
            println!("Planned remediation steps:");
            for p in &plans {
                for cmd in p.preview_commands() {
                    println!("  $ {cmd}");
                }
            }
            print!("Apply these fixes now? [y/N]: ");
            let _ = io::stdout().flush();
            let mut ans = String::new();
            let _ = io::stdin().read_line(&mut ans);
            if !matches!(ans.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                return Ok(report.exit_code(opts.strict));
            }
        }
        let summary = execute_plans(
            &plans,
            &env,
            &cfg,
            &ExecutionOptions {
                dry_run,
                include_warnings: false,
                verify_after_step: !dry_run,
            },
            tui::print_remediation_event,
        );
        return Ok(if summary.failed == 0 { 0 } else { 1 });
    }

    Ok(report.exit_code(opts.strict))
}

fn cmd_setup(args: &[String]) -> Result<u8, String> {
    let mut explicit: Option<WizardFrontend> = None;
    let mut targets: Vec<TargetFilter> = Vec::new();
    let mut reset = false;
    let mut non_interactive = false;
    let mut dry_run = false;
    let mut auto_yes = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "Usage: ferroui setup [--gui | --browser | --cli] [--target <...>] \
                     [--reset] [--non-interactive] [--dry-run] [--yes]"
                );
                return Ok(0);
            }
            "--gui" => explicit = Some(WizardFrontend::Gui),
            "--browser" => explicit = Some(WizardFrontend::Browser),
            "--cli" => explicit = Some(WizardFrontend::Cli),
            "--target" => {
                i += 1;
                let v = args.get(i).ok_or("--target requires a value")?;
                for tok in v.split(',') {
                    targets.push(TargetFilter::parse(tok)?);
                }
            }
            "--reset" => reset = true,
            "--non-interactive" => non_interactive = true,
            "--dry-run" => dry_run = true,
            "-y" | "--yes" => auto_yes = true,
            other => return Err(format!("unknown option for `setup`: {other}")),
        }
        i += 1;
    }

    let env = SystemProbeEnv::from_current_dir();
    let cfg = if reset {
        GlobalConfig::default()
    } else {
        GlobalConfig::load_default().unwrap_or_default()
    };
    let mut state = WizardState::new(cfg);
    if !targets.is_empty() {
        state.selected_targets = targets;
    }

    let current_exe = env::current_exe().ok();
    let frontend = resolve_frontend(&env, explicit, non_interactive, current_exe.as_deref());

    match frontend {
        WizardFrontend::Gui => {
            if let Some(gui_bin) = find_companion_gui_binary(&env, current_exe.as_deref()) {
                let mut cmd = Command::new(&gui_bin);
                if dry_run {
                    cmd.arg("--dry-run");
                }
                for t in &state.selected_targets {
                    cmd.args(["--target", t.as_str()]);
                }
                match cmd.status() {
                    Ok(st) if st.success() => return Ok(0),
                    Ok(_) | Err(_) => {
                        eprintln!(
                            "note: native ferroui-setup-ui could not open; falling back to local browser wizard"
                        );
                    }
                }
            } else {
                eprintln!(
                    "note: ferroui-setup-ui companion binary not installed; falling back to local browser wizard"
                );
            }
            browser_wizard::run_browser_wizard(state, dry_run)
        }
        WizardFrontend::Browser => browser_wizard::run_browser_wizard(state, dry_run),
        WizardFrontend::Cli => tui::run_tui_setup(
            &mut state,
            &env,
            &tui::TuiSetupOptions { non_interactive, dry_run, auto_yes },
        ),
    }
}

fn cmd_init(args: &[String]) -> Result<u8, String> {
    let cfg = GlobalConfig::load_default().unwrap_or_default();
    let mut name: Option<String> = None;
    let mut dir_override: Option<PathBuf> = None;
    let mut template = TemplateKind::parse(&cfg.defaults.template).unwrap_or(TemplateKind::Rsx);
    let mut theme = ThemeKind::parse(&cfg.defaults.theme).unwrap_or(ThemeKind::Fluent);
    let mut renderer = RendererKind::parse(&cfg.defaults.renderer).unwrap_or(RendererKind::Skia);
    let mut mode = DependencyMode::parse(&cfg.defaults.dependency_mode).unwrap_or(DependencyMode::Crates);
    let mut ferroui_path: Option<PathBuf> = None;
    let mut no_git = false;
    let mut json_out = false;
    let mut _yes = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "Usage: ferroui init [name] [--dir <path>] \
                     [--template <rsx|builders|xaml-mvvm|xaml-codebehind|cross-platform|control-lib|https://...>] \
                     [--theme <fluent|winui3|material3|macos26|simple>] \
                     [--renderer <skia|vello|vello-hybrid|vello-gpu|progpu|progpu-rust|quartz|d2d>] \
                     [--mode <crates|submodule>] [--ferroui-path <path>] [--no-git] [--yes] [--json]"
                );
                return Ok(0);
            }
            "--dir" => {
                i += 1;
                dir_override = Some(PathBuf::from(args.get(i).ok_or("--dir requires a path")?));
            }
            "--template" => {
                i += 1;
                template = TemplateKind::parse(args.get(i).ok_or("--template requires a value")?)?;
            }
            "--theme" => {
                i += 1;
                theme = ThemeKind::parse(args.get(i).ok_or("--theme requires a value")?)?;
            }
            "--renderer" => {
                i += 1;
                renderer = RendererKind::parse(args.get(i).ok_or("--renderer requires a value")?)?;
            }
            "--mode" => {
                i += 1;
                mode = DependencyMode::parse(args.get(i).ok_or("--mode requires a value")?)?;
            }
            "--ferroui-path" => {
                i += 1;
                ferroui_path = Some(PathBuf::from(args.get(i).ok_or("--ferroui-path requires a path")?));
            }
            "--no-git" => no_git = true,
            "-y" | "--yes" => _yes = true,
            "--json" => json_out = true,
            arg if !arg.starts_with('-') && name.is_none() => name = Some(arg.to_string()),
            other => return Err(format!("unknown argument for `init`: {other}")),
        }
        i += 1;
    }

    let project_name = match name {
        Some(n) => n,
        None => {
            if _yes {
                "ferroui-app".to_string()
            } else {
                print!("Project name [ferroui-app]: ");
                let _ = io::stdout().flush();
                let mut line = String::new();
                let _ = io::stdin().read_line(&mut line);
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    "ferroui-app".to_string()
                } else {
                    trimmed.to_string()
                }
            }
        }
    };

    let cwd = env::current_dir().map_err(|e| format!("cannot get current dir: {e}"))?;
    let destination = dir_override.unwrap_or_else(|| cwd.join(&project_name));
    let ferroui_source_dir = ferroui_path.or_else(|| {
        if !cfg.toolchains.ferroui_repo_path.is_empty() {
            Some(PathBuf::from(&cfg.toolchains.ferroui_repo_path))
        } else {
            find_ferroui_checkout(&cwd)
        }
    });

    let result = scaffold_project(
        &InitOptions {
            name: project_name,
            destination,
            template,
            theme,
            renderer,
            mode,
            no_git,
            ferroui_source_dir,
            ferroui_version: None,
        },
        &cfg,
    )?;

    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&result).map_err(|e| format!("JSON error: {e}"))?
        );
    } else {
        println!("Created FerroUI project `{}` at {}", result.project_name, result.project_dir);
        println!("  Bundle ID: {}", result.bundle_id);
        println!("  Template:  {} (theme: {}, renderer: {}, mode: {})", result.template, result.theme, result.renderer, result.mode);
        println!("  Files:     {} file(s) generated", result.files_created.len());
        println!("\nNext steps:\n  cd {}\n  cargo run", result.project_dir);
    }
    Ok(0)
}

fn cmd_add(args: &[String]) -> Result<u8, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        println!(
            "Usage: ferroui add <view|control|window|user-control|templated-control|styles|resource-dictionary|target> <name>"
        );
        return Ok(0);
    }
    if args.len() < 2 {
        return Err("`ferroui add` requires `<kind> <name>`".into());
    }
    let kind = AddItemKind::parse(&args[0], &args[1])?;
    let cwd = env::current_dir().map_err(|e| format!("cannot get current dir: {e}"))?;
    let files = add_item(&cwd, kind, &args[1])?;
    for f in files {
        println!("  created {f}");
    }
    Ok(0)
}

fn cmd_sync_workspace(args: &[String]) -> Result<u8, String> {
    let mut check_only = false;
    let mut ferroui_path: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("Usage: ferroui sync-workspace [--check] [--ferroui-path <path>]");
                return Ok(0);
            }
            "--check" => check_only = true,
            "--ferroui-path" => {
                i += 1;
                ferroui_path = Some(PathBuf::from(args.get(i).ok_or("--ferroui-path requires a path")?));
            }
            other => return Err(format!("unknown option for `sync-workspace`: {other}")),
        }
        i += 1;
    }

    let cwd = env::current_dir().map_err(|e| format!("cannot get current dir: {e}"))?;
    let ferroui_root = ferroui_path.unwrap_or_else(|| cwd.join("FerroUI"));
    let res = sync_app_workspace(&cwd, &ferroui_root, check_only)?;
    if check_only {
        if res.in_sync {
            println!("Cargo.toml is in sync with {}", ferroui_root.display());
            Ok(0)
        } else {
            eprintln!("Cargo.toml is out of sync with {} (run `ferroui sync-workspace`)", ferroui_root.display());
            Ok(1)
        }
    } else {
        if res.updated {
            println!("Synchronized Cargo.toml from {}", ferroui_root.display());
        } else {
            println!("Cargo.toml already up to date.");
        }
        Ok(0)
    }
}

fn cmd_update(args: &[String]) -> Result<u8, String> {
    let cfg = GlobalConfig::load_default().unwrap_or_default();
    let mut channel = UpdateChannel::parse(&cfg.cli.update_channel).unwrap_or(UpdateChannel::Stable);
    let mut target_version: Option<String> = None;
    let mut allow_downgrade = false;
    let mut force = false;
    let mut check_only = false;
    let mut manifest_url: Option<String> = None;
    let mut public_key: Option<String> = None;
    let mut json_out = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "Usage: ferroui update [--check] [--channel <stable|nightly>] [--version <semver>] \
                     [--allow-downgrade] [--force] [--manifest-url <url>] [--public-key <key>] [--json]"
                );
                return Ok(0);
            }
            "--check" => check_only = true,
            "--channel" => {
                i += 1;
                channel = UpdateChannel::parse(args.get(i).ok_or("--channel requires stable or nightly")?)?;
            }
            "--version" => {
                i += 1;
                target_version = Some(args.get(i).ok_or("--version requires a semver")?.clone());
            }
            "--allow-downgrade" => allow_downgrade = true,
            "--force" => force = true,
            "--manifest-url" => {
                i += 1;
                manifest_url = Some(args.get(i).ok_or("--manifest-url requires a URL")?.clone());
            }
            "--public-key" => {
                i += 1;
                public_key = Some(args.get(i).ok_or("--public-key requires a key")?.clone());
            }
            "--json" => json_out = true,
            other => return Err(format!("unknown option for `update`: {other}")),
        }
        i += 1;
    }

    let current_exe = env::current_exe().map_err(|e| format!("cannot locate running executable: {e}"))?;
    let transport = CurlHttpTransport;
    let outcome = run_update(
        &transport,
        &UpdateOptions {
            channel,
            target_version,
            allow_downgrade,
            force,
            check_only,
            manifest_url,
            public_key,
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            target_triple: current_target_triple(),
            current_exe,
        },
        &[],
    )?;

    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&outcome).map_err(|e| format!("JSON error: {e}"))?
        );
    } else {
        println!("{}", outcome.message);
    }

    if check_only && outcome.update_available {
        return Ok(10);
    }
    Ok(0)
}

fn cmd_config(args: &[String]) -> Result<u8, String> {
    let mut json_out = false;
    let mut positional: Vec<&str> = Vec::new();
    for a in args {
        match a.as_str() {
            "-h" | "--help" => {
                println!("Usage: ferroui config <get <key> | set <key> <value> | list | path | reset> [--json]");
                return Ok(0);
            }
            "--json" => json_out = true,
            other => positional.push(other),
        }
    }
    let Some(&sub) = positional.first() else {
        return Err("`ferroui config` requires a subcommand: get, set, list, path, or reset".into());
    };
    let path = config_file_path();

    match sub {
        "path" => {
            if json_out {
                println!("{}", json!({ "path": path.display().to_string() }));
            } else {
                println!("{}", path.display());
            }
            Ok(0)
        }
        "list" => {
            let cfg = GlobalConfig::load_from(&path)?;
            if json_out {
                let mut map = serde_json::Map::new();
                for (k, v) in cfg.list_entries() {
                    map.insert(k, Value::String(v));
                }
                println!("{}", serde_json::to_string_pretty(&Value::Object(map)).unwrap());
            } else {
                for (k, v) in cfg.list_entries() {
                    println!("{k} = {v}");
                }
            }
            Ok(0)
        }
        "get" => {
            let key = positional.get(1).ok_or("`config get` requires a key")?;
            let cfg = GlobalConfig::load_from(&path)?;
            let val = cfg.get_key(key);
            if json_out {
                println!("{}", json!({ "key": key, "value": val }));
            } else if let Some(v) = val {
                println!("{v}");
            } else {
                return Err(format!("config key `{key}` not found"));
            }
            Ok(0)
        }
        "set" => {
            let key = positional.get(1).ok_or("`config set` requires `<key> <value>`")?;
            let val = positional.get(2).ok_or("`config set` requires `<key> <value>`")?;
            let mut cfg = GlobalConfig::load_from(&path)?;
            cfg.set_key(key, val)?;
            cfg.save_to(&path)?;
            if json_out {
                println!("{}", json!({ "key": key, "value": val, "saved": true }));
            } else {
                println!("Updated {key} = {val}");
            }
            Ok(0)
        }
        "reset" => {
            let cfg = GlobalConfig::default();
            cfg.save_to(&path)?;
            if json_out {
                println!("{}", json!({ "reset": true, "path": path.display().to_string() }));
            } else {
                println!("Reset global config to defaults at {}", path.display());
            }
            Ok(0)
        }
        other => Err(format!("unknown `config` action `{other}`")),
    }
}

fn cmd_completions(args: &[String]) -> Result<u8, String> {
    let Some(first) = args.first() else {
        return Err("usage: ferroui completions <bash|zsh|fish|powershell>".into());
    };
    if matches!(first.as_str(), "-h" | "--help") {
        println!("Usage: ferroui completions <bash|zsh|fish|powershell>");
        return Ok(0);
    }
    let shell = completions::Shell::parse(first)?;
    print!("{}", completions::generate_completions(shell));
    Ok(0)
}

fn cmd_mcp(args: &[String]) -> Result<u8, String> {
    let mut allow_writes = false;
    for a in args {
        match a.as_str() {
            "-h" | "--help" => {
                println!(
                    "Usage: ferroui mcp [--allow-write]\n\n\
                     Starts a zero-GUI stdio JSON-RPC 2.0 MCP server exposing `ferroui_doctor`,\n\
                     `ferroui_setup_plan`, `ferroui_config_get`, and `ferroui_init`.\n\
                     By default runs read-only; pass `--allow-write` to enable `ferroui_init`."
                );
                return Ok(0);
            }
            "--allow-write" => allow_writes = true,
            other => return Err(format!("unknown option for `mcp`: {other}")),
        }
    }

    let env = SystemProbeEnv::from_current_dir();
    let cfg = GlobalConfig::load_default().unwrap_or_default();
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines() {
        let line = line.map_err(|e| format!("stdin read error: {e}"))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                let _ = writeln!(stdout, "{err}");
                let _ = stdout.flush();
                continue;
            }
        };
        if let Some(resp) = handle_jsonrpc_message(&msg, &env, &cfg, allow_writes) {
            writeln!(stdout, "{resp}").map_err(|e| format!("stdout write error: {e}"))?;
            stdout.flush().map_err(|e| format!("stdout flush error: {e}"))?;
        }
    }
    Ok(0)
}

fn copy_to_clipboard(text: &str) -> Result<(), String> {
    let (cmd, args): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("pbcopy", &[])
    } else if cfg!(windows) {
        ("clip", &[])
    } else {
        ("xclip", &["-selection", "clipboard"])
    };
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("clipboard command `{cmd}` unavailable: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(text.as_bytes());
    }
    let _ = child.wait();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_help_version_completions_and_config_smoke() {
        assert_eq!(run(&["--help".into()]).unwrap(), 0);
        assert_eq!(run(&["--version".into()]).unwrap(), 0);
        for sh in ["bash", "zsh", "fish", "powershell"] {
            assert_eq!(run(&["completions".into(), sh.into()]).unwrap(), 0);
        }
        assert!(run(&["nonexistent-cmd".into()]).is_err());
    }
}
