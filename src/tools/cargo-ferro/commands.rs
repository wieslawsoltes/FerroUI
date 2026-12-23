//! Transparent `test`, `check`, `run`, and `build` wrappers over stock `cargo`
//! and `FerroUI/scripts/build-browser.sh`.

use std::env;
use std::path::PathBuf;
use std::process::Command;

use crate::sccache::{build_cargo_plan, format_shell_invocation, shell_quote, CacheOptions};
use crate::workspace::{find_on_path, locate_browser_tools_dir, WorkspaceInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CargoAction {
    Test,
    Check,
    Run,
    Build,
}

impl CargoAction {
    pub fn as_str(self) -> &'static str {
        match self {
            CargoAction::Test => "test",
            CargoAction::Check => "check",
            CargoAction::Run => "run",
            CargoAction::Build => "build",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildTarget {
    Desktop,
    Web,
}

#[derive(Debug, Clone)]
pub struct ParsedCargoCommand {
    pub action: CargoAction,
    pub target: BuildTarget,
    pub dry_run: bool,
    pub verbose: bool,
    pub cache: CacheOptions,
    pub tools_dir: Option<PathBuf>,
    pub serve_port: Option<u16>,
    pub test_steps: Vec<Vec<String>>,
    pub passthrough: Vec<String>,
}

pub fn parse_cargo_command(action: CargoAction, args: &[String]) -> Result<ParsedCargoCommand, String> {
    let mut target = BuildTarget::Desktop;
    let mut dry_run = false;
    let mut verbose = false;
    let mut cache = CacheOptions {
        disable_sccache: env::var("FERRO_NO_SCCACHE").is_ok_and(|v| v == "1"),
        ..CacheOptions::default()
    };
    let mut tools_dir = None;
    let mut serve_port = None;
    let mut test_steps = Vec::new();
    let mut passthrough = Vec::new();

    let mut iter = args.iter();
    let mut after_double_dash = false;
    while let Some(arg) = iter.next() {
        if after_double_dash {
            passthrough.push(arg.clone());
            continue;
        }
        match arg.as_str() {
            "--" => {
                after_double_dash = true;
                passthrough.push(arg.clone());
            }
            "--dry-run" => dry_run = true,
            "-v" | "--verbose" => verbose = true,
            "--no-sccache" => cache.disable_sccache = true,
            "--no-split-incremental" => cache.disable_split_incremental = true,
            "--build-tools" => cache.use_build_tools = true,
            "--fast-debug" => cache.fast_debug = true,
            "--incremental-pkg" => {
                let pkg = iter.next().ok_or("--incremental-pkg requires a package name")?;
                cache.incremental_packages.push(pkg.clone());
            }
            "--tools-dir" => {
                let dir = iter.next().ok_or("--tools-dir requires a path")?;
                tools_dir = Some(PathBuf::from(dir));
            }
            "--target" if matches!(action, CargoAction::Build | CargoAction::Run) => {
                let value = iter.next().ok_or("--target requires desktop, web, or a Cargo target triple")?;
                match value.as_str() {
                    "desktop" => target = BuildTarget::Desktop,
                    "web" | "browser" => target = BuildTarget::Web,
                    triple => {
                        // Forward raw Rust target triples straight to cargo.
                        passthrough.push("--target".to_string());
                        passthrough.push(triple.to_string());
                    }
                }
            }
            "--serve" if action == CargoAction::Run => {
                serve_port = Some(8080);
            }
            "--serve-port" if action == CargoAction::Run => {
                let value = iter.next().ok_or("--serve-port requires a port number")?;
                let port = value
                    .parse::<u16>()
                    .map_err(|_| format!("invalid port number {value:?}"))?;
                serve_port = Some(port);
            }
            "--step" if action == CargoAction::Test => {
                let value = iter.next().ok_or("--step requires an argument string")?;
                let tokens = split_shell_words(value);
                if tokens.is_empty() {
                    return Err("--step cannot be empty".to_string());
                }
                test_steps.push(tokens);
            }
            other => passthrough.push(other.to_string()),
        }
    }

    Ok(ParsedCargoCommand {
        action,
        target,
        dry_run,
        verbose,
        cache,
        tools_dir,
        serve_port,
        test_steps,
        passthrough,
    })
}

pub fn execute_cargo_command(ws: &WorkspaceInfo, parsed: &ParsedCargoCommand) -> Result<u8, String> {
    if parsed.target == BuildTarget::Web {
        return execute_web_command(ws, parsed);
    }

    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let sccache = find_on_path("sccache");
    let existing_basedirs = env::var("SCCACHE_BASEDIRS").ok();
    let plan = build_cargo_plan(ws, sccache.as_deref(), existing_basedirs.as_deref(), &parsed.cache);

    let invocations: Vec<Vec<String>> = if parsed.action == CargoAction::Test && !parsed.test_steps.is_empty() {
        parsed
            .test_steps
            .iter()
            .map(|step| {
                let mut argv = vec![parsed.action.as_str().to_string()];
                argv.extend(plan.cargo_config_args.clone());
                argv.extend(parsed.passthrough.clone());
                argv.extend(step.clone());
                argv
            })
            .collect()
    } else {
        let mut argv = vec![parsed.action.as_str().to_string()];
        argv.extend(plan.cargo_config_args.clone());
        argv.extend(parsed.passthrough.clone());
        vec![argv]
    };

    for (index, argv) in invocations.iter().enumerate() {
        if parsed.dry_run || parsed.verbose {
            if invocations.len() > 1 {
                println!("# step {}/{}", index + 1, invocations.len());
            }
            let text = format_shell_invocation(&plan.env_vars, &cargo, argv);
            if parsed.dry_run {
                println!("{text}");
                continue;
            } else {
                eprintln!("{text}");
            }
        }
        let mut cmd = Command::new(&cargo);
        cmd.args(argv).current_dir(&ws.workspace_root);
        for (k, v) in &plan.env_vars {
            cmd.env(k, v);
        }
        let status = cmd
            .status()
            .map_err(|e| format!("failed to execute `{cargo}`: {e}"))?;
        if !status.success() {
            return Ok(status.code().unwrap_or(1) as u8);
        }
    }

    Ok(0)
}

fn execute_web_command(ws: &WorkspaceInfo, parsed: &ParsedCargoCommand) -> Result<u8, String> {
    let ferroui = ws
        .ferroui_root
        .as_deref()
        .ok_or_else(|| "cannot locate FerroUI checkout (`./FerroUI` or `FERROUI_ROOT`) for --target web".to_string())?;
    let script = ferroui.join("scripts/build-browser.sh");
    if !script.is_file() {
        return Err(format!("missing browser build script at {}", script.display()));
    }

    let mut package: Option<String> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut script_args: Vec<String> = Vec::new();
    let mut iter = parsed.passthrough.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-p" | "--package" => {
                package = Some(iter.next().ok_or("-p/--package requires a package name")?.clone());
            }
            "--out" => {
                let value = iter.next().ok_or("--out requires a directory path")?.clone();
                out_dir = Some(PathBuf::from(&value));
                script_args.push("--out".to_string());
                script_args.push(value);
            }
            "--features" | "--brotli-quality" | "--editor-messages" => {
                let value = iter.next().ok_or_else(|| format!("{arg} requires a value"))?.clone();
                script_args.push(arg.clone());
                script_args.push(value);
            }
            "--debug" | "--debug-symbols" | "--unwind" | "--threads" | "--both" | "--brotli"
            | "--keep-raw-wasm" | "--no-default-features" | "--webapp-prebuilt" | "--reuse-webapp" => {
                script_args.push(arg.clone());
            }
            other if !other.starts_with('-') && package.is_none() => {
                package = Some(other.to_string());
            }
            other => {
                return Err(format!("unsupported argument for `--target web`: {other}"));
            }
        }
    }

    let package = package.or_else(|| guess_browser_package(ws)).ok_or_else(|| {
        "specify the browser package with `-p <package>` (or as a positional argument)".to_string()
    })?;

    let mut full_args = vec![package.clone()];
    full_args.extend(script_args);

    let mut env_vars = Vec::new();
    if !ws.is_ferroui_repo {
        env_vars.push((
            "FERROUI_BROWSER_WORKSPACE".to_string(),
            ws.workspace_root.display().to_string(),
        ));
    }

    let tools_dir = locate_browser_tools_dir(parsed.tools_dir.as_deref(), Some(ferroui));
    let build_cmd_str = format!(
        "{} {}",
        shell_quote(&script.display().to_string()),
        full_args.iter().map(|a| shell_quote(a)).collect::<Vec<_>>().join(" ")
    );
    let shell_command = match &tools_dir {
        Some(dir) => format!("source {} && {}", shell_quote(&dir.join("env.sh").display().to_string()), build_cmd_str),
        None => build_cmd_str,
    };

    if parsed.dry_run || parsed.verbose {
        let preview = format_shell_invocation(&env_vars, "bash", &["-euo".to_string(), "pipefail".to_string(), "-c".to_string(), shell_command.clone()]);
        if parsed.dry_run {
            println!("{preview}");
            if let Some(port) = parsed.serve_port {
                let serve_dir = out_dir
                    .clone()
                    .unwrap_or_else(|| ws.target_directory.join("browser").join(&package));
                println!("python3 -m http.server {port} --directory {}", shell_quote(&serve_dir.display().to_string()));
            }
            return Ok(0);
        } else {
            eprintln!("{preview}");
        }
    }

    let mut cmd = Command::new("bash");
    cmd.args(["-euo", "pipefail", "-c", &shell_command])
        .current_dir(&ws.workspace_root);
    for (k, v) in &env_vars {
        cmd.env(k, v);
    }
    let status = cmd
        .status()
        .map_err(|e| format!("failed to run browser build: {e}"))?;
    if !status.success() {
        return Ok(status.code().unwrap_or(1) as u8);
    }

    if let Some(port) = parsed.serve_port {
        let serve_dir = out_dir.unwrap_or_else(|| ws.target_directory.join("browser").join(&package));
        println!("Serving {} on http://127.0.0.1:{port}", serve_dir.display());
        let status = Command::new("python3")
            .args(["-m", "http.server", &port.to_string(), "--directory"])
            .arg(&serve_dir)
            .status()
            .map_err(|e| format!("failed to start python3 http.server: {e}"))?;
        return Ok(status.code().unwrap_or(1) as u8);
    }

    Ok(0)
}

fn guess_browser_package(ws: &WorkspaceInfo) -> Option<String> {
    let matches: Vec<&String> = ws
        .member_packages
        .iter()
        .filter(|name| name.ends_with("-browser") || name.ends_with("_browser"))
        .collect();
    if matches.len() == 1 {
        Some(matches[0].clone())
    } else {
        None
    }
}

pub fn split_shell_words(input: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '\\' if !in_single => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}
