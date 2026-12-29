//! The frame gate: the gauntlet (tier 16) and the still wall (tier 20) in a headless window of
//! 1280 x 820 points at a scaling of 2, as the desktop program opens them, rendered through the
//! compositor into a raster Skia framebuffer of 2560 x 1640 pixels, with no pointer device.
//! Built with the feature `progpu` and run with `FERROUI_RENDERER=progpu`, the ProGPU backend
//! draws the frames instead and reads them back into that framebuffer.
//! It is the frame benchmark of the local performance gate (`scripts/perf/gate.py`); run it in an
//! optimised build, alone:
//!
//! ```sh
//! cargo test -p gauntlet-benchmark --release --test frame_gate -- --ignored --nocapture --test-threads=1
//! ```
//!
//! `GATE_FRAMES` (240) and `GATE_WARMUP` (60) set the frames measured and the frames before them;
//! `PERF_FONTS` the folder of `Roboto-Regular.ttf` and `Roboto-Bold.ttf` (the Material theme's
//! assets of this checkout by default). `GATE_SURFACE=metal` (macOS) renders into a Metal texture
//! and `GATE_SURFACE=vulkan` (cross-platform) renders into a `VK_EXT_headless_surface` Vulkan
//! swapchain instead of the framebuffer, as the window of the platform is drawn: a GPU backend
//! draws on the system's GPU device without reading the frames back, each frame waits until the
//! device has drawn it, and the line adds that wait (`device_wait_ms_per_frame`, a part of the
//! render time). `GATE_SURFACE=none` draws nothing: what is left is the framework's own work. The
//! module `counting` has the other variables: how Skia draws the frames on a GPU
//! (`PERF_PIPELINING`, `PERF_BANDS`), and the pace of a display (`GATE_PACED`). The test `scenario_of_the_environment` measures the screen and the tier
//! the program's `PERF_SCENARIO` (`gauntlet`, `wall`, `patchwork`) and `PERF_TIER` name, so every
//! tier can be compared (the patchwork also needs `PERF_CHAT` and the monospaced face in
//! `PERF_FONTS`, as the program does).
//!
//! The compositor is in the render-thread mode of the desktop (`Compositor::with_render_thread`,
//! synchronous commits on the UI thread): a thread of the test ticks the render loop whenever the
//! compositor wakes it, as the copy of the harness of `samples/ControlCatalog/tests/frame_benchmark.rs`
//! below does. The frames are the screens' own: each callback of the top level's animation frame
//! advances the frame index once and requests the next one, and the media context runs the next
//! render pass once the render thread has accepted the batch before it. Nothing follows wall
//! time: the global clock never ticks, and the screens read only the frame index. No frame waits
//! for a display, so the times are the cost of a frame.
//!
//! Each scenario prints a line for the gate,
//!
//! ```text
//! GATE {"bench":"gauntlet/16","frames":240,"warmup":60,"ui_ms_per_frame":12.3456,"render_ms_per_frame":7.8901,"wall_ms_per_frame":14.0000,"rendered":241}
//! ```
//!
//! with, per frame of the frame index: the time the UI thread spent running its jobs (the
//! animation frame callback, layout, the recording of the render data, the commit and the jobs
//! the frames post back; not the time it waited), the time the render thread spent in its ticks,
//! and the wall time of the run; and, where the system counts them, the instructions of the process
//! and of its threads, as `tests/FerroUI.FrameBenchmarks/tests/frames.rs` describes them. `rendered` is the frames the surface received. The gate compares
//! the three times for a frame the surface received (`frames / rendered` of them), and a scenario
//! fails here when the surface receives fewer than nine in ten of its frames: every frame of the
//! scenarios changes the picture, and a frame of the frame index that commits nothing is a second
//! animation frame and a second layout for one picture (docs/porting/desktop-performance.md,
//! section 9.46).

use ferroui_base::animation::{IClock, IGlobalClock, PlayState, SignedDuration};
use ferroui_base::media::{FontManager, MediaContext};
use ferroui_base::platform::surfaces::{
    FramebufferLockProperties, IFramebufferPlatformSurface, IFramebufferRenderTarget, IPlatformRenderSurface,
    IPlatformRenderSurfaceRenderTarget,
};
use ferroui_base::platform::{AlphaFormat, ILockedFramebuffer, PixelFormats, RenderTargetSceneInfo, RetainedFramebuffer};
use ferroui_base::reactive::{IDisposable, IObservable, IObserver, LightweightSubject};
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::rendering::{IRenderLoop, IRenderLoopTask};
use ferroui_base::input::raw::{RawPointerEventArgs, RawPointerEventType};
use ferroui_base::input::{IInputDevice, InputManager, MouseDevice, RawInputModifiers};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{PixelSize, Point, Ref, Vector};
use ferroui_controls::testing::{CompositorTestServices, MockWindowingPlatform, TestServices};
use ferroui_controls::{Application, Control, Window};
use ferroui_themes_fluent::FluentTheme;
use gauntlet_benchmark::measurement::OverTimeStats;
use gauntlet_benchmark::{Clock, DeviceRoboto, GauntletView, PatchworkView, WallView};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

#[path = "../../../tests/FerroUI.FrameBenchmarks/tests/counting/mod.rs"]
mod counting;

use counting::nothing::{chosen, NothingSurface};
use counting::{device, threads};

/// The window of the desktop program (`app.rs`), in points, and the scaling of a display of high
/// density.
const WIDTH: f64 = 1280.0;
const HEIGHT: f64 = 820.0;
const SCALING: f64 = 2.0;

/// The interval of the ticks the server compositor asks for without a commit (60 Hz).
const TICK_INTERVAL: Duration = Duration::from_micros(16_667);

/// How long the frame index may stand still before the gate gives up.
const FRAME_TIMEOUT: Duration = Duration::from_secs(30);

fn variable(name: &str, fallback: i32) -> i32 {
    std::env::var(name).ok().and_then(|value| value.trim().parse().ok()).filter(|value| *value >= 0).unwrap_or(fallback)
}

// --- the surface ---------------------------------------------------------------------------------

/// A window surface rendered to in memory: a raster framebuffer of the window's pixels.
struct RasterSurface {
    frames: Arc<AtomicU32>,
    keep_last: bool,
    last_rgba: Arc<Mutex<Option<(PixelSize, Vec<u8>)>>>,
}

impl IPlatformRenderSurface for RasterSurface {
    fn as_framebuffer_surface(&self) -> Option<&dyn IFramebufferPlatformSurface> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IFramebufferPlatformSurface for RasterSurface {
    fn create_framebuffer_render_target(&self) -> Rc<dyn IFramebufferRenderTarget> {
        Rc::new(RasterTarget {
            framebuffer: RefCell::new(None),
            frames: self.frames.clone(),
            keep_last: self.keep_last,
            last_rgba: self.last_rgba.clone(),
        })
    }
}

/// The surface of the gate's window: the raster framebuffer, `GATE_SURFACE=metal` (macOS Metal
/// texture not on screen), or `GATE_SURFACE=vulkan` (cross-platform `VK_EXT_headless_surface`
/// Vulkan swapchain), for which the compositor is made with the graphics of the system's GPU
/// device, so a GPU backend draws on that device and its queue, which the surface waits for when a
/// frame is presented. `GATE_SURFACE=none` is a surface that only counts its frames.
enum GateSurface {
    Raster {
        frames: Arc<AtomicU32>,
        last_rgba: Arc<Mutex<Option<(PixelSize, Vec<u8>)>>>,
    },
    Nothing(Arc<AtomicU32>),
    #[cfg(target_os = "macos")]
    Metal(Arc<ferroui_metal::offscreen::OffscreenMetalSurface>),
    Vulkan(Arc<ferroui_vulkan::offscreen::OffscreenVulkanSurface>),
    #[cfg(feature = "graphite-dawn")]
    Dawn(Arc<ferroui_dawn::offscreen::OffscreenDawnSurface>),
}

impl GateSurface {
    #[cfg(target_os = "macos")]
    fn metal() -> bool {
        counting::surface() == "metal"
    }

    fn vulkan() -> bool {
        counting::surface() == "vulkan"
    }

    #[cfg(feature = "graphite-dawn")]
    fn dawn() -> bool {
        counting::surface() == "dawn"
    }

    fn label() -> &'static str {
        match counting::surface() {
            "metal" => "Metal surface",
            "vulkan" => "Vulkan surface",
            "dawn" => "Dawn surface",
            "none" => "surface that draws nothing",
            _ => "raster framebuffer",
        }
    }

    fn dump_requested() -> bool {
        std::env::var_os("GATE_DUMP").is_some_and(|v| !v.is_empty())
    }

    fn graphics() -> Option<Arc<dyn ferroui_base::platform::IPlatformGraphics>> {
        #[cfg(target_os = "macos")]
        if Self::metal() {
            let graphics = ferroui_metal::offscreen::OffscreenMetalGraphics::try_new().expect("GATE_SURFACE=metal needs a Metal device");
            return Some(graphics);
        }
        if Self::vulkan() {
            let graphics = ferroui_vulkan::offscreen::OffscreenVulkanGraphics::try_new_with_reason().unwrap_or_else(
                |reason| panic!("GATE_SURFACE=vulkan needs a Vulkan device with VK_EXT_headless_surface: {reason}"),
            );
            return Some(graphics);
        }
        #[cfg(feature = "graphite-dawn")]
        if Self::dawn() {
            return Some(ferroui_skia::gpu::dawn::native_offscreen_dawn_graphics());
        }
        None
    }

    fn setup(window_impl: &Rc<ferroui_controls::testing::MockWindowImpl>) -> GateSurface {
        let keep_last = Self::dump_requested();
        #[cfg(target_os = "macos")]
        if Self::metal() {
            use ferroui_metal::offscreen::{OffscreenFramePresentation, OffscreenMetalSurface};
            let size = PixelSize::new((WIDTH * SCALING) as i32, (HEIGHT * SCALING) as i32);
            // At the pace of a display the next frame begins while the device draws this one.
            let pres = match keep_last {
                true => OffscreenFramePresentation::Kept,
                false if counting::is_paced() => OffscreenFramePresentation::Committed,
                false => OffscreenFramePresentation::Drawn,
            };
            let surface = OffscreenMetalSurface::new(size, SCALING, pres, None);
            window_impl.setup_surfaces(vec![surface.clone() as Arc<dyn IPlatformRenderSurface>]);
            return GateSurface::Metal(surface);
        }
        if Self::vulkan() {
            use ferroui_vulkan::offscreen::{OffscreenFramePresentation, OffscreenVulkanSurface};
            let size = PixelSize::new((WIDTH * SCALING) as i32, (HEIGHT * SCALING) as i32);
            let pres = if keep_last { OffscreenFramePresentation::Kept } else { OffscreenFramePresentation::Drawn };
            let surface = OffscreenVulkanSurface::with_presentation(size, SCALING, pres, None);
            window_impl.setup_surfaces(vec![surface.clone() as Arc<dyn IPlatformRenderSurface>]);
            return GateSurface::Vulkan(surface);
        }
        #[cfg(feature = "graphite-dawn")]
        if Self::dawn() {
            use ferroui_dawn::offscreen::OffscreenDawnPresentation;
            let size = PixelSize::new((WIDTH * SCALING) as i32, (HEIGHT * SCALING) as i32);
            let pres = if keep_last { OffscreenDawnPresentation::Kept } else { OffscreenDawnPresentation::Drawn };
            let surface = ferroui_skia::gpu::dawn::native_offscreen_dawn_surface(size, SCALING, pres);
            window_impl.setup_surfaces(vec![surface.clone() as Arc<dyn IPlatformRenderSurface>]);
            return GateSurface::Dawn(surface);
        }
        let frames = Arc::new(AtomicU32::new(0));
        if counting::surface() == "none" {
            let surface = NothingSurface::new(frames.clone());
            window_impl.setup_surfaces(vec![Arc::new(surface) as Arc<dyn IPlatformRenderSurface>]);
            return GateSurface::Nothing(frames);
        }
        let last_rgba = Arc::new(Mutex::new(None));
        window_impl.setup_surfaces(vec![Arc::new(RasterSurface {
            frames: frames.clone(),
            keep_last,
            last_rgba: last_rgba.clone(),
        }) as Arc<dyn IPlatformRenderSurface>]);
        GateSurface::Raster { frames, last_rgba }
    }

    fn frames(&self) -> u32 {
        match self {
            GateSurface::Raster { frames, .. } | GateSurface::Nothing(frames) => frames.load(Ordering::SeqCst),
            #[cfg(target_os = "macos")]
            GateSurface::Metal(surface) => surface.frames(),
            GateSurface::Vulkan(surface) => surface.frames(),
            #[cfg(feature = "graphite-dawn")]
            GateSurface::Dawn(surface) => surface.frames(),
        }
    }

    /// The count of the frames, for the render thread.
    fn counter(&self) -> FrameCounter {
        match self {
            GateSurface::Raster { frames, .. } | GateSurface::Nothing(frames) => {
                let frames = frames.clone();
                Box::new(move || frames.load(Ordering::SeqCst))
            }
            #[cfg(target_os = "macos")]
            GateSurface::Metal(surface) => {
                let surface = surface.clone();
                Box::new(move || surface.frames())
            }
            GateSurface::Vulkan(surface) => {
                let surface = surface.clone();
                Box::new(move || surface.frames())
            }
            #[cfg(feature = "graphite-dawn")]
            GateSurface::Dawn(surface) => {
                let surface = surface.clone();
                Box::new(move || surface.frames())
            }
        }
    }

    fn device_wait(&self) -> Duration {
        match self {
            GateSurface::Raster { .. } | GateSurface::Nothing(_) => Duration::ZERO,
            #[cfg(target_os = "macos")]
            GateSurface::Metal(surface) => surface.waited(),
            GateSurface::Vulkan(surface) => surface.waited(),
            #[cfg(feature = "graphite-dawn")]
            GateSurface::Dawn(surface) => surface.waited(),
        }
    }

    fn dump_pam(&self, path: &str) {
        let (sz, pixels, bgra) = match self {
            GateSurface::Raster { last_rgba, .. } => {
                let Some((sz, px)) = last_rgba.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
                (sz, px, false)
            }
            GateSurface::Nothing(_) => return,
            #[cfg(target_os = "macos")]
            GateSurface::Metal(surface) => {
                let Some((sz, px)) = surface.last_frame() else { return };
                (sz, px, true)
            }
            GateSurface::Vulkan(surface) => {
                let Some((sz, px)) = surface.last_frame() else { return };
                (sz, px, false)
            }
            #[cfg(feature = "graphite-dawn")]
            GateSurface::Dawn(surface) => {
                let Some((sz, px)) = surface.last_frame() else { return };
                (sz, px, false)
            }
        };
        let (w, h) = (sz.width as usize, sz.height as usize);
        let mut out = format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").into_bytes();
        if bgra {
            out.reserve(pixels.len());
            for px in pixels.chunks_exact(4) {
                out.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
            }
        } else {
            out.extend_from_slice(&pixels);
        }
        if let Some(parent) = std::path::Path::new(path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, out);
    }
}

/// The render target of a [`RasterSurface`]: an object of the server side, used on either thread
/// under the compositor lock; what it shares with the test is the atomic count of frames.
struct RasterTarget {
    framebuffer: RefCell<Option<Rc<RetainedFramebuffer>>>,
    frames: Arc<AtomicU32>,
    keep_last: bool,
    last_rgba: Arc<Mutex<Option<(PixelSize, Vec<u8>)>>>,
}

impl IPlatformRenderSurfaceRenderTarget for RasterTarget {}

impl IFramebufferRenderTarget for RasterTarget {
    fn lock(&self, _scene_info: &RenderTargetSceneInfo) -> (Rc<dyn ILockedFramebuffer>, FramebufferLockProperties) {
        let size = PixelSize::new((WIDTH * SCALING) as i32, (HEIGHT * SCALING) as i32);
        let mut framebuffer = self.framebuffer.borrow_mut();
        let framebuffer =
            framebuffer.get_or_insert_with(|| RetainedFramebuffer::new(size, PixelFormats::RGBA8888, AlphaFormat::Premul));
        let frames = self.frames.clone();
        let keep_last = self.keep_last;
        let last_rgba = self.last_rgba.clone();
        let locked = framebuffer.lock(Vector::new(96.0 * SCALING, 96.0 * SCALING), move |fb| {
            if keep_last {
                let sz = fb.size();
                let (w, h, rb) = (sz.width as usize, sz.height as usize, fb.row_bytes() as usize);
                let mut copy = Vec::with_capacity(w * h * 4);
                // SAFETY: framebuffer holds `h` rows of `rb` bytes during the blit callback.
                let pixels = unsafe { std::slice::from_raw_parts(fb.address(), rb * h) };
                for row in pixels.chunks(rb) {
                    copy.extend_from_slice(&row[..w * 4]);
                }
                *last_rgba.lock().unwrap_or_else(|e| e.into_inner()) = Some((sz, copy));
            }
            frames.fetch_add(1, Ordering::SeqCst);
        });
        (locked, FramebufferLockProperties::default())
    }

    fn dispose(&self) {
        if let Some(framebuffer) = self.framebuffer.borrow_mut().take() {
            framebuffer.dispose();
        }
    }
}

// --- the render thread ---------------------------------------------------------------------------

/// Returns how many frames the surface of the window received.
type FrameCounter = Box<dyn Fn() -> u32 + Send>;

#[derive(Default)]
struct RenderLoopState {
    /// The number the system gives the render thread.
    thread: u64,
    /// The loop was woken and has not ticked since.
    requested: bool,
    /// A tick is running.
    ticking: bool,
    /// A task of the last tick asked for the next one.
    wants_next_tick: bool,
    stopped: bool,
    /// Number of render ticks completed so far.
    ticks_completed: u64,
    /// The time spent inside the ticks so far.
    tick_time: Duration,
    /// What the render thread did in its ticks.
    ticks: threads::Own,
    /// At the pace of a display: the frames that missed a refresh, and the refreshes they missed.
    late_frames: u32,
    missed_refreshes: u64,
}

/// A render loop ticked by a thread of its own when it is woken: the compositor wakes it for
/// every batch it commits. It reports that it runs in the background.
#[derive(Default)]
struct WokenRenderLoop {
    tasks: Mutex<Vec<Arc<dyn IRenderLoopTask>>>,
    state: Mutex<RenderLoopState>,
    changed: Condvar,
}

impl WokenRenderLoop {
    fn state(&self) -> MutexGuard<'_, RenderLoopState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The body of the render thread: ticks when the loop is woken, and after [`TICK_INTERVAL`]
    /// when the last tick asked for another; at the pace of a display, with the refresh that
    /// follows. `presented` counts the frames of the surface.
    fn run(&self, presented: &dyn Fn() -> u32) {
        let mut display = counting::pace::Display::of_the_environment();
        let mut state = self.state();
        state.thread = threads::current();
        loop {
            while !state.stopped && !state.requested {
                let (next, result) = self.changed.wait_timeout(state, TICK_INTERVAL).unwrap_or_else(|e| e.into_inner());
                state = next;
                if result.timed_out() && state.wants_next_tick {
                    break;
                }
            }
            if state.stopped {
                return;
            }
            if let Some(display) = &display {
                drop(state);
                display.wait();
                state = self.state();
                if state.stopped {
                    return;
                }
            }
            state.requested = false;
            state.ticking = true;
            drop(state);

            let shown = presented();
            let counted = threads::own();
            let start = Instant::now();
            let tasks = self.tasks.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let mut wants_next_tick = false;
            for task in tasks {
                wants_next_tick |= task.render();
            }
            let elapsed = start.elapsed();
            let counted = threads::own().since(counted);
            let missed = display.as_mut().filter(|_| presented() != shown).map_or(0, |display| display.frame_is_ready());

            state = self.state();
            state.missed_refreshes += missed;
            state.late_frames += u32::from(missed > 0);
            state.ticking = false;
            state.wants_next_tick = wants_next_tick;
            state.ticks_completed = state.ticks_completed.wrapping_add(1);
            state.tick_time += elapsed;
            state.ticks.add(counted);
            self.changed.notify_all();
        }
    }

    fn tick_time(&self) -> Duration {
        self.state().tick_time
    }

    fn ticks(&self) -> threads::Own {
        self.state().ticks
    }

    fn ticks_completed(&self) -> u64 {
        self.state().ticks_completed
    }

    /// The frames that missed a refresh so far, and the refreshes they missed.
    fn missed(&self) -> (u32, u64) {
        let state = self.state();
        (state.late_frames, state.missed_refreshes)
    }

    /// The number of the render thread, once it runs.
    fn thread(&self) -> u64 {
        self.state().thread
    }

    /// Waits until a render tick completes beyond `seen_ticks`, for `timeout` at most.
    fn wait_for_progress(&self, seen_ticks: u64, timeout: Duration) {
        let state = self.state();
        if state.ticks_completed != seen_ticks || state.stopped {
            return;
        }
        let _ = self.changed.wait_timeout(state, timeout);
    }

    /// Waits until no render tick is pending, running, or scheduled for draw-ahead completion,
    /// for `timeout` at most.
    fn wait_idle(&self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        let mut state = self.state();
        while (state.requested || state.ticking || state.wants_next_tick) && Instant::now() < deadline {
            let rem = deadline.saturating_duration_since(Instant::now());
            let (next, _) = self.changed.wait_timeout(state, rem).unwrap_or_else(|e| e.into_inner());
            state = next;
        }
    }

    fn stop(&self) {
        self.state().stopped = true;
        self.changed.notify_all();
    }
}

impl IRenderLoop for WokenRenderLoop {
    fn add(&self, i: Arc<dyn IRenderLoopTask>) {
        self.tasks.lock().unwrap_or_else(|e| e.into_inner()).push(i);
    }

    fn remove(&self, i: &Arc<dyn IRenderLoopTask>) {
        self.tasks.lock().unwrap_or_else(|e| e.into_inner()).retain(|t| !Arc::ptr_eq(t, i));
    }

    fn runs_in_background(&self) -> bool {
        true
    }

    fn wakeup(&self) {
        self.state().requested = true;
        self.changed.notify_all();
    }
}

/// The global clock of the gate: animations subscribe to it, and it never ticks.
#[derive(Default)]
struct StillClock {
    subject: LightweightSubject<SignedDuration>,
    play_state: Cell<Option<PlayState>>,
}

impl IObservable<SignedDuration> for StillClock {
    fn subscribe(&self, observer: Rc<dyn IObserver<SignedDuration>>) -> Rc<dyn IDisposable> {
        self.subject.subscribe(observer)
    }
}

impl IClock for StillClock {
    fn play_state(&self) -> PlayState {
        self.play_state.get().unwrap_or(PlayState::Run)
    }

    fn set_play_state(&self, value: PlayState) {
        self.play_state.set(Some(value))
    }
}

impl IGlobalClock for StillClock {}

// --- the gate ------------------------------------------------------------------------------------

/// A shown window with a screen, rendering on a thread of the gate.
struct Gate {
    input_impl: Rc<ferroui_controls::testing::MockWindowImpl>,
    pointer: Option<Point>,
    // Declared before the services: the compositor is dropped before the application scope.
    _compositor: Rc<Compositor>,
    render_loop: Arc<WokenRenderLoop>,
    render_thread: Option<thread::JoinHandle<()>>,
    _services: CompositorTestServices,
    window: Ref<Window>,
    surface: GateSurface,
}

/// What a run of frames measured.
struct Run {
    /// The frames the frame index advanced by.
    frames: u32,
    /// The frames the surface received.
    rendered: u32,
    ui: Duration,
    render: Duration,
    /// The instructions the UI thread retired in the jobs of the frames, and the render thread in its ticks.
    jobs: threads::Own,
    ticks: threads::Own,
    wall: Duration,
    /// Of `render`, the time the frames waited for the device (the Metal surface).
    device_wait: Duration,
    /// At the pace of a display: the frames that missed a refresh, and the refreshes they missed.
    late_frames: u32,
    missed_refreshes: u64,
    /// Per-frame sequential wall time samples (ms), used for over-time graphs, tail percentiles,
    /// rolling worst-window bursts, and drift detection.
    frame_wall_ms: Vec<f64>,
    /// Per-frame sequential UI thread busy time samples (ms).
    frame_ui_ms: Vec<f64>,
    /// Per-frame sequential render thread tick time samples (ms).
    frame_render_ms: Vec<f64>,
    /// Periodic in-process RSS samples (MB) across the run (up to ~25 samples).
    rss_timeline_mb: Vec<f64>,
    /// Periodic in-process physical memory footprint samples (MB) across the run (macOS `phys_footprint`, else RSS).
    footprint_timeline_mb: Vec<f64>,
}

/// The render interface, the font manager and the text shaper of the gate: those of the desktop
/// program (Skia and HarfBuzz) or, selected by `FERROUI_RENDERER` when the matching Cargo feature
/// is enabled:
/// - `progpu` (feature `progpu`): ProGPU render interface, font manager and text shaper;
/// - `vello`, `vello-hybrid`, `vello-gpu`, `vello-cpu` (feature `vello`): Vello render interface
///   and font manager with HarfBuzz text shaping;
/// - `quartz` / `quartz-metal` (macOS, feature `quartz` / `quartz-metal`): Quartz render interface,
///   CoreText font manager and CoreText text shaper.
fn with_backend(services: TestServices) -> TestServices {
    let renderer = std::env::var("FERROUI_RENDERER").ok();
    let renderer = renderer.as_deref().map(str::trim);

    #[cfg(feature = "progpu")]
    if renderer == Some("progpu") {
        let shaper_name = std::env::var("FERROUI_TEXT_SHAPER").ok();
        let shaper: Rc<dyn ferroui_base::platform::ITextShaperImpl> = match shaper_name
            .as_deref()
            .map(str::trim)
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("direct-ot" | "direct_ot" | "directot") => Rc::new(ferroui_progpu::DirectOpenTypeTextShaper::new()),
            Some("harfbuzz" | "hb") => Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new()),
            _ => Rc::new(ferroui_progpu::ProGpuTextShaper::new()),
        };
        return services
            .with_render_interface(chosen(Rc::new(ferroui_progpu::ProGpuPlatformRenderInterface::new())))
            .with_font_manager_impl(Rc::new(ferroui_progpu::ProGpuFontManager::new()))
            .with_text_shaper_impl(shaper);
    }

    #[cfg(feature = "progpu-rust")]
    if renderer == Some("progpu-rust") {
        let shaper_env = std::env::var("FERROUI_TEXT_SHAPER").ok();
        let shaper: Rc<dyn ferroui_base::platform::ITextShaperImpl> = match shaper_env.as_deref() {
            Some("direct-ot") | Some("direct_ot") | Some("directot") => {
                Rc::new(ferroui_progpu_rust::DirectOpenTypeTextShaper::new())
            }
            Some("harfbuzz") | Some("hb") => Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new()),
            _ => Rc::new(ferroui_progpu_rust::ProGpuTextShaper::new()),
        };
        return services
            .with_render_interface(chosen(Rc::new(ferroui_progpu_rust::ProGpuPlatformRenderInterface::new())))
            .with_font_manager_impl(Rc::new(ferroui_progpu_rust::ProGpuFontManager::new()))
            .with_text_shaper_impl(shaper);
    }

    #[cfg(feature = "vello")]
    if let Some(options) = match renderer {
        Some("vello") => Some(ferroui_vello::VelloOptions::default()),
        Some("vello-hybrid") => {
            Some(ferroui_vello::VelloOptions::with_rendering_mode(ferroui_vello::VelloRenderingMode::Hybrid))
        }
        Some("vello-gpu") => {
            Some(ferroui_vello::VelloOptions::with_rendering_mode(ferroui_vello::VelloRenderingMode::Gpu))
        }
        Some("vello-cpu") => {
            Some(ferroui_vello::VelloOptions::with_rendering_mode(ferroui_vello::VelloRenderingMode::Cpu))
        }
        _ => None,
    } {
        return services
            .with_render_interface(chosen(Rc::new(ferroui_vello::PlatformRenderInterface::new(options))))
            .with_font_manager_impl(Rc::new(ferroui_vello::FontManagerImpl::new()))
            .with_text_shaper_impl(Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new()));
    }

    #[cfg(all(target_os = "macos", feature = "quartz"))]
    if matches!(renderer, Some("quartz" | "quartz-metal")) {
        return services
            .with_render_interface(chosen(Rc::new(ferroui_quartz::QuartzRenderInterface)))
            .with_font_manager_impl(Rc::new(ferroui_quartz::QuartzFontManager::default()))
            .with_text_shaper_impl(Rc::new(ferroui_quartz::QuartzTextShaper));
    }

    #[cfg(feature = "skia")]
    {
        // Named only by the backends of the other features.
        let _ = renderer;
        counting::choose_how_skia_draws();
        services
            .with_render_interface(chosen(Rc::new(ferroui_skia::PlatformRenderInterface::new(None, None))))
            .with_font_manager_impl(Rc::new(ferroui_skia::FontManagerImpl::new()))
            .with_text_shaper_impl(Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new()))
    }
    #[cfg(not(feature = "skia"))]
    {
        let _ = services;
        panic!(
            "frame_gate built without `skia` requires FERROUI_RENDERER matching an enabled feature (got {renderer:?})"
        );
    }
}

impl Gate {
    /// Starts an application with the services of the desktop program (Skia, HarfBuzz, the light
    /// Fluent theme, Roboto from files) and shows `screen` in a window; the first frame is
    /// rendered by the UI thread (the show is a synchronous commit), the ones after it by the
    /// render thread.
    /// Shows `screen`; with `pointer`, a mouse moves to that point of the window first, so that
    /// pointer-over and tooltips follow the scene as on a desktop with the pointer in the window.
    fn start(screen: impl FnOnce() -> Ref<Control>, pointer: Option<Point>) -> Gate {
        counting::kept::own_folder();
        if std::env::var_os("PERF_FONTS").is_none() {
            std::env::set_var("PERF_FONTS", concat!(env!("CARGO_MANIFEST_DIR"), "/../../src/FerroUI.Themes.Material/Assets"));
        }
        let services = CompositorTestServices::start(
            with_backend(TestServices::styled_window())
                .with_global_clock(Rc::new(StillClock::default()))
                // As an application: input goes through the pre-processors (pointer-over), and
                // tooltips follow the pointer (`ToolTipService`, registered with the input manager).
                .with_input_manager(Rc::new(InputManager::new()))
                .with_theme(|| FluentTheme::new().as_style()),
        );
        // What the application of the program does when it initialises (`app.rs`).
        Application::current()
            .expect("the application of the gate")
            .set_requested_theme_variant(Some(ThemeVariant::light()));
        FontManager::current().add_font_collection(Rc::new(DeviceRoboto::new()));

        let render_loop = Arc::new(WokenRenderLoop::default());
        let compositor = Compositor::with_render_thread(
            render_loop.clone(),
            GateSurface::graphics(),
            true,
            &MediaContext::instance().scheduler(),
            Dispatcher::ui_thread(),
            None,
            None,
        );
        assert!(compositor.renders_on_render_thread());

        let window_impl = MockWindowingPlatform::create_window_mock_with_size(WIDTH, HEIGHT);
        window_impl.setup_compositor(Some(compositor.clone()));
        window_impl.render_scaling.set(SCALING);
        window_impl.desktop_scaling.set(SCALING);
        let surface = GateSurface::setup(&window_impl);

        let input_impl = window_impl.clone();
        let window = Window::with_impl(window_impl);
        window.set_width(WIDTH);
        window.set_height(HEIGHT);
        window.set_can_resize(false);
        window.set_content(Some(Control::boxed(screen())));
        window.show();

        let thread_loop = render_loop.clone();
        let presented = surface.counter();
        let render_thread = thread::spawn(move || thread_loop.run(&*presented));
        Gate {
            input_impl,
            pointer,
            _compositor: compositor,
            render_loop,
            render_thread: Some(render_thread),
            _services: services,
            window,
            surface,
        }
    }

    /// Moves a mouse to the gate's pointer position, once the screen is laid out and rendered.
    fn move_pointer(&self) {
        let Some(position) = self.pointer else { return };
        let input = ferroui_controls::platform::ITopLevelImpl::input(&*self.input_impl).expect("the window handles input");
        let device: Rc<dyn IInputDevice> = MouseDevice::new();
        let args: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(RawPointerEventArgs::new(
            device,
            0,
            self.window.input_root(),
            RawPointerEventType::Move,
            position,
            RawInputModifiers::NONE,
        ));
        ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*input, Default::default(), &args);
    }

    /// Runs the jobs of the UI thread until the screen's animation frames have advanced the frame
    /// index by `frames`, and returns what that took (including per-frame over-time series).
    fn run(&self, frames: i32) -> Run {
        let first = Clock::frame();
        let target = first + frames;
        let rendered = self.surface.frames();
        let tick_time = self.render_loop.tick_time();
        let ticks = self.render_loop.ticks();
        let (late_frames, missed_refreshes) = self.render_loop.missed();
        let mut jobs_did = threads::Own::default();
        let waited = self.surface.device_wait();
        let start = Instant::now();
        let mut ui = Duration::ZERO;
        let mut last = first;
        let mut moved_at = start;
        let capacity = frames.max(0) as usize;
        let mut frame_wall_ms = Vec::with_capacity(capacity);
        let mut frame_ui_ms = Vec::with_capacity(capacity);
        let mut frame_render_ms = Vec::with_capacity(capacity);
        let sample_stride = (capacity / 24).max(1);
        let mut rss_timeline_mb = Vec::with_capacity(26);
        let mut footprint_timeline_mb = Vec::with_capacity(26);
        let (r0, f0) = memory_stats_mb();
        rss_timeline_mb.push(r0);
        footprint_timeline_mb.push(f0);
        let mut frame_start = start;
        let mut frame_ui = Duration::ZERO;
        let mut frame_render_start = tick_time;
        while Clock::frame() < target {
            let seen_ticks = self.render_loop.ticks_completed();
            // A look at an empty queue is neither timed nor counted: a UI thread that is done sooner waits longer for the render thread and looks
            // more often, and would seem to cost more. A job that is posted after the look is run, and counted, in the next turn.
            if Dispatcher::ui_thread().has_jobs_with_priority(DispatcherPriority::SYSTEM_IDLE) {
                let counted = threads::own();
                let jobs = Instant::now();
                Dispatcher::ui_thread().run_jobs(None);
                let job_elapsed = jobs.elapsed();
                jobs_did.add(threads::own().since(counted));
                ui += job_elapsed;
                frame_ui += job_elapsed;
            }
            let frame = Clock::frame();
            if frame != last {
                let now = Instant::now();
                let steps = (frame - last).max(1) as usize;
                let wall_step = now.duration_since(frame_start).as_secs_f64() * 1000.0 / steps as f64;
                let ui_step = frame_ui.as_secs_f64() * 1000.0 / steps as f64;
                let now_render = self.render_loop.tick_time();
                let render_step = now_render.saturating_sub(frame_render_start).as_secs_f64() * 1000.0 / steps as f64;
                for _ in 0..steps {
                    frame_wall_ms.push(wall_step);
                    frame_ui_ms.push(ui_step);
                    frame_render_ms.push(render_step);
                }
                if frame_wall_ms.len() % sample_stride == 0 || frame >= target {
                    let (rm, fm) = memory_stats_mb();
                    rss_timeline_mb.push(rm);
                    footprint_timeline_mb.push(fm);
                }
                last = frame;
                moved_at = now;
                frame_start = now;
                frame_ui = Duration::ZERO;
                frame_render_start = now_render;
                continue;
            }
            assert!(moved_at.elapsed() < FRAME_TIMEOUT, "the frame index stood at {frame} for {FRAME_TIMEOUT:?}");
            self.render_loop.wait_for_progress(seen_ticks, Duration::from_millis(2));
        }
        Run {
            frames: (Clock::frame() - first) as u32,
            rendered: self.surface.frames() - rendered,
            ui,
            render: self.render_loop.tick_time().saturating_sub(tick_time),
            jobs: jobs_did,
            ticks: self.render_loop.ticks().since(ticks),
            wall: start.elapsed(),
            device_wait: self.surface.device_wait().saturating_sub(waited),
            late_frames: self.render_loop.missed().0 - late_frames,
            missed_refreshes: self.render_loop.missed().1 - missed_refreshes,
            frame_wall_ms,
            frame_ui_ms,
            frame_render_ms,
            rss_timeline_mb,
            footprint_timeline_mb,
        }
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        // The render thread ends first: the window is closed by frames of this thread.
        self.render_loop.stop();
        if let Some(handle) = self.render_thread.take() {
            let _ = handle.join();
        }
        self.window.close();
    }
}

/// The instructions and the cycles of a frame on each of the two threads, as fields of the line of the gate: nothing where the system does not count them.
fn thread_fields(run: &Run) -> String {
    if run.jobs.instructions == 0 {
        return String::new();
    }
    let per_frame = |count: u64| count / u64::from(run.frames.max(1));
    format!(
        ",\"ui_instructions_per_frame\":{},\"render_instructions_per_frame\":{},\"ui_cycles_per_frame\":{},\"render_cycles_per_frame\":{}",
        per_frame(run.jobs.instructions),
        per_frame(run.ticks.instructions),
        per_frame(run.jobs.cycles),
        per_frame(run.ticks.cycles)
    )
}

/// Shows `screen`, runs the warm-up frames and the measured ones, and prints the line of the gate
/// and a summary.
fn measure(bench: &str, pointer: Option<Point>, screen: impl FnOnce() -> Ref<Control>) {
    let frames = variable("GATE_FRAMES", 240).max(1);
    let warmup = variable("GATE_WARMUP", 60);
    let gate = Gate::start(screen, pointer);
    gate.run(warmup);
    counting::kept::wait_until_written();
    gate.move_pointer();
    gate.run(warmup.min(10));
    let counters = ferroui_base::diagnostics::perf_counters::snapshot();
    let watch = device::begin();
    let before = threads::begin(gate.render_loop.thread());
    let run = gate.run(frames);
    let parts = before.and_then(threads::Before::end);
    let drawn = watch.map(device::Watch::end);
    let counters = ferroui_base::diagnostics::perf_counters::snapshot().since(&counters);
    assert!(run.rendered > 0, "{bench}: the surface received no frame");
    // Every frame of the scenarios changes the picture, so every render pass has a batch to
    // commit: fewer frames received than frames run means passes that committed nothing.
    assert!(
        u64::from(run.rendered) * 10 >= u64::from(run.frames) * 9,
        "{bench}: the surface received {} frames of {}: render passes committed nothing",
        run.rendered,
        run.frames
    );

    let per_frame = |time: Duration| time.as_secs_f64() * 1000.0 / f64::from(run.frames);
    let (ui, render, wall) = (per_frame(run.ui), per_frame(run.render), per_frame(run.wall));
    let overtime = OverTimeStats::from_samples(&run.frame_wall_ms);
    let ui_overtime = OverTimeStats::from_samples(&run.frame_ui_ms);
    let render_overtime = OverTimeStats::from_samples(&run.frame_render_ms);
    let mut device_wait = if counting::draws_on_a_gpu() {
        format!(",\"device_wait_ms_per_frame\":{:.4}", per_frame(run.device_wait))
    } else {
        String::new()
    };
    device_wait += &drawn.map(|drawn| drawn.fields(run.frames)).unwrap_or_default();
    device_wait += &counting::surface_fields();
    if counting::is_paced() {
        device_wait += &format!(",\"late_frames\":{},\"missed_refreshes\":{}", run.late_frames, run.missed_refreshes);
    }
    let counted =
        parts.as_ref().map(|parts| parts.fields(run.frames, run.jobs.instructions, run.ticks.instructions)).unwrap_or_default();
    let (rss_end_mb, fp_end_mb) = memory_stats_mb();
    let rss_start_mb = run.rss_timeline_mb.first().copied().unwrap_or(rss_end_mb);
    let rss_peak_mb = run.rss_timeline_mb.iter().copied().fold(rss_end_mb, f64::max);
    let rss_growth_mb = rss_end_mb - rss_start_mb;
    let fp_start_mb = run.footprint_timeline_mb.first().copied().unwrap_or(fp_end_mb);
    let fp_peak_mb = run.footprint_timeline_mb.iter().copied().fold(fp_end_mb, f64::max);
    let fp_growth_mb = fp_end_mb - fp_start_mb;
    let fmt_mb_vec = |v: &[f64]| v.iter().map(|x| format!("{x:.1}")).collect::<Vec<_>>().join(",");
    let memory = format!(
        ",\"frames_mb\":{rss_end_mb:.1},\"rss_start_mb\":{rss_start_mb:.1},\"rss_peak_mb\":{rss_peak_mb:.1},\
         \"rss_growth_mb\":{rss_growth_mb:.2},\"footprint_start_mb\":{fp_start_mb:.1},\"footprint_mb\":{fp_end_mb:.1},\
         \"footprint_peak_mb\":{fp_peak_mb:.1},\"footprint_growth_mb\":{fp_growth_mb:.2},\
         \"rss_timeline_mb\":[{}],\"footprint_timeline_mb\":[{}]",
        fmt_mb_vec(&run.rss_timeline_mb),
        fmt_mb_vec(&run.footprint_timeline_mb),
    );
    let overtime_fields = format!(
        ",\"wall_p50_ms\":{:.4},\"wall_p95_ms\":{:.4},\"wall_p99_ms\":{:.4},\"wall_max_ms\":{:.4},\
         \"worst_window_ms\":{:.4},\"early_mean_ms\":{:.4},\"late_mean_ms\":{:.4},\"drift_ratio\":{:.4},\
         \"spike_count\":{},\"spike_pct\":{:.2},\"ui_p95_ms\":{:.4},\"render_p95_ms\":{:.4},\"timeline_ms\":{}",
        overtime.p50_ms,
        overtime.p95_ms,
        overtime.p99_ms,
        overtime.max_ms,
        overtime.worst_window_ms,
        overtime.early_mean_ms,
        overtime.late_mean_ms,
        overtime.drift_ratio,
        overtime.spike_count,
        overtime.spike_pct,
        ui_overtime.p95_ms,
        render_overtime.p95_ms,
        overtime.timeline_json()
    );
    println!(
        "GATE {{\"bench\":\"{bench}\",\"frames\":{},\"warmup\":{warmup},\"ui_ms_per_frame\":{ui:.4},\
         \"render_ms_per_frame\":{render:.4},\"wall_ms_per_frame\":{wall:.4},\"rendered\":{}{device_wait}{memory}{overtime_fields}{}}}",
        run.frames,
        run.rendered,
        thread_fields(&run) + &counted
    );
    if let Some(parts) = &parts {
        println!("{bench} threads, in millions of instructions a frame: {}", parts.summary(run.frames));
    }
    println!(
        "{bench}: {} frames after {warmup} of warm-up ({} rendered), {} {} x {}, render-thread mode: \
         UI thread {ui:.3} ms a frame, render thread {render:.3} ms a frame, {wall:.3} ms a frame of wall time ({:.1} fps)",
        run.frames,
        run.rendered,
        GateSurface::label(),
        (WIDTH * SCALING) as i32,
        (HEIGHT * SCALING) as i32,
        1000.0 / wall
    );
    println!(
        "{bench} over-time: [{}] p50={:.2}ms p95={:.2}ms p99={:.2}ms max={:.2}ms worst-16f={:.2}ms drift={:.2}x (early={:.2}ms -> late={:.2}ms) spikes={}/{} ({:.1}% > {:.1}ms)",
        overtime.sparkline(),
        overtime.p50_ms,
        overtime.p95_ms,
        overtime.p99_ms,
        overtime.max_ms,
        overtime.worst_window_ms,
        overtime.drift_ratio,
        overtime.early_mean_ms,
        overtime.late_mean_ms,
        overtime.spike_count,
        run.frame_wall_ms.len(),
        overtime.spike_pct,
        overtime.spike_threshold_ms,
    );
    println!(
        "{bench} memory: rss {rss_start_mb:.1}->{rss_end_mb:.1} MB (peak {rss_peak_mb:.1}, Δ{rss_growth_mb:+.2} MB) | footprint {fp_start_mb:.1}->{fp_end_mb:.1} MB (peak {fp_peak_mb:.1}, Δ{fp_growth_mb:+.2} MB)"
    );
    if let Ok(dump_path) = std::env::var("GATE_DUMP") {
        if !dump_path.trim().is_empty() {
            // Drain the last committed batch on the render thread without advancing `Clock::frame()`
            // so all backends (pipelined draw-ahead and synchronous) dump the exact same frame index.
            gate.render_loop.wait_idle(Duration::from_secs(2));
            gate.surface.dump_pam(dump_path.trim());
        }
    }
    if let Ok(path) = std::env::var("GATE_SAMPLES_JSON") {
        let fmt_vec = |v: &[f64]| {
            v.iter().map(|x| format!("{x:.4}")).collect::<Vec<_>>().join(",")
        };
        let payload = format!(
            "{{\"bench\":\"{bench}\",\"wall_ms\":[{}],\"ui_ms\":[{}],\"render_ms\":[{}],\"rss_mb\":[{}],\"footprint_mb\":[{}]}}\n",
            fmt_vec(&run.frame_wall_ms),
            fmt_vec(&run.frame_ui_ms),
            fmt_vec(&run.frame_render_ms),
            fmt_mb_vec(&run.rss_timeline_mb),
            fmt_mb_vec(&run.footprint_timeline_mb),
        );
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = file.write_all(payload.as_bytes());
        }
    }
    // With the feature `counters`: the work of the framework per frame (nothing without it).
    if cfg!(feature = "counters") {
        println!("{bench} counters:\n{}", counters.report_per(u64::from(run.frames), "frame"));
    }
    drop(gate);
    counting::kept::take_away();
}

/// Fast in-process memory stats in megabytes: `(rss_mb, phys_footprint_mb)`.
fn memory_stats_mb() -> (f64, f64) {
    #[cfg(target_os = "macos")]
    {
        #[repr(C, align(8))]
        struct TaskVmInfoBuf {
            words: [u32; 96],
        }
        const TASK_VM_INFO: u32 = 22;
        const TASK_VM_INFO_COUNT: u32 = 93;
        unsafe extern "C" {
            fn mach_task_self() -> u32;
            fn task_info(target_task: u32, flavor: u32, task_info_out: *mut u32, task_info_cnt: *mut u32) -> i32;
        }
        let mut buf = TaskVmInfoBuf { words: [0; 96] };
        let mut count = TASK_VM_INFO_COUNT;
        // SAFETY: `buf` is 384 bytes (>= 372 bytes = 93 * 4) and 8-byte aligned; offsets 16 and 144
        // match `task_vm_info_data_t.{resident_size, phys_footprint}` on 64-bit Darwin.
        let kr = unsafe { task_info(mach_task_self(), TASK_VM_INFO, buf.words.as_mut_ptr(), &mut count) };
        if kr == 0 {
            let bytes = unsafe { std::slice::from_raw_parts(buf.words.as_ptr().cast::<u8>(), 372) };
            let rss = u64::from_ne_bytes(bytes[16..24].try_into().unwrap()) as f64 / (1024.0 * 1024.0);
            let fp = u64::from_ne_bytes(bytes[144..152].try_into().unwrap()) as f64 / (1024.0 * 1024.0);
            return (rss, fp);
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(statm) = std::fs::read_to_string("/proc/self/statm") {
            if let Some(pages) = statm.split_whitespace().nth(1).and_then(|s| s.parse::<f64>().ok()) {
                let rss = pages * 4096.0 / (1024.0 * 1024.0);
                return (rss, rss);
            }
        }
    }
    #[cfg(unix)]
    {
        let rss = std::process::Command::new("ps")
            .args(["-o", "rss=", "-p", &std::process::id().to_string()])
            .output()
            .ok()
            .and_then(|output| String::from_utf8(output.stdout).ok())
            .and_then(|kilobytes| kilobytes.trim().parse::<f64>().ok())
            .map_or(0.0, |kilobytes| kilobytes / 1024.0);
        (rss, rss)
    }
    #[cfg(not(unix))]
    {
        (0.0, 0.0)
    }
}

#[test]
#[ignore = "the frame gate: run in an optimised build with --ignored --nocapture --test-threads=1"]
fn scenario_of_the_environment() {
    // Without `PERF_SCENARIO` it measures nothing, so that the gate's run of every test is as before.
    let Ok(scenario) = std::env::var("PERF_SCENARIO") else { return };
    let tier = variable("PERF_TIER", 5);
    match scenario.trim() {
        "wall" => measure(&format!("wall/{tier}"), None, || WallView::new(tier, 0).upcast()),
        "patchwork" => measure(&format!("patchwork/{tier}"), None, || PatchworkView::new(tier, 0).upcast()),
        _ => measure(&format!("gauntlet/{tier}"), None, || GauntletView::new(tier, 0).upcast()),
    }
}

#[test]
#[ignore = "the frame gate: run in an optimised build with --ignored --nocapture --test-threads=1"]
fn gauntlet_tier_16() {
    measure("gauntlet/16", None, || GauntletView::new(16, 0).upcast());
}

#[test]
#[ignore = "the frame gate: run in an optimised build with --ignored --nocapture --test-threads=1"]
fn still_wall_tier_20() {
    measure("wall/20", None, || WallView::new(20, 0).upcast());
}

#[test]
#[ignore = "the frame gate: run in an optimised build with --ignored --nocapture --test-threads=1"]
fn still_wall_tier_20_with_the_pointer_in_the_window() {
    measure("wall/20+pointer", Some(Point::new(WIDTH / 2.0, HEIGHT / 2.0)), || WallView::new(20, 0).upcast());
}

#[test]
#[ignore = "the frame gate: run in an optimised build with --ignored --nocapture --test-threads=1"]
fn patchwork_tier_17() {
    measure("patchwork/17", None, || PatchworkView::new(17, 0).upcast());
}
