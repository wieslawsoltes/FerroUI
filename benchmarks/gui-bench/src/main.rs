//! `ferroui-gui-bench`: FerroUI implementation of `huacnlee/gui-bench` across all rendering
//! backends and platforms.
//!
//! Two modes:
//! 1. **Standard `huacnlee/gui-bench` windowed mode** (drop-in for Linux `fakeland`, macOS, Windows):
//!    `ferroui-gui-bench --scenario app|list --rows N`
//!    Selects backend via `FERROUI_RENDERER=skia|progpu|progpu-rust|quartz|quartz-metal|vello|vello-hybrid|vello-gpu`.
//! 2. **Deterministic cross-backend automated benchmark mode**:
//!    `ferroui-gui-bench --bench --scenario app|list --rows N --backend skia|progpu|progpu-rust|quartz-metal|vello-gpu|vello-hybrid|vello|quartz --surface metal|raster [--verify-pixels] [--dump-frame out.pam] [--json out.json]`

use ferroui_gui_bench::app_ui::AppDashboard;
use ferroui_gui_bench::bench::{run_benchmark, BenchConfig, SurfaceKind};
use ferroui_gui_bench::list_ui::ListDashboard;
use ferroui_gui_bench::spec::{Scenario, WINDOW_HEIGHT, WINDOW_WIDTH};

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let mut bench_mode = false;
    let mut scenario_name = "app".to_string();
    let mut rows: usize = 100;
    let mut backend = std::env::var("FERROUI_RENDERER").unwrap_or_else(|_| "skia".to_string());
    let mut surface = if cfg!(target_os = "macos") { SurfaceKind::Metal } else { SurfaceKind::Raster };
    let mut scaling: f64 = 1.0;
    let mut iterations: usize = 5;
    let mut verify_pixels = false;
    let mut dump_frame: Option<String> = None;
    let mut json_out: Option<String> = None;

    while let Some(arg) = args.next() {
        let (opt, inline) = match arg.split_once('=') {
            Some((k, v)) => (k.to_string(), Some(v.to_string())),
            None => (arg, None),
        };
        let mut take_val = |name: &str| -> String {
            inline.clone().or_else(|| args.next()).unwrap_or_else(|| {
                eprintln!("ferroui-gui-bench: {name} requires a value");
                std::process::exit(2);
            })
        };
        match opt.as_str() {
            "--bench" => bench_mode = true,
            "--scenario" => scenario_name = take_val("--scenario"),
            "--rows" => {
                let raw = take_val("--rows");
                rows = raw.parse().unwrap_or_else(|_| {
                    eprintln!("ferroui-gui-bench: invalid --rows `{raw}`");
                    std::process::exit(2);
                });
            }
            "--backend" => backend = take_val("--backend"),
            "--surface" => {
                surface = match take_val("--surface").as_str() {
                    "metal" => SurfaceKind::Metal,
                    "raster" => SurfaceKind::Raster,
                    other => {
                        eprintln!("ferroui-gui-bench: unknown --surface `{other}`");
                        std::process::exit(2);
                    }
                };
            }
            "--scaling" => scaling = take_val("--scaling").parse().unwrap_or(1.0),
            "--iterations" => iterations = take_val("--iterations").parse().unwrap_or(5),
            "--verify-pixels" => verify_pixels = true,
            "--dump-frame" => dump_frame = Some(take_val("--dump-frame")),
            "--json" => json_out = Some(take_val("--json")),
            other => {
                eprintln!("ferroui-gui-bench: unknown argument `{other}`");
                std::process::exit(2);
            }
        }
    }

    let scenario = match scenario_name.as_str() {
        "app" => Scenario::App { count: rows },
        "list" => Scenario::List { count: rows },
        other => {
            eprintln!("ferroui-gui-bench: unknown scenario `{other}`");
            std::process::exit(2);
        }
    };

    if bench_mode {
        let cfg = BenchConfig {
            scenario,
            backend: backend.trim().to_string(),
            surface,
            scaling,
            iterations,
            verify_pixels,
            dump_frame,
            json_out,
        };
        let report = run_benchmark(&cfg);
        println!(
            "=== FerroUI gui-bench: scenario={} rows={} ({} elements) backend={} surface={} scaling={} ===",
            report.scenario, report.rows, report.elements, report.backend, report.surface, report.scaling
        );
        println!(
            "startup: total={:.2} ms (build={:.2}, show={:.2}, first_frame={:.2}) | rss={:.1} MB | idle_frames={} | pixels={}",
            report.startup_total_ms,
            report.startup_build_ms,
            report.startup_show_ms,
            report.startup_first_frame_ms,
            report.rss_mb,
            report.idle_frames,
            if report.pixel_checks_passed { "PASS" } else { "FAIL" }
        );
        if !report.pixel_checks_passed {
            for chk in &report.pixel_checks {
                if !chk.passed {
                    println!("  PIXEL MISMATCH ({},{}): expected {} got {}", chk.x, chk.y, chk.expected, chk.actual);
                }
            }
        }
        println!(
            "{:<18} {:>8} {:>8} {:>8} {:>8} {:>8} {:>9}",
            "step", "p50_ms", "p95_ms", "ui_ms", "rnd_ms", "gpu_ms", "miss144%"
        );
        for st in &report.steps {
            let m144 = st.missed_144hz_pct.map_or_else(|| "-".into(), |v| format!("{v:.1}%"));
            println!(
                "{:<18} {:>8.2} {:>8.2} {:>8.2} {:>8.2} {:>8.2} {:>9}",
                st.step, st.p50_ms, st.p95_ms, st.ui_p50_ms, st.render_p50_ms, st.gpu_wait_p50_ms, m144
            );
        }
        return;
    }

    run_windowed(scenario, backend.trim());
}

#[cfg(not(any(target_os = "android", target_os = "ios", target_os = "emscripten")))]
fn run_windowed(scenario: Scenario, renderer: &str) {
    use ferroui_base::styling::ThemeVariant;
    use ferroui_controls::{AppBuilder, Application, Control, Window};
    use ferroui_desktop::AppBuilderDesktopExtensions;
    use ferroui_themes_simple::SimpleTheme;

    let builder = AppBuilder::configure::<Application>().use_platform_detect();
    #[cfg(feature = "progpu")]
    let builder = if renderer == "progpu" {
        use ferroui_progpu_integration::ProGpuApplicationExtensions;
        builder.use_progpu()
    } else {
        builder
    };
    #[cfg(feature = "progpu-rust")]
    let builder = if renderer == "progpu-rust" {
        use ferroui_progpu_integration::ProGpuRustApplicationExtensions;
        builder.use_progpu_rust()
    } else {
        builder
    };
    #[cfg(all(target_os = "macos", feature = "quartz"))]
    let builder = if matches!(renderer, "quartz" | "quartz-metal") {
        use ferroui_platform_integration::QuartzApplicationExtensions;
        builder.use_quartz()
    } else {
        builder
    };
    #[cfg(feature = "vello")]
    let builder = if matches!(renderer, "vello" | "vello-hybrid" | "vello-gpu") {
        use ferroui_platform_integration::VelloApplicationExtensions;
        builder.use_vello()
    } else {
        builder
    };

    let args: Vec<String> = Vec::new();
    builder.start(
        move |app, _| {
            app.styles().add(SimpleTheme::new().as_style());
            app.set_requested_theme_variant(Some(ThemeVariant::light()));
            let window = Window::new();
            window.set_title(Some(scenario.title().to_string()));
            window.set_width(WINDOW_WIDTH);
            window.set_height(WINDOW_HEIGHT);
            let content = match scenario {
                Scenario::App { count } => AppDashboard::build(count).root,
                Scenario::List { count } => ListDashboard::build(count).root,
            };
            window.set_content(Some(Control::boxed(&content)));
            app.run_window(window);
        },
        &args,
    );
}

#[cfg(any(target_os = "android", target_os = "ios", target_os = "emscripten"))]
fn run_windowed(_scenario: Scenario, _renderer: &str) {
    eprintln!("windowed desktop launch is not used on mobile/browser targets");
}
