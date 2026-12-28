//! Port of the platform file of the upstream headless project: the
//! headless platform, its options and the `use_headless` extension of the
//! application builder.

use crate::headless_platform_render_interface::HeadlessPlatformRenderInterface;
use crate::headless_platform_stubs::{HeadlessClipboardImplStub, HeadlessCursorFactoryStub, HeadlessIconLoaderStub};
use crate::headless_render_timer::HeadlessRenderTimer;
use crate::headless_window_impl::HeadlessWindowImpl;
use ferroui_base::input::platform::{
    Clipboard, IClipboard, IClipboardImpl, KeyGestureFormatInfo, PlatformHotkeyConfiguration,
};
use ferroui_base::input::{IKeyboardDevice, KeyboardDevice, MouseDevice};
use ferroui_base::media::MediaContext;
use ferroui_base::platform::{
    DefaultPlatformSettings, ICursorFactory, IPlatformGraphics, IPlatformSettings, PixelFormat, PixelFormats,
};
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::rendering::{IRenderLoop, IRenderTimer, RenderLoop, SleepLoopRenderTimer};
use ferroui_base::threading::{Dispatcher, DispatcherFrame};
use ferroui_base::{FerroLocator, LocatorExtensions};
use ferroui_controls::platform::{IPlatformIconLoader, ITopLevelImpl, ITrayIconImpl, IWindowImpl, IWindowingPlatform};
use ferroui_controls::AppBuilder;
#[cfg(feature = "harfbuzz")]
use ferroui_harfbuzz::HarfBuzzApplicationExtensions;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};

ferroui_base::ferro_thread_local! {
    // The two static fields of the original. They are per thread: the compositor is an `Rc`,
    // and a headless application lives on the one thread that initialised the platform.
    static COMPOSITOR: RefCell<Option<Rc<Compositor>>> = const { RefCell::new(None) };
    /// The render timer when it is the headless one (the UI thread timer
    /// that can be ticked by force); `None` for the sleep loop timer.
    static HEADLESS_RENDER_TIMER: RefCell<Option<Arc<HeadlessRenderTimer>>> = const { RefCell::new(None) };
    /// The options the platform was initialised with, which its windows share and read on
    /// every use (the options object of the original, which the windows hold by reference).
    static OPTIONS: RefCell<Option<SharedHeadlessOptions>> = const { RefCell::new(None) };
    /// Optional offscreen Vulkan graphics active on this thread when initialized via
    /// [`FerroHeadlessVulkanExtensions::use_headless_vulkan`] (feature `vulkan`, #2412).
    #[cfg(feature = "vulkan")]
    static VULKAN_GRAPHICS: RefCell<Option<Arc<ferroui_vulkan::offscreen::OffscreenVulkanGraphics>>> =
        const { RefCell::new(None) };
    /// Optional offscreen Metal graphics active on this thread on macOS when initialized via
    /// [`FerroHeadlessMetalExtensions::use_headless_metal`] (feature `metal`, #2529).
    #[cfg(all(target_os = "macos", feature = "metal"))]
    static METAL_GRAPHICS: RefCell<Option<Arc<ferroui_metal::offscreen::OffscreenMetalGraphics>>> =
        const { RefCell::new(None) };
    #[cfg(all(target_os = "macos", feature = "metal"))]
    static METAL_PRESENTATION: std::cell::Cell<ferroui_metal::offscreen::OffscreenFramePresentation> =
        const { std::cell::Cell::new(ferroui_metal::offscreen::OffscreenFramePresentation::Kept) };
}

/// The options of the platform as its windows hold them, and an application of another language: a
/// change is seen where they are read next.
#[derive(Clone, Debug, Default)]
pub struct SharedHeadlessOptions(Arc<RwLock<FerroHeadlessPlatformOptions>>);

impl SharedHeadlessOptions {
    /// Shares options.
    pub fn new(options: FerroHeadlessPlatformOptions) -> Self {
        Self(Arc::new(RwLock::new(options)))
    }

    /// The options as they are now. Nothing may change them for as long as the result lives.
    pub fn read(&self) -> RwLockReadGuard<'_, FerroHeadlessPlatformOptions> {
        self.0.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// The options, to change them. Nothing may read them for as long as the result lives.
    #[cfg(any(test, feature = "language-binding"))]
    pub fn write(&self) -> std::sync::RwLockWriteGuard<'_, FerroHeadlessPlatformOptions> {
        self.0.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The headless platform.
pub struct FerroHeadlessPlatform;

struct HeadlessWindowingPlatform {
    options: SharedHeadlessOptions,
}

impl IWindowingPlatform for HeadlessWindowingPlatform {
    fn create_window(&self) -> Rc<dyn IWindowImpl> {
        HeadlessWindowImpl::new(&self.options)
    }

    fn create_embeddable_top_level(&self) -> Rc<dyn ITopLevelImpl> {
        let window: Rc<dyn ITopLevelImpl> = self.create_embeddable_window();
        window
    }

    /// The headless platform has no surface of somebody else
    /// (`PlatformNotSupportedException`). A root of a binding of another
    /// language brings a platform of its own, and has a window that is not
    /// shown beside it.
    ///
    /// # Panics
    /// Always, but for such a binding.
    fn create_embeddable_window(&self) -> Rc<dyn IWindowImpl> {
        #[cfg(feature = "language-binding")]
        return HeadlessWindowImpl::new(&self.options);
        #[cfg(not(feature = "language-binding"))]
        panic!("Operation is not supported on this platform.");
    }

    fn create_tray_icon(&self) -> Option<Rc<dyn ITrayIconImpl>> {
        None
    }

    fn get_windows_z_order(&self, windows: &[Rc<dyn IWindowImpl>], z_order: &mut [i64]) {
        for (i, window) in windows.iter().enumerate() {
            z_order[i] = window
                .as_any()
                .downcast_ref::<HeadlessWindowImpl>()
                .map_or(0, |window| i64::from(window.z_order()));
        }
    }
}

impl FerroHeadlessPlatform {
    /// The compositor of the platform; `None` before the platform is
    /// initialised.
    pub(crate) fn compositor() -> Option<Rc<Compositor>> {
        COMPOSITOR.with(|compositor| compositor.borrow().clone())
    }

    /// Lets go of the compositor of the calling thread. Not in the
    /// original, whose compositor is a static field that lives as long as
    /// the process: here it belongs to the thread that initialised the
    /// platform, and a thread that ends must drop it while it still has its
    /// dispatcher. Left to the destructors of the thread, the compositor is
    /// dropped after the dispatcher is gone, and its removal from the render
    /// loop, which asserts the UI thread, panics there.
    /// The options of the platform of the calling thread, which its windows read on every use;
    /// `None` before the platform is initialised. A test changes them for its own duration (the
    /// `Reconfigure` of the tests of the original changes the object the platform was given).
    #[allow(dead_code)] // read by the tests of the crate
    pub(crate) fn options() -> Option<SharedHeadlessOptions> {
        OPTIONS.with(|options| options.borrow().clone())
    }

    pub(crate) fn release_compositor() {
        let compositor = COMPOSITOR.with(|slot| slot.borrow_mut().take());
        drop(compositor);
        #[cfg(feature = "vulkan")]
        if let Some(graphics) = VULKAN_GRAPHICS.with(|slot| slot.borrow_mut().take()) {
            graphics.dispose();
        }
        #[cfg(all(target_os = "macos", feature = "metal"))]
        {
            let _ = METAL_GRAPHICS.with(|slot| slot.borrow_mut().take());
        }
    }

    /// Returns the active [`OffscreenVulkanGraphics`](ferroui_vulkan::offscreen::OffscreenVulkanGraphics)
    /// for the current thread when initialized with [`FerroHeadlessVulkanExtensions::use_headless_vulkan`]
    /// and a compatible Vulkan headless driver is available (#2412).
    #[cfg(feature = "vulkan")]
    pub fn vulkan_graphics() -> Option<Arc<ferroui_vulkan::offscreen::OffscreenVulkanGraphics>> {
        VULKAN_GRAPHICS.with(|slot| slot.borrow().clone())
    }

    /// Returns the active [`OffscreenMetalGraphics`](ferroui_metal::offscreen::OffscreenMetalGraphics)
    /// for the current thread on macOS when initialized with [`FerroHeadlessMetalExtensions::use_headless_metal`] (#2529).
    #[cfg(all(target_os = "macos", feature = "metal"))]
    pub fn metal_graphics() -> Option<Arc<ferroui_metal::offscreen::OffscreenMetalGraphics>> {
        METAL_GRAPHICS.with(|slot| slot.borrow().clone())
    }

    #[cfg(all(target_os = "macos", feature = "metal"))]
    pub(crate) fn metal_presentation() -> ferroui_metal::offscreen::OffscreenFramePresentation {
        METAL_PRESENTATION.with(|slot| slot.get())
    }

    pub(crate) fn initialize(options: &SharedHeadlessOptions) {
        #[cfg(feature = "vulkan")]
        if let Some(prev) = VULKAN_GRAPHICS.with(|slot| slot.borrow_mut().take()) {
            prev.dispose();
        }
        #[cfg(all(target_os = "macos", feature = "metal"))]
        {
            let _ = METAL_GRAPHICS.with(|slot| slot.borrow_mut().take());
        }
        Self::initialize_with_graphics(options, None);
    }

    #[cfg(all(target_os = "macos", feature = "metal"))]
    pub(crate) fn initialize_metal(
        options: &SharedHeadlessOptions,
        presentation: ferroui_metal::offscreen::OffscreenFramePresentation,
    ) {
        #[cfg(feature = "vulkan")]
        if let Some(prev) = VULKAN_GRAPHICS.with(|slot| slot.borrow_mut().take()) {
            prev.dispose();
        }
        let _ = METAL_GRAPHICS.with(|slot| slot.borrow_mut().take());
        METAL_PRESENTATION.with(|slot| slot.set(presentation));
        let graphics: Option<Arc<dyn IPlatformGraphics>> =
            ferroui_metal::offscreen::OffscreenMetalGraphics::try_new().map(|mtl| {
                METAL_GRAPHICS.with(|slot| *slot.borrow_mut() = Some(mtl.clone()));
                mtl as Arc<dyn IPlatformGraphics>
            });
        Self::initialize_with_graphics(options, graphics);
    }

    #[cfg(feature = "vulkan")]
    pub(crate) fn initialize_vulkan(
        options: &SharedHeadlessOptions,
        vulkan_options: ferroui_vulkan::offscreen::OffscreenVulkanOptions,
    ) {
        if let Some(prev) = VULKAN_GRAPHICS.with(|slot| slot.borrow_mut().take()) {
            prev.dispose();
        }
        let graphics: Option<Arc<dyn IPlatformGraphics>> =
            match ferroui_vulkan::offscreen::OffscreenVulkanGraphics::try_create(vulkan_options) {
                Ok(vk) => {
                    VULKAN_GRAPHICS.with(|slot| *slot.borrow_mut() = Some(vk.clone()));
                    Some(vk)
                }
                Err(_) => None,
            };
        Self::initialize_with_graphics(options, graphics);
    }

    fn initialize_with_graphics(
        options: &SharedHeadlessOptions,
        graphics: Option<Arc<dyn IPlatformGraphics>>,
    ) {
        #[cfg(feature = "language-binding")]
        crate::headless_window_extensions::register_conversion();
        let (fps, should_render_on_ui_thread, use_shared_mouse_device) = {
            let options = options.read();
            (options.fps, options.should_render_on_ui_thread, options.use_shared_mouse_device)
        };
        if use_shared_mouse_device == Some(true) {
            MouseDevice::reset_primary_for_unit_tests();
        }

        let clipboard_impl: Rc<dyn IClipboardImpl> = Rc::new(HeadlessClipboardImplStub::default());
        let clipboard: Rc<dyn IClipboard> = Clipboard::new(clipboard_impl.clone());

        let (render_timer, headless_render_timer): (Arc<dyn IRenderTimer>, Option<Arc<HeadlessRenderTimer>>) =
            if should_render_on_ui_thread {
                let timer = Arc::new(HeadlessRenderTimer::new(fps));
                (timer.clone(), Some(timer))
            } else {
                (Arc::new(SleepLoopRenderTimer::new(fps)), None)
            };
        HEADLESS_RENDER_TIMER.with(|slot| *slot.borrow_mut() = headless_render_timer);

        let keyboard_device: Rc<dyn IKeyboardDevice> = KeyboardDevice::new();
        let render_loop: Arc<dyn IRenderLoop> = RenderLoop::from_timer(render_timer);
        OPTIONS.with(|slot| *slot.borrow_mut() = Some(options.clone()));
        let windowing_platform: Rc<dyn IWindowingPlatform> = Rc::new(HeadlessWindowingPlatform { options: options.clone() });

        let locator = FerroLocator::current_mutable();
        locator
            .bind::<dyn IClipboardImpl>()
            .to_constant(clipboard_impl)
            .bind::<dyn IClipboard>()
            .to_constant(clipboard)
            .bind::<dyn ICursorFactory>()
            .to_singleton::<HeadlessCursorFactoryStub>(|instance| instance)
            .bind::<dyn IPlatformSettings>()
            .to_singleton::<DefaultPlatformSettings>(|instance| instance)
            .bind::<dyn IPlatformIconLoader>()
            .to_singleton::<HeadlessIconLoaderStub>(|instance| instance)
            .bind::<dyn IKeyboardDevice>()
            .to_constant(keyboard_device)
            .bind::<Arc<dyn IRenderLoop>>()
            .to_constant(Rc::new(render_loop))
            .bind::<dyn IWindowingPlatform>()
            .to_constant(windowing_platform)
            .bind_to_self_singleton::<PlatformHotkeyConfiguration>()
            .bind_to_self(Rc::new(KeyGestureFormatInfo::new(Some(HashMap::new()), "Cmd", "Ctrl", "Alt", "Shift")));
        if let Some(platform_graphics) = &graphics {
            locator.bind::<Arc<dyn IPlatformGraphics>>().to_constant(Rc::new(platform_graphics.clone()));
        }

        let compositor = Compositor::new(graphics, false);
        COMPOSITOR.with(|slot| *slot.borrow_mut() = Some(compositor));
    }

    /// Uses the manual clock (not from upstream, #2042): the render timer ticks only when a tick
    /// is forced ([`force_render_timer_tick`](Self::force_render_timer_tick)), and the time of
    /// its ticks (which drives the animations) and of input events is the time advanced with
    /// [`advance_time`](Self::advance_time), from zero. Called before the application is set up;
    /// it holds for the process.
    pub fn use_manual_time() {
        crate::headless_clock::use_manual();
    }

    /// Advances the manual clock by `by` (not from upstream, #2042). Nothing renders until a tick
    /// is forced.
    pub fn advance_time(by: std::time::Duration) {
        crate::headless_clock::advance(by);
    }

    /// The time of the manual clock, `None` when it is not in use (not from upstream, #2042).
    pub fn manual_time() -> Option<std::time::Duration> {
        crate::headless_clock::manual_time()
    }

    /// Forces renderer to process a rendering timer tick.
    /// Use this method before calling
    /// [`get_last_rendered_frame`](crate::HeadlessWindowExtensions::get_last_rendered_frame).
    ///
    /// `count` is the count of frames to be ticked on the timer (1 in the
    /// original when it is not given).
    ///
    /// # Panics
    /// Panics if the render timer is not the headless one and the
    /// compositor is not initialized (`InvalidOperationException`).
    pub fn force_render_timer_tick(count: i32) {
        let timer = HEADLESS_RENDER_TIMER.with(|timer| timer.borrow().clone());
        if let Some(timer) = timer {
            for _ in 0..count {
                timer.force_tick();
            }
            // The animations go on with a frame that is played, also where nothing was to be drawn in the one before
            // (not from upstream, DEVIATIONS.md).
            if let Some(context) = FerroLocator::current().get_service::<MediaContext>() {
                context.frame_was_played();
            }
        } else {
            let Some(compositor) = Self::compositor() else {
                panic!("Compositor is not initialized.");
            };

            let frame = DispatcherFrame::new();
            // `RequestCommitAsync` of the original is the processed signal of the batch, which a
            // render thread gives before it draws the frame of the batch. The tick waits for the
            // frame (the rendered signal), so that a capture right after it holds what the batch
            // changed (not from upstream, DEVIATIONS.md: the frame a capture read was the one
            // before the change whenever the commit that follows was asked for early).
            let batch = compositor.request_commit_async();
            let continuation_frame = frame.clone();
            batch.rendered().on_completed(move || continuation_frame.set_continue(false));
            Dispatcher::current_dispatcher().push_frame(&frame);
        }
    }
}

/// Options for configuring the headless platform.
#[derive(Clone, Debug, PartialEq)]
pub struct FerroHeadlessPlatformOptions {
    /// Gets or sets the number of frames per second at which the renderer should run.
    /// Default 60.
    pub fps: i32,

    /// Render directly on the UI thread instead of using a dedicated render thread.
    /// This can be usable if your device doesn't have multiple cores to begin with.
    /// This setting is true by default (the documentation of the original says false).
    pub should_render_on_ui_thread: bool,

    /// Gets or sets a value indicating whether to use headless drawing mode, which allows
    /// rendering without creating an actual window.
    ///
    /// Disable this option if you are using the Skia backend or another drawing backend.
    pub use_headless_drawing: bool,

    /// Gets or sets the pixel format to be used for the headless window framebuffers.
    pub frame_buffer_format: PixelFormat,

    /// Embeds popups to the window when set to true. The default value is true.
    pub overlay_popups: bool,

    /// Shares a single mouse device between all top-levels when set to true, so that pointer
    /// capture and click counting are global rather than per-window, as they are on the other
    /// platforms. When `None` or false, every top-level gets its own mouse device.
    pub use_shared_mouse_device: Option<bool>,

    /// When false, top-level windows always report a [`PixelPoint`](ferroui_base::PixelPoint)
    /// origin position and ignore moves, as on Wayland where the compositor owns window
    /// placement. Popups still report their position relative to their parent. The default value
    /// is true.
    pub supports_window_positioning: bool,

    /// When true, desktop scaling is always 1 and screen coordinates (window position,
    /// `point_to_screen`, `point_to_client`) are logical units regardless of render scaling, as on
    /// macOS and Wayland. The default value is false: screen coordinates are physical pixels, as
    /// on Windows and X11.
    pub use_logical_desktop_coordinates: bool,
}

impl Default for FerroHeadlessPlatformOptions {
    fn default() -> Self {
        Self {
            fps: 60,
            should_render_on_ui_thread: true,
            use_headless_drawing: true,
            frame_buffer_format: PixelFormats::RGBA8888,
            overlay_popups: true,
            use_shared_mouse_device: None,
            supports_window_positioning: true,
            use_logical_desktop_coordinates: false,
        }
    }
}

/// The `use_headless` extension of the application builder.
pub trait FerroHeadlessPlatformExtensions {
    /// Uses the headless platform: its windowing subsystem, the standard
    /// runtime platform, the HarfBuzz text shaper and, with
    /// [`use_headless_drawing`](FerroHeadlessPlatformOptions::use_headless_drawing),
    /// its rendering subsystem.
    fn use_headless(&self, opts: FerroHeadlessPlatformOptions) -> AppBuilder;
}

impl FerroHeadlessPlatformExtensions for AppBuilder {
    fn use_headless(&self, opts: FerroHeadlessPlatformOptions) -> AppBuilder {
        SharedHeadlessOptions::new(opts).used_by(self)
    }
}

impl SharedHeadlessOptions {
    /// Uses the headless platform with these options, as
    /// [`use_headless`](FerroHeadlessPlatformExtensions::use_headless) does.
    pub fn used_by(self, builder: &AppBuilder) -> AppBuilder {
        if self.read().use_headless_drawing {
            // The builder is a handle: the call configures the builder it is made on.
            drop(builder.use_rendering_subsystem(HeadlessPlatformRenderInterface::initialize, "Headless"));
        }
        let builder = builder
            .use_standard_runtime_platform_subsystem()
            .use_windowing_subsystem(move || FerroHeadlessPlatform::initialize(&self), "Headless");
        #[cfg(feature = "harfbuzz")]
        let builder = builder.use_harfbuzz();
        builder
    }
}

/// Optional offscreen Metal GPU extension for [`AppBuilder`] on macOS (feature `metal`, #2529).
///
/// Configures the headless compositor with [`OffscreenMetalGraphics`](ferroui_metal::offscreen::OffscreenMetalGraphics)
/// and gives each headless window an [`OffscreenMetalSurface`](ferroui_metal::offscreen::OffscreenMetalSurface)
/// before the raster fallback surface.
#[cfg(all(target_os = "macos", feature = "metal"))]
pub trait FerroHeadlessMetalExtensions {
    /// Uses the headless platform with Metal offscreen rendering and `Kept` frame readback.
    fn use_headless_metal(&self, opts: FerroHeadlessPlatformOptions) -> AppBuilder;

    /// Uses the headless platform with Metal offscreen rendering and an explicit presentation mode.
    fn use_headless_metal_with_presentation(
        &self,
        opts: FerroHeadlessPlatformOptions,
        presentation: ferroui_metal::offscreen::OffscreenFramePresentation,
    ) -> AppBuilder;
}

#[cfg(all(target_os = "macos", feature = "metal"))]
impl FerroHeadlessMetalExtensions for AppBuilder {
    fn use_headless_metal(&self, opts: FerroHeadlessPlatformOptions) -> AppBuilder {
        self.use_headless_metal_with_presentation(
            opts,
            ferroui_metal::offscreen::OffscreenFramePresentation::Kept,
        )
    }

    fn use_headless_metal_with_presentation(
        &self,
        opts: FerroHeadlessPlatformOptions,
        presentation: ferroui_metal::offscreen::OffscreenFramePresentation,
    ) -> AppBuilder {
        if opts.use_headless_drawing {
            drop(self.use_rendering_subsystem(HeadlessPlatformRenderInterface::initialize, "Headless"));
        }
        let options = SharedHeadlessOptions::new(opts);
        let builder = self.use_standard_runtime_platform_subsystem().use_windowing_subsystem(
            move || FerroHeadlessPlatform::initialize_metal(&options, presentation),
            "HeadlessMetal",
        );
        #[cfg(feature = "harfbuzz")]
        let builder = builder.use_harfbuzz();
        builder
    }
}

/// Optional offscreen Vulkan GPU extension for [`AppBuilder`] (enabled via the `vulkan` feature,
/// #2412).
///
/// Configures the headless compositor with [`OffscreenVulkanGraphics`](ferroui_vulkan::offscreen::OffscreenVulkanGraphics)
/// (`VK_EXT_headless_surface`) and gives each headless window an offscreen Vulkan surface (with
/// automatic fallback to the raster framebuffer when no Vulkan headless driver is available).
#[cfg(feature = "vulkan")]
pub trait FerroHeadlessVulkanExtensions {
    /// Uses the headless platform with default [`OffscreenVulkanOptions`](ferroui_vulkan::offscreen::OffscreenVulkanOptions).
    fn use_headless_vulkan(&self, opts: FerroHeadlessPlatformOptions) -> AppBuilder;

    /// Uses the headless platform with explicit [`OffscreenVulkanOptions`](ferroui_vulkan::offscreen::OffscreenVulkanOptions).
    fn use_headless_vulkan_with_options(
        &self,
        opts: FerroHeadlessPlatformOptions,
        vulkan_options: ferroui_vulkan::offscreen::OffscreenVulkanOptions,
    ) -> AppBuilder;
}

#[cfg(feature = "vulkan")]
impl FerroHeadlessVulkanExtensions for AppBuilder {
    fn use_headless_vulkan(&self, opts: FerroHeadlessPlatformOptions) -> AppBuilder {
        self.use_headless_vulkan_with_options(opts, ferroui_vulkan::offscreen::OffscreenVulkanOptions::default())
    }

    fn use_headless_vulkan_with_options(
        &self,
        opts: FerroHeadlessPlatformOptions,
        vulkan_options: ferroui_vulkan::offscreen::OffscreenVulkanOptions,
    ) -> AppBuilder {
        if opts.use_headless_drawing {
            drop(self.use_rendering_subsystem(HeadlessPlatformRenderInterface::initialize, "Headless"));
        }
        let options = SharedHeadlessOptions::new(opts);
        let builder = self.use_standard_runtime_platform_subsystem().use_windowing_subsystem(
            move || FerroHeadlessPlatform::initialize_vulkan(&options, vulkan_options.clone()),
            "HeadlessVulkan",
        );
        #[cfg(feature = "harfbuzz")]
        let builder = builder.use_harfbuzz();
        builder
    }
}

#[cfg(all(test, feature = "vulkan"))]
mod vulkan_tests {
    use super::*;
    use ferroui_base::platform::IOptionalFeatureProvider;
    use ferroui_base::reactive::{Disposable, IDisposable};
    use ferroui_vulkan::{IVulkanDevice, IVulkanInstance, VulkanOptions};
    use std::any::{Any, TypeId};

    struct StubInstance;
    impl IVulkanInstance for StubInstance {
        fn handle(&self) -> isize { 0x1000 }
        fn get_instance_proc_address(&self, _: isize, _: &str) -> isize { 0 }
        fn get_device_proc_address(&self, _: isize, _: &str) -> isize { 0 }
        fn enabled_extensions(&self) -> Vec<String> { Vec::new() }
    }

    struct StubDevice;
    impl IOptionalFeatureProvider for StubDevice {
        fn try_get_feature(&self, _: TypeId) -> Option<Rc<dyn Any>> { None }
    }
    impl IVulkanDevice for StubDevice {
        fn handle(&self) -> isize { 0x2000 }
        fn physical_device_handle(&self) -> isize { 0x3000 }
        fn main_queue_handle(&self) -> isize { 0x4000 }
        fn graphics_queue_family_index(&self) -> u32 { 0 }
        fn instance(&self) -> Arc<dyn IVulkanInstance> { Arc::new(StubInstance) }
        fn is_lost(&self) -> bool { false }
        fn lock(&self) -> Rc<dyn IDisposable> { Disposable::empty() }
        fn enabled_extensions(&self) -> Vec<String> { Vec::new() }
        fn dispose(&self) {}
    }

    #[test]
    fn headless_vulkan_registers_graphics_and_exposes_vulkan_surface_before_raster() {
        let _scope = FerroLocator::enter_scope();
        let vulkan_options = ferroui_vulkan::offscreen::OffscreenVulkanOptions {
            vulkan_options: VulkanOptions { custom_shared_device: Some(Arc::new(StubDevice)), ..Default::default() },
            require_headless_surface: false,
        };
        let opts = FerroHeadlessPlatformOptions::default();
        FerroHeadlessPlatform::initialize_vulkan(&SharedHeadlessOptions::new(opts), vulkan_options);

        assert!(FerroHeadlessPlatform::vulkan_graphics().is_some());
        assert!(FerroLocator::current().get_service::<Arc<dyn IPlatformGraphics>>().is_some());

        let platform = FerroLocator::current().get_required_service::<dyn IWindowingPlatform>();
        let window = platform.create_window();
        let surfaces = window.surfaces();
        assert_eq!(surfaces.len(), 2, "Vulkan surface + raster fallback surface");
        assert!(surfaces[0].as_any().is::<ferroui_vulkan::offscreen::OffscreenVulkanSurface>());
        assert!(surfaces[1].as_framebuffer_surface().is_some());

        window.dispose();
        FerroHeadlessPlatform::release_compositor();
        assert!(FerroHeadlessPlatform::vulkan_graphics().is_none());
    }
}
