//! Standalone `ferroui-auto` CLI for:
//! - Running `.fauto` / `.json` scripts (`run`)
//! - Inspecting live UI trees, screenshots, and WCAG visual audits (`inspect`, `screenshot`, `audit`)
//! - Hosting a 100% W3C WebDriver / Appium 2/3 REST HTTP server (`serve`)
//! - Managing Golden Visual Regression baselines & interactive review workbenches (`golden`)

use ferroui_automation::annotation::ImageBuffer;
use ferroui_automation::appium::AppiumServer;
use ferroui_automation::driver::{BrowserLaunchConfig, LaunchConfig};
use ferroui_automation::golden::{
    approve_from_results, compare_images, prune_orphaned_baselines, verify_manifest, GoldenOptions,
    GoldenReport, MaskRegion,
};
use ferroui_automation::protocol::{RectF, TreeKind};
use ferroui_automation::report::{CaseStatus, TestReport};
use ferroui_automation::script::ScriptSuite;
use ferroui_automation::session::Session;
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

fn print_usage() {
    eprintln!(
        "ferroui-auto — FerroUI Cross-Platform UI Automation, Appium Server & Golden CLI\n\
         \n\
         USAGE:\n\
           ferroui-auto run <script.fauto|script.json> [TARGET] [--out <dir>]\n\
           ferroui-auto inspect [TARGET] [--depth <n>]\n\
           ferroui-auto screenshot <out.png> [TARGET]\n\
           ferroui-auto audit [TARGET]\n\
           ferroui-auto serve [--port <4723>] [--app <exe> [--arg <arg>]... [--headless]] [--connect <host:port> [--token <hex>]] [--browser-site <dir>] [--cdp <url>]\n\
           ferroui-auto bridge (--launch <exe> [--arg <arg>]... [--headless] | --cdp <url> | --upstream <url>) [--port <9222>] [--chrome <path>] [--sync-ms <75>]\n\
           ferroui-auto golden compare <expected.png> <actual.png> [--diff <out.png>] [--sbs <out.png>] [--threshold <0.002>] [--color-threshold <0.10>] [--min-ssim <0.985>] [--mask x,y,w,h] [--no-aa]\n\
           ferroui-auto golden approve --results <golden_results.json> --baselines <dir> [--filter <substr>]\n\
           ferroui-auto golden report --results <golden_results.json> --out <golden_report.html>\n\
           ferroui-auto golden summary --results <golden_results.json>\n\
           ferroui-auto golden prune --results <golden_results.json> --baselines <dir> [--apply]\n\
           ferroui-auto golden check-manifest --baselines <dir>\n\
         \n\
         TARGETS:\n\
           --connect <host:port> [--token <hex>]\n\
           --launch <executable> [--arg <arg>]... [--headless]\n\
           --browser-site <dir> [--query <qs>]\n\
           --android <serial> [--port <9335>] [--token <hex>]\n\
           --ios <udid> [--bundle-id <id>] [--port <9335>] [--token <hex>]\n"
    );
}

fn next_flag_value<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str, ExitCode> {
    *i += 1;
    match args.get(*i) {
        Some(v) => Ok(v.as_str()),
        None => {
            eprintln!("error: flag '{flag}' requires a value");
            Err(ExitCode::from(2))
        }
    }
}

fn parse_flag_value<T: std::str::FromStr>(
    args: &[String],
    i: &mut usize,
    flag: &str,
) -> Result<T, ExitCode> {
    let raw = next_flag_value(args, i, flag)?;
    raw.parse::<T>().map_err(|_| {
        eprintln!("error: invalid value '{raw}' for '{flag}'");
        ExitCode::from(2)
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        return ExitCode::SUCCESS;
    }
    match args[0].as_str() {
        "-V" | "--version" => {
            println!("ferroui-auto {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        "-h" | "--help" | "help" => {
            print_usage();
            return ExitCode::SUCCESS;
        }
        "serve" => return run_serve(&args[1..]),
        "bridge" => return run_bridge(&args[1..]),
        "golden" => return run_golden(&args[1..]),
        _ => {}
    }

    let sub = args[0].as_str();
    let mut connect_addr: Option<String> = None;
    let mut token: Option<String> = None;
    let mut launch_exe: Option<PathBuf> = None;
    let mut launch_args: Vec<String> = Vec::new();
    let mut headless = false;
    let mut browser_site: Option<PathBuf> = None;
    let mut browser_query = String::new();
    let mut android_serial: Option<String> = None;
    let mut ios_udid: Option<String> = None;
    let mut bundle_id = "org.ferroui.control-catalog".to_owned();
    let mut mobile_port: u16 = 9335;
    let mut out_dir = PathBuf::from("target/ferroui-auto");
    let mut depth: usize = 8;
    let mut positional: Vec<String> = Vec::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_usage();
                return ExitCode::SUCCESS;
            }
            "--connect" => match next_flag_value(&args, &mut i, "--connect") {
                Ok(v) => connect_addr = Some(v.to_owned()),
                Err(code) => return code,
            },
            "--token" => match next_flag_value(&args, &mut i, "--token") {
                Ok(v) => token = Some(v.to_owned()),
                Err(code) => return code,
            },
            "--launch" => match next_flag_value(&args, &mut i, "--launch") {
                Ok(v) => launch_exe = Some(PathBuf::from(v)),
                Err(code) => return code,
            },
            "--arg" => match next_flag_value(&args, &mut i, "--arg") {
                Ok(v) => launch_args.push(v.to_owned()),
                Err(code) => return code,
            },
            "--headless" => {
                headless = true;
            }
            "--browser-site" => match next_flag_value(&args, &mut i, "--browser-site") {
                Ok(v) => browser_site = Some(PathBuf::from(v)),
                Err(code) => return code,
            },
            "--query" => match next_flag_value(&args, &mut i, "--query") {
                Ok(v) => browser_query = v.to_owned(),
                Err(code) => return code,
            },
            "--android" => match next_flag_value(&args, &mut i, "--android") {
                Ok(v) => android_serial = Some(v.to_owned()),
                Err(code) => return code,
            },
            "--ios" => match next_flag_value(&args, &mut i, "--ios") {
                Ok(v) => ios_udid = Some(v.to_owned()),
                Err(code) => return code,
            },
            "--bundle-id" => match next_flag_value(&args, &mut i, "--bundle-id") {
                Ok(v) => bundle_id = v.to_owned(),
                Err(code) => return code,
            },
            "--port" => match parse_flag_value::<u16>(&args, &mut i, "--port") {
                Ok(p) => mobile_port = p,
                Err(code) => return code,
            },
            "--out" => match next_flag_value(&args, &mut i, "--out") {
                Ok(v) => out_dir = PathBuf::from(v),
                Err(code) => return code,
            },
            "--depth" => match parse_flag_value::<usize>(&args, &mut i, "--depth") {
                Ok(d) => depth = d,
                Err(code) => return code,
            },
            other if other.starts_with('-') => {
                eprintln!("error: unknown flag '{other}'");
                print_usage();
                return ExitCode::from(2);
            }
            other => positional.push(other.to_owned()),
        }
        i += 1;
    }

    if !matches!(sub, "run" | "inspect" | "screenshot" | "audit") {
        eprintln!("unknown subcommand '{sub}'");
        print_usage();
        return ExitCode::from(2);
    }

    let session_res = if let Some(addr) = connect_addr {
        Session::connect_tcp(addr, token)
    } else if let Some(exe) = launch_exe {
        let mut cfg = LaunchConfig::new(exe);
        let has_headless_arg = launch_args.iter().any(|a| a == "--headless");
        for a in launch_args {
            cfg = cfg.arg(a);
        }
        if headless {
            if !has_headless_arg {
                cfg = cfg.arg("--headless");
            }
            cfg = cfg.env("FERROUI_HEADLESS", "1");
        }
        Session::launch_desktop(cfg)
    } else if let Some(site) = browser_site {
        Session::launch_browser(BrowserLaunchConfig::new(site).query(browser_query))
    } else if let Some(serial) = android_serial {
        let adb = std::env::var("ADB").unwrap_or_else(|_| "adb".to_owned());
        Session::connect_android(adb, serial, mobile_port, token, Duration::from_secs(30))
    } else if let Some(udid) = ios_udid {
        Session::connect_ios(udid, bundle_id, mobile_port, token, Duration::from_secs(30))
    } else {
        eprintln!("error: specify --connect, --launch, --browser-site, --android, or --ios");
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
                    println!(
                        "Saved {}x{} screenshot to {}",
                        img.width,
                        img.height,
                        out.display()
                    );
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
        _ => ExitCode::from(2),
    }
}

fn run_serve(args: &[String]) -> ExitCode {
    let mut port: u16 = 4723;
    let mut app_exe: Option<String> = None;
    let mut app_args: Vec<String> = Vec::new();
    let mut headless = false;
    let mut shutdown_on_stdin_eof = false;
    let mut connect_addr: Option<String> = None;
    let mut token: Option<String> = None;
    let mut browser_site: Option<String> = None;
    let mut cdp_endpoint: Option<String> = None;
    let mut allow_arbitrary_launch = false;
    let mut allowed_origins: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_usage();
                return ExitCode::SUCCESS;
            }
            "--port" => match parse_flag_value::<u16>(args, &mut i, "--port") {
                Ok(p) => port = p,
                Err(code) => return code,
            },
            "--app" | "--launch" => {
                let flag = args[i].as_str();
                match next_flag_value(args, &mut i, flag) {
                    Ok(v) => app_exe = Some(v.to_owned()),
                    Err(code) => return code,
                }
            }
            "--arg" => match next_flag_value(args, &mut i, "--arg") {
                Ok(v) => app_args.push(v.to_owned()),
                Err(code) => return code,
            },
            "--headless" => {
                headless = true;
            }
            "--shutdown-on-stdin-eof" => {
                shutdown_on_stdin_eof = true;
            }
            "--connect" => match next_flag_value(args, &mut i, "--connect") {
                Ok(v) => connect_addr = Some(v.to_owned()),
                Err(code) => return code,
            },
            "--token" => match next_flag_value(args, &mut i, "--token") {
                Ok(v) => token = Some(v.to_owned()),
                Err(code) => return code,
            },
            "--browser-site" => match next_flag_value(args, &mut i, "--browser-site") {
                Ok(v) => browser_site = Some(v.to_owned()),
                Err(code) => return code,
            },
            "--cdp" => match next_flag_value(args, &mut i, "--cdp") {
                Ok(v) => cdp_endpoint = Some(v.to_owned()),
                Err(code) => return code,
            },
            "--allow-arbitrary-launch" => {
                allow_arbitrary_launch = true;
            }
            "--allow-origin" => match next_flag_value(args, &mut i, "--allow-origin") {
                Ok(v) => allowed_origins.push(v.to_owned()),
                Err(code) => return code,
            },
            other => {
                eprintln!("error: unknown serve argument '{other}'");
                print_usage();
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    let mut caps = ferroui_automation::appium::Capabilities::new();
    let mut opts = serde_json::Map::new();
    if let Some(addr) = connect_addr {
        opts.insert("addr".to_owned(), serde_json::Value::String(addr));
    }
    if let Some(tok) = token {
        opts.insert("token".to_owned(), serde_json::Value::String(tok));
    }
    if let Some(site) = browser_site {
        opts.insert("siteDir".to_owned(), serde_json::Value::String(site));
    }
    if let Some(exe) = app_exe {
        opts.insert("app".to_owned(), serde_json::Value::String(exe));
    }
    if !app_args.is_empty() {
        opts.insert(
            "args".to_owned(),
            serde_json::Value::Array(app_args.into_iter().map(serde_json::Value::String).collect()),
        );
    }
    if headless {
        opts.insert("headless".to_owned(), serde_json::Value::Bool(true));
    }
    if let Some(cdp) = cdp_endpoint {
        opts.insert("cdpEndpoint".to_owned(), serde_json::Value::String(cdp));
    }
    if !opts.is_empty() {
        caps = caps.ferroui_options(serde_json::Value::Object(opts));
    }

    let mut dispatcher = ferroui_automation::appium::AppiumDispatcher::new()
        .with_allow_arbitrary_launch(allow_arbitrary_launch)
        .with_allowed_origins(allowed_origins);
    if !caps.always_match.is_empty() {
        dispatcher = dispatcher.with_default_capabilities(caps);
    }
    let server = AppiumServer::start_with_dispatcher(port, std::sync::Arc::new(dispatcher));
    let server = match server {
        Ok(s) => s,
        Err(e) => {
            eprintln!("failed to start W3C WebDriver / BiDi server on port {port}: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("FERROUI_WEBDRIVER_URL={}", server.base_url());
    println!("FERROUI_BIDI_WS={}", server.bidi_ws_url());
    eprintln!(
        "FerroUI W3C WebDriver (Classic + BiDi) / Appium 2/3 server listening on {} (BiDi: {})",
        server.base_url(),
        server.bidi_ws_url()
    );
    eprintln!("Press Ctrl+C to stop.");
    wait_for_shutdown_signal(shutdown_on_stdin_eof);
    server.stop();
    drop(server);
    ExitCode::SUCCESS
}

static SHUTDOWN_REQUESTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn handle_termination_signal(_sig: libc::c_int) {
    SHUTDOWN_REQUESTED.store(true, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(windows)]
unsafe extern "system" fn handle_console_ctrl(_ctrl_type: u32) -> i32 {
    SHUTDOWN_REQUESTED.store(true, std::sync::atomic::Ordering::Relaxed);
    1
}

#[cfg(windows)]
extern "system" {
    fn SetConsoleCtrlHandler(
        handler: Option<unsafe extern "system" fn(u32) -> i32>,
        add: i32,
    ) -> i32;
}

fn wait_for_shutdown_signal(shutdown_on_stdin_eof: bool) {
    SHUTDOWN_REQUESTED.store(false, std::sync::atomic::Ordering::Release);
    #[cfg(unix)]
    unsafe {
        libc::signal(
            libc::SIGINT,
            handle_termination_signal as *const () as libc::sighandler_t,
        );
        libc::signal(
            libc::SIGTERM,
            handle_termination_signal as *const () as libc::sighandler_t,
        );
    }
    #[cfg(windows)]
    unsafe {
        SetConsoleCtrlHandler(Some(handle_console_ctrl), 1);
    }
    if shutdown_on_stdin_eof {
        let _ = thread::Builder::new()
            .name("FerroUI Stdin EOF Watch".to_owned())
            .spawn(|| {
                use std::io::Read as _;
                let mut stdin = std::io::stdin().lock();
                let mut buf = [0u8; 64];
                loop {
                    match stdin.read(&mut buf) {
                        Ok(0) | Err(_) => {
                            SHUTDOWN_REQUESTED.store(true, std::sync::atomic::Ordering::Release);
                            break;
                        }
                        Ok(_) => {}
                    }
                }
            });
    }
    while !SHUTDOWN_REQUESTED.load(std::sync::atomic::Ordering::Acquire) {
        thread::sleep(Duration::from_millis(50));
    }
}

fn run_bridge(args: &[String]) -> ExitCode {
    use ferroui_automation::cdp_bridge::{CdpBridgeConfig, CdpBridgeServer};

    let mut port: u16 = 9222;
    let mut cdp_url: Option<String> = None;
    let mut launch_exe: Option<PathBuf> = None;
    let mut launch_args: Vec<String> = Vec::new();
    let mut headless = false;
    let mut shutdown_on_stdin_eof = false;
    let mut chrome_path: Option<PathBuf> = None;
    let mut sync_ms: Option<u64> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_usage();
                return ExitCode::SUCCESS;
            }
            "--port" => match parse_flag_value::<u16>(args, &mut i, "--port") {
                Ok(p) => port = p,
                Err(code) => return code,
            },
            "--cdp" | "--upstream" => {
                let flag = args[i].as_str();
                match next_flag_value(args, &mut i, flag) {
                    Ok(v) => cdp_url = Some(v.to_owned()),
                    Err(code) => return code,
                }
            }
            "--launch" | "--app" => {
                let flag = args[i].as_str();
                match next_flag_value(args, &mut i, flag) {
                    Ok(v) => launch_exe = Some(PathBuf::from(v)),
                    Err(code) => return code,
                }
            }
            "--arg" => match next_flag_value(args, &mut i, "--arg") {
                Ok(v) => launch_args.push(v.to_owned()),
                Err(code) => return code,
            },
            "--headless" => {
                headless = true;
            }
            "--shutdown-on-stdin-eof" => {
                shutdown_on_stdin_eof = true;
            }
            "--chrome" => match next_flag_value(args, &mut i, "--chrome") {
                Ok(v) => chrome_path = Some(PathBuf::from(v)),
                Err(code) => return code,
            },
            "--sync-ms" => match parse_flag_value::<u64>(args, &mut i, "--sync-ms") {
                Ok(ms) => sync_ms = Some(ms.max(10)),
                Err(code) => return code,
            },
            other => {
                eprintln!("error: unknown bridge argument '{other}'");
                print_usage();
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    let mut config = if let Some(exe) = launch_exe {
        let mut launch = LaunchConfig::new(exe);
        let mut has_headless = false;
        for a in launch_args {
            if a == "--headless" {
                has_headless = true;
            }
            launch = launch.arg(a);
        }
        if headless {
            if !has_headless {
                launch = launch.arg("--headless");
            }
            launch = launch.env("FERROUI_HEADLESS", "1");
        }
        CdpBridgeConfig::launch(launch)
    } else if let Some(url) = cdp_url {
        CdpBridgeConfig::connect(url)
    } else {
        eprintln!(
            "error: `ferroui-auto bridge` requires `--launch <executable>` or `--cdp <url>` / `--upstream <url>`"
        );
        return ExitCode::from(2);
    };
    config = config.listen_port(port);
    if let Some(chrome) = chrome_path {
        config = config.chrome_executable(chrome);
    }
    if let Some(ms) = sync_ms {
        config = config.sync_interval(Duration::from_millis(ms));
    }

    let server = match CdpBridgeServer::start(config) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("failed to start FerroUI Semantic CDP Projection Bridge: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("FERROUI_CDP_BRIDGE_URL={}", server.http_url());
    println!("FERROUI_CDP_BRIDGE_WS={}", server.browser_ws_url());
    eprintln!(
        "FerroUI Semantic CDP Projection Bridge ready at {} (backing FerroUI CDP: {})",
        server.http_url(),
        server.ferroui_cdp_url()
    );
    eprintln!("Connect Playwright with chromium.connectOverCDP(\"{}\") or Puppeteer with puppeteer.connect({{ browserURL: \"{}\" }})", server.http_url(), server.http_url());
    eprintln!("Press Ctrl+C to stop.");
    wait_for_shutdown_signal(shutdown_on_stdin_eof);
    server.stop();
    drop(server);
    ExitCode::SUCCESS
}

fn run_golden(args: &[String]) -> ExitCode {
    let Some(sub) = args.first().map(String::as_str) else {
        print_usage();
        return ExitCode::from(2);
    };
    if matches!(sub, "-h" | "--help") {
        print_usage();
        return ExitCode::SUCCESS;
    }
    let rest = &args[1..];
    match sub {
        "compare" => {
            let mut pos = Vec::new();
            let mut diff_out: Option<PathBuf> = None;
            let mut sbs_out: Option<PathBuf> = None;
            let mut opts = GoldenOptions::default();
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "-h" | "--help" => {
                        print_usage();
                        return ExitCode::SUCCESS;
                    }
                    "--diff" => match next_flag_value(rest, &mut i, "--diff") {
                        Ok(v) => diff_out = Some(PathBuf::from(v)),
                        Err(code) => return code,
                    },
                    "--sbs" => match next_flag_value(rest, &mut i, "--sbs") {
                        Ok(v) => sbs_out = Some(PathBuf::from(v)),
                        Err(code) => return code,
                    },
                    "--threshold" => match parse_flag_value::<f64>(rest, &mut i, "--threshold") {
                        Ok(v) => opts.max_mismatch_ratio = v,
                        Err(code) => return code,
                    },
                    "--color-threshold" => {
                        match parse_flag_value::<f64>(rest, &mut i, "--color-threshold") {
                            Ok(v) => opts.color_threshold = v,
                            Err(code) => return code,
                        }
                    }
                    "--mask" => {
                        let spec = match next_flag_value(rest, &mut i, "--mask") {
                            Ok(v) => v,
                            Err(code) => return code,
                        };
                        let nums: Vec<f64> = spec
                            .split(',')
                            .filter_map(|p| p.trim().parse::<f64>().ok())
                            .collect();
                        if nums.len() != 4 {
                            eprintln!("error: --mask expects 4 comma-separated numbers x,y,w,h (got '{spec}')");
                            return ExitCode::from(2);
                        }
                        opts.masks.push(MaskRegion::new(
                            RectF::new(nums[0], nums[1], nums[2], nums[3]),
                            "cli",
                        ));
                    }
                    "--min-ssim" => match parse_flag_value::<f64>(rest, &mut i, "--min-ssim") {
                        Ok(v) => opts.min_ssim = v,
                        Err(code) => return code,
                    },
                    "--no-aa" => opts.ignore_antialiasing = false,
                    other if other.starts_with('-') => {
                        eprintln!("error: unknown golden compare flag '{other}'");
                        return ExitCode::from(2);
                    }
                    other => pos.push(other.to_owned()),
                }
                i += 1;
            }
            if pos.len() < 2 {
                eprintln!("usage: ferroui-auto golden compare <expected.png> <actual.png>");
                return ExitCode::from(2);
            }
            let exp = match std::fs::read(&pos[0]).and_then(|b| {
                ImageBuffer::from_png(&b).map_err(|e| std::io::Error::other(e.to_string()))
            }) {
                Ok(img) => img,
                Err(e) => {
                    eprintln!("error reading {}: {e}", pos[0]);
                    return ExitCode::FAILURE;
                }
            };
            let act = match std::fs::read(&pos[1]).and_then(|b| {
                ImageBuffer::from_png(&b).map_err(|e| std::io::Error::other(e.to_string()))
            }) {
                Ok(img) => img,
                Err(e) => {
                    eprintln!("error reading {}: {e}", pos[1]);
                    return ExitCode::FAILURE;
                }
            };
            let cmp = compare_images(&exp, &act, &opts);
            if let Some(p) = diff_out {
                let _ = cmp.diff_image.save_png(p);
            }
            if let Some(p) = sbs_out {
                let _ = cmp.side_by_side_image.save_png(p);
            }
            println!(
                "{} | size={}x{} | diff={} px ({:.4}%) | aa_ignored={} | ssim={:.4}",
                if cmp.passed { "PASS" } else { "FAIL" },
                cmp.width,
                cmp.height,
                cmp.diff_pixels,
                cmp.mismatch_ratio * 100.0,
                cmp.aa_pixels_ignored,
                cmp.ssim
            );
            if cmp.passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        "approve" => {
            let mut results: Option<PathBuf> = None;
            let mut baselines: Option<PathBuf> = None;
            let mut filter: Option<String> = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "-h" | "--help" => {
                        print_usage();
                        return ExitCode::SUCCESS;
                    }
                    "--results" => match next_flag_value(rest, &mut i, "--results") {
                        Ok(v) => results = Some(PathBuf::from(v)),
                        Err(code) => return code,
                    },
                    "--baselines" => match next_flag_value(rest, &mut i, "--baselines") {
                        Ok(v) => baselines = Some(PathBuf::from(v)),
                        Err(code) => return code,
                    },
                    "--filter" => match next_flag_value(rest, &mut i, "--filter") {
                        Ok(v) => filter = Some(v.to_owned()),
                        Err(code) => return code,
                    },
                    other => {
                        eprintln!("error: unknown golden approve argument '{other}'");
                        return ExitCode::from(2);
                    }
                }
                i += 1;
            }
            let (Some(res), Some(base)) = (results, baselines) else {
                eprintln!("usage: ferroui-auto golden approve --results <json> --baselines <dir>");
                return ExitCode::from(2);
            };
            match approve_from_results(&res, &base, filter.as_deref()) {
                Ok(n) => {
                    println!("Approved {n} golden baseline(s) into {}", base.display());
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "report" => {
            let mut results: Option<PathBuf> = None;
            let mut out = PathBuf::from("golden_report.html");
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "-h" | "--help" => {
                        print_usage();
                        return ExitCode::SUCCESS;
                    }
                    "--results" => match next_flag_value(rest, &mut i, "--results") {
                        Ok(v) => results = Some(PathBuf::from(v)),
                        Err(code) => return code,
                    },
                    "--out" => match next_flag_value(rest, &mut i, "--out") {
                        Ok(v) => out = PathBuf::from(v),
                        Err(code) => return code,
                    },
                    other => {
                        eprintln!("error: unknown golden report argument '{other}'");
                        return ExitCode::from(2);
                    }
                }
                i += 1;
            }
            let Some(res) = results else {
                eprintln!("usage: ferroui-auto golden report --results <json> --out <html-path>");
                return ExitCode::from(2);
            };
            let text = match std::fs::read_to_string(&res) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("error reading {}: {e}", res.display());
                    return ExitCode::FAILURE;
                }
            };
            let rep: GoldenReport = match serde_json::from_str(&text) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("error parsing {}: {e}", res.display());
                    return ExitCode::FAILURE;
                }
            };
            match rep.write_html(&out) {
                Ok(()) => {
                    println!("Wrote interactive Golden Workbench to {}", out.display());
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "summary" => {
            let mut results: Option<PathBuf> = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "-h" | "--help" => {
                        print_usage();
                        return ExitCode::SUCCESS;
                    }
                    "--results" => match next_flag_value(rest, &mut i, "--results") {
                        Ok(v) => results = Some(PathBuf::from(v)),
                        Err(code) => return code,
                    },
                    other => {
                        eprintln!("error: unknown golden summary argument '{other}'");
                        return ExitCode::from(2);
                    }
                }
                i += 1;
            }
            let Some(res) = results else {
                eprintln!("usage: ferroui-auto golden summary --results <golden_results.json>");
                return ExitCode::from(2);
            };
            let text = match std::fs::read_to_string(&res) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("error reading {}: {e}", res.display());
                    return ExitCode::FAILURE;
                }
            };
            let rep: GoldenReport = match serde_json::from_str(&text) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("error parsing {}: {e}", res.display());
                    return ExitCode::FAILURE;
                }
            };
            print!("{}", rep.to_github_markdown());
            if rep.failed_count() == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        "prune" => {
            let mut results: Option<PathBuf> = None;
            let mut baselines: Option<PathBuf> = None;
            let mut apply = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "-h" | "--help" => {
                        print_usage();
                        return ExitCode::SUCCESS;
                    }
                    "--results" => match next_flag_value(rest, &mut i, "--results") {
                        Ok(v) => results = Some(PathBuf::from(v)),
                        Err(code) => return code,
                    },
                    "--baselines" => match next_flag_value(rest, &mut i, "--baselines") {
                        Ok(v) => baselines = Some(PathBuf::from(v)),
                        Err(code) => return code,
                    },
                    "--apply" => apply = true,
                    other => {
                        eprintln!("error: unknown golden prune argument '{other}'");
                        return ExitCode::from(2);
                    }
                }
                i += 1;
            }
            let (Some(res), Some(base)) = (results, baselines) else {
                eprintln!("usage: ferroui-auto golden prune --results <json> --baselines <dir> [--apply]");
                return ExitCode::from(2);
            };
            match prune_orphaned_baselines(&base, &res, !apply) {
                Ok(orphans) => {
                    for o in &orphans {
                        println!("{} {o}", if apply { "REMOVED" } else { "ORPHAN" });
                    }
                    println!(
                        "{} orphaned baseline(s) {}",
                        orphans.len(),
                        if apply { "removed" } else { "found (pass --apply to delete)" }
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "check-manifest" => {
            let mut baselines: Option<PathBuf> = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "-h" | "--help" => {
                        print_usage();
                        return ExitCode::SUCCESS;
                    }
                    "--baselines" => match next_flag_value(rest, &mut i, "--baselines") {
                        Ok(v) => baselines = Some(PathBuf::from(v)),
                        Err(code) => return code,
                    },
                    other => {
                        eprintln!("error: unknown golden check-manifest argument '{other}'");
                        return ExitCode::from(2);
                    }
                }
                i += 1;
            }
            let Some(base) = baselines else {
                eprintln!("usage: ferroui-auto golden check-manifest --baselines <dir>");
                return ExitCode::from(2);
            };
            match verify_manifest(&base) {
                Ok(issues) if issues.is_empty() => {
                    println!("Manifest OK in {}", base.display());
                    ExitCode::SUCCESS
                }
                Ok(issues) => {
                    for issue in issues {
                        eprintln!("MANIFEST ERROR: {issue}");
                    }
                    ExitCode::FAILURE
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        other => {
            eprintln!("unknown golden subcommand '{other}'");
            print_usage();
            ExitCode::from(2)
        }
    }
}
