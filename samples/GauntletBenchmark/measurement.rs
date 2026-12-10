//! Cross-platform fixed-frame benchmark timing with one rendered composition batch per scene step.
//!
//! Active whenever `PERF_MEASURE_FRAMES` is set in the environment or configured programmatically
//! via [`configure`] (for browser URL query params, iOS `SIMCTL_CHILD_*`, or Android intent extras).
//! Without it the frames are requested via normal `request_animation_frame`.

use crate::{Clock, Launch};
#[cfg(not(target_os = "emscripten"))]
use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::rendering::composition::ElementComposition;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::Size;
use ferroui_controls::{Application, TopLevel};
use std::{cell::RefCell, sync::OnceLock, time::Instant};

static START: OnceLock<Instant> = OnceLock::new();
static CONFIG: OnceLock<(usize, i32)> = OnceLock::new();

pub fn start() {
    let _ = START.set(Instant::now());
}

/// Configures fixed-frame measurement programmatically (for browser/mobile hosts without env vars).
pub fn configure(frames: usize, warmup: i32) {
    assert!(frames > 0, "measure frames must be > 0");
    assert!(warmup >= 0, "warmup frames must be >= 0");
    start();
    let _ = CONFIG.set((frames, warmup));
}

/// The Win32 options of a measured run on Windows (`scripts/compare-windows-gauntlet-renderers.ps1`).
/// With `PERF_MEASURE_FRAMES` set and no non-Skia/Direct2D renderer requested, pins the Win32
/// rendering mode and rejects software ANGLE adapters.
#[cfg(all(windows, feature = "renderer-measurement"))]
pub fn use_measured_renderer(builder: ferroui_controls::AppBuilder) -> ferroui_controls::AppBuilder {
    use ferroui_win32::{Win32PlatformOptions, Win32RenderingMode};
    use std::rc::Rc;

    if std::env::var_os("PERF_MEASURE_FRAMES").is_none() {
        return builder;
    }
    let renderer = std::env::var("FERROUI_RENDERER").ok();
    if matches!(renderer.as_deref(), Some("progpu" | "progpu-rust" | "vello" | "vello-hybrid" | "vello-gpu" | "vello-cpu")) {
        return builder;
    }
    builder.with(Rc::new(Win32PlatformOptions {
        rendering_mode: vec![if cfg!(feature = "direct2d") {
            Win32RenderingMode::Direct3D11
        } else {
            Win32RenderingMode::AngleEgl
        }],
        graphics_adapter_selection_callback: Some(Rc::new(|adapters| {
            assert!(!adapters.is_empty(), "No ANGLE adapters available");
            let description = adapters[0].description.as_deref().unwrap_or_default();
            Launch::log(&format!("PERF_GPU {description}"));
            assert!(!description.to_lowercase().contains("basic render"), "Software ANGLE adapter rejected");
            0
        })),
        ..Default::default()
    }))
}

struct Measurement {
    frames: usize,
    warmup: i32,
    last: Option<Instant>,
    first_callback_ms: f64,
    samples: Vec<f64>,
    done: bool,
    pointer_over_frames: usize,
    viewport: Option<(Size, f64)>,
    viewport_changed: bool,
    #[cfg(all(windows, feature = "direct2d"))]
    initial_presents: u64,
}

impl Measurement {
    fn from_config() -> Option<Self> {
        let (frames, warmup) = if let Some(&pair) = CONFIG.get() {
            pair
        } else {
            let frames = std::env::var("PERF_MEASURE_FRAMES")
                .ok()?
                .trim()
                .parse::<usize>()
                .expect("PERF_MEASURE_FRAMES must be an integer");
            let warmup = std::env::var("PERF_WARMUP_FRAMES").map_or(60, |v| {
                v.trim().parse::<i32>().expect("PERF_WARMUP_FRAMES must be an integer")
            });
            (frames, warmup)
        };
        assert!(frames > 0);
        assert!(warmup >= 0);
        assert_eq!(Launch::get().freeze, 0, "Fixed-frame measurement cannot also freeze");
        Some(Self {
            frames,
            warmup,
            last: None,
            first_callback_ms: START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0,
            samples: Vec::with_capacity(frames),
            done: false,
            pointer_over_frames: 0,
            viewport: None,
            viewport_changed: false,
            #[cfg(all(windows, feature = "direct2d"))]
            initial_presents: 0,
        })
    }
}

ferroui_base::ferro_thread_local! {
    static RUN: RefCell<Option<Option<Measurement>>> = const { RefCell::new(None) };
    static NEXT_SCENE: RefCell<Option<Box<dyn FnOnce()>>> = RefCell::new(None);
}

fn ensure_run_initialized() -> bool {
    RUN.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Some(Measurement::from_config());
        }
        slot.as_ref().and_then(Option::as_ref).is_some()
    })
}

pub(crate) fn request_next_scene(top_level: &TopLevel, next: impl FnOnce() + 'static) {
    if !ensure_run_initialized() {
        top_level.request_animation_frame(move |_| next());
        return;
    }
    // On browser (single-threaded / JS WebGPU RAF pacing), `request_animation_frame` already aligns
    // each scene step with the compositor's rendered frame. On desktop and mobile, wait on the
    // compositor's rendered batch so we time full render-thread presentation without coalescing.
    #[cfg(target_os = "emscripten")]
    {
        top_level.request_animation_frame(move |_| next());
        return;
    }
    #[cfg(not(target_os = "emscripten"))]
    {
        NEXT_SCENE.with_borrow_mut(|pending| {
            assert!(pending.is_none());
            *pending = Some(Box::new(next));
        });
        let visual = ElementComposition::get_element_visual(top_level).expect("The window composition visual");
        let batch = visual.compositor().request_commit_async();
        let dispatcher = Dispatcher::ui_thread();
        batch.rendered().on_completed(move || {
            dispatcher.post(
                || {
                    if let Some(next) = NEXT_SCENE.with_borrow_mut(Option::take) {
                        next();
                    }
                },
                DispatcherPriority::RENDER,
            );
        });
    }
}

fn close_desktop_window() {
    if let Some(lifetime) = Application::current().and_then(|app| app.application_lifetime()) {
        if let Some(window) = lifetime
            .as_classic_desktop_style_application_lifetime()
            .and_then(|desktop| desktop.main_window())
        {
            window.close();
        }
    }
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn default_backend_name() -> String {
    if let Some(label) = Launch::backend_label() {
        return label;
    }
    if let Ok(renderer) = std::env::var("FERROUI_RENDERER") {
        let trimmed = renderer.trim();
        if !trimmed.is_empty() {
            return trimmed.to_ascii_lowercase();
        }
    }
    if cfg!(all(windows, feature = "direct2d")) {
        "direct2d".to_string()
    } else if cfg!(all(target_os = "macos", feature = "quartz-metal")) {
        "quartz-metal".to_string()
    } else if cfg!(all(target_os = "macos", feature = "quartz")) {
        "quartz".to_string()
    } else if cfg!(windows) {
        "skia-angle".to_string()
    } else if cfg!(any(target_os = "macos", target_os = "ios")) {
        "skia-metal".to_string()
    } else if cfg!(target_os = "emscripten") {
        "browser".to_string()
    } else {
        "skia".to_string()
    }
}

/// Called before advancing the scene index, after the preceding batch rendered.
pub(crate) fn on_frame(top_level: Option<&TopLevel>) -> bool {
    if !ensure_run_initialized() {
        return false;
    }
    RUN.with_borrow_mut(|slot| {
        let Some(run) = slot.as_mut().and_then(Option::as_mut) else {
            return false;
        };
        if run.done {
            return true;
        }
        if Clock::frame() < run.warmup {
            return false;
        }
        let now = Instant::now();
        let (client, scaling, pointer_over) = match top_level {
            Some(tl) => (tl.client_size(), tl.render_scaling(), tl.is_pointer_over()),
            None => (Size::new(0.0, 0.0), 1.0, false),
        };
        let initial_viewport = *run.viewport.get_or_insert((client, scaling));
        run.viewport_changed |= initial_viewport != (client, scaling);
        if let Some(previous) = run.last.replace(now) {
            run.samples.push(now.duration_since(previous).as_secs_f64() * 1000.0);
            if pointer_over {
                run.pointer_over_frames += 1;
            }
        } else {
            #[cfg(all(windows, feature = "direct2d"))]
            {
                run.initial_presents = ferroui_direct2d::statistics()[3];
            }
        }
        if run.samples.len() < run.frames {
            return false;
        }
        run.done = true;
        let elapsed_ms: f64 = run.samples.iter().sum();
        let mean = elapsed_ms / run.frames as f64;
        let mut sorted = run.samples.clone();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        let p95 = sorted[((sorted.len() - 1) as f64 * 0.95).ceil() as usize];
        let backend = default_backend_name();
        let samples_json: String = run
            .samples
            .iter()
            .map(|sample| format!("{sample:.4}"))
            .collect::<Vec<_>>()
            .join(",");

        #[cfg(all(windows, feature = "direct2d"))]
        let native_extra = {
            let stats = ferroui_direct2d::statistics();
            let measured_presents = stats[3] - run.initial_presents;
            format!(
                ",\"native_measured_presents\":{measured_presents},\"native_statistics_including_startup_and_warmup\":{stats:?}"
            )
        };
        #[cfg(not(all(windows, feature = "direct2d")))]
        let native_extra = String::new();

        let result = format!(
            "{{\"backend\":{},\"platform\":{},\"scenario\":{},\"tier\":{},\"warmup_frames\":{},\"measured_frames\":{},\"last_scene_frame\":{},\"elapsed_ms\":{:.4},\"mean_ms\":{:.4},\"callback_fps\":{:.2},\"median_ms\":{:.4},\"p95_ms\":{:.4},\"first_callback_ms\":{:.2},\"client_width\":{:.1},\"client_height\":{:.1},\"render_scaling\":{:.2},\"viewport_changed_during_measurement\":{},\"pointer_over_frames\":{},\"samples_ms\":[{}]{}}}",
            json_escape(&backend),
            json_escape(std::env::consts::OS),
            json_escape(Launch::get().scenario()),
            Launch::get().tier,
            run.warmup,
            run.frames,
            Clock::frame(),
            elapsed_ms,
            mean,
            1000.0 / mean,
            median,
            p95,
            run.first_callback_ms,
            client.width,
            client.height,
            scaling,
            run.viewport_changed,
            run.pointer_over_frames,
            samples_json,
            native_extra,
        );

        #[cfg(not(target_os = "emscripten"))]
        if let Ok(path) = std::env::var("PERF_RESULTS_JSON") {
            std::fs::write(&path, &result).expect("Write benchmark results");
        }
        Launch::log(&format!("PERF_RESULT {result}"));

        #[cfg(not(target_os = "emscripten"))]
        if let Ok(path) = std::env::var("PERF_CAPTURE_PATH") {
            if let Some(tl) = top_level {
                if let Some(visual) = ElementComposition::get_element_visual(tl) {
                    let compositor = visual.compositor();
                    let task = compositor.create_composition_visual_snapshot(&visual, tl.render_scaling());
                    compositor.commit();
                    let pending = task.clone();
                    task.on_completed(move || {
                        if let Some(Ok(bitmap)) = pending.take_result() {
                            bitmap
                                .save_to_file(&path, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::DEFAULT))
                                .expect("Save composition capture");
                        }
                        Dispatcher::ui_thread().post(close_desktop_window, DispatcherPriority::BACKGROUND);
                    });
                    return true;
                }
            }
        }
        close_desktop_window();
        true
    })
}
