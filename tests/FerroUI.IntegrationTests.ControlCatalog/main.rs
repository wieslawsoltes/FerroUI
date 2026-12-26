//! Unified cross-platform integration test runner for FerroUI ControlCatalog.
//!
//! Drives ControlCatalog through `ferroui-automation` across ALL 6 supported platforms + Headless CI:
//! - `--mode headless`  : In-process `FerroHeadlessPlatform` + pure-Rust `Vello` (fast deterministic CI)
//! - `--mode desktop`   : Launches `control-catalog-desktop` over loopback TCP + optional `--os-checks`
//! - `--mode browser`   : Launches Chrome/Chromium over native Rust CDP against built WASM site
//! - `--mode android`   : Connects over `adb forward` TCP + exercises native `adb` OS input/screencap
//! - `--mode ios`       : Connects over simulator loopback TCP + exercises `xcrun simctl` capture
//! - `--mode connect`   : Connects to any running app exposing `AutomationServer`

mod runner;
mod suites;

use ferroui_automation::prelude::*;
use runner::{ensure_output_dirs, SuiteConfig, SuiteContext};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

#[derive(Clone, Debug)]
struct CliArgs {
    mode: String,
    out_dir: PathBuf,
    filter: Option<String>,
    all_pages: bool,
    max_pages: Option<usize>,
    record_video: bool,
    os_checks: bool,
    appium_checks: bool,
    golden_checks: bool,
    golden_baselines: Option<PathBuf>,
    golden_mode: Option<GoldenMode>,
    exe: Option<PathBuf>,
    site: Option<PathBuf>,
    chrome: Option<PathBuf>,
    chrome_headless: bool,
    serial: Option<String>,
    udid: Option<String>,
    bundle_id: String,
    port: u16,
    addr: Option<String>,
    token: Option<String>,
    renderer: Option<String>,
    platform_label: Option<String>,
}

fn parse_args() -> CliArgs {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut cfg = CliArgs {
        mode: std::env::var("FERROUI_AUTO_MODE").unwrap_or_else(|_| "headless".to_owned()),
        out_dir: PathBuf::new(),
        filter: None,
        all_pages: true,
        max_pages: None,
        record_video: true,
        os_checks: false,
        appium_checks: true,
        golden_checks: true,
        golden_baselines: None,
        golden_mode: None,
        exe: None,
        site: None,
        chrome: None,
        chrome_headless: true,
        serial: None,
        udid: None,
        bundle_id: "org.ferroui.control-catalog".to_owned(),
        port: 9335,
        addr: None,
        token: None,
        renderer: None,
        platform_label: None,
    };

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--mode" if i + 1 < args.len() => {
                cfg.mode = args[i + 1].clone();
                i += 2;
            }
            "--out" if i + 1 < args.len() => {
                cfg.out_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--filter" if i + 1 < args.len() => {
                cfg.filter = Some(args[i + 1].clone());
                i += 2;
            }
            "--all-pages" => {
                cfg.all_pages = true;
                i += 1;
            }
            "--no-all-pages" => {
                cfg.all_pages = false;
                i += 1;
            }
            "--max-pages" if i + 1 < args.len() => {
                cfg.max_pages = args[i + 1].parse().ok();
                i += 2;
            }
            "--video" => {
                cfg.record_video = true;
                i += 1;
            }
            "--no-video" => {
                cfg.record_video = false;
                i += 1;
            }
            "--os-checks" => {
                cfg.os_checks = true;
                i += 1;
            }
            "--no-appium-checks" => {
                cfg.appium_checks = false;
                i += 1;
            }
            "--no-golden" => {
                cfg.golden_checks = false;
                i += 1;
            }
            "--golden-baselines" if i + 1 < args.len() => {
                cfg.golden_baselines = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--golden-mode" if i + 1 < args.len() => {
                cfg.golden_mode = Some(match args[i + 1].to_ascii_lowercase().as_str() {
                    "all" | "update" => GoldenMode::UpdateAll,
                    "missing" => GoldenMode::UpdateMissing,
                    "record" => GoldenMode::RecordOnly,
                    _ => GoldenMode::Verify,
                });
                i += 2;
            }
            "--exe" if i + 1 < args.len() => {
                cfg.exe = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--site" if i + 1 < args.len() => {
                cfg.site = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--chrome" if i + 1 < args.len() => {
                cfg.chrome = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--headed" => {
                cfg.chrome_headless = false;
                i += 1;
            }
            "--serial" if i + 1 < args.len() => {
                cfg.serial = Some(args[i + 1].clone());
                i += 2;
            }
            "--udid" if i + 1 < args.len() => {
                cfg.udid = Some(args[i + 1].clone());
                i += 2;
            }
            "--bundle-id" if i + 1 < args.len() => {
                cfg.bundle_id = args[i + 1].clone();
                i += 2;
            }
            "--port" if i + 1 < args.len() => {
                cfg.port = args[i + 1].parse().unwrap_or(9335);
                i += 2;
            }
            "--addr" if i + 1 < args.len() => {
                cfg.addr = Some(args[i + 1].clone());
                i += 2;
            }
            "--token" if i + 1 < args.len() => {
                cfg.token = Some(args[i + 1].clone());
                i += 2;
            }
            "--renderer" if i + 1 < args.len() => {
                cfg.renderer = Some(args[i + 1].clone());
                i += 2;
            }
            "--platform" if i + 1 < args.len() => {
                cfg.platform_label = Some(args[i + 1].clone());
                i += 2;
            }
            "--nocapture" | "--show-output" => {
                // Ignore standard cargo-test passthrough flags cleanly.
                i += 1;
            }
            "--help" | "-h" => {
                print_help();
                std::process::exit(0);
            }
            other => {
                // Treat bare positional argument (like `cargo test -- <filter>`) as a filter.
                if !other.starts_with('-') && cfg.filter.is_none() {
                    cfg.filter = Some(other.to_owned());
                }
                i += 1;
            }
        }
    }

    if cfg.out_dir.as_os_str().is_empty() {
        cfg.out_dir = PathBuf::from(format!("target/automation-reports/{}", cfg.mode));
    }
    cfg
}

fn print_help() {
    println!(
        "ControlCatalog Cross-Platform Integration Suite\n\n\
         USAGE:\n  catalog_suite [OPTIONS]\n\n\
         OPTIONS:\n\
           --mode <headless|desktop|browser|android|ios|connect>  Execution target (default: headless)\n\
           --out <dir>              Report & media output directory\n\
           --filter <substr>        Run only test cases matching substring\n\
           --all-pages / --no-all-pages  Enable/disable exhaustive ~170-page sweep (default: on)\n\
           --max-pages <n>          Limit number of pages visited in sweep\n\
           --video / --no-video     Record annotated highlight video (default: on)\n\
           --os-checks              Run native OS input/capture checks (desktop/android/ios)\n\
           --exe <path>             Desktop control-catalog-desktop executable\n\
           --renderer <name>        Pass --renderer <name> to desktop executable\n\
           --site <dir>             Built Browser WASM output directory\n\
           --chrome <path>          Explicit Chrome/Chromium binary path\n\
           --headed                 Launch Chrome with visible window instead of headless\n\
           --serial <id>            Android emulator/device adb serial\n\
           --udid <id>              iOS Simulator UDID\n\
           --port <n>               Device/simulator automation port (default: 9335)\n\
           --addr <host:port>       Connect to an already-running AutomationServer\n\
           --token <secret>         Optional bearer token\n\
           --platform <label>       Override platform label shown in reports"
    );
}

fn main() -> ExitCode {
    let args = parse_args();
    if let Err(e) = ensure_output_dirs(&args.out_dir) {
        eprintln!("failed to create output dir {}: {e}", args.out_dir.display());
        return ExitCode::FAILURE;
    }

    let platform_label = args.platform_label.clone().unwrap_or_else(|| {
        format!("{}-{}-{}", args.mode, std::env::consts::OS, std::env::consts::ARCH)
    });

    let suite_cfg = SuiteConfig {
        platform_label: platform_label.clone(),
        mode: args.mode.clone(),
        out_dir: args.out_dir.clone(),
        filter: args.filter.clone(),
        all_pages: args.all_pages,
        max_pages: args.max_pages,
        record_video: args.record_video,
        os_checks: args.os_checks,
        allow_resize: matches!(args.mode.as_str(), "headless" | "desktop" | "connect"),
        settle_delay: match args.mode.as_str() {
            "headless" => Duration::from_millis(0),
            "desktop" | "connect" => Duration::from_millis(45),
            "browser" => Duration::from_millis(90),
            "android" | "ios" => Duration::from_millis(120),
            _ => Duration::from_millis(50),
        },
    };

    println!("=========================================================================");
    println!(" FerroUI ControlCatalog Integration Suite");
    println!(" Mode     : {}", suite_cfg.mode);
    println!(" Platform : {}", suite_cfg.platform_label);
    println!(" Output   : {}", suite_cfg.out_dir.display());
    println!(" Sweep    : {} (max={:?})", suite_cfg.all_pages, suite_cfg.max_pages);
    println!(" Video    : {}", suite_cfg.record_video);
    println!(" OS Checks: {}", suite_cfg.os_checks);
    println!("=========================================================================");

    let outcome = match args.mode.as_str() {
        "headless" => run_headless(&args, &suite_cfg),
        "desktop" => run_desktop(&args, &suite_cfg),
        "browser" => run_browser(&args, &suite_cfg),
        "android" => run_android(&args, &suite_cfg),
        "ios" => run_ios(&args, &suite_cfg),
        "connect" => run_connect(&args, &suite_cfg),
        other => Err(AutomationError::invalid_input(format!(
            "unsupported --mode '{other}' (expected headless|desktop|browser|android|ios|connect)"
        ))),
    };

    match outcome {
        Ok(report) => {
            if let Err(e) = write_reports(&report, &suite_cfg.out_dir) {
                eprintln!("warning: failed writing report files: {e}");
            }
            println!("\n=========================================================================");
            println!(
                " RESULT [{}]: {} passed, {} failed, {} skipped ({:.2}s)",
                report.platform,
                report.passed_count(),
                report.failed_count(),
                report.skipped_count(),
                report.total_duration_ms as f64 / 1000.0
            );
            println!(" HTML Report : {}/report.html", suite_cfg.out_dir.display());
            println!(" JSON Report : {}/report.json", suite_cfg.out_dir.display());
            println!(" JUnit XML   : {}/junit.xml", suite_cfg.out_dir.display());
            println!("=========================================================================");
            if report.failed_count() == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(err) => {
            eprintln!("FATAL SUITE ERROR: {err}");
            ExitCode::FAILURE
        }
    }
}

fn write_reports(report: &TestReport, out_dir: &std::path::Path) -> Result<()> {
    report.write_json(out_dir.join("report.json"))?;
    report.write_junit_xml(out_dir.join("junit.xml"))?;
    report.write_html(out_dir.join("report.html"))?;
    Ok(())
}

fn execute_session_suite(
    session: &mut Session,
    cfg: &SuiteConfig,
    extra_os_hook: impl FnOnce(&mut SuiteContext<'_>),
) -> TestReport {
    if cfg.record_video {
        session.start_video(format!("ControlCatalog — {}", cfg.platform_label));
    }

    let mut ctx = SuiteContext::new(session, cfg);
    suites::run_all(&mut ctx);
    extra_os_hook(&mut ctx);

    // Finalize highlight video (lossless APNG always + optional MP4 via ffmpeg when available).
    if cfg.record_video && ctx.video_frames_captured > 0 {
        let apng_rel = "videos/catalog_tour.apng";
        let apng_abs = cfg.out_dir.join(apng_rel);
        match ctx.session.save_video(&apng_abs, VideoFormat::Apng) {
            Ok(art) => {
                let bytes = std::fs::metadata(&art.path).map(|m| m.len()).unwrap_or(0);
                println!(
                    "  [VIDEO] Saved {} ({} frames, {}x{}, {:.1} KB)",
                    apng_abs.display(),
                    art.frame_count,
                    art.width,
                    art.height,
                    bytes as f64 / 1024.0
                );
                // Attach video to a summary case so it shows in the HTML gallery.
                ctx.report.push(CaseReport {
                    name: "highlight_video_recording".to_owned(),
                    category: "media".to_owned(),
                    status: CaseStatus::Passed,
                    duration_ms: 0,
                    error: None,
                    distinct_colors: None,
                    steps: vec![StepRecord {
                        name: format!(
                            "Encoded {} frames ({}x{}) to lossless APNG",
                            art.frame_count, art.width, art.height
                        ),
                        duration_ms: 0,
                        ok: true,
                        detail: None,
                    }],
                    artifacts: vec![ArtifactRef {
                        kind: "video".to_owned(),
                        label: format!("ControlCatalog Tour ({} frames)", art.frame_count),
                        path: apng_rel.to_owned(),
                    }],
                    findings: Vec::new(),
                });
            }
            Err(e) => {
                eprintln!("  [WARN] Failed to save highlight APNG: {e}");
            }
        }
    }

    ctx.report
}

fn resolve_golden_mode(args: &CliArgs) -> GoldenMode {
    if let Some(m) = args.golden_mode {
        return m;
    }
    if std::env::var("FERROUI_UPDATE_GOLDENS").is_ok() {
        return GoldenMode::from_env();
    }
    // Default to UpdateMissing when no explicit baselines dir is given so first-time runs
    // establish baselines & SHA-256 manifest cleanly while verifying existing baselines strictly.
    if args.golden_baselines.is_some() {
        GoldenMode::Verify
    } else {
        GoldenMode::UpdateMissing
    }
}

fn run_desktop_os_checks(ctx: &mut SuiteContext<'_>) {
    if !ctx.config.os_checks {
        return;
    }
    let Some(backend) = ferroui_automation::os::native_os() else {
        ctx.record_skipped(
            "os_drivers",
            "native_os_readiness",
            "no native OS backend compiled for this target",
        );
        return;
    };
    suites::os_drivers::run_with_backend(
        ctx,
        backend.as_ref(),
        suites::os_drivers::OsCoordMapper::Desktop,
    );
}

#[cfg(feature = "headless")]
fn run_headless(args: &CliArgs, cfg: &SuiteConfig) -> Result<TestReport> {
    use ferroui_base::threading::CancellationToken;
    use ferroui_base::Ref;
    use ferroui_controls::{AppBuilder, Window};
    use ferroui_platform_integration::headless::{
        FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions,
        FerroTestApplicationAttribute, FerroTestAssembly, FerroTestIsolationAttribute,
        FerroTestIsolationLevel, HeadlessUnitTestSession,
    };
    use ferroui_platform_integration::VelloApplicationExtensions;

    static CATALOG_ASSEMBLY: FerroTestAssembly = FerroTestAssembly {
        name: "ferroui_control_catalog_integration_suite",
        test_application: Some(FerroTestApplicationAttribute::new(|| {
            AppBuilder::configure::<control_catalog::App>()
                .use_headless(FerroHeadlessPlatformOptions {
                    use_headless_drawing: false,
                    ..Default::default()
                })
                .use_vello()
                .after_setup(|_| {
                    control_catalog::register_automation_actions();
                })
        })),
        test_isolation: Some(FerroTestIsolationAttribute::new(
            FerroTestIsolationLevel::PerTest,
        )),
    };

    let cfg_owned = cfg.clone();
    let run_appium = args.appium_checks;
    let run_golden = args.golden_checks;
    let golden_baselines = args.golden_baselines.clone();
    let golden_mode = resolve_golden_mode(args);
    let test_session = HeadlessUnitTestSession::get_or_start_for_assembly(Some(&CATALOG_ASSEMBLY));
    let report = test_session
        .dispatch_result(
            move || -> Result<TestReport> {
                let window: Ref<Window> = control_catalog::MainWindow::new().upcast();
                window.set_data_context(Some(
                    control_catalog::view_models::MainWindowViewModel::new()
                        as ferroui_base::BoxedValue,
                ));
                window.set_width(1280.0);
                window.set_height(800.0);
                window.show();

                let driver = HeadlessDriver::for_root(&window).with_auto_pump_frames(2);
                driver.pump_frames(4);
                let mut session = Session::new(driver)
                    .with_timeout(Duration::from_secs(5))
                    .with_poll_interval(Duration::from_millis(5));

                let mut report = execute_session_suite(&mut session, &cfg_owned, move |ctx| {
                    if run_golden {
                        suites::golden_regression::run(ctx, golden_baselines, golden_mode);
                    }
                });
                if run_appium {
                    suites::appium_parity::run_with_boxed_driver(
                        &mut report,
                        &cfg_owned,
                        session.into_driver(),
                    );
                }
                window.close();
                Ok(report)
            },
            CancellationToken::none(),
        )
        .wait()
        .map_err(|_| AutomationError::transport("headless session task cancelled"))??;

    Ok(report)
}

#[cfg(not(feature = "headless"))]
fn run_headless(_args: &CliArgs, _cfg: &SuiteConfig) -> Result<TestReport> {
    Err(AutomationError::unsupported(
        "built without `headless` feature; recompile with default features or pass --mode desktop|browser|android|ios|connect",
    ))
}

fn run_desktop(args: &CliArgs, cfg: &SuiteConfig) -> Result<TestReport> {
    let exe = args.exe.clone().ok_or_else(|| {
        AutomationError::invalid_input("--mode desktop requires --exe <path-to-control-catalog-desktop>")
    })?;
    let mut launch = LaunchConfig::new(exe).startup_timeout(Duration::from_secs(60));
    if let Some(ref renderer) = args.renderer {
        launch = launch.arg("--renderer").arg(renderer.clone());
    }
    let tcp = TcpDriver::launch(launch)?;
    let addr = tcp.addr().to_owned();
    let token = tcp.token().map(ToOwned::to_owned);
    let mut session = Session::new(tcp)
        .with_timeout(Duration::from_secs(8))
        .with_poll_interval(Duration::from_millis(25));
    let run_appium = args.appium_checks;
    let run_golden = args.golden_checks;
    let golden_baselines = args.golden_baselines.clone();
    let golden_mode = resolve_golden_mode(args);
    Ok(execute_session_suite(&mut session, cfg, move |ctx| {
        if run_appium {
            suites::appium_parity::run_over_http(ctx, &addr, token.as_deref());
        }
        if run_golden {
            suites::golden_regression::run(ctx, golden_baselines, golden_mode);
        }
        run_desktop_os_checks(ctx);
    }))
}

fn run_browser(args: &CliArgs, cfg: &SuiteConfig) -> Result<TestReport> {
    let site = args.site.clone().ok_or_else(|| {
        AutomationError::invalid_input("--mode browser requires --site <path-to-built-wasm-dir>")
    })?;
    let mut launch = BrowserLaunchConfig::new(site)
        .headless(args.chrome_headless)
        .viewport(1280, 800)
        .startup_timeout(Duration::from_secs(90));
    if let Some(ref chrome) = args.chrome {
        launch = launch.chrome(chrome.clone());
    }
    let cdp = BrowserCdpDriver::launch(launch)?;
    let browser_os = cdp.os_backend();
    let mut session = Session::new(cdp)
        .with_timeout(Duration::from_secs(12))
        .with_poll_interval(Duration::from_millis(40));
    let run_appium = args.appium_checks;
    let run_golden = args.golden_checks;
    let golden_baselines = args.golden_baselines.clone();
    let golden_mode = resolve_golden_mode(args);
    let mut report = execute_session_suite(&mut session, cfg, move |ctx| {
        if run_golden {
            suites::golden_regression::run(ctx, golden_baselines, golden_mode);
        }
        suites::os_drivers::run_with_backend(
            ctx,
            &browser_os,
            suites::os_drivers::OsCoordMapper::Browser,
        );
    });
    if run_appium {
        suites::appium_parity::run_with_boxed_driver(&mut report, cfg, session.into_driver());
    }
    Ok(report)
}

fn run_android(args: &CliArgs, cfg: &SuiteConfig) -> Result<TestReport> {
    let serial = args.serial.clone().ok_or_else(|| {
        AutomationError::invalid_input("--mode android requires --serial <emulator-5554>")
    })?;
    let adb_bin = std::env::var("ADB")
        .or_else(|_| {
            std::env::var("ANDROID_HOME")
                .map(|h| format!("{h}/platform-tools/adb"))
        })
        .unwrap_or_else(|_| "adb".to_owned());

    let android_os = ferroui_automation::os::android::AndroidAdbBackend::new(&adb_bin, &serial);
    let token = args.token.clone();
    let android_drv = AndroidAdbDriver::connect(
        adb_bin,
        serial,
        args.port,
        args.token.clone(),
        Duration::from_secs(60),
    )?;
    let addr = android_drv.local_addr();
    let mut session = Session::new(android_drv)
        .with_timeout(Duration::from_secs(12))
        .with_poll_interval(Duration::from_millis(50));

    let run_appium = args.appium_checks;
    let run_golden = args.golden_checks;
    let golden_baselines = args.golden_baselines.clone();
    let golden_mode = resolve_golden_mode(args);
    Ok(execute_session_suite(&mut session, cfg, move |ctx| {
        if run_appium {
            suites::appium_parity::run_over_http(ctx, &addr, token.as_deref());
        }
        if run_golden {
            suites::golden_regression::run(ctx, golden_baselines, golden_mode);
        }
        suites::os_drivers::run_with_backend(
            ctx,
            &android_os,
            suites::os_drivers::OsCoordMapper::Android,
        );
    }))
}

fn run_ios(args: &CliArgs, cfg: &SuiteConfig) -> Result<TestReport> {
    let udid = args.udid.clone().ok_or_else(|| {
        AutomationError::invalid_input("--mode ios requires --udid <simulator-udid>")
    })?;
    let ios_os = ferroui_automation::os::ios::IosSimctlBackend::new(&udid);
    let addr = format!("127.0.0.1:{}", args.port);
    let token = args.token.clone();
    let mut session = Session::connect_ios(
        udid,
        args.bundle_id.clone(),
        args.port,
        args.token.clone(),
        Duration::from_secs(60),
    )?
    .with_timeout(Duration::from_secs(12))
    .with_poll_interval(Duration::from_millis(50));

    let run_appium = args.appium_checks;
    let run_golden = args.golden_checks;
    let golden_baselines = args.golden_baselines.clone();
    let golden_mode = resolve_golden_mode(args);
    Ok(execute_session_suite(&mut session, cfg, move |ctx| {
        if run_appium {
            suites::appium_parity::run_over_http(ctx, &addr, token.as_deref());
        }
        if run_golden {
            suites::golden_regression::run(ctx, golden_baselines, golden_mode);
        }
        suites::os_drivers::run_with_backend(
            ctx,
            &ios_os,
            suites::os_drivers::OsCoordMapper::IosSim(&ios_os),
        );
    }))
}

fn run_connect(args: &CliArgs, cfg: &SuiteConfig) -> Result<TestReport> {
    let addr = args.addr.clone().ok_or_else(|| {
        AutomationError::invalid_input("--mode connect requires --addr 127.0.0.1:<port>")
    })?;
    let token = args.token.clone();
    let mut session = Session::connect_tcp(&addr, args.token.clone())?
        .with_timeout(Duration::from_secs(10))
        .with_poll_interval(Duration::from_millis(25));
    let run_appium = args.appium_checks;
    let run_golden = args.golden_checks;
    let golden_baselines = args.golden_baselines.clone();
    let golden_mode = resolve_golden_mode(args);
    Ok(execute_session_suite(&mut session, cfg, move |ctx| {
        if run_appium {
            suites::appium_parity::run_over_http(ctx, &addr, token.as_deref());
        }
        if run_golden {
            suites::golden_regression::run(ctx, golden_baselines, golden_mode);
        }
        run_desktop_os_checks(ctx);
    }))
}
