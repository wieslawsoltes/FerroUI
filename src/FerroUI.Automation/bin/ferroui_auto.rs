//! Standalone `ferroui-auto` CLI for running `.fauto` / `.json` test scripts, inspecting live
//! FerroUI apps, capturing annotated screenshots, and generating HTML/JSON/JUnit reports.

use ferroui_automation::driver::{BrowserLaunchConfig, LaunchConfig};
use ferroui_automation::protocol::TreeKind;
use ferroui_automation::report::{CaseStatus, TestReport};
use ferroui_automation::script::ScriptSuite;
use ferroui_automation::session::Session;
use std::path::PathBuf;
use std::process::ExitCode;

fn print_usage() {
    eprintln!(
        "ferroui-auto — FerroUI Cross-Platform UI Automation CLI\n\
         \n\
         USAGE:\n\
           ferroui-auto run <script.fauto|script.json> [TARGET] [--out <dir>]\n\
           ferroui-auto inspect [TARGET] [--depth <n>]\n\
           ferroui-auto screenshot <out.png> [TARGET]\n\
           ferroui-auto audit [TARGET]\n\
         \n\
         TARGETS:\n\
           --connect <host:port> [--token <hex>]\n\
           --launch <executable> [--arg <arg>]...\n\
           --browser-site <dir> [--query <qs>]\n"
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        print_usage();
        return ExitCode::SUCCESS;
    }

    let sub = args[0].as_str();
    let mut connect_addr: Option<String> = None;
    let mut token: Option<String> = None;
    let mut launch_exe: Option<PathBuf> = None;
    let mut launch_args: Vec<String> = Vec::new();
    let mut browser_site: Option<PathBuf> = None;
    let mut browser_query = String::new();
    let mut out_dir = PathBuf::from("target/ferroui-auto");
    let mut depth: usize = 8;
    let mut positional: Vec<String> = Vec::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--connect" => {
                i += 1;
                connect_addr = args.get(i).cloned();
            }
            "--token" => {
                i += 1;
                token = args.get(i).cloned();
            }
            "--launch" => {
                i += 1;
                launch_exe = args.get(i).map(PathBuf::from);
            }
            "--arg" => {
                i += 1;
                if let Some(a) = args.get(i) {
                    launch_args.push(a.clone());
                }
            }
            "--browser-site" => {
                i += 1;
                browser_site = args.get(i).map(PathBuf::from);
            }
            "--query" => {
                i += 1;
                browser_query = args.get(i).cloned().unwrap_or_default();
            }
            "--out" => {
                i += 1;
                if let Some(d) = args.get(i) {
                    out_dir = PathBuf::from(d);
                }
            }
            "--depth" => {
                i += 1;
                if let Some(d) = args.get(i).and_then(|v| v.parse().ok()) {
                    depth = d;
                }
            }
            other => positional.push(other.to_owned()),
        }
        i += 1;
    }

    let session_res = if let Some(addr) = connect_addr {
        Session::connect_tcp(addr, token)
    } else if let Some(exe) = launch_exe {
        let mut cfg = LaunchConfig::new(exe);
        for a in launch_args {
            cfg = cfg.arg(a);
        }
        Session::launch_desktop(cfg)
    } else if let Some(site) = browser_site {
        Session::launch_browser(BrowserLaunchConfig::new(site).query(browser_query))
    } else {
        eprintln!("error: specify --connect, --launch, or --browser-site");
        return ExitCode::from(2);
    };

    let mut session = match session_res {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    match sub {
        "run" => {
            let Some(script_path) = positional.first() else {
                eprintln!("error: run requires a .fauto or .json script path");
                return ExitCode::from(2);
            };
            let source = match std::fs::read_to_string(script_path) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("error reading {script_path}: {e}");
                    return ExitCode::FAILURE;
                }
            };
            let suite = match ScriptSuite::parse(&source) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("error parsing {script_path}: {e}");
                    return ExitCode::FAILURE;
                }
            };
            let _ = std::fs::create_dir_all(&out_dir);
            let case = session.run_script(&suite, &out_dir);
            let passed = case.status == CaseStatus::Passed;
            let mut report = TestReport::new(
                suite.name,
                std::env::consts::OS,
                session.driver_name().to_owned(),
            );
            report.push(case);
            let _ = report.write_json(out_dir.join("report.json"));
            let _ = report.write_junit_xml(out_dir.join("junit.xml"));
            let _ = report.write_html(out_dir.join("report.html"));
            println!(
                "Report written to {} ({} passed, {} failed)",
                out_dir.display(),
                report.passed_count(),
                report.failed_count()
            );
            if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        "inspect" => match session.tree(TreeKind::Visual, depth) {
            Ok(tree) => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&tree).unwrap_or_default()
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        },
        "screenshot" => {
            let out = positional
                .first()
                .map(PathBuf::from)
                .unwrap_or_else(|| out_dir.join("screenshot.png"));
            match session.save_screenshot(&out) {
                Ok(img) => {
                    println!("Saved {}x{} screenshot to {}", img.width, img.height, out.display());
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "audit" => match session.visual_audit() {
            Ok(audit) => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&audit).unwrap_or_default()
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        },
        other => {
            eprintln!("unknown subcommand '{other}'");
            print_usage();
            ExitCode::from(2)
        }
    }
}
