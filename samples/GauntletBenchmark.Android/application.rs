//! The Android entry point of the Cranpose UI benchmark (`gauntlet`, `wall`, `patchwork`).
//!
//! ```text
//! scripts/android/apk.sh package --package gauntlet-benchmark-android --no-default-features --features progpu --release
//! adb install -r <apk>
//! adb shell am start -n org.ferroui.gauntlet.benchmark.android/org.ferroui.android.FerroMainActivity \
//!     --es PERF_SCENARIO gauntlet --es PERF_TIER 6 --es PERF_MEASURE_FRAMES 60 --es PERF_WARMUP_FRAMES 15
//! adb logcat -v raw -s ferroui-gauntlet:I
//! ```

#[cfg(target_os = "android")]
ferroui_platform_integration::android_application!(application::build);

#[cfg(target_os = "android")]
mod application {
    use ferroui_android::interop::java::{call_object, string_of};
    use ferroui_android::log::{self, LogPriority};
    use ferroui_android::{
        AndroidPlatformOptions, AndroidRenderingMode, FerroActivity, FerroAndroidApplication,
    };
    use ferroui_base::logging::LogEventLevel;
    use ferroui_controls::AppBuilder;
    use ferroui_platform_integration::android::AndroidApplicationExtensions;
    use gauntlet_benchmark::{App, Launch};
    use std::rc::Rc;

    const TAG: &str = "ferroui-gauntlet";

    fn sysprop(name: &str) -> Option<String> {
        extern "C" {
            fn __system_property_get(name: *const std::ffi::c_char, value: *mut std::ffi::c_char) -> std::ffi::c_int;
        }
        let cname = std::ffi::CString::new(name).ok()?;
        let mut buf = [0u8; 92];
        // SAFETY: `cname` is NUL-terminated and `buf` holds at least `PROP_VALUE_MAX` (92) bytes.
        let len = unsafe { __system_property_get(cname.as_ptr(), buf.as_mut_ptr().cast()) };
        if len > 0 {
            let s = String::from_utf8_lossy(&buf[..len as usize]).trim().to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
        None
    }

    fn property(key: &str) -> Option<String> {
        let context = FerroAndroidApplication::context();
        let path = call_object(&context, "getFilesDir", "()Ljava/io/File;", &[])
            .and_then(|directory| call_object(&directory, "getAbsolutePath", "()Ljava/lang/String;", &[]))
            .map(|path| string_of(&path));
        if let Some(value) = path
            .and_then(|path| std::fs::read_to_string(format!("{path}/ferroui.properties")).ok())
            .and_then(|text| {
                text.lines()
                    .filter_map(|line| line.trim().split_once('='))
                    .find(|(name, _)| name.trim() == key)
                    .map(|(_, value)| value.trim().to_string())
            })
        {
            return Some(value);
        }
        sysprop(&format!("debug.ferroui.{key}"))
    }

    fn launch_from_activity() -> Option<Launch> {
        let activity = FerroActivity::current_main_activity()?;
        let scenario = activity
            .intent_string_extra("PERF_SCENARIO")
            .or_else(|| property("scenario"))
            .unwrap_or_else(|| "gauntlet".to_string());
        let tier = activity
            .intent_string_extra("PERF_TIER")
            .or_else(|| property("tier"))
            .and_then(|v| v.trim().parse::<i32>().ok())
            .unwrap_or(5);
        let freeze = activity
            .intent_string_extra("PERF_FREEZE")
            .or_else(|| property("freeze"))
            .and_then(|v| v.trim().parse::<i32>().ok())
            .unwrap_or(0);
        if let Some(frames) = activity
            .intent_string_extra("PERF_MEASURE_FRAMES")
            .or_else(|| property("measure_frames"))
            .and_then(|v| v.trim().parse::<usize>().ok())
            .filter(|&n| n > 0)
        {
            let warmup = activity
                .intent_string_extra("PERF_WARMUP_FRAMES")
                .or_else(|| property("warmup_frames"))
                .and_then(|v| v.trim().parse::<i32>().ok())
                .unwrap_or(15);
            gauntlet_benchmark::measurement::configure(frames, warmup);
        }
        Some(Launch::from_scenario(&scenario, tier, freeze))
    }

    pub fn build() -> AppBuilder {
        gauntlet_benchmark::measurement::start();
        Launch::report_to(|line| log::write(LogPriority::Info, TAG, line));
        Launch::launch_from(launch_from_activity);

        let mut options = AndroidPlatformOptions::default();
        let rendering = property("rendering");
        match rendering.as_deref() {
            Some("software") => options.rendering_mode = vec![AndroidRenderingMode::Software],
            Some("vulkan") => options.rendering_mode = vec![AndroidRenderingMode::Vulkan, AndroidRenderingMode::Software],
            Some("egl") => options.rendering_mode = vec![AndroidRenderingMode::Egl, AndroidRenderingMode::Software],
            _ => {}
        }
        let requested_renderer = property("renderer");
        let builder = AppBuilder::configure::<App>()
            .with(Rc::new(options))
            .use_android();

        #[cfg(feature = "progpu-rust")]
        let builder = if matches!(requested_renderer.as_deref(), Some("progpu-rust"))
            || (requested_renderer.is_none() && !cfg!(any(feature = "skia", feature = "progpu")))
        {
            use ferroui_progpu_integration::ProGpuRustApplicationExtensions;
            Launch::set_backend_label("progpu-rust-android");
            builder.use_progpu_rust()
        } else {
            builder
        };
        #[cfg(feature = "progpu")]
        let builder = if matches!(requested_renderer.as_deref(), Some("progpu"))
            || (requested_renderer.is_none() && !cfg!(any(feature = "skia", feature = "progpu-rust")))
        {
            use ferroui_progpu_integration::ProGpuApplicationExtensions;
            Launch::set_backend_label("progpu-android");
            builder.use_progpu()
        } else {
            builder
        };
        if Launch::backend_label().is_none() {
            let mode = rendering.unwrap_or_else(|| "egl".to_string());
            Launch::set_backend_label(format!("skia-{mode}"));
        }

        builder.log_to_delegate(
            |line| log::write(LogPriority::Warn, TAG, line),
            LogEventLevel::Warning,
            &[],
        )
    }
}
