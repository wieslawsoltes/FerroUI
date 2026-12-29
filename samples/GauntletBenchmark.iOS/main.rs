//! The iOS entry point of the Cranpose UI benchmark (`gauntlet`, `wall`, `patchwork`).
//!
//! ```text
//! cargo build -p gauntlet-benchmark-ios --no-default-features --features progpu --target aarch64-apple-ios-sim --release
//! scripts/ios/bundle.sh --package gauntlet-benchmark-ios --bin gauntlet-benchmark-ios \
//!     --profile release --name GauntletBenchmark --bundle-id org.ferroui.gauntletbenchmark --no-build
//! xcrun simctl install booted <bundle>
//! SIMCTL_CHILD_PERF_SCENARIO=gauntlet SIMCTL_CHILD_PERF_TIER=8 SIMCTL_CHILD_PERF_MEASURE_FRAMES=60 \
//!     SIMCTL_CHILD_PERF_WARMUP_FRAMES=15 SIMCTL_CHILD_PERF_REPORT=1 \
//!     xcrun simctl launch --console-pty --terminate-running-process booted org.ferroui.gauntletbenchmark
//! ```

#[cfg(not(target_os = "ios"))]
fn main() {
    eprintln!("gauntlet-benchmark-ios: this is the iOS entry point of the Cranpose benchmark; it needs UIKit");
}

#[cfg(target_os = "ios")]
fn main() {
    ferroui_platform_integration::ios::run_application_with(std::rc::Rc::new(host::AppDelegate))
}

#[cfg(target_os = "ios")]
mod host {
    use ferroui_base::logging::LogEventLevel;
    use ferroui_controls::AppBuilder;
    use ferroui_ios::{IFerroAppDelegate, IosPlatformOptions, IosRenderingMode};
    use ferroui_platform_integration::ios::{FerroApplicationDelegate, IosApplicationExtensions};
    use gauntlet_benchmark::{App, Launch};
    use std::rc::Rc;

    pub struct AppDelegate;

    fn env_i32(name: &str, fallback: i32) -> i32 {
        std::env::var(name)
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(fallback)
    }

    impl FerroApplicationDelegate for AppDelegate {
        fn create_app_builder(&self, app_delegate: Rc<dyn IFerroAppDelegate>) -> AppBuilder {
            gauntlet_benchmark::measurement::start();
            let scenario = std::env::var("PERF_SCENARIO").unwrap_or_else(|_| "gauntlet".to_string());
            let tier = env_i32("PERF_TIER", 5);
            let freeze = env_i32("PERF_FREEZE", 0);
            Launch::set(Launch::from_scenario(&scenario, tier, freeze));

            let mut options = IosPlatformOptions::default();
            if let Ok(mode) = std::env::var("FERROUI_IOS_RENDERING_MODE") {
                match mode.trim().to_ascii_lowercase().as_str() {
                    "metal" => options.rendering_mode = vec![IosRenderingMode::Metal],
                    "opengl" | "eagl" => options.rendering_mode = vec![IosRenderingMode::OpenGl],
                    _ => {}
                }
            }

            let builder = AppBuilder::configure::<App>()
                .with(Rc::new(options))
                .use_ios_with_delegate(app_delegate);

            let requested = std::env::var("FERROUI_RENDERER").ok();
            let requested = requested.as_deref().map(str::trim);

            #[cfg(feature = "progpu-rust")]
            if matches!(requested, Some("progpu-rust"))
                || (requested.is_none() && !cfg!(any(feature = "skia", feature = "quartz-metal", feature = "progpu")))
            {
                use ferroui_progpu_integration::ProGpuRustApplicationExtensions;
                Launch::set_backend_label("progpu-rust-metal");
                return builder.use_progpu_rust();
            }
            #[cfg(feature = "progpu")]
            if matches!(requested, Some("progpu"))
                || (requested.is_none() && !cfg!(any(feature = "skia", feature = "quartz-metal")))
            {
                use ferroui_progpu_integration::ProGpuApplicationExtensions;
                Launch::set_backend_label("progpu-metal");
                return builder.use_progpu();
            }
            let mode_suffix = std::env::var("FERROUI_IOS_RENDERING_MODE")
                .ok()
                .map(|m| m.trim().to_ascii_lowercase())
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| "metal".to_string());
            Launch::set_backend_label(if cfg!(feature = "quartz-metal") {
                "quartz-metal".to_string()
            } else {
                format!("skia-{mode_suffix}")
            });
            builder
        }

        fn customize_app_builder(&self, builder: AppBuilder) -> AppBuilder {
            builder.log_to_trace(LogEventLevel::Warning, &[])
        }
    }
}
