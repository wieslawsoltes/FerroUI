//! The standalone headless platform: options, virtual windowing factory, render
//! timer / render loop, manual clock, and optional offscreen Vulkan graphics.

use crate::headless_platform_stubs::{HeadlessClipboardImplStub, HeadlessCursorFactoryStub, HeadlessIconLoaderStub};
use crate::headless_render_timer::HeadlessRenderTimer;
use crate::headless_window_impl::HeadlessWindowImpl;
use ferroui_graphics_contracts::platform::{IPlatformGraphics, PixelFormat, PixelFormats};
use ferroui_platform_core::rendering::{IRenderLoop, IRenderTimer, RenderLoop};
#[cfg(not(target_family = "wasm"))]
use ferroui_platform_core::rendering::SleepLoopRenderTimer;
use ferroui_platform_core::FerroLocator;
use ferroui_windowing_contracts::input::platform::{
    Clipboard, IClipboard, IClipboardImpl, KeyGestureFormatInfo, PlatformHotkeyConfiguration,
};
use ferroui_windowing_contracts::platform::{
    DefaultPlatformSettings, ICursorFactory, IPlatformIconLoader, IPlatformSettings, ITopLevelImpl, ITrayIconImpl,
    IWindowImpl, IWindowingPlatform,
};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Hook providing additional features on [`HeadlessWindowImpl::try_get_feature`]
/// (used by `ferroui-platform-integration::headless` to expose `Compositor`).
pub type HeadlessExtraFeatureProvider = Rc<dyn Fn(&HeadlessWindowImpl, TypeId) -> Option<Rc<dyn Any>>>;

/// Hook invoked by [`FerroHeadlessPlatform::force_render_timer_tick`] when running
/// with a background render thread (`should_render_on_ui_thread == false`).
pub type HeadlessForceTickHook = Rc<dyn Fn(i32)>;

/// Hook invoked by [`FerroHeadlessPlatform::force_render_timer_tick`] after ticking
/// the UI-thread [`HeadlessRenderTimer`] (used by `ferroui-platform-integration::headless`
/// to notify `MediaContext::frame_was_played` so animations advance on manual frames).
pub type HeadlessPostTickHook = Rc<dyn Fn()>;

ferroui_platform_core::ferro_thread_local! {
    /// The render timer when it is the headless one (the UI thread timer
    /// that can be ticked by force); `None` for the sleep loop timer.
    static HEADLESS_RENDER_TIMER: RefCell<Option<Arc<HeadlessRenderTimer>>> = const { RefCell::new(None) };
    /// The options the platform was initialised with, which its windows share and read on
    /// every use (the options object of the original, which the windows hold by reference).
    static OPTIONS: RefCell<Option<SharedHeadlessOptions>> = const { RefCell::new(None) };
    /// Optional offscreen Vulkan graphics active on this thread (#2412).
    #[cfg(feature = "vulkan")]
    static VULKAN_GRAPHICS: RefCell<Option<Arc<ferroui_vulkan::offscreen::OffscreenVulkanGraphics>>> =
        const { RefCell::new(None) };
    /// Optional offscreen Metal graphics active on this thread on macOS (#2529).
    #[cfg(all(target_os = "macos", feature = "metal"))]
    static METAL_GRAPHICS: RefCell<Option<Arc<ferroui_metal::offscreen::OffscreenMetalGraphics>>> =
        const { RefCell::new(None) };
    #[cfg(all(target_os = "macos", feature = "metal"))]
    static METAL_PRESENTATION: std::cell::Cell<ferroui_metal::offscreen::OffscreenFramePresentation> =
        const { std::cell::Cell::new(ferroui_metal::offscreen::OffscreenFramePresentation::Kept) };
    static EXTRA_FEATURE_PROVIDERS: RefCell<Vec<HeadlessExtraFeatureProvider>> = const { RefCell::new(Vec::new()) };
    static FORCE_TICK_HOOK: RefCell<Option<HeadlessForceTickHook>> = const { RefCell::new(None) };
    static POST_TICK_HOOK: RefCell<Option<HeadlessPostTickHook>> = const { RefCell::new(None) };
}

/// Registers an extra feature provider queried by [`HeadlessWindowImpl::try_get_feature`].
pub fn register_headless_extra_feature_provider(provider: HeadlessExtraFeatureProvider) {
    EXTRA_FEATURE_PROVIDERS.with(|slot| slot.borrow_mut().push(provider));
}

/// Queries registered extra feature providers for a [`HeadlessWindowImpl`].
pub(crate) fn query_headless_extra_feature(window: &HeadlessWindowImpl, feature_type: TypeId) -> Option<Rc<dyn Any>> {
    let providers = EXTRA_FEATURE_PROVIDERS.with(|slot| slot.borrow().clone());
    for provider in providers {
        if let Some(feature) = provider(window, feature_type) {
            return Some(feature);
        }
    }
    None
}

/// Registers a fallback hook invoked by [`FerroHeadlessPlatform::force_render_timer_tick`]
/// when no UI-thread [`HeadlessRenderTimer`] is active (e.g., background render thread).
pub fn register_headless_force_tick_hook(hook: Option<HeadlessForceTickHook>) {
    FORCE_TICK_HOOK.with(|slot| *slot.borrow_mut() = hook);
}

/// Registers a hook invoked after [`FerroHeadlessPlatform::force_render_timer_tick`] ticks
/// the UI-thread render timer.
pub fn register_headless_post_tick_hook(hook: Option<HeadlessPostTickHook>) {
    POST_TICK_HOOK.with(|slot| *slot.borrow_mut() = hook);
}

/// Downcasts an [`ITopLevelImpl`] to [`HeadlessWindowImpl`].
pub fn headless_window_of(top_level: &dyn ITopLevelImpl) -> Option<&HeadlessWindowImpl> {
    top_level.as_any().downcast_ref::<HeadlessWindowImpl>()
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
    pub fn write(&self) -> RwLockWriteGuard<'_, FerroHeadlessPlatformOptions> {
        self.0.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Standalone windowing platform producing virtual [`HeadlessWindowImpl`] instances.
pub struct HeadlessWindowingPlatform {
    options: SharedHeadlessOptions,
    render_loop: Arc<dyn IRenderLoop>,
    render_timer: Option<Arc<HeadlessRenderTimer>>,
    clipboard: Rc<dyn IClipboard>,
    cursor_factory: Rc<dyn ICursorFactory>,
    platform_settings: Rc<dyn IPlatformSettings>,
    icon_loader: Rc<dyn IPlatformIconLoader>,
}

impl HeadlessWindowingPlatform {
    /// Creates a new headless windowing platform directly without touching `FerroLocator`.
    pub fn new(options: FerroHeadlessPlatformOptions) -> Rc<Self> {
        let shared = SharedHeadlessOptions::new(options);
        let (fps, should_render_on_ui_thread) = {
            let opts = shared.read();
            (opts.fps, opts.should_render_on_ui_thread)
        };
        let (render_timer, headless_render_timer): (Arc<dyn IRenderTimer>, Option<Arc<HeadlessRenderTimer>>) = {
            #[cfg(not(target_family = "wasm"))]
            {
                if should_render_on_ui_thread {
                    let timer = Arc::new(HeadlessRenderTimer::new(fps));
                    (timer.clone(), Some(timer))
                } else {
                    (Arc::new(SleepLoopRenderTimer::new(fps)), None)
                }
            }
            #[cfg(target_family = "wasm")]
            {
                let _ = should_render_on_ui_thread;
                let timer = Arc::new(HeadlessRenderTimer::new(fps));
                (timer.clone(), Some(timer))
            }
        };
        let render_loop: Arc<dyn IRenderLoop> = RenderLoop::from_timer(render_timer);
        let clipboard_impl: Rc<dyn IClipboardImpl> = Rc::new(HeadlessClipboardImplStub::default());
        let clipboard: Rc<dyn IClipboard> = Clipboard::new(clipboard_impl);
        let cursor_factory: Rc<dyn ICursorFactory> = Rc::new(HeadlessCursorFactoryStub::default());
        let platform_settings: Rc<dyn IPlatformSettings> = Rc::new(DefaultPlatformSettings::default());
        let icon_loader: Rc<dyn IPlatformIconLoader> = Rc::new(HeadlessIconLoaderStub::default());
        Rc::new(Self {
            options: shared,
            render_loop,
            render_timer: headless_render_timer,
            clipboard,
            cursor_factory,
            platform_settings,
            icon_loader,
        })
    }

    /// Creates a virtual [`HeadlessWindowImpl`] owned by this platform.
    pub fn create_headless_window(&self) -> Rc<HeadlessWindowImpl> {
        HeadlessWindowImpl::new(&self.options)
    }

    /// Returns the shared options governing windows created by this platform.
    pub fn options(&self) -> &SharedHeadlessOptions {
        &self.options
    }

    /// Returns the render loop driven by this platform's timer.
    pub fn render_loop(&self) -> Arc<dyn IRenderLoop> {
        self.render_loop.clone()
    }

    /// Returns the clipboard owned by this headless platform instance.
    pub fn clipboard(&self) -> Rc<dyn IClipboard> {
        self.clipboard.clone()
    }

    /// Returns the cursor factory owned by this headless platform instance.
    pub fn cursor_factory(&self) -> Rc<dyn ICursorFactory> {
        self.cursor_factory.clone()
    }

    /// Returns the platform settings owned by this headless platform instance.
    pub fn platform_settings(&self) -> Rc<dyn IPlatformSettings> {
        self.platform_settings.clone()
    }

    /// Returns the icon loader owned by this headless platform instance.
    pub fn icon_loader(&self) -> Rc<dyn IPlatformIconLoader> {
        self.icon_loader.clone()
    }

    /// Forces `count` UI-thread render timer ticks when `should_render_on_ui_thread` is true.
    pub fn force_render_timer_tick(&self, count: i32) {
        if let Some(timer) = &self.render_timer {
            for _ in 0..count {
                timer.force_tick();
            }
        }
    }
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
    /// Always, unless built with the `language-binding` feature.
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

/// The standalone headless platform.
pub struct FerroHeadlessPlatform;

/// Ergonomic alias for [`FerroHeadlessPlatform`] (`HeadlessPlatform::new(options)`).
pub type HeadlessPlatform = FerroHeadlessPlatform;

impl FerroHeadlessPlatform {
    /// Explicit standalone constructor creating a [`HeadlessWindowingPlatform`] with
    /// zero `FerroLocator` or `Compositor` coupling.
    pub fn new(options: FerroHeadlessPlatformOptions) -> Rc<HeadlessWindowingPlatform> {
        HeadlessWindowingPlatform::new(options)
    }

    /// The options of the platform of the calling thread, which its windows read on every use;
    /// `None` before the platform is initialised.
    pub fn options() -> Option<SharedHeadlessOptions> {
        OPTIONS.with(|options| options.borrow().clone())
    }

    /// Disposes and clears any active offscreen Vulkan graphics on the current thread.
    pub fn release_vulkan_graphics() {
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
    /// for the current thread when initialized with Vulkan offscreen graphics (#2412).
    #[cfg(feature = "vulkan")]
    pub fn vulkan_graphics() -> Option<Arc<ferroui_vulkan::offscreen::OffscreenVulkanGraphics>> {
        VULKAN_GRAPHICS.with(|slot| slot.borrow().clone())
    }

    /// Returns the active [`OffscreenMetalGraphics`](ferroui_metal::offscreen::OffscreenMetalGraphics)
    /// for the current thread on macOS when initialized with Metal offscreen graphics (#2529).
    #[cfg(all(target_os = "macos", feature = "metal"))]
    pub fn metal_graphics() -> Option<Arc<ferroui_metal::offscreen::OffscreenMetalGraphics>> {
        METAL_GRAPHICS.with(|slot| slot.borrow().clone())
    }

    #[cfg(all(target_os = "macos", feature = "metal"))]
    pub(crate) fn metal_presentation() -> ferroui_metal::offscreen::OffscreenFramePresentation {
        METAL_PRESENTATION.with(|slot| slot.get())
    }

    /// Registers the standalone headless platform services in [`FerroLocator`] without
    /// coupling to `Compositor`, `AppBuilder`, or any UI controls crate.
    pub fn initialize_standalone(options: &SharedHeadlessOptions) -> Rc<HeadlessWindowingPlatform> {
        Self::release_vulkan_graphics();
        Self::initialize_standalone_with_graphics(options, None)
    }

    /// Registers the standalone headless platform with optional offscreen Metal graphics on macOS (#2529).
    #[cfg(all(target_os = "macos", feature = "metal"))]
    pub fn initialize_standalone_metal(
        options: &SharedHeadlessOptions,
        presentation: ferroui_metal::offscreen::OffscreenFramePresentation,
    ) -> (Rc<HeadlessWindowingPlatform>, Option<Arc<dyn IPlatformGraphics>>) {
        Self::release_vulkan_graphics();
        METAL_PRESENTATION.with(|slot| slot.set(presentation));
        let graphics: Option<Arc<dyn IPlatformGraphics>> =
            ferroui_metal::offscreen::OffscreenMetalGraphics::try_new().map(|mtl| {
                METAL_GRAPHICS.with(|slot| *slot.borrow_mut() = Some(mtl.clone()));
                mtl as Arc<dyn IPlatformGraphics>
            });
        let platform = Self::initialize_standalone_with_graphics(options, graphics.clone());
        (platform, graphics)
    }

    /// Registers the standalone headless platform with optional offscreen Vulkan graphics (#2412).
    #[cfg(feature = "vulkan")]
    pub fn initialize_standalone_vulkan(
        options: &SharedHeadlessOptions,
        vulkan_options: ferroui_vulkan::offscreen::OffscreenVulkanOptions,
    ) -> (Rc<HeadlessWindowingPlatform>, Option<Arc<dyn IPlatformGraphics>>) {
        Self::release_vulkan_graphics();
        let graphics: Option<Arc<dyn IPlatformGraphics>> =
            match ferroui_vulkan::offscreen::OffscreenVulkanGraphics::try_create(vulkan_options) {
                Ok(vk) => {
                    VULKAN_GRAPHICS.with(|slot| *slot.borrow_mut() = Some(vk.clone()));
                    Some(vk)
                }
                Err(_) => None,
            };
        let platform = Self::initialize_standalone_with_graphics(options, graphics.clone());
        (platform, graphics)
    }

    fn initialize_standalone_with_graphics(
        options: &SharedHeadlessOptions,
        graphics: Option<Arc<dyn IPlatformGraphics>>,
    ) -> Rc<HeadlessWindowingPlatform> {
        let (fps, should_render_on_ui_thread) = {
            let options = options.read();
            (options.fps, options.should_render_on_ui_thread)
        };

        let clipboard_impl: Rc<dyn IClipboardImpl> = Rc::new(HeadlessClipboardImplStub::default());
        let clipboard: Rc<dyn IClipboard> = Clipboard::new(clipboard_impl.clone());

        let (render_timer, headless_render_timer): (Arc<dyn IRenderTimer>, Option<Arc<HeadlessRenderTimer>>) = {
            #[cfg(not(target_family = "wasm"))]
            {
                if should_render_on_ui_thread {
                    let timer = Arc::new(HeadlessRenderTimer::new(fps));
                    (timer.clone(), Some(timer))
                } else {
                    (Arc::new(SleepLoopRenderTimer::new(fps)), None)
                }
            }
            #[cfg(target_family = "wasm")]
            {
                let _ = should_render_on_ui_thread;
                let timer = Arc::new(HeadlessRenderTimer::new(fps));
                (timer.clone(), Some(timer))
            }
        };
        HEADLESS_RENDER_TIMER.with(|slot| *slot.borrow_mut() = headless_render_timer.clone());

        let render_loop: Arc<dyn IRenderLoop> = RenderLoop::from_timer(render_timer);
        let cursor_factory: Rc<dyn ICursorFactory> = Rc::new(HeadlessCursorFactoryStub::default());
        let platform_settings: Rc<dyn IPlatformSettings> = Rc::new(DefaultPlatformSettings::default());
        let icon_loader: Rc<dyn IPlatformIconLoader> = Rc::new(HeadlessIconLoaderStub::default());
        OPTIONS.with(|slot| *slot.borrow_mut() = Some(options.clone()));
        let platform = Rc::new(HeadlessWindowingPlatform {
            options: options.clone(),
            render_loop: render_loop.clone(),
            render_timer: headless_render_timer,
            clipboard: clipboard.clone(),
            cursor_factory: cursor_factory.clone(),
            platform_settings: platform_settings.clone(),
            icon_loader: icon_loader.clone(),
        });
        let windowing_platform: Rc<dyn IWindowingPlatform> = platform.clone();

        let locator = FerroLocator::current_mutable();
        locator
            .bind::<dyn IClipboardImpl>()
            .to_constant(clipboard_impl)
            .bind::<dyn IClipboard>()
            .to_constant(clipboard)
            .bind::<dyn ICursorFactory>()
            .to_constant(cursor_factory)
            .bind::<dyn IPlatformSettings>()
            .to_constant(platform_settings)
            .bind::<dyn IPlatformIconLoader>()
            .to_constant(icon_loader)
            .bind::<Arc<dyn IRenderLoop>>()
            .to_constant(Rc::new(render_loop))
            .bind::<dyn IWindowingPlatform>()
            .to_constant(windowing_platform)
            .bind_to_self_singleton::<PlatformHotkeyConfiguration>()
            .bind_to_self(Rc::new(KeyGestureFormatInfo::new(Some(HashMap::new()), "Cmd", "Ctrl", "Alt", "Shift")));
        if let Some(platform_graphics) = &graphics {
            locator.bind::<Arc<dyn IPlatformGraphics>>().to_constant(Rc::new(platform_graphics.clone()));
        }

        platform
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
    ///
    /// `count` is the count of frames to be ticked on the timer (1 in the
    /// original when it is not given).
    ///
    /// # Panics
    /// Panics if the render timer is not the headless one and no fallback
    /// compositor tick hook is registered.
    pub fn force_render_timer_tick(count: i32) {
        let timer = HEADLESS_RENDER_TIMER.with(|timer| timer.borrow().clone());
        if let Some(timer) = timer {
            for _ in 0..count {
                timer.force_tick();
            }
            if let Some(post_tick) = POST_TICK_HOOK.with(|slot| slot.borrow().clone()) {
                post_tick();
            }
        } else if let Some(hook) = FORCE_TICK_HOOK.with(|slot| slot.borrow().clone()) {
            hook(count);
        } else {
            panic!("Compositor is not initialized.");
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

    /// When false, top-level windows always report a [`PixelPoint`](ferroui_geometry::PixelPoint)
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

#[cfg(all(test, feature = "vulkan"))]
mod vulkan_tests {
    use super::*;
    use ferroui_platform_core::{Disposable, IDisposable, IOptionalFeatureProvider, LocatorExtensions};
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
        let (platform, graphics) = FerroHeadlessPlatform::initialize_standalone_vulkan(
            &SharedHeadlessOptions::new(opts),
            vulkan_options,
        );

        assert!(graphics.is_some());
        assert!(FerroHeadlessPlatform::vulkan_graphics().is_some());
        assert!(FerroLocator::current().get_service::<Arc<dyn IPlatformGraphics>>().is_some());

        let window = platform.create_window();
        let surfaces = window.surfaces();
        assert_eq!(surfaces.len(), 2, "Vulkan surface + raster fallback surface");
        assert!(surfaces[0].as_any().is::<ferroui_vulkan::offscreen::OffscreenVulkanSurface>());
        assert!(surfaces[1].as_framebuffer_surface().is_some());

        window.dispose();
        FerroHeadlessPlatform::release_vulkan_graphics();
        assert!(FerroHeadlessPlatform::vulkan_graphics().is_none());
    }
}
