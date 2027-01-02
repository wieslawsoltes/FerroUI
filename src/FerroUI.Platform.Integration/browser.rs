//! FerroUI `AppBuilder`, `FerroView`, compositor, input-capture, accessibility, and
//! element-bridge integration for the standalone [`ferroui_browser`] backend.

pub use ferroui_browser::{
    interop, rendering, storage,
    BrowserAccessibility, BrowserAccessibilityMode, BrowserAppNotificationManager, BrowserAppState,
    BrowserBadgeNotificationManager, BrowserBitmapDecoder, BrowserElement, BrowserElementAction,
    BrowserElementBridge, BrowserElementCompletion, BrowserElementError, BrowserElementEvent,
    BrowserElementKind, BrowserElementOptions, BrowserElementRequestState, BrowserImageFetcher,
    BrowserInputHandler, BrowserInputPane, BrowserInsetsManager, BrowserNavigationEvent,
    BrowserNavigationHistory, BrowserNavigationKind, BrowserNavigationMode, BrowserNavigationOptions,
    BrowserPlatform, BrowserPlatformLifetimeEvents, BrowserPlatformOptions, BrowserPlatformSettings,
    BrowserRenderer, BrowserRenderingMode, BrowserRuntimePlatform, BrowserRuntimePlatformServices,
    BrowserScreen, BrowserScreenKey, BrowserScreens, BrowserSingleThreadedDispatcherImpl,
    BrowserSystemNavigationManagerImpl, BrowserTextInputMethod, BrowserTopLevelImpl,
    BrowserWindowFallbackPolicy, BrowserWindowHostKind, BrowserWindowIcon, BrowserWindowImpl,
    BrowserWindowSnapshot, BrowserWindowingPlatform, ClipboardImpl, CssCursor, CssCursorFactory,
    IBrowserElementHost, IconLoaderStub, JsObjectControlHandle, JsObjectPlatformHandle,
    UserAgentPlatform, DEFAULT_WINDOWS_STORAGE_KEY,
};

use ferroui_base::input::{
    FocusChangedEventArgs, IInputDevice, IKeyboardDevice, InputElement, KeyboardDevice, MouseDevice,
    PlatformScrolling, Pointer, PointerType,
};
use ferroui_base::interactivity::Interactive;
use ferroui_base::media::MediaContext;
use ferroui_base::platform::IPlatformGraphics;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::rendering::composition::server::ServerCompositor;
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{FerroLocator, LocatorExtensions, Rect, Ref, Size, Visual, WeakRef};
use ferroui_browser::interop::{dom_helper, input_helper, JsObject};
use ferroui_browser::rendering::{
    register_browser_compositor_factory, set_fail_if_major_performance_caveat, BrowserSharedRenderLoop,
    IBrowserSurfaceCompositor, RenderWorker,
};
use ferroui_browser::{
    register_accessibility_settings, register_browser_extra_feature_provider,
    register_browser_mouse_device_hint_factory, register_browser_window_hit_test_hook,
    register_browser_window_host_attached_hook, AccessibilityLayoutSubscriber, AccessibilityRootFactory,
    IPointerCapture,
};
use ferroui_controls::application_lifetimes::{
    ClassicDesktopStyleApplicationLifetime, IApplicationLifetime, ISingleTopLevelApplicationLifetime,
    ISingleViewApplicationLifetime,
};
use ferroui_controls::automation::accessibility_node_for_peer;
use ferroui_controls::automation::peers::ControlAutomationPeer;
use ferroui_controls::embedding::EmbeddableControlRoot;
use ferroui_controls::platform::ITopLevelImpl;
use ferroui_controls::{AppBuilder, Control, ShutdownMode, TopLevel};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

ferroui_base::ferro_thread_local! {
    static KEYBOARD: RefCell<Option<Rc<KeyboardDevice>>> = const { RefCell::new(None) };
    static BROWSER_HOOKS_INSTALLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Returns the registered browser [`KeyboardDevice`].
///
/// # Panics
/// Panics if [`register_browser_platform`] has not been called on this thread.
pub fn browser_keyboard() -> Rc<KeyboardDevice> {
    match KEYBOARD.with(|slot| slot.borrow().clone()) {
        Some(keyboard) => keyboard,
        None => panic!("BrowserWindowingPlatform not registered."),
    }
}

/// Real FerroUI [`Compositor`] adapter implementing [`IBrowserSurfaceCompositor`] so
/// `RenderTargetBrowserSurface` stays decoupled from `Compositor` while keeping exact
/// render-worker locking and GPU teardown behavior.
struct FerroBrowserSurfaceCompositor {
    compositor: Rc<Compositor>,
}

impl FerroBrowserSurfaceCompositor {
    fn new(gpu: Arc<dyn IPlatformGraphics>, render_on_worker: bool) -> Rc<dyn IBrowserSurfaceCompositor> {
        let compositor = if !render_on_worker {
            Compositor::with_scheduler(
                BrowserSharedRenderLoop::render_loop(),
                Some(gpu),
                false,
                &MediaContext::instance().scheduler(),
                Dispatcher::ui_thread(),
                None,
                None,
            )
        } else {
            Compositor::with_render_thread(
                BrowserSharedRenderLoop::render_loop(),
                Some(gpu),
                false,
                &MediaContext::instance().scheduler(),
                Dispatcher::ui_thread(),
                None,
                None,
            )
        };
        Rc::new(Self { compositor })
    }
}

fn release_and_stop_server(server: &Rc<ServerCompositor>) {
    server.release_gpu_resources();
    server.stop_rendering();
}

impl IBrowserSurfaceCompositor for FerroBrowserSurfaceCompositor {
    fn is_confined_to_render_thread(&self) -> bool {
        self.compositor.is_confined_to_render_thread()
    }

    fn release_gpu_resources_and_then(&self, then: Box<dyn FnOnce() + Send + 'static>) -> bool {
        if self.compositor.is_confined_to_render_thread() {
            let server = self.compositor.locked_server();
            RenderWorker::post(move || {
                let _ = server.try_with(|s| s.release_gpu_resources());
                then();
            })
        } else {
            self.compositor.with_server(|s| s.release_gpu_resources());
            then();
            false
        }
    }

    fn stop_rendering(&self) {
        if self.compositor.is_confined_to_render_thread() {
            let server = self.compositor.locked_server();
            let _ = RenderWorker::post(move || {
                let _ = server.try_with(|s| s.stop_rendering());
            });
        } else {
            self.compositor.with_server(|s| s.stop_rendering());
        }
    }

    fn release_and_stop_and_then(
        &self,
        then: Box<dyn FnOnce() + Send + 'static>,
        fallback: Box<dyn FnOnce()>,
    ) {
        if self.compositor.is_confined_to_render_thread() {
            let server = self.compositor.locked_server();
            let posted = RenderWorker::post(move || {
                let _ = server.try_with(release_and_stop_server);
                then();
            });
            if !posted {
                fallback();
            }
        } else {
            self.compositor.with_server(release_and_stop_server);
            then();
        }
    }

    fn commit_and_request_frame(&self) {
        MediaContext::instance().commit_and_request_frame(&self.compositor);
    }

    fn as_feature_any(&self) -> Rc<dyn Any> {
        Rc::new(self.compositor.clone())
    }
}

/// Installs the FerroUI browser hooks (compositor factory, pointer-capture mouse device factory,
/// window focus/accessibility/hit-test hooks, `Compositor`/`IPrintProvider`/`IAutofillImpl`
/// optional features) once per thread.
fn ensure_browser_integration_hooks() {
    if BROWSER_HOOKS_INSTALLED.with(|installed| installed.replace(true)) {
        return;
    }

    register_browser_compositor_factory(Some(Rc::new(FerroBrowserSurfaceCompositor::new)));

    register_browser_mouse_device_hint_factory(Some(Rc::new(
        |pointer_id: i64, capture: Rc<dyn IPointerCapture>| {
            let pointer = Pointer::with_platform_capture(
                Pointer::get_next_free_id(),
                PointerType::Mouse,
                true,
                move |element: Option<&Ref<InputElement>>| {
                    if element.is_some() {
                        capture.set_pointer_capture(pointer_id);
                    } else {
                        capture.release_pointer_capture(pointer_id);
                    }
                },
            );
            let device: Rc<dyn IInputDevice> = MouseDevice::with_pointer(pointer);
            Rc::new(device) as Rc<dyn Any>
        },
    )));

    register_browser_extra_feature_provider(Rc::new(|top_level: &BrowserTopLevelImpl, feature_type: TypeId| {
        if feature_type == TypeId::of::<Compositor>() {
            return top_level
                .surface()
                .and_then(|surface| surface.surface_compositor())
                .map(|compositor| compositor.as_feature_any());
        }
        None
    }));

    register_browser_window_hit_test_hook(Some(Rc::new(|window_id| {
        TopLevel::from_window_id(window_id).map_or(true, |tl| tl.is_hit_test_visible())
    })));

    register_browser_window_host_attached_hook(Some(Rc::new(
        |window: &BrowserWindowImpl, container: &JsObject, a11y: Option<&Rc<BrowserAccessibility>>| {
            let top_level = TopLevel::from_window_id(ITopLevelImpl::window_id(window))?;
            let focus_host = container.clone();
            let token = top_level.add_handler(
                InputElement::got_focus_event(),
                move |_: &Interactive, _: &FocusChangedEventArgs| {
                    input_helper::focus_element(&focus_host);
                },
            );
            let layout_sub = a11y.map(|a11y| {
                let weak_a11y = Rc::downgrade(a11y);
                top_level.layout_updated(move || {
                    if let Some(a11y) = weak_a11y.upgrade() {
                        a11y.notify_layout_dirty();
                    }
                })
            });
            let weak_tl = top_level.downgrade();
            let cleanup = RefCell::new(Some((weak_tl, token, layout_sub)));
            Some(Disposable::create(move || {
                if let Some((weak_tl, token, layout_sub)) = cleanup.borrow_mut().take() {
                    if let Some(tl) = weak_tl.upgrade() {
                        tl.remove_handler(InputElement::got_focus_event(), token);
                    }
                    drop(layout_sub);
                }
            }))
        },
    )));

    #[cfg(feature = "browser-printing")]
    crate::browser_printing::register_browser_print_provider();

    #[cfg(feature = "browser-autofill")]
    crate::browser_autofill::register_browser_autofill();
}

/// Registers the browser windowing platform along with FerroUI's [`KeyboardDevice`],
/// [`PlatformScrolling`], compositor, pointer capture, printing, and autofill hooks.
pub fn register_browser_platform() {
    ensure_browser_integration_hooks();
    BrowserWindowingPlatform::register();

    let keyboard = KeyboardDevice::new();
    KEYBOARD.with(|slot| *slot.borrow_mut() = Some(keyboard.clone()));
    let keyboard_device: Rc<dyn IKeyboardDevice> = keyboard;
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IKeyboardDevice>().to_constant(keyboard_device);

    if let Some(settings) = FerroLocator::current().get_service::<BrowserPlatformSettings>() {
        locator.bind::<PlatformScrolling>().to_func(move || {
            let scrolling = match settings.user_agent_platform() {
                UserAgentPlatform::Android => PlatformScrolling::ANDROID,
                UserAgentPlatform::Ios | UserAgentPlatform::MacOs => PlatformScrolling::APPLE,
                UserAgentPlatform::Other => PlatformScrolling::STANDARD,
            };
            Some(Rc::new(scrolling))
        });
    }
}

/// Control-backed [`IBrowserElementHost`] adapter used by [`BrowserElementBridgeExt::acquire`].
struct ControlElementHost {
    control: WeakRef<Control>,
}

impl IBrowserElementHost for ControlElementHost {
    fn rect(&self) -> Option<(Rect, Size)> {
        let control = self.control.upgrade()?;
        let root = control.visual_root()?;
        let transform = control.transform_to_visual(&root)?;
        Some((Rect::from_size(control.bounds().size()).transform_to_aabb(transform), root.bounds().size()))
    }

    fn is_effectively_visible(&self) -> bool {
        self.control.upgrade().is_some_and(|control| control.is_effectively_visible())
    }

    fn accessible_name(&self) -> String {
        self.control
            .upgrade()
            .map(|control| ControlAutomationPeer::create_peer_for_element(&control).get_name())
            .unwrap_or_default()
    }

    fn on_layout_updated(&self, handler: Rc<dyn Fn()>) -> Subscription {
        match self.control.upgrade() {
            Some(control) => control.layout_updated(move || handler()),
            None => Subscription::new(Disposable::empty()),
        }
    }

    fn on_detached(&self, handler: Rc<dyn Fn()>) -> Subscription {
        match self.control.upgrade() {
            Some(control) => control.detached_from_visual_tree(move |_| handler()),
            None => Subscription::new(Disposable::empty()),
        }
    }
}

/// FerroUI [`Visual`]/[`Control`] convenience extensions for [`BrowserElementBridge`].
pub trait BrowserElementBridgeExt {
    /// The bridge of the browser view `visual` is shown in, created on first use.
    fn for_visual(visual: &Visual) -> Option<Rc<BrowserElementBridge>>;
    /// Acquires a pooled DOM element tracked over `control`.
    fn acquire(&self, control: &Control, options: &BrowserElementOptions) -> Option<BrowserElement>;
}

impl BrowserElementBridgeExt for BrowserElementBridge {
    fn for_visual(visual: &Visual) -> Option<Rc<BrowserElementBridge>> {
        let top_level = TopLevel::get_top_level(Some(visual))?;
        let platform_impl = top_level.platform_impl()?;
        if let Some(browser_top_level) = platform_impl.as_any().downcast_ref::<BrowserTopLevelImpl>() {
            return browser_top_level.element_bridge();
        }
        platform_impl
            .as_any()
            .downcast_ref::<BrowserWindowImpl>()?
            .element_bridge()
    }

    fn acquire(&self, control: &Control, options: &BrowserElementOptions) -> Option<BrowserElement> {
        let host = Rc::new(ControlElementHost { control: control.to_ref().downgrade() });
        self.acquire_host(host, options)
    }
}

/// FerroUI [`TopLevel`] convenience extension for [`BrowserAccessibility`].
pub trait BrowserAccessibilityExt {
    /// Looks up the [`BrowserAccessibility`] tree associated with `top_level`.
    fn of(top_level: &Ref<TopLevel>) -> Option<Rc<BrowserAccessibility>>;
}

impl BrowserAccessibilityExt for BrowserAccessibility {
    fn of(top_level: &Ref<TopLevel>) -> Option<Rc<BrowserAccessibility>> {
        let platform_impl = top_level.platform_impl()?;
        let id = if let Some(btl) = platform_impl.as_any().downcast_ref::<BrowserTopLevelImpl>() {
            btl.top_level_id()
        } else {
            platform_impl
                .as_any()
                .downcast_ref::<BrowserWindowImpl>()?
                .top_level_impl()
                .top_level_id()
        };
        BrowserAccessibility::get(id)
    }
}

/// Shows FerroUI content in an element of the web page.
pub struct FerroView {
    top_level: Ref<EmbeddableControlRoot>,
    accessibility: Option<Rc<BrowserAccessibility>>,
}

impl FerroView {
    /// Creates a view over the element with the given id.
    ///
    /// # Panics
    /// Panics when the document has no such element.
    pub fn new(div_id: &str) -> Rc<Self> {
        match dom_helper::get_element_by_id(div_id, &BrowserWindowingPlatform::global_this()) {
            Some(host) => Self::with_host(host),
            None => panic!("Element with id '{div_id}' was not found in the html document."),
        }
    }

    /// Creates a view over an HTML host element.
    ///
    /// # Panics
    /// Panics when `host` is null or undefined.
    pub fn with_host(host: JsObject) -> Rc<Self> {
        if host.is_null() || host.is_undefined() {
            panic!("Value cannot be null. (Parameter 'host')");
        }

        ensure_browser_integration_hooks();

        let host_content = match dom_helper::create_ferro_host(&host) {
            Some(host_content) => host_content,
            None => panic!("The host of the view wasn't initialized."),
        };

        let native_controls_container = match host_content.native_host() {
            Some(native_host) => native_host,
            None => panic!("NativeHost cannot be null"),
        };
        let input_element = match host_content.input_element() {
            Some(input_element) => input_element,
            None => panic!("InputElement cannot be null"),
        };

        let accessibility_host = host_content.accessibility_host();

        let browser_top_level = BrowserTopLevelImpl::new(host.clone(), native_controls_container, input_element);
        let top_level_id = browser_top_level.top_level_id();
        let surface = browser_top_level.surface();
        let top_level_impl: Rc<dyn ITopLevelImpl> = browser_top_level;
        let top_level = EmbeddableControlRoot::with_impl(top_level_impl);

        top_level.prepare();
        top_level.add_handler(InputElement::got_focus_event(), {
            let host = host.clone();
            move |_: &Interactive, _: &FocusChangedEventArgs| input_helper::focus_element(&host)
        });
        top_level.renderer().start();

        let mode = FerroLocator::current()
            .get_service::<BrowserPlatformOptions>()
            .map(|options| options.accessibility)
            .unwrap_or_default();
        let top_level_ref: Ref<TopLevel> = top_level.clone().upcast();
        let accessibility = accessibility_host.map(|accessibility_host| {
            let weak_tl = top_level_ref.downgrade();
            let root_factory: AccessibilityRootFactory = Rc::new(move || {
                let tl = weak_tl.upgrade()?;
                let peer = ControlAutomationPeer::create_peer_for_element(&tl);
                Some(accessibility_node_for_peer(&peer))
            });
            let weak_tl = top_level_ref.downgrade();
            let layout_subscriber: AccessibilityLayoutSubscriber = Rc::new(move |cb| match weak_tl.upgrade() {
                Some(tl) => tl.layout_updated(move || cb()),
                None => Subscription::new(Disposable::empty()),
            });
            BrowserAccessibility::new(root_factory, Some(layout_subscriber), top_level_id, accessibility_host, &host, mode)
        });

        if let Some(surface) = surface {
            surface.shared().on_first_frame(Box::new(move || {
                let splash = dom_helper::get_elements_by_class_name("ferroui-splash", &host).or_else(|| {
                    dom_helper::get_element_by_id("ferroui-splash", &BrowserWindowingPlatform::global_this())
                });
                if let Some(splash) = splash {
                    dom_helper::add_css_class(&splash, "splash-close");
                }
            }));
        }

        Rc::new(Self { top_level, accessibility })
    }

    /// The content of the view.
    pub fn content(&self) -> Option<Ref<Control>> {
        let content = self.top_level.content()?;
        match Control::from_boxed(&content) {
            Some(control) => Some(control),
            None => panic!("Unable to cast the content of the view to a control."),
        }
    }

    /// Sets the content of the view.
    pub fn set_content(&self, value: Option<Ref<Control>>) {
        self.top_level.set_content(value.map(Control::boxed));
    }

    /// Whether the view mirrors its automation tree into the page.
    pub fn is_accessibility_enabled(&self) -> bool {
        self.accessibility.as_ref().is_some_and(|accessibility| accessibility.is_enabled())
    }

    /// Turns the accessibility mirror of the view on or off.
    pub fn set_accessibility_enabled(&self, enabled: bool) {
        if let Some(accessibility) = &self.accessibility {
            accessibility.set_enabled(enabled);
        }
    }

    /// The accessibility mirror of the view.
    pub fn accessibility(&self) -> Option<&Rc<BrowserAccessibility>> {
        self.accessibility.as_ref()
    }

    /// The top level of the view.
    pub fn top_level(&self) -> Ref<TopLevel> {
        self.top_level.clone().upcast()
    }

    /// Closes the view and releases its canvas surface.
    pub fn dispose(&self) {
        if let Some(accessibility) = &self.accessibility {
            accessibility.set_enabled(false);
        }
        self.top_level.dispose();
    }
}

/// The lifetime of an application that shows one view in a web page.
#[derive(Default)]
pub struct BrowserSingleViewLifetime {
    view: RefCell<Option<Rc<FerroView>>>,
}

impl BrowserSingleViewLifetime {
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    pub fn view(&self) -> Option<Rc<FerroView>> {
        self.view.borrow().clone()
    }

    pub fn set_view(&self, view: Option<Rc<FerroView>>) {
        *self.view.borrow_mut() = view;
    }

    fn ensure_view(&self) -> Rc<FerroView> {
        match self.view() {
            Some(view) => view,
            None => panic!(
                "Browser lifetime was not initialized. Make sure AppBuilder::start_browser_app was called."
            ),
        }
    }
}

impl IApplicationLifetime for BrowserSingleViewLifetime {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_single_view_application_lifetime(&self) -> Option<&dyn ISingleViewApplicationLifetime> {
        Some(self)
    }

    fn as_single_top_level_application_lifetime(&self) -> Option<&dyn ISingleTopLevelApplicationLifetime> {
        Some(self)
    }
}

impl ISingleViewApplicationLifetime for BrowserSingleViewLifetime {
    fn main_view(&self) -> Option<Ref<Control>> {
        self.ensure_view().content()
    }

    fn set_main_view(&self, value: Option<Ref<Control>>) {
        self.ensure_view().set_content(value);
    }
}

impl ISingleTopLevelApplicationLifetime for BrowserSingleViewLifetime {
    fn top_level(&self) -> Option<Ref<TopLevel>> {
        self.view().map(|view| view.top_level())
    }
}

/// Starts an application in a web page.
pub trait BrowserAppBuilder {
    fn start_browser_app(&self, main_div_id: &str, options: Option<BrowserPlatformOptions>);

    fn start_browser_app_with_classic_desktop_lifetime(
        &self,
        main_div_id: &str,
        args: &[String],
        options: Option<BrowserPlatformOptions>,
    ) -> i32;

    fn start_browser_app_with_classic_desktop_lifetime_and_shutdown_mode(
        &self,
        main_div_id: &str,
        args: &[String],
        shutdown_mode: ShutdownMode,
        options: Option<BrowserPlatformOptions>,
    ) -> i32;

    fn setup_browser_app_with_classic_desktop_lifetime(
        &self,
        main_div_id: &str,
        args: &[String],
        options: Option<BrowserPlatformOptions>,
    ) -> Rc<ClassicDesktopStyleApplicationLifetime>;

    fn setup_browser_app(&self, options: Option<BrowserPlatformOptions>);

    fn use_browser(&self) -> AppBuilder;

    fn use_platform_app_notifications(&self) -> AppBuilder;

    fn use_platform_badge_notifications(&self) -> AppBuilder;

    fn with_accessibility_settings(&self) -> AppBuilder;

    fn with_text_scaling(&self) -> AppBuilder;
}

static PROGPU_RENDERER_HOOK: OnceLock<fn(&AppBuilder) -> AppBuilder> = OnceLock::new();

/// Registers a custom ProGPU render backend initializer (`|builder| builder.use_progpu()`)
/// overriding the built-in `browser-progpu` initializer.
pub fn register_progpu_renderer(initializer: fn(&AppBuilder) -> AppBuilder) {
    let _ = PROGPU_RENDERER_HOOK.set(initializer);
}

fn use_progpu_renderer(builder: &AppBuilder) -> AppBuilder {
    if let Some(initializer) = PROGPU_RENDERER_HOOK.get() {
        let configured = initializer(builder);
        #[cfg(all(feature = "browser-progpu", feature = "simulated-typefaces"))]
        ferroui_base::media::register_typeface_simulator(ferroui_progpu::typeface_simulator_of);
        return configured;
    }
    #[cfg(feature = "browser-progpu")]
    {
        #[cfg(feature = "simulated-typefaces")]
        ferroui_base::media::register_typeface_simulator(ferroui_progpu::typeface_simulator_of);
        builder
            .use_rendering_subsystem(ferroui_progpu::initialize, "ProGPU")
            .use_text_shaping_subsystem(ferroui_progpu::initialize_text_shaping, "ProGPU")
    }
    #[cfg(not(feature = "browser-progpu"))]
    {
        let _ = builder;
        panic!(
            "BrowserPlatformOptions::renderer asks for the ProGPU backend, and the module was built without the feature \
             `browser-progpu` of ferroui-platform-integration (or register a custom initializer with \
             `ferroui_platform_integration::browser::register_progpu_renderer`)"
        );
    }
}

#[cfg(feature = "browser-skia")]
fn use_skia_renderer(builder: &AppBuilder) -> AppBuilder {
    use crate::{HarfBuzzApplicationExtensions, SkiaApplicationExtensions};
    builder.use_harfbuzz().use_skia()
}

#[cfg(not(feature = "browser-skia"))]
fn use_skia_renderer(_builder: &AppBuilder) -> AppBuilder {
    panic!("The browser module was built without the `browser-skia` feature; select BrowserRenderer::ProGpu or BrowserRenderer::Vello");
}

#[cfg(feature = "browser-vello")]
fn use_vello_renderer(builder: &AppBuilder) -> AppBuilder {
    use crate::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
    use ferroui_vello::{VelloOptions, VelloRenderingMode};

    if FerroLocator::current().get_service::<VelloOptions>().is_none() {
        FerroLocator::current_mutable().bind_to_self(Rc::new(VelloOptions {
            rendering_modes: [Some(VelloRenderingMode::Hybrid), Some(VelloRenderingMode::Cpu), None],
            ..VelloOptions::default()
        }));
    }

    builder.use_harfbuzz().use_vello()
}

#[cfg(not(feature = "browser-vello"))]
fn use_vello_renderer(_builder: &AppBuilder) -> AppBuilder {
    panic!(
        "BrowserPlatformOptions::renderer asks for the Vello backend, and the module was built without the feature \
         `browser-vello` of ferroui-platform-integration"
    );
}

/// Availability helper for [`BrowserRenderer`] based on the compiled
/// `ferroui-platform-integration` browser backend features.
pub trait BrowserRendererExt {
    /// Whether this render backend is compiled into the current browser build.
    fn is_available(self) -> bool;
}

impl BrowserRendererExt for BrowserRenderer {
    fn is_available(self) -> bool {
        match self {
            BrowserRenderer::Skia => cfg!(feature = "browser-skia"),
            BrowserRenderer::Vello => cfg!(feature = "browser-vello"),
            BrowserRenderer::ProGpu => cfg!(feature = "browser-progpu"),
        }
    }
}

/// The default render backend compiled into the current browser build.
pub fn default_browser_renderer() -> BrowserRenderer {
    if cfg!(feature = "browser-progpu") {
        BrowserRenderer::ProGpu
    } else if cfg!(feature = "browser-vello") {
        BrowserRenderer::Vello
    } else if cfg!(feature = "browser-skia") {
        BrowserRenderer::Skia
    } else {
        BrowserRenderer::ProGpu
    }
}

/// Default [`BrowserPlatformOptions`] for the compiled browser render backend.
pub fn default_browser_platform_options() -> BrowserPlatformOptions {
    let renderer = default_browser_renderer();
    let mut opts = BrowserPlatformOptions::default();
    opts.renderer = renderer;
    if renderer == BrowserRenderer::ProGpu {
        opts.rendering_mode = vec![BrowserRenderingMode::WebGPU];
    }
    opts
}

fn default_compiled_browser_renderer() -> BrowserRenderer {
    default_browser_renderer()
}

fn use_browser_windowing(builder: &AppBuilder) -> AppBuilder {
    builder
        .use_runtime_platform_subsystem(|| BrowserRuntimePlatformServices::register(None), "Browser")
        .use_windowing_subsystem(register_browser_platform, "")
}

/// Prepares the browser backend for an application that is set up by its host.
pub fn pre_setup_browser(builder: &AppBuilder, options: Option<BrowserPlatformOptions>) -> AppBuilder {
    let options = match options {
        Some(options) => Rc::new(options),
        None => FerroLocator::current()
            .get_service::<BrowserPlatformOptions>()
            .unwrap_or_else(|| Rc::new(default_browser_platform_options())),
    };

    let renderer = options.renderer;
    let fail_if_major_performance_caveat = options.fail_if_major_performance_caveat;
    FerroLocator::current_mutable().bind_to_self(options);

    ensure_browser_integration_hooks();
    BrowserWindowingPlatform::set_global_this(dom_helper::get_global_this());
    set_fail_if_major_performance_caveat(fail_if_major_performance_caveat);

    let builder = if builder.windowing_subsystem_initializer().is_none() {
        use_browser_windowing(builder)
    } else {
        builder.clone()
    };

    match renderer {
        BrowserRenderer::ProGpu => use_progpu_renderer(&builder),
        BrowserRenderer::Vello => use_vello_renderer(&builder),
        BrowserRenderer::Skia => use_skia_renderer(&builder),
    }
}

fn options_for_classic_desktop(main_div_id: &str, options: Option<BrowserPlatformOptions>) -> BrowserPlatformOptions {
    let mut opts = options.unwrap_or_else(default_browser_platform_options);
    if opts.main_window_element_id.is_none() {
        opts.main_window_element_id = Some(main_div_id.to_string());
    }
    opts
}

impl BrowserAppBuilder for AppBuilder {
    fn start_browser_app(&self, main_div_id: &str, options: Option<BrowserPlatformOptions>) {
        let builder = pre_setup_browser(self, options);

        let lifetime = BrowserSingleViewLifetime::new();
        builder.after_application_setup({
            let lifetime = lifetime.clone();
            let main_div_id = main_div_id.to_string();
            move |_| {
                lifetime.set_view(Some(FerroView::new(&main_div_id)));
            }
        });

        let lifetime: Rc<dyn IApplicationLifetime> = lifetime;
        builder.setup_with_lifetime(lifetime);
    }

    fn start_browser_app_with_classic_desktop_lifetime(
        &self,
        main_div_id: &str,
        args: &[String],
        options: Option<BrowserPlatformOptions>,
    ) -> i32 {
        let builder = pre_setup_browser(self, Some(options_for_classic_desktop(main_div_id, options)));
        builder.start_with_classic_desktop_lifetime(args)
    }

    fn start_browser_app_with_classic_desktop_lifetime_and_shutdown_mode(
        &self,
        main_div_id: &str,
        args: &[String],
        shutdown_mode: ShutdownMode,
        options: Option<BrowserPlatformOptions>,
    ) -> i32 {
        let builder = pre_setup_browser(self, Some(options_for_classic_desktop(main_div_id, options)));
        builder.start_with_classic_desktop_lifetime_and_shutdown_mode(args, shutdown_mode)
    }

    fn setup_browser_app_with_classic_desktop_lifetime(
        &self,
        main_div_id: &str,
        args: &[String],
        options: Option<BrowserPlatformOptions>,
    ) -> Rc<ClassicDesktopStyleApplicationLifetime> {
        let builder = pre_setup_browser(self, Some(options_for_classic_desktop(main_div_id, options)));
        let lifetime = ClassicDesktopStyleApplicationLifetime::new();
        lifetime.set_args(Some(args.to_vec()));
        let lifetime_trait: Rc<dyn IApplicationLifetime> = lifetime.clone();
        builder.setup_with_lifetime(lifetime_trait);
        lifetime
    }

    fn setup_browser_app(&self, options: Option<BrowserPlatformOptions>) {
        let builder = pre_setup_browser(self, options);

        let lifetime: Rc<dyn IApplicationLifetime> = BrowserSingleViewLifetime::new();
        builder.setup_with_lifetime(lifetime);
    }

    fn use_browser(&self) -> AppBuilder {
        let builder = use_browser_windowing(self);
        match default_compiled_browser_renderer() {
            BrowserRenderer::ProGpu if cfg!(feature = "browser-progpu") => use_progpu_renderer(&builder),
            BrowserRenderer::Vello if cfg!(feature = "browser-vello") => use_vello_renderer(&builder),
            BrowserRenderer::Skia if cfg!(feature = "browser-skia") => use_skia_renderer(&builder),
            _ => builder,
        }
    }

    fn use_platform_app_notifications(&self) -> AppBuilder {
        self.after_platform_services_setup(|_| BrowserAppNotificationManager::register())
    }

    fn use_platform_badge_notifications(&self) -> AppBuilder {
        self.after_platform_services_setup(|_| BrowserBadgeNotificationManager::register())
    }

    fn with_accessibility_settings(&self) -> AppBuilder {
        self.after_platform_services_setup(|_| register_accessibility_settings())
    }

    fn with_text_scaling(&self) -> AppBuilder {
        self.with_accessibility_settings().with_controls_text_scaling()
    }
}
