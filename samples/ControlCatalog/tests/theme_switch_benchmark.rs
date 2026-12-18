//! Real-world `ControlCatalog` Light <-> Dark theme-switching benchmark (`WinUITheme`).
//!
//! Boots the full `ControlCatalog` shell (`App::new()`, `WinUITheme`, `MainView`, `NavigationView`
//! with 167 items, `Compositor`, and `RasterSurface`), navigates to representative heavy pages
//! (`Home`, `Buttons`, `Calendar`, `ColorPicker`, `TableView`, `Flyouts`, `Settings`), and measures:
//! - Cold first `Light -> Dark` switch (`sync`, `layout`, `render`, `total`)
//! - Warm steady `Dark <-> Light` switches (median of 10 switches)
//! - Framework perf-counter deltas when built with `--features perf-counters`
//! - Visual color/pixel verification that Light and Dark actually apply cleanly.
//!
//! Run in release mode:
//! ```sh
//! cargo test -p control-catalog --release --lib theme_switch_benchmark -- --ignored --nocapture --test-threads=1
//! cargo test -p control-catalog --release --features perf-counters --lib theme_switch_benchmark -- --ignored --nocapture --test-threads=1
//! ```

use super::frame_benchmark::RasterSurface;
use super::support::*;
use crate::models::PageItem;
use crate::view_models::MainWindowViewModel;
use crate::{register_types, App, MainView};
use ferroui_base::animation::SignedDuration;
use ferroui_base::diagnostics::perf_counters::{self, PerfCounter};
use ferroui_base::input::{
    IKeyboardDevice, IKeyboardNavigationHandler, KeyboardDevice, KeyboardNavigationHandler,
};
use ferroui_base::layout::ILayoutManager;
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::rendering::testing::ManualRenderLoop;
use ferroui_base::styling::{IThemeVariantHost, ThemeVariant};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{BoxedValue, FerroLocator, Ref, Visual};
use ferroui_controls::presentation_source::IRendererFactory;
use ferroui_controls::testing::{
    CompositorTestServices, MockWindowingPlatform, UnitTestApplication, UnitTestApplicationScope,
};
use ferroui_controls::{Application, Control, Window};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

const SETTLE_FRAMES: usize = 8;
const FRAME_TIME_MS: f64 = 100.0;
const WARM_SWITCHES: usize = 10;

struct BenchShell {
    window: Ref<Window>,
    main_view: Ref<MainView>,
    view_model: Rc<MainWindowViewModel>,
    clock: Rc<TestGlobalClock>,
    time: Cell<f64>,
    _surface: Arc<RasterSurface>,
    _compositor: Rc<Compositor>,
    render_loop: Arc<ManualRenderLoop>,
    _app: UnitTestApplicationScope,
}

impl BenchShell {
    fn start() -> Self {
        register_types();
        let clock = Rc::new(TestGlobalClock::default());
        let keyboard = KeyboardDevice::new();
        let mut services = catalog_services_with_clock(clock.clone())
            .with_input_manager(Rc::new(ferroui_base::input::InputManager::new()))
            .with_keyboard_device({
                let keyboard = keyboard.clone();
                move || Some(keyboard.clone() as Rc<dyn IKeyboardDevice>)
            })
            .with_keyboard_navigation(|| {
                Some(KeyboardNavigationHandler::new() as Rc<dyn IKeyboardNavigationHandler>)
            });
        services.theme = None;
        let app = UnitTestApplication::start_with(services, || App::new().upcast());
        FerroLocator::current_mutable()
            .bind::<dyn IThemeVariantHost>()
            .to_constant(Application::current().expect("the application").as_theme_variant_host());
        FerroLocator::current_mutable().bind::<dyn IRendererFactory>().to_func(|| None);
        let render_loop = ManualRenderLoop::new();
        let compositor = CompositorTestServices::create_dummy_compositor(Some(render_loop.clone()));

        let window_impl = MockWindowingPlatform::create_window_mock_with_size(1400.0, 900.0);
        window_impl.setup_compositor(Some(compositor.clone()));
        let surface = RasterSurface::new();
        window_impl.setup_surfaces(vec![surface.clone() as Arc<dyn IPlatformRenderSurface>]);
        let window = Window::with_impl(window_impl);
        window.set_width(1400.0);
        window.set_height(900.0);
        let view_model = MainWindowViewModel::new();
        let main_view = MainView::new();
        main_view.set_data_context(Some(view_model.clone() as BoxedValue));
        window.set_content(Some(Control::boxed(&main_view)));
        window.show();
        let shell = Self {
            window,
            main_view,
            view_model,
            clock,
            time: Cell::new(0.0),
            _surface: surface,
            _compositor: compositor,
            render_loop,
            _app: app,
        };
        Application::current()
            .expect("the application")
            .set_requested_theme_variant(Some(ThemeVariant::light()));
        shell.settle();
        shell
    }

    fn frame(&self) {
        Dispatcher::ui_thread().run_jobs(None);
        let time = self.time.get() + FRAME_TIME_MS;
        self.time.set(time);
        self.clock.pulse(SignedDuration::from_milliseconds(time));
        Dispatcher::ui_thread().run_jobs(None);
        self.render_loop.tick();
        Dispatcher::ui_thread().run_jobs(None);
    }

    fn settle(&self) {
        for _ in 0..SETTLE_FRAMES {
            self.frame();
        }
    }

    fn find_page(&self, header: &str) -> Rc<PageItem> {
        if header == "Home" {
            return self.view_model.home_item();
        }
        if header == "Settings" {
            return self.view_model.settings_item();
        }
        for item in crate::smoke::pages(&self.view_model) {
            if item.header() == header {
                return item;
            }
        }
        panic!("page '{header}' not found in ControlCatalog");
    }

    fn show_page(&self, header: &str) {
        let item = self.find_page(header);
        self.view_model.navigate_to_item(&item);
        self.settle();
    }

    fn count_visuals(&self) -> usize {
        fn walk(v: &Visual) -> usize {
            let mut n = 1;
            for child in v.visual_children().snapshot().iter() {
                n += walk(child);
            }
            n
        }
        walk(&self.window)
    }

    /// Measures one theme switch broken down into synchronous propagation, layout pass, and
    /// compositor commit + render tick.
    fn measure_switch(&self, variant: ThemeVariant) -> (f64, f64, f64, f64) {
        let app = Application::current().expect("the application");
        let t0 = Instant::now();
        app.set_requested_theme_variant(Some(variant.clone()));
        let sync_ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(Some(variant), self.window.actual_theme_variant());

        let t1 = Instant::now();
        self.window.layout_manager().execute_layout_pass();
        let layout_ms = t1.elapsed().as_secs_f64() * 1000.0;

        let t2 = Instant::now();
        Dispatcher::ui_thread().run_jobs(None);
        self.render_loop.tick();
        Dispatcher::ui_thread().run_jobs(None);
        let render_ms = t2.elapsed().as_secs_f64() * 1000.0;

        (sync_ms, layout_ms, render_ms, sync_ms + layout_ms + render_ms)
    }
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(|a, b| a.total_cmp(b));
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        (values[mid - 1] + values[mid]) * 0.5
    }
}

#[test]
#[ignore = "theme switch benchmark: run in release mode with --ignored --nocapture --test-threads=1"]
fn theme_switch_benchmark_control_catalog() {
    let shell = BenchShell::start();
    let pages = ["Home", "Buttons", "Calendar", "ColorPicker", "TableView", "Flyouts", "Settings"];

    println!();
    println!("ControlCatalog WinUITheme Light <-> Dark Switch Benchmark (1400x900)");
    println!(
        "{:<13} {:>7} | {:>29} | {:>31}",
        "Page", "Visuals", "Cold L->D (sync/lay/rnd/tot)", "Warm med10 (sync/lay/rnd/tot)"
    );
    println!("{}", "-".repeat(88));

    let mut is_dark = false;
    for page in pages {
        shell.show_page(page);
        if is_dark {
            let _ = shell.measure_switch(ThemeVariant::light());
        }
        let visuals = shell.count_visuals();

        // Cold (or first on this page) Light -> Dark
        let (cs, cl, cr, ct) = shell.measure_switch(ThemeVariant::dark());
        is_dark = true;

        // Warm steady Dark <-> Light switches
        let before_counters = perf_counters::snapshot();
        let (mut syncs, mut lays, mut rnds, mut tots) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for _ in 0..WARM_SWITCHES {
            let next = if is_dark { ThemeVariant::light() } else { ThemeVariant::dark() };
            let (s, l, r, t) = shell.measure_switch(next);
            is_dark = !is_dark;
            syncs.push(s);
            lays.push(l);
            rnds.push(r);
            tots.push(t);
        }
        let after_counters = perf_counters::snapshot();
        let diff = after_counters.since(&before_counters);

        println!(
            "{:<13} {:>7} | {:>6.2} / {:>5.2} / {:>5.2} / {:>6.2} ms | {:>6.2} / {:>5.2} / {:>5.2} / {:>6.2} ms",
            page,
            visuals,
            cs,
            cl,
            cr,
            ct,
            median(syncs),
            median(lays),
            median(rnds),
            median(tots),
        );

        let dyn_lookups = diff.get(PerfCounter::DynamicResourceLookups);
        if dyn_lookups > 0 {
            let per = |c: PerfCounter| diff.get(c) as f64 / WARM_SWITCHES as f64;
            println!(
                "   counters/switch: dyn_lookups={:.0} res_lookups={:.0} hosts_probed={:.0} bindings_pub={:.0} prop_raised={:.0} prop_listeners={:.0} tb_drop_para={:.0} tb_drop_shape={:.0}",
                per(PerfCounter::DynamicResourceLookups),
                per(PerfCounter::ResourceLookups),
                per(PerfCounter::ResourceHostsProbed),
                per(PerfCounter::BindingValuesPublished),
                per(PerfCounter::PropertyChangesRaised),
                per(PerfCounter::PropertyChangesWithObjectListeners),
                per(PerfCounter::TextBlockLayoutDropsParagraph),
                per(PerfCounter::TextBlockLayoutDropsShaping),
            );
        }
    }
    let _ = &shell.main_view;
}

/// Visual regression check for theme switching on `ControlCatalog`: renders `Home`, `Buttons`,
/// `Calendar`, and `Settings` into an offscreen RGBA framebuffer and asserts that switching
/// `Light -> Dark -> Light` actually updates rendered pixels (including plain `TextBlock`
/// foregrounds rendered via `draw_with_foreground`) and returns to the exact Light luminance.
#[test]
fn theme_switch_updates_rendered_pixels_on_catalog_pages() {
    use ferroui_base::platform::surfaces::{
        FramebufferLockProperties, IFramebufferPlatformSurface, IFramebufferRenderTarget,
        IPlatformRenderSurfaceRenderTarget,
    };
    use ferroui_base::platform::{AlphaFormat, ILockedFramebuffer, PixelFormats, RenderTargetSceneInfo, RetainedFramebuffer};
    use ferroui_base::{PixelSize, Vector};
    use std::cell::RefCell;
    use std::sync::Mutex;

    struct LuminanceSurface {
        last_luma: Arc<Mutex<Option<(f64, u64)>>>,
    }

    struct LuminanceTarget {
        fb: RefCell<Option<Rc<RetainedFramebuffer>>>,
        last_luma: Arc<Mutex<Option<(f64, u64)>>>,
    }

    impl IPlatformRenderSurface for LuminanceSurface {
        fn as_framebuffer_surface(&self) -> Option<&dyn IFramebufferPlatformSurface> {
            Some(self)
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    impl IFramebufferPlatformSurface for LuminanceSurface {
        fn create_framebuffer_render_target(&self) -> Rc<dyn IFramebufferRenderTarget> {
            Rc::new(LuminanceTarget { fb: RefCell::new(None), last_luma: self.last_luma.clone() })
        }
    }

    impl IPlatformRenderSurfaceRenderTarget for LuminanceTarget {}

    impl IFramebufferRenderTarget for LuminanceTarget {
        fn lock(&self, _scene_info: &RenderTargetSceneInfo) -> (Rc<dyn ILockedFramebuffer>, FramebufferLockProperties) {
            let size = PixelSize::new(1400, 900);
            let mut fb = self.fb.borrow_mut();
            let fb = fb.get_or_insert_with(|| RetainedFramebuffer::new(size, PixelFormats::RGBA8888, AlphaFormat::Premul));
            let last_luma = self.last_luma.clone();
            let locked = fb.lock(Vector::new(96.0, 96.0), move |fb| {
                let w = fb.size().width as usize;
                let h = fb.size().height as usize;
                let stride = fb.row_bytes() as usize;
                let ptr = fb.address();
                let mut sum = 0u64;
                let mut hash = 0xcbf29ce484222325u64;
                let mut count = 0u64;
                // Sample a deterministic grid across the full window (header, nav pane, page body).
                for y in (0..h).step_by(8) {
                    let row = unsafe { std::slice::from_raw_parts(ptr.add(y * stride), w * 4) };
                    for x in (0..w).step_by(8) {
                        let r = row[x * 4] as u64;
                        let g = row[x * 4 + 1] as u64;
                        let b = row[x * 4 + 2] as u64;
                        let luma = (299 * r + 587 * g + 114 * b) / 1000;
                        sum += luma;
                        hash = (hash ^ luma).wrapping_mul(0x100000001b3);
                        count += 1;
                    }
                }
                *last_luma.lock().unwrap() = Some((sum as f64 / count as f64, hash));
            });
            (locked, FramebufferLockProperties::default())
        }

        fn dispose(&self) {
            if let Some(fb) = self.fb.borrow_mut().take() {
                fb.dispose();
            }
        }
    }

    register_types();
    let clock = Rc::new(TestGlobalClock::default());
    let keyboard = KeyboardDevice::new();
    let mut services = catalog_services_with_clock(clock.clone())
        .with_input_manager(Rc::new(ferroui_base::input::InputManager::new()))
        .with_keyboard_device({
            let keyboard = keyboard.clone();
            move || Some(keyboard.clone() as Rc<dyn IKeyboardDevice>)
        })
        .with_keyboard_navigation(|| {
            Some(KeyboardNavigationHandler::new() as Rc<dyn IKeyboardNavigationHandler>)
        });
    services.theme = None;
    let _app = UnitTestApplication::start_with(services, || App::new().upcast());
    let app = Application::current().expect("the application");
    FerroLocator::current_mutable()
        .bind::<dyn IThemeVariantHost>()
        .to_constant(app.as_theme_variant_host());
    FerroLocator::current_mutable().bind::<dyn IRendererFactory>().to_func(|| None);
    let render_loop = ManualRenderLoop::new();
    let compositor = CompositorTestServices::create_dummy_compositor(Some(render_loop.clone()));
    let window_impl = MockWindowingPlatform::create_window_mock_with_size(1400.0, 900.0);
    window_impl.setup_compositor(Some(compositor));
    let last_luma = Arc::new(Mutex::new(None));
    let surface = Arc::new(LuminanceSurface { last_luma: last_luma.clone() });
    window_impl.setup_surfaces(vec![surface as Arc<dyn IPlatformRenderSurface>]);
    let window = Window::with_impl(window_impl);
    window.set_width(1400.0);
    window.set_height(900.0);
    let view_model = MainWindowViewModel::new();
    let main_view = MainView::new();
    main_view.set_data_context(Some(view_model.clone() as BoxedValue));
    window.set_content(Some(Control::boxed(&main_view)));
    window.show();

    let time = Cell::new(0.0);
    let settle = || {
        for _ in 0..SETTLE_FRAMES {
            Dispatcher::ui_thread().run_jobs(None);
            time.set(time.get() + FRAME_TIME_MS);
            clock.pulse(SignedDuration::from_milliseconds(time.get()));
            Dispatcher::ui_thread().run_jobs(None);
            render_loop.tick();
            Dispatcher::ui_thread().run_jobs(None);
        }
    };
    let render_switch = |variant: ThemeVariant| -> (f64, u64) {
        app.set_requested_theme_variant(Some(variant));
        window.layout_manager().execute_layout_pass();
        // Pump twice so any pre-existing animation batch completes and the newly committed
        // theme batch is guaranteed to render into `last_luma`.
        for _ in 0..2 {
            Dispatcher::ui_thread().run_jobs(None);
            render_loop.tick();
            Dispatcher::ui_thread().run_jobs(None);
        }
        last_luma.lock().unwrap().expect("expected a rendered frame after theme switch")
    };

    app.set_requested_theme_variant(Some(ThemeVariant::light()));
    settle();

    for page in ["Home", "Buttons", "Calendar", "Settings"] {
        let item = match page {
            "Home" => view_model.home_item(),
            "Settings" => view_model.settings_item(),
            other => crate::smoke::pages(&view_model)
                .into_iter()
                .find(|i| i.header() == other)
                .expect("page exists"),
        };
        view_model.navigate_to_item(&item);
        settle();

        let (light1_luma, light1_hash) = last_luma.lock().unwrap().expect("settled Light frame");
        let (dark_luma, dark_hash) = render_switch(ThemeVariant::dark());
        let (light2_luma, light2_hash) = render_switch(ThemeVariant::light());
        println!(
            "visual {page}: L1={light1_luma:.2} ({light1_hash:#x}) D={dark_luma:.2} ({dark_hash:#x}) L2={light2_luma:.2} ({light2_hash:#x})"
        );

        assert!(
            light1_luma > 170.0,
            "{page}: expected bright Light render, got mean luma {light1_luma:.1}"
        );
        assert!(
            dark_luma < 90.0,
            "{page}: expected dark Dark render, got mean luma {dark_luma:.1}"
        );
        assert_ne!(light1_hash, dark_hash, "{page}: Light and Dark frames must differ");
        assert!(
            (light1_luma - light2_luma).abs() < 0.5,
            "{page}: switching Dark -> Light did not restore Light luminance ({light1_luma:.2} vs {light2_luma:.2})"
        );
    }
    let _ = &main_view;
}
