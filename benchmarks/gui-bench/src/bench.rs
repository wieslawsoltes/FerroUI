//! Deterministic cross-platform / all-backend benchmark driver for `ferroui-gui-bench`.
//!
//! Runs the exact `1280x800` `app` and `list` scenarios inside FerroUI's real `Window`,
//! `Compositor` (render-thread mode), and `InputManager`, rendering to either:
//! - `--surface metal` (macOS): real GPU `OffscreenMetalSurface` with GPU fence wait
//!   (`device_wait_ms`) and `last_frame()` readback for pixel verification.
//! - `--surface raster` (all platforms): in-memory `RetainedFramebuffer` (RGBA8888 premul)
//!   with direct pixel verification and `.pam` screenshot dump.

use crate::app_ui::AppDashboard;
use crate::list_ui::ListDashboard;
use crate::spec::*;
use ferroui_base::animation::{IClock, IGlobalClock, PlayState, SignedDuration};
use ferroui_base::input::raw::{
    RawKeyEventArgs, RawKeyEventType, RawMouseWheelEventArgs, RawPointerEventArgs,
    RawPointerEventType, RawTextInputEventArgs,
};
use ferroui_base::input::{
    IInputDevice, IKeyboardDevice, InputManager, Key, KeyDeviceType, KeyboardDevice, MouseDevice,
    PhysicalKey, RawInputModifiers,
};
use ferroui_base::media::MediaContext;
use ferroui_base::platform::surfaces::{
    FramebufferLockProperties, IFramebufferPlatformSurface, IFramebufferRenderTarget,
    IPlatformRenderSurface, IPlatformRenderSurfaceRenderTarget,
};
use ferroui_base::platform::{
    AlphaFormat, ILockedFramebuffer, PixelFormats, RenderTargetSceneInfo, RetainedFramebuffer,
};
use ferroui_base::reactive::{IDisposable, IObservable, IObserver, LightweightSubject};
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::rendering::{IRenderLoop, IRenderLoopTask};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{PixelSize, Point, Ref, Size, Vector};
use ferroui_controls::platform::ITopLevelImpl;
use ferroui_controls::testing::{CompositorTestServices, MockWindowImpl, MockWindowingPlatform, TestServices};
use ferroui_controls::{Application, Control, Window, WindowResizeReason};
use ferroui_themes_simple::SimpleTheme;
use serde::Serialize;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceKind {
    Metal,
    Raster,
}

#[derive(Debug, Clone)]
pub struct BenchConfig {
    pub scenario: Scenario,
    pub backend: String,
    pub surface: SurfaceKind,
    pub scaling: f64,
    pub iterations: usize,
    pub verify_pixels: bool,
    pub dump_frame: Option<String>,
    pub json_out: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StepResult {
    pub step: String,
    pub samples: usize,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub mean_ms: f64,
    pub min_ms: f64,
    pub max_ms: f64,
    pub ui_p50_ms: f64,
    pub render_p50_ms: f64,
    pub gpu_wait_p50_ms: f64,
    pub drift_ratio: f64,
    pub samples_ms: Vec<f64>,
    pub rss_mb: f64,
    pub footprint_mb: f64,
    pub missed_144hz_pct: Option<f64>,
    pub missed_60hz_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemorySample {
    pub phase: String,
    pub rss_mb: f64,
    pub footprint_mb: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PixelCheckResult {
    pub x: i32,
    pub y: i32,
    pub expected: String,
    pub actual: String,
    pub passed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BenchReport {
    pub scenario: String,
    pub rows: usize,
    pub elements: usize,
    pub backend: String,
    pub surface: String,
    pub scaling: f64,
    pub startup_build_ms: f64,
    pub startup_show_ms: f64,
    pub startup_first_frame_ms: f64,
    pub startup_total_ms: f64,
    pub rss_mb: f64,
    pub rss_end_mb: f64,
    pub rss_peak_mb: f64,
    pub rss_growth_mb: f64,
    pub footprint_start_mb: f64,
    pub footprint_end_mb: f64,
    pub footprint_peak_mb: f64,
    pub footprint_growth_mb: f64,
    pub memory_timeline: Vec<MemorySample>,
    pub idle_frames: u32,
    pub pixel_checks_passed: bool,
    pub pixel_checks: Vec<PixelCheckResult>,
    pub steps: Vec<StepResult>,
}

// ---- Render loop & surfaces -------------------------------------------------------------------

#[derive(Default)]
struct RenderLoopState {
    requested: bool,
    ticking: bool,
    wants_next_tick: bool,
    stopped: bool,
    tick_time: Duration,
}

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

    fn run(&self) {
        let mut state = self.state();
        loop {
            while !state.stopped && !state.requested {
                let (next, res) = self
                    .changed
                    .wait_timeout(state, Duration::from_millis(8))
                    .unwrap_or_else(|e| e.into_inner());
                state = next;
                if res.timed_out() && state.wants_next_tick {
                    break;
                }
            }
            if state.stopped {
                return;
            }
            state.requested = false;
            state.ticking = true;
            drop(state);

            let start = Instant::now();
            let tasks = self.tasks.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let mut wants = false;
            for task in tasks {
                wants |= task.render();
            }
            let elapsed = start.elapsed();

            state = self.state();
            state.ticking = false;
            state.wants_next_tick = wants;
            state.tick_time += elapsed;
            self.changed.notify_all();
        }
    }

    fn tick_time(&self) -> Duration {
        self.state().tick_time
    }

    fn wait_for_tick_end(&self) {
        let mut state = self.state();
        while state.ticking {
            state = self
                .changed
                .wait_timeout(state, Duration::from_millis(8))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    fn wait_for_progress(&self, timeout: Duration) {
        let state = self.state();
        if state.requested || state.ticking {
            let _ = self.changed.wait_timeout(state, timeout);
        } else {
            drop(state);
            thread::yield_now();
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
        self.play_state.set(Some(value));
    }
}

impl IGlobalClock for StillClock {}

struct RasterShared {
    size: Mutex<(PixelSize, f64)>,
    frames: AtomicU32,
    last_rgba: Mutex<Option<(PixelSize, Vec<u8>)>>,
}

struct RasterSurface {
    shared: Arc<RasterShared>,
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
        Rc::new(RasterTarget { framebuffer: RefCell::new(None), shared: self.shared.clone() })
    }
}

struct RasterTarget {
    framebuffer: RefCell<Option<Rc<RetainedFramebuffer>>>,
    shared: Arc<RasterShared>,
}

impl IPlatformRenderSurfaceRenderTarget for RasterTarget {}

impl IFramebufferRenderTarget for RasterTarget {
    fn lock(&self, _scene_info: &RenderTargetSceneInfo) -> (Rc<dyn ILockedFramebuffer>, FramebufferLockProperties) {
        let (size, scaling) = *self.shared.size.lock().unwrap_or_else(|e| e.into_inner());
        let mut fb_slot = self.framebuffer.borrow_mut();
        let needs_new = fb_slot.as_ref().is_none_or(|fb| fb.size() != size);
        if needs_new {
            if let Some(old) = fb_slot.take() {
                old.dispose();
            }
            *fb_slot = Some(RetainedFramebuffer::new(size, PixelFormats::RGBA8888, AlphaFormat::Premul));
        }
        let fb = fb_slot.as_ref().unwrap();
        let shared = self.shared.clone();
        let locked = fb.lock(Vector::new(96.0 * scaling, 96.0 * scaling), move |framebuffer| {
            let sz = framebuffer.size();
            let (w, h, rb) = (sz.width as usize, sz.height as usize, framebuffer.row_bytes() as usize);
            let mut copy = Vec::with_capacity(w * h * 4);
            // SAFETY: framebuffer contains `h` rows of `rb` bytes, valid during blit callback.
            let pixels = unsafe { std::slice::from_raw_parts(framebuffer.address(), rb * h) };
            for row in pixels.chunks(rb) {
                copy.extend_from_slice(&row[..w * 4]);
            }
            *shared.last_rgba.lock().unwrap_or_else(|e| e.into_inner()) = Some((sz, copy));
            shared.frames.fetch_add(1, Ordering::SeqCst);
        });
        (locked, FramebufferLockProperties::default())
    }

    fn dispose(&self) {
        if let Some(fb) = self.framebuffer.borrow_mut().take() {
            fb.dispose();
        }
    }
}

enum BenchSurface {
    Raster(Arc<RasterShared>),
    #[cfg(target_os = "macos")]
    Metal(Arc<ferroui_metal::offscreen::OffscreenMetalSurface>),
}

impl BenchSurface {
    fn frames(&self) -> u32 {
        match self {
            BenchSurface::Raster(s) => s.frames.load(Ordering::SeqCst),
            #[cfg(target_os = "macos")]
            BenchSurface::Metal(s) => s.frames(),
        }
    }

    fn device_wait(&self) -> Duration {
        match self {
            BenchSurface::Raster(_) => Duration::ZERO,
            #[cfg(target_os = "macos")]
            BenchSurface::Metal(s) => s.waited(),
        }
    }

    fn resize(&self, width: f64, height: f64, scaling: f64) {
        let size = PixelSize::new((width * scaling).round() as i32, (height * scaling).round() as i32);
        match self {
            BenchSurface::Raster(s) => {
                *s.size.lock().unwrap_or_else(|e| e.into_inner()) = (size, scaling);
            }
            #[cfg(target_os = "macos")]
            BenchSurface::Metal(s) => s.resize(size, scaling),
        }
    }

    fn last_frame(&self) -> Option<(PixelSize, Vec<u8>)> {
        match self {
            BenchSurface::Raster(s) => s.last_rgba.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            #[cfg(target_os = "macos")]
            BenchSurface::Metal(s) => s.last_frame(),
        }
    }
}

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
    let rss = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.trim().parse::<f64>().ok())
        .map_or(0.0, |kb| kb / 1024.0);
    (rss, rss)
}

fn configure_backend(backend: &str, services: TestServices) -> TestServices {
    match backend {
        #[cfg(feature = "progpu")]
        "progpu" => services
            .with_render_interface(Rc::new(ferroui_progpu::ProGpuPlatformRenderInterface::new()))
            .with_font_manager_impl(Rc::new(ferroui_progpu::ProGpuFontManager::new()))
            .with_text_shaper_impl(Rc::new(ferroui_progpu::ProGpuTextShaper::new())),
        #[cfg(feature = "progpu-rust")]
        "progpu-rust" => services
            .with_render_interface(Rc::new(ferroui_progpu_rust::ProGpuPlatformRenderInterface::new()))
            .with_font_manager_impl(Rc::new(ferroui_progpu_rust::ProGpuFontManager::new()))
            .with_text_shaper_impl(Rc::new(ferroui_progpu_rust::ProGpuTextShaper::new())),
        #[cfg(all(target_os = "macos", feature = "quartz"))]
        "quartz" | "quartz-metal" => services
            .with_render_interface(Rc::new(ferroui_quartz::QuartzRenderInterface))
            .with_font_manager_impl(Rc::new(ferroui_quartz::QuartzFontManager::default()))
            .with_text_shaper_impl(Rc::new(ferroui_quartz::QuartzTextShaper)),
        #[cfg(feature = "vello")]
        "vello" | "vello-hybrid" | "vello-gpu" => {
            let mode = match backend {
                #[cfg(feature = "vello-gpu")]
                "vello-gpu" => ferroui_vello::VelloRenderingMode::Gpu,
                #[cfg(feature = "vello-hybrid")]
                "vello-hybrid" => ferroui_vello::VelloRenderingMode::Hybrid,
                _ => ferroui_vello::VelloRenderingMode::Cpu,
            };
            let opts = ferroui_vello::VelloOptions { rendering_modes: [Some(mode), None, None], ..Default::default() };
            services
                .with_render_interface(Rc::new(ferroui_vello::PlatformRenderInterface::new(opts)))
                .with_font_manager_impl(Rc::new(ferroui_vello::FontManagerImpl::new()))
                .with_text_shaper_impl(Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new()))
        }
        #[cfg(feature = "skia")]
        "skia" | "skia-graphite" => services
            .with_render_interface(Rc::new(ferroui_skia::PlatformRenderInterface::new(None, None)))
            .with_font_manager_impl(Rc::new(ferroui_skia::FontManagerImpl::new()))
            .with_text_shaper_impl(Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new())),
        other => panic!("backend `{other}` is not compiled into this binary (check --features)"),
    }
}

struct Harness {
    input_impl: Rc<MockWindowImpl>,
    _compositor: Rc<Compositor>,
    render_loop: Arc<WokenRenderLoop>,
    render_thread: Option<thread::JoinHandle<()>>,
    _services: CompositorTestServices,
    window: Ref<Window>,
    surface: BenchSurface,
    mouse: Rc<dyn IInputDevice>,
    keyboard: Rc<dyn IInputDevice>,
    timestamp: Cell<u64>,
    scaling: f64,
    startup_build_ms: f64,
    startup_show_ms: f64,
    startup_first_frame_ms: f64,
    app: Option<AppDashboard>,
    _list: Option<ListDashboard>,
}

impl Harness {
    fn start(cfg: &BenchConfig) -> Self {
        let services = CompositorTestServices::start(
            configure_backend(&cfg.backend, TestServices::styled_window())
                .with_global_clock(Rc::new(StillClock::default()))
                .with_input_manager(Rc::new(InputManager::new()))
                .with_keyboard_device(|| Some(KeyboardDevice::new() as Rc<dyn IKeyboardDevice>))
                .with_theme(|| SimpleTheme::new().as_style()),
        );
        Application::current()
            .expect("application")
            .set_requested_theme_variant(Some(ThemeVariant::light()));

        let graphics: Option<Arc<dyn ferroui_base::platform::IPlatformGraphics>> = {
            #[cfg(target_os = "macos")]
            if cfg.surface == SurfaceKind::Metal {
                Some(
                    ferroui_metal::offscreen::OffscreenMetalGraphics::try_new()
                        .expect("Metal device required for --surface metal"),
                )
            } else {
                None
            }
            #[cfg(not(target_os = "macos"))]
            {
                None
            }
        };

        let render_loop = Arc::new(WokenRenderLoop::default());
        let compositor = Compositor::with_render_thread(
            render_loop.clone(),
            graphics,
            true,
            &MediaContext::instance().scheduler(),
            Dispatcher::ui_thread(),
            None,
            None,
        );

        let window_impl = MockWindowingPlatform::create_window_mock_with_size(WINDOW_WIDTH, WINDOW_HEIGHT);
        window_impl.setup_compositor(Some(compositor.clone()));
        window_impl.render_scaling.set(cfg.scaling);
        window_impl.desktop_scaling.set(cfg.scaling);

        let surface = match cfg.surface {
            #[cfg(target_os = "macos")]
            SurfaceKind::Metal => {
                use ferroui_metal::offscreen::{OffscreenFramePresentation, OffscreenMetalSurface};
                let size = PixelSize::new(
                    (WINDOW_WIDTH * cfg.scaling).round() as i32,
                    (WINDOW_HEIGHT * cfg.scaling).round() as i32,
                );
                let pres = if cfg.verify_pixels || cfg.dump_frame.is_some() {
                    OffscreenFramePresentation::Kept
                } else {
                    OffscreenFramePresentation::Drawn
                };
                let s = OffscreenMetalSurface::new(size, cfg.scaling, pres, None);
                window_impl.setup_surfaces(vec![s.clone() as Arc<dyn IPlatformRenderSurface>]);
                BenchSurface::Metal(s)
            }
            #[cfg(not(target_os = "macos"))]
            SurfaceKind::Metal => panic!("--surface metal is only available on macOS"),
            SurfaceKind::Raster => {
                let size = PixelSize::new(
                    (WINDOW_WIDTH * cfg.scaling).round() as i32,
                    (WINDOW_HEIGHT * cfg.scaling).round() as i32,
                );
                let shared = Arc::new(RasterShared {
                    size: Mutex::new((size, cfg.scaling)),
                    frames: AtomicU32::new(0),
                    last_rgba: Mutex::new(None),
                });
                window_impl.setup_surfaces(vec![Arc::new(RasterSurface { shared: shared.clone() })
                    as Arc<dyn IPlatformRenderSurface>]);
                BenchSurface::Raster(shared)
            }
        };

        let window = Window::with_impl(window_impl.clone());
        window.set_width(WINDOW_WIDTH);
        window.set_height(WINDOW_HEIGHT);
        window.set_can_resize(true);

        let t_build = Instant::now();
        let (root, app, list) = match cfg.scenario {
            Scenario::App { count } => {
                let d = AppDashboard::build(count);
                let r = d.root.clone();
                (r, Some(d), None)
            }
            Scenario::List { count } => {
                let d = ListDashboard::build(count);
                let r = d.root.clone();
                (r, None, Some(d))
            }
        };
        let startup_build_ms = t_build.elapsed().as_secs_f64() * 1000.0;

        let t_show = Instant::now();
        window.set_content(Some(Control::boxed(&root)));
        window.show();
        let startup_show_ms = t_show.elapsed().as_secs_f64() * 1000.0;

        let thread_loop = render_loop.clone();
        let render_thread = thread::spawn(move || thread_loop.run());

        let mut h = Self {
            input_impl: window_impl,
            _compositor: compositor,
            render_loop,
            render_thread: Some(render_thread),
            _services: services,
            window,
            surface,
            mouse: MouseDevice::new(),
            keyboard: KeyboardDevice::instance()
                .map(|k| k as Rc<dyn IInputDevice>)
                .unwrap_or_else(|| KeyboardDevice::new()),
            timestamp: Cell::new(1),
            scaling: cfg.scaling,
            startup_build_ms,
            startup_show_ms,
            startup_first_frame_ms: 0.0,
            app,
            _list: list,
        };

        let t_ff = Instant::now();
        h.wait_next_frame(0, Duration::from_secs(30));
        h.startup_first_frame_ms = t_ff.elapsed().as_secs_f64() * 1000.0;
        // Park pointer at PARK as gui-bench does before checks.
        h.pointer_move(PARK);
        h.drain_short(Duration::from_millis(20));
        h
    }

    fn next_ts(&self) -> u64 {
        let t = self.timestamp.get() + 7;
        self.timestamp.set(t);
        t
    }

    fn send_input(&self, args: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs>) {
        if let Some(cb) = ITopLevelImpl::input(&*self.input_impl) {
            cb(args);
        }
    }

    fn pointer_move(&self, (x, y): (f64, f64)) {
        self.send_input(Rc::new(RawPointerEventArgs::new(
            self.mouse.clone(),
            self.next_ts(),
            self.window.input_root(),
            RawPointerEventType::Move,
            Point::new(x, y),
            RawInputModifiers::NONE,
        )));
    }

    fn pointer_click(&self, (x, y): (f64, f64)) {
        let pt = Point::new(x, y);
        self.send_input(Rc::new(RawPointerEventArgs::new(
            self.mouse.clone(),
            self.next_ts(),
            self.window.input_root(),
            RawPointerEventType::Move,
            pt,
            RawInputModifiers::NONE,
        )));
        self.send_input(Rc::new(RawPointerEventArgs::new(
            self.mouse.clone(),
            self.next_ts(),
            self.window.input_root(),
            RawPointerEventType::LeftButtonDown,
            pt,
            RawInputModifiers::LEFT_MOUSE_BUTTON,
        )));
        self.send_input(Rc::new(RawPointerEventArgs::new(
            self.mouse.clone(),
            self.next_ts(),
            self.window.input_root(),
            RawPointerEventType::LeftButtonUp,
            pt,
            RawInputModifiers::NONE,
        )));
    }

    fn wheel(&self, (x, y): (f64, f64), dy: f64) {
        self.send_input(Rc::new(RawMouseWheelEventArgs::new(
            self.mouse.clone(),
            self.next_ts(),
            self.window.input_root(),
            Point::new(x, y),
            Vector::new(0.0, dy),
            RawInputModifiers::NONE,
        )));
    }

    fn type_text(&self, text: &str) {
        self.send_input(Rc::new(RawTextInputEventArgs::new(
            self.keyboard.clone(),
            self.next_ts(),
            self.window.input_root(),
            text,
        )));
    }

    fn press_key(&self, key: Key, physical: PhysicalKey) {
        self.send_input(Rc::new(RawKeyEventArgs::new(
            self.keyboard.clone(),
            self.next_ts(),
            self.window.input_root(),
            RawKeyEventType::KeyDown,
            key,
            RawInputModifiers::NONE,
            physical,
            None,
            KeyDeviceType::Keyboard,
        )));
        self.send_input(Rc::new(RawKeyEventArgs::new(
            self.keyboard.clone(),
            self.next_ts(),
            self.window.input_root(),
            RawKeyEventType::KeyUp,
            key,
            RawInputModifiers::NONE,
            physical,
            None,
            KeyDeviceType::Keyboard,
        )));
    }

    fn resize_window(&self, w: f64, h: f64) {
        let size = Size::new(w, h);
        self.surface.resize(w, h, self.scaling);
        self.input_impl.client_size.set(size);
        self.window.set_width(w);
        self.window.set_height(h);
        if let Some(cb) = ITopLevelImpl::resized(&*self.input_impl) {
            cb(size, WindowResizeReason::User);
        }
    }

    fn wait_next_frame(&self, before_frames: u32, timeout: Duration) -> (Duration, Duration, Duration) {
        let tick_before = self.render_loop.tick_time();
        let wait_before = self.surface.device_wait();
        let start = Instant::now();
        let mut ui = Duration::ZERO;
        while self.surface.frames() <= before_frames {
            let t0 = Instant::now();
            Dispatcher::ui_thread().run_jobs(None);
            ui += t0.elapsed();
            if self.surface.frames() > before_frames {
                break;
            }
            if start.elapsed() >= timeout {
                break;
            }
            self.render_loop.wait_for_progress(Duration::from_micros(250));
        }
        self.render_loop.wait_for_tick_end();
        let render = self.render_loop.tick_time().saturating_sub(tick_before);
        let gpu_wait = self.surface.device_wait().saturating_sub(wait_before);
        (ui, render, gpu_wait)
    }

    fn drain_short(&self, dur: Duration) {
        let end = Instant::now() + dur;
        while Instant::now() < end {
            Dispatcher::ui_thread().run_jobs(None);
            self.render_loop.wait_for_progress(Duration::from_millis(1));
        }
        self.render_loop.wait_for_tick_end();
    }

    /// Times one interaction from input injection to presented frame completion.
    fn measure_action(&self, action: impl FnOnce(&Self)) -> (f64, f64, f64, f64) {
        self.render_loop.wait_for_tick_end();
        let before = self.surface.frames();
        let start = Instant::now();
        action(self);
        let (ui, render, gpu) = self.wait_next_frame(before, Duration::from_secs(5));
        let total = start.elapsed();
        (
            total.as_secs_f64() * 1000.0,
            ui.as_secs_f64() * 1000.0,
            render.as_secs_f64() * 1000.0,
            gpu.as_secs_f64() * 1000.0,
        )
    }

    fn verify_pixels(&self, checks: &[(i32, i32, u32)]) -> (bool, Vec<PixelCheckResult>) {
        let Some((sz, pixels)) = self.surface.last_frame() else {
            return (false, Vec::new());
        };
        let mut all_ok = true;
        let mut results = Vec::with_capacity(checks.len());
        let w = sz.width as usize;
        let h = sz.height as usize;
        for &(lx, ly, expected) in checks {
            let px = ((lx as f64) * self.scaling).round() as usize;
            let py = ((ly as f64) * self.scaling).round() as usize;
            if px >= w || py >= h {
                all_ok = false;
                results.push(PixelCheckResult {
                    x: lx,
                    y: ly,
                    expected: format!("#{expected:06x}"),
                    actual: "OOB".into(),
                    passed: false,
                });
                continue;
            }
            let idx = (py * w + px) * 4;
            // OffscreenMetalSurface stores BGRA8; RasterSurface stores RGBA8.
            let (r, g, b) = match self.surface {
                BenchSurface::Raster(_) => (pixels[idx], pixels[idx + 1], pixels[idx + 2]),
                #[cfg(target_os = "macos")]
                BenchSurface::Metal(_) => (pixels[idx + 2], pixels[idx + 1], pixels[idx]),
            };
            let actual = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
            let er = ((expected >> 16) & 0xff) as i32;
            let eg = ((expected >> 8) & 0xff) as i32;
            let eb = (expected & 0xff) as i32;
            let ok = (r as i32 - er).abs() <= 4
                && (g as i32 - eg).abs() <= 4
                && (b as i32 - eb).abs() <= 4;
            if !ok {
                all_ok = false;
            }
            results.push(PixelCheckResult {
                x: lx,
                y: ly,
                expected: format!("#{expected:06x}"),
                actual: format!("#{actual:06x}"),
                passed: ok,
            });
        }
        (all_ok, results)
    }

    fn dump_pam(&self, path: &str) {
        let Some((sz, pixels)) = self.surface.last_frame() else {
            return;
        };
        let (w, h) = (sz.width as usize, sz.height as usize);
        let mut out = format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").into_bytes();
        match self.surface {
            BenchSurface::Raster(_) => out.extend_from_slice(&pixels),
            #[cfg(target_os = "macos")]
            BenchSurface::Metal(_) => {
                for px in pixels.chunks_exact(4) {
                    out.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
                }
            }
        }
        let _ = std::fs::write(path, out);
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        if let Some(app) = &self.app {
            app.stop_live();
        }
        self.render_loop.stop();
        if let Some(handle) = self.render_thread.take() {
            let _ = handle.join();
        }
        self.window.close();
    }
}

fn summarize(step: &str, samples: &[(f64, f64, f64, f64)], pacing: bool) -> StepResult {
    let raw_totals: Vec<f64> = samples.iter().map(|s| s.0).collect();
    let mut totals = raw_totals.clone();
    let mut uis: Vec<f64> = samples.iter().map(|s| s.1).collect();
    let mut renders: Vec<f64> = samples.iter().map(|s| s.2).collect();
    let mut gpus: Vec<f64> = samples.iter().map(|s| s.3).collect();
    totals.sort_by(|a, b| a.total_cmp(b));
    uis.sort_by(|a, b| a.total_cmp(b));
    renders.sort_by(|a, b| a.total_cmp(b));
    gpus.sort_by(|a, b| a.total_cmp(b));

    let pct = |v: &[f64], p: f64| -> f64 {
        if v.is_empty() {
            return 0.0;
        }
        let idx = ((v.len() as f64 - 1.0) * p).round() as usize;
        v[idx.min(v.len() - 1)]
    };
    let n = totals.len().max(1) as f64;
    let mean = totals.iter().sum::<f64>() / n;
    let drift_ratio = if raw_totals.len() >= 4 {
        let half = raw_totals.len() / 2;
        let early = raw_totals[..half].iter().sum::<f64>() / half as f64;
        let late = raw_totals[raw_totals.len() - half..].iter().sum::<f64>() / half as f64;
        if early > 1e-6 { late / early } else { 1.0 }
    } else {
        1.0
    };
    let (rss_mb, footprint_mb) = memory_stats_mb();
    let missed_144 = pacing.then(|| totals.iter().filter(|&&ms| ms > 1000.0 / 144.0).count() as f64 / n * 100.0);
    let missed_60 = pacing.then(|| totals.iter().filter(|&&ms| ms > 1000.0 / 60.0).count() as f64 / n * 100.0);

    StepResult {
        step: step.to_string(),
        samples: samples.len(),
        p50_ms: pct(&totals, 0.50),
        p95_ms: pct(&totals, 0.95),
        mean_ms: mean,
        min_ms: totals.first().copied().unwrap_or(0.0),
        max_ms: totals.last().copied().unwrap_or(0.0),
        ui_p50_ms: pct(&uis, 0.50),
        render_p50_ms: pct(&renders, 0.50),
        gpu_wait_p50_ms: pct(&gpus, 0.50),
        drift_ratio,
        samples_ms: raw_totals,
        rss_mb,
        footprint_mb,
        missed_144hz_pct: missed_144,
        missed_60hz_pct: missed_60,
    }
}

pub fn run_benchmark(cfg: &BenchConfig) -> BenchReport {
    let h = Harness::start(cfg);

    // Pixel check + optional screenshot dump at startup steady state.
    let checks = match cfg.scenario {
        Scenario::App { .. } => &APP_CHECKS[..],
        Scenario::List { .. } => &LIST_CHECKS[..],
    };
    let (pixel_checks_passed, pixel_checks) = if cfg.verify_pixels {
        h.verify_pixels(checks)
    } else {
        (true, Vec::new())
    };
    if let Some(path) = &cfg.dump_frame {
        h.dump_pam(path);
    }

    // Idle check (300ms settling window, verifying zero spurious repaints).
    let idle_before = h.surface.frames();
    h.drain_short(Duration::from_millis(300));
    let idle_frames = h.surface.frames().saturating_sub(idle_before);
    let (rss_mb, footprint_start_mb) = memory_stats_mb();

    let mut steps = Vec::new();
    let iters = cfg.iterations.max(1);

    match cfg.scenario {
        Scenario::App { count } => {
            // 1. hover-nav
            h.pointer_move(HOVER_NAV_AWAY);
            h.drain_short(Duration::from_millis(10));
            let mut s = Vec::with_capacity(iters);
            for _ in 0..iters {
                s.push(h.measure_action(|h| h.pointer_move(HOVER_NAV_AT)));
                let _ = h.measure_action(|h| h.pointer_move(HOVER_NAV_AWAY));
            }
            steps.push(summarize("hover-nav", &s, false));

            // 2. hover-row
            h.pointer_move(HOVER_ROW_AWAY);
            h.drain_short(Duration::from_millis(10));
            let mut s = Vec::with_capacity(iters);
            for _ in 0..iters {
                s.push(h.measure_action(|h| h.pointer_move(HOVER_ROW_AT)));
                let _ = h.measure_action(|h| h.pointer_move(HOVER_ROW_AWAY));
            }
            steps.push(summarize("hover-row", &s, false));
            h.pointer_move(PARK);
            h.drain_short(Duration::from_millis(10));

            // 3. click-compare
            let mut s = Vec::with_capacity(iters);
            for _ in 0..iters {
                s.push(h.measure_action(|h| h.pointer_click(CLICK_COMPARE)));
                let _ = h.measure_action(|h| h.pointer_click(CLICK_COMPARE));
            }
            steps.push(summarize("click-compare", &s, false));

            // 4. click-filter
            let mut s = Vec::with_capacity(iters);
            for _ in 0..iters {
                s.push(h.measure_action(|h| h.pointer_click(CLICK_FILTER)));
                let _ = h.measure_action(|h| h.pointer_click(CLICK_FILTER));
            }
            steps.push(summarize("click-filter", &s, false));

            // 5. click-sort
            let mut s = Vec::with_capacity(iters);
            for _ in 0..iters {
                s.push(h.measure_action(|h| h.pointer_click(CLICK_SORT)));
                let _ = h.measure_action(|h| h.pointer_click(CLICK_SORT));
            }
            steps.push(summarize("click-sort", &s, false));

            // 6. click-menu
            let mut s = Vec::with_capacity(iters);
            for _ in 0..iters {
                s.push(h.measure_action(|h| h.pointer_click(CLICK_MENU)));
                let _ = h.measure_action(|h| h.pointer_click(CLICK_MENU));
            }
            steps.push(summarize("click-menu", &s, false));

            // 7. key-search (focus search, type 'z' hiding all rows, backspace restoring)
            let _ = h.measure_action(|h| h.pointer_click(SEARCH_PT));
            let mut s = Vec::with_capacity(iters);
            for _ in 0..iters {
                s.push(h.measure_action(|h| h.type_text("z")));
                let _ = h.measure_action(|h| h.press_key(Key::Back, PhysicalKey::Backspace));
            }
            steps.push(summarize("key-search", &s, false));

            // 8. scroll (glide), scroll-wheel, scroll-fling (when rows tall enough)
            if (count as f64) * ORDER_ROW_HEIGHT >= WINDOW_HEIGHT + 800.0 {
                let mut glide = Vec::with_capacity(30);
                for _ in 0..30 {
                    glide.push(h.measure_action(|h| h.wheel(SCROLL_POINTER, -0.5)));
                }
                steps.push(summarize("scroll", &glide, true));

                let mut wheel = Vec::with_capacity(15);
                for _ in 0..15 {
                    wheel.push(h.measure_action(|h| h.wheel(SCROLL_POINTER, -1.0)));
                }
                steps.push(summarize("scroll-wheel", &wheel, false));

                let mut fling = Vec::with_capacity(20);
                for _ in 0..20 {
                    fling.push(h.measure_action(|h| h.wheel(SCROLL_POINTER, -4.0)));
                }
                steps.push(summarize("scroll-fling", &fling, true));

                if let Some(sv) = h.app.as_ref().and_then(|a| a.scroll_viewer()) {
                    sv.set_offset(Vector::new(0.0, 0.0));
                    h.drain_short(Duration::from_millis(10));
                }
            }

            // 9. resize (overview: 640x480 -> 1200x800 in 12 steps, then restore 1280x800)
            let mut rsz = Vec::with_capacity(12);
            for step_i in 0..12 {
                let t = step_i as f64 / 11.0;
                let w = (640.0 + (1200.0 - 640.0) * t).round();
                let ht = (480.0 + (800.0 - 480.0) * t).round();
                rsz.push(h.measure_action(|h| h.resize_window(w, ht)));
            }
            steps.push(summarize("resize", &rsz, false));
            let _ = h.measure_action(|h| h.resize_window(WINDOW_WIDTH, WINDOW_HEIGHT));

            // 10. live (toggle Live ON, step 20 animation frames @ 144Hz, then OFF)
            let _ = h.measure_action(|h| h.pointer_click(LIVE_PT));
            let mut live_samples = Vec::with_capacity(24);
            for frame_i in 1..=24 {
                let elapsed_ms = frame_i as f64 * (1000.0 / 144.0);
                live_samples.push(h.measure_action(|h| {
                    if let Some(app) = &h.app {
                        app.step_live(elapsed_ms);
                    }
                }));
            }
            steps.push(summarize("live", &live_samples, true));
            let _ = h.measure_action(|h| h.pointer_click(LIVE_PT));

            // 11. page-messages, key-type, resize-messages, page-overview
            let mut p_msg = Vec::with_capacity(iters);
            let mut p_ovw = Vec::with_capacity(iters);
            let mut key_type_done = false;
            let mut rsz_msg_done = false;
            for _ in 0..iters {
                p_msg.push(h.measure_action(|h| h.pointer_click(NAV_MESSAGES_PT)));
                if !key_type_done {
                    let _ = h.measure_action(|h| h.pointer_click(SEARCH_PT));
                    let mut kt = Vec::with_capacity(iters);
                    for _ in 0..iters {
                        kt.push(h.measure_action(|h| h.type_text("a")));
                        let _ = h.measure_action(|h| h.press_key(Key::Back, PhysicalKey::Backspace));
                    }
                    steps.push(summarize("key-type", &kt, false));
                    key_type_done = true;
                }
                if !rsz_msg_done {
                    let mut rm = Vec::with_capacity(12);
                    for step_i in 0..12 {
                        let t = step_i as f64 / 11.0;
                        let w = (640.0 + (1200.0 - 640.0) * t).round();
                        let ht = (480.0 + (800.0 - 480.0) * t).round();
                        rm.push(h.measure_action(|h| h.resize_window(w, ht)));
                    }
                    steps.push(summarize("resize-messages", &rm, false));
                    let _ = h.measure_action(|h| h.resize_window(WINDOW_WIDTH, WINDOW_HEIGHT));
                    rsz_msg_done = true;
                }
                p_ovw.push(h.measure_action(|h| h.pointer_click(NAV_OVERVIEW_PT)));
            }
            steps.push(summarize("page-messages", &p_msg, false));
            steps.push(summarize("page-overview", &p_ovw, false));
        }
        Scenario::List { .. } => {
            // 1. hover-row
            h.pointer_move(HOVER_LIST_ROW_AWAY);
            h.drain_short(Duration::from_millis(10));
            let mut s = Vec::with_capacity(iters);
            for _ in 0..iters {
                s.push(h.measure_action(|h| h.pointer_move(HOVER_LIST_ROW_AT)));
                let _ = h.measure_action(|h| h.pointer_move(HOVER_LIST_ROW_AWAY));
            }
            steps.push(summarize("hover-row", &s, false));

            // 2. click-sort (10,000 or 1,000,000 rows!)
            let mut s = Vec::with_capacity(iters);
            for _ in 0..iters {
                s.push(h.measure_action(|h| h.pointer_click(CLICK_LIST_SORT)));
                let _ = h.measure_action(|h| h.pointer_click(CLICK_LIST_SORT));
            }
            steps.push(summarize("click-sort", &s, false));

            // 3. scroll, scroll-wheel, scroll-fling
            let mut glide = Vec::with_capacity(30);
            for _ in 0..30 {
                glide.push(h.measure_action(|h| h.wheel(SCROLL_POINTER, -0.5)));
            }
            steps.push(summarize("scroll", &glide, true));

            let mut wheel = Vec::with_capacity(15);
            for _ in 0..15 {
                wheel.push(h.measure_action(|h| h.wheel(SCROLL_POINTER, -1.0)));
            }
            steps.push(summarize("scroll-wheel", &wheel, false));

            let mut fling = Vec::with_capacity(20);
            for _ in 0..20 {
                fling.push(h.measure_action(|h| h.wheel(SCROLL_POINTER, -4.0)));
            }
            steps.push(summarize("scroll-fling", &fling, true));
        }
    }

    let (rss_end_mb, footprint_end_mb) = memory_stats_mb();
    let mut memory_timeline = Vec::with_capacity(steps.len() + 2);
    memory_timeline.push(MemorySample { phase: "startup".into(), rss_mb, footprint_mb: footprint_start_mb });
    for s in &steps {
        memory_timeline.push(MemorySample { phase: s.step.clone(), rss_mb: s.rss_mb, footprint_mb: s.footprint_mb });
    }
    memory_timeline.push(MemorySample { phase: "end".into(), rss_mb: rss_end_mb, footprint_mb: footprint_end_mb });
    let rss_peak_mb = memory_timeline.iter().map(|m| m.rss_mb).fold(rss_mb, f64::max);
    let footprint_peak_mb = memory_timeline.iter().map(|m| m.footprint_mb).fold(footprint_start_mb, f64::max);

    let report = BenchReport {
        scenario: cfg.scenario.name().to_string(),
        rows: cfg.scenario.rows(),
        elements: match cfg.scenario {
            Scenario::App { count } => elements(count),
            Scenario::List { count } => count,
        },
        backend: cfg.backend.clone(),
        surface: match cfg.surface {
            SurfaceKind::Metal => "metal".into(),
            SurfaceKind::Raster => "raster".into(),
        },
        scaling: cfg.scaling,
        startup_build_ms: h.startup_build_ms,
        startup_show_ms: h.startup_show_ms,
        startup_first_frame_ms: h.startup_first_frame_ms,
        startup_total_ms: h.startup_build_ms + h.startup_show_ms + h.startup_first_frame_ms,
        rss_mb,
        rss_end_mb,
        rss_peak_mb,
        rss_growth_mb: rss_end_mb - rss_mb,
        footprint_start_mb,
        footprint_end_mb,
        footprint_peak_mb,
        footprint_growth_mb: footprint_end_mb - footprint_start_mb,
        memory_timeline,
        idle_frames,
        pixel_checks_passed,
        pixel_checks,
        steps,
    };

    if let Some(path) = &cfg.json_out {
        if let Some(parent) = std::path::Path::new(path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let json = serde_json::to_string_pretty(&report).expect("serialize report");
        std::fs::write(path, json).expect("write report json");
    }

    report
}
