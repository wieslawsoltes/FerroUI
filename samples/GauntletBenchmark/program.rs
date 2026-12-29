//! The gauntlet, the still wall or the patchwork in a desktop window, as the desktop harness of the
//! Cranpose benchmark runs it.
//!
//! ```text
//! PERF_TIER=16 PERF_FONTS=path/to/fonts cargo run --release -p gauntlet-benchmark
//! PERF_SCENARIO=wall PERF_TIER=20 PERF_FONTS=path/to/fonts cargo run --release -p gauntlet-benchmark
//! PERF_SCENARIO=patchwork PERF_TIER=17 PERF_FONTS=path/to/fonts PERF_CHAT=path/to/chat-assets \
//!     cargo run --release -p gauntlet-benchmark
//! ```
//!
//! `PERF_TIER` (default 5), `PERF_FREEZE` (default 0: never) and `PERF_SCENARIO` (`wall` for the
//! still wall, `patchwork` for the patchwork, anything else for the gauntlet) choose what runs;
//! `PERF_FONTS` names the folder of the Roboto files and of the monospaced face of the patchwork's
//! chat (falls back to embedded fonts when absent), `PERF_CHAT` the folder of the chat's pictures
//! (falls back to embedded assets when absent).
//!
//! Render backend selection: `FERROUI_RENDERER=skia|progpu|progpu-rust|vello|vello-hybrid|vello-gpu|vello-cpu`
//! and platform rendering mode: `FRAMES_RENDERING=glx|egl|vulkan|angle|wgl|metal|opengl|software`
//! (plus `FERROUI_WAYLAND=1` on Linux to test Wayland).
//! Fixed-frame measurement: `PERF_MEASURE_FRAMES=N`, `PERF_WARMUP_FRAMES=M`, `PERF_RESULTS_JSON=<path>`,
//! `PERF_CAPTURE_PATH=<path>`.

#[cfg(any(target_os = "android", target_os = "ios", target_os = "emscripten"))]
fn main() -> std::process::ExitCode {
    eprintln!("perf-compare-ferroui: use the platform host package on mobile/browser targets");
    std::process::ExitCode::SUCCESS
}

#[cfg(not(any(target_os = "android", target_os = "ios", target_os = "emscripten")))]
fn main() -> std::process::ExitCode {
    desktop::run()
}

#[cfg(not(any(target_os = "android", target_os = "ios", target_os = "emscripten")))]
mod desktop {
    use ferroui_controls::AppBuilder;
    use gauntlet_benchmark::{App, Launch};
    use std::rc::Rc;

    fn variable(name: &str, fallback: i32) -> i32 {
        std::env::var(name).ok().and_then(|value| value.trim().parse().ok()).unwrap_or(fallback)
    }

    pub fn run() -> std::process::ExitCode {
        gauntlet_benchmark::measurement::start();
        let scenario = std::env::var("PERF_SCENARIO").ok();
        Launch::set(Launch::from_scenario(
            scenario.as_deref().unwrap_or("gauntlet"),
            variable("PERF_TIER", 5),
            variable("PERF_FREEZE", 0),
        ));
        let args: Vec<String> = std::env::args().skip(1).collect();
        let builder = AppBuilder::configure::<App>();
        let builder = configure_platform_options(builder);
        #[cfg(all(windows, feature = "renderer-measurement"))]
        let builder = gauntlet_benchmark::measurement::use_measured_renderer(builder);
        let builder = configure_platform(builder);
        #[cfg(target_os = "linux")]
        let builder = configure_wayland(builder);
        #[cfg(feature = "skia")]
        let builder = {
            let bands = std::env::var("PERF_BANDS").ok().and_then(|value| value.trim().parse::<usize>().ok());
            let pipelining = std::env::var("PERF_PIPELINING").ok().and_then(|value| {
                match value.trim().to_ascii_lowercase().as_str() {
                    "on" => Some(ferroui_skia::SkiaFramePipelining::On),
                    "off" => Some(ferroui_skia::SkiaFramePipelining::Off),
                    "adaptive" => Some(ferroui_skia::SkiaFramePipelining::Adaptive),
                    _ => None,
                }
            });
            if bands.is_some() || pipelining.is_some() {
                let mut options = ferroui_skia::SkiaOptions::default();
                if let Some(bands) = bands {
                    options.frame_pipelining_bands = bands;
                }
                if let Some(mode) = pipelining {
                    options.frame_pipelining = mode;
                }
                builder.with(Rc::new(options))
            } else {
                builder
            }
        };
        #[cfg(feature = "vello")]
        let builder = use_vello_of_the_environment(builder);
        #[cfg(feature = "progpu")]
        let builder = use_progpu_of_the_environment(builder);
        #[cfg(feature = "progpu-rust")]
        let builder = use_progpu_rust_of_the_environment(builder);

        let backend_label = compute_backend_label(&builder);
        Launch::set_backend_label(backend_label);

        let exit_code = builder.start_with_classic_desktop_lifetime(&args);
        #[cfg(feature = "vello")]
        ferroui_vello::perf::print_summary();
        std::process::ExitCode::from(exit_code as u8)
    }

    fn compute_backend_label(builder: &AppBuilder) -> String {
        let base = builder
            .rendering_subsystem_name()
            .unwrap_or_else(|| "default".to_string())
            .to_ascii_lowercase();
        let mode = std::env::var("FRAMES_RENDERING")
            .ok()
            .map(|v| v.trim().to_ascii_lowercase())
            .filter(|v| !v.is_empty());
        match mode {
            Some(m) => format!("{base}-{m}"),
            None => base,
        }
    }

    #[cfg(any(
        feature = "skia",
        all(feature = "quartz", target_os = "macos"),
        all(feature = "direct2d", windows)
    ))]
    fn configure_platform(builder: AppBuilder) -> AppBuilder {
        use ferroui_desktop::AppBuilderDesktopExtensions;
        builder.use_platform_detect()
    }

    #[cfg(not(any(
        feature = "skia",
        all(feature = "quartz", target_os = "macos"),
        all(feature = "direct2d", windows)
    )))]
    fn configure_platform(builder: AppBuilder) -> AppBuilder {
        #[cfg(target_os = "macos")]
        let builder = {
            use ferroui_platform_integration::FerroNativePlatformExtensions;
            builder.use_ferro_native()
        };
        #[cfg(windows)]
        let builder = {
            use ferroui_platform_integration::Win32ApplicationExtensions;
            builder.use_win32()
        };
        #[cfg(target_os = "linux")]
        let builder = {
            use ferroui_desktop::FerroX11PlatformExtensions;
            builder.use_x11()
        };
        #[cfg(feature = "progpu")]
        let builder = {
            use ferroui_progpu_integration::ProGpuApplicationExtensions;
            builder.use_progpu()
        };
        #[cfg(all(feature = "progpu-rust", not(feature = "progpu")))]
        let builder = {
            use ferroui_progpu_integration::ProGpuRustApplicationExtensions;
            builder.use_progpu_rust()
        };
        builder
    }

    #[cfg(target_os = "macos")]
    fn configure_platform_options(builder: AppBuilder) -> AppBuilder {
        use ferroui_native::{FerroNativePlatformOptions, FerroNativeRenderingMode};
        let mode = std::env::var("FRAMES_RENDERING").ok();
        let rendering_mode = match mode.as_deref().map(str::trim) {
            Some("metal") => vec![FerroNativeRenderingMode::Metal],
            Some("opengl") => vec![FerroNativeRenderingMode::OpenGl],
            Some("software") => vec![FerroNativeRenderingMode::Software],
            _ if cfg!(feature = "quartz") => vec![if cfg!(feature = "quartz-metal") {
                FerroNativeRenderingMode::Metal
            } else {
                FerroNativeRenderingMode::Software
            }],
            _ => return builder,
        };
        builder.with(Rc::new(FerroNativePlatformOptions { rendering_mode, ..Default::default() }))
    }

    #[cfg(target_os = "linux")]
    fn configure_platform_options(builder: AppBuilder) -> AppBuilder {
        use ferroui_x11::{X11PlatformOptions, X11RenderingMode};
        let mut options = X11PlatformOptions::new();
        match std::env::var("FRAMES_RENDERING").ok().as_deref().map(str::trim) {
            Some("glx") => options.rendering_mode = vec![X11RenderingMode::Glx],
            Some("egl") => options.rendering_mode = vec![X11RenderingMode::Egl],
            Some("vulkan") => options.rendering_mode = vec![X11RenderingMode::Vulkan],
            Some("software") => options.rendering_mode = vec![X11RenderingMode::Software],
            _ => return builder,
        }
        builder.with(Rc::new(options))
    }

    #[cfg(windows)]
    fn configure_platform_options(builder: AppBuilder) -> AppBuilder {
        use ferroui_win32::{Win32PlatformOptions, Win32RenderingMode};
        let mut options = Win32PlatformOptions::default();
        match std::env::var("FRAMES_RENDERING").ok().as_deref().map(str::trim) {
            Some("angle") => options.rendering_mode = vec![Win32RenderingMode::AngleEgl],
            Some("wgl") => options.rendering_mode = vec![Win32RenderingMode::Wgl, Win32RenderingMode::Software],
            Some("vulkan") => options.rendering_mode = vec![Win32RenderingMode::Vulkan],
            Some("software") => options.rendering_mode = vec![Win32RenderingMode::Software],
            _ => return builder,
        }
        builder.with(Rc::new(options))
    }

    #[cfg(target_os = "linux")]
    fn configure_wayland(builder: AppBuilder) -> AppBuilder {
        use ferroui_platform_integration::FerroWaylandPlatformExtensions;
        use ferroui_wayland::WaylandPlatformOptions;
        match std::env::var("FERROUI_WAYLAND").ok().as_deref().map(str::trim) {
            Some("1") | Some("true") | Some("wayland") => {
                builder.with(Rc::new(WaylandPlatformOptions::new())).use_wayland_with_fallback()
            }
            Some("software") => {
                let mut options = WaylandPlatformOptions::new();
                options.gl_profiles = Vec::new();
                builder.with(Rc::new(options)).use_wayland_with_fallback()
            }
            _ => builder,
        }
    }

    #[cfg(feature = "vello")]
    fn use_vello_of_the_environment(builder: AppBuilder) -> AppBuilder {
        use ferroui_platform_integration::VelloApplicationExtensions;
        use ferroui_vello::{VelloOptions, VelloRenderingMode};
        let options = match std::env::var("FERROUI_RENDERER").ok().as_deref() {
            Some("vello") => VelloOptions::default(),
            Some("vello-hybrid") => VelloOptions::with_rendering_mode(VelloRenderingMode::Hybrid),
            Some("vello-gpu") => VelloOptions::with_rendering_mode(VelloRenderingMode::Gpu),
            Some("vello-cpu") => VelloOptions::with_rendering_mode(VelloRenderingMode::Cpu),
            _ => return builder,
        };
        builder.with(Rc::new(options)).use_vello()
    }

    #[cfg(feature = "progpu")]
    fn use_progpu_of_the_environment(builder: AppBuilder) -> AppBuilder {
        use ferroui_progpu_integration::ProGpuApplicationExtensions;
        match std::env::var("FERROUI_RENDERER").ok().as_deref() {
            Some("progpu") => builder.use_progpu(),
            _ => builder,
        }
    }

    #[cfg(feature = "progpu-rust")]
    fn use_progpu_rust_of_the_environment(builder: AppBuilder) -> AppBuilder {
        use ferroui_progpu_integration::ProGpuRustApplicationExtensions;
        match std::env::var("FERROUI_RENDERER").ok().as_deref() {
            Some("progpu-rust") => builder.use_progpu_rust(),
            _ => builder,
        }
    }
}
