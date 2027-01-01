use crate::browser_element_bridge::BrowserElementBridge;
use crate::browser_input_handler::{BrowserInputHandler, IInputTopLevel};
use crate::browser_insets_manager::BrowserInsetsManager;
use crate::browser_native_control_host::BrowserNativeControlHost;
use crate::browser_options::BrowserPlatformOptions;
#[cfg(feature = "passkeys")]
use crate::browser_credential_impl::BrowserCredentialImpl;
#[cfg(feature = "haptics")]
use crate::browser_platform_feedback::BrowserPlatformFeedback;
#[cfg(feature = "system-pickers")]
use crate::browser_platform_picker::BrowserPlatformPicker;
#[cfg(feature = "share")]
use crate::browser_share::BrowserShare;
use crate::clipboard_impl::ClipboardImpl;
use crate::cursor::CssCursor;
#[cfg(target_arch = "wasm32")]
use crate::interop::dom_helper;
use crate::interop::{input_helper, window_helper, JsObject};
use crate::js_object_control_handle::JsObjectControlHandle;
use crate::rendering::{RenderTargetBrowserSurface, RenderWorker};
use crate::storage::{BrowserLauncher, BrowserStorageProvider};
#[cfg(target_arch = "wasm32")]
use crate::windowing_platform::BrowserWindowingPlatform;
use ferroui_accessibility_contracts::IAccessibilityNode;
use ferroui_geometry::{Matrix, PixelPoint, Point, Rect, Size};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_platform_core::platform::{IOptionalFeatureProvider, IPlatformHandle};
use ferroui_platform_core::IDisposable;
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_windowing_contracts::input::platform::{Clipboard, IClipboard};
use ferroui_windowing_contracts::input::text_input::ITextInputMethodImpl;
use ferroui_windowing_contracts::input::{PlatformRawInputEvent, WindowId};
use ferroui_windowing_contracts::storage::{ILauncher, IStorageProvider};
use ferroui_windowing_contracts::platform::{
    AcrylicPlatformCompensationLevels, ICursorImpl, IInputPane, IInsetsManager, INativeControlHostImpl, IPopupImpl,
    IScreenImpl, ISystemNavigationManagerImpl, ITopLevelImpl, PlatformThemeVariant, WindowResizeReason,
    WindowTransparencyLevel,
};
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle, WebCanvasWindowHandle,
    WindowHandle,
};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex, PoisonError};

/// Extra feature provider hook registered by `ferroui-platform-integration` so
/// FerroUI-coupled features (`Compositor`, `IPrintProvider`, `IAutofillImpl`) can be
/// served from [`BrowserTopLevelImpl::try_get_feature`] without coupling `ferroui-browser`
/// to `ferroui-base`, `ferroui-controls`, or `ferroui-printing`.
pub type BrowserExtraFeatureProvider = Rc<dyn Fn(&BrowserTopLevelImpl, TypeId) -> Option<Rc<dyn Any>>>;

/// Dispose callback registered by `ferroui-platform-integration` to tear down per-view
/// UI-layer state (such as `BrowserAutofill`) when a [`BrowserTopLevelImpl`] is disposed.
pub type BrowserTopLevelDisposeHook = Rc<dyn Fn(i32)>;

/// Listener notified when conditional passkey mediation waiting state changes on a view.
pub type ConditionalMediationListener = Rc<dyn Fn(i32, bool)>;

/// Accessibility root factory signature matching [`ITopLevelImpl::accessibility_root`].
pub type BrowserAccessibilityRootFactory = Rc<dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>>;

ferroui_platform_core::ferro_thread_local! {
    static LAST_TOP_LEVEL_ID: Cell<i32> = const { Cell::new(0) };
    static TOP_LEVELS: RefCell<HashMap<i32, Weak<BrowserTopLevelImpl>>> = RefCell::new(HashMap::new());
    static GLOBAL_EVENTS_INITIALIZED: Cell<bool> = const { Cell::new(false) };
    static EXTRA_FEATURE_PROVIDERS: RefCell<Vec<BrowserExtraFeatureProvider>> = const { RefCell::new(Vec::new()) };
    static DISPOSE_HOOKS: RefCell<Vec<BrowserTopLevelDisposeHook>> = const { RefCell::new(Vec::new()) };
    static CONDITIONAL_MEDIATION_LISTENERS: RefCell<Vec<ConditionalMediationListener>> = const { RefCell::new(Vec::new()) };
}

/// Registers an extra feature provider queried by [`BrowserTopLevelImpl::try_get_feature`].
pub fn register_browser_extra_feature_provider(provider: BrowserExtraFeatureProvider) {
    EXTRA_FEATURE_PROVIDERS.with(|list| list.borrow_mut().push(provider));
}

/// Registers a callback invoked with `top_level_id` when a [`BrowserTopLevelImpl`] is disposed.
pub fn register_browser_top_level_dispose_hook(hook: BrowserTopLevelDisposeHook) {
    DISPOSE_HOOKS.with(|list| list.borrow_mut().push(hook));
}

/// Registers a callback invoked when conditional passkey mediation begins or ends for a view.
pub fn register_conditional_mediation_listener(listener: ConditionalMediationListener) {
    CONDITIONAL_MEDIATION_LISTENERS.with(|list| list.borrow_mut().push(listener));
}

#[allow(dead_code)]
pub(crate) fn notify_conditional_mediation_changed(top_level_id: i32, waiting: bool) {
    let listeners = CONDITIONAL_MEDIATION_LISTENERS.with(|list| list.borrow().clone());
    for listener in listeners {
        listener(top_level_id, waiting);
    }
}

type Callback<T> = RefCell<Option<Rc<T>>>;

/// The top-level of a view or browser window: a canvas inside an element of the
/// main page or a child browser popup window.
pub struct BrowserTopLevelImpl {
    window_id: WindowId,
    weak_self: Weak<BrowserTopLevelImpl>,
    container: RefCell<Option<JsObject>>,
    /// Heap-pinned copy of the active container `JsObject` for `raw-window-handle` 0.6.
    container_rwh: RefCell<Option<Box<JsObject>>>,
    /// Stable pointer into `container_rwh`, or null while detached/disposed.
    container_rwh_ptr: Cell<*mut c_void>,
    native_control_host: RefCell<Option<Rc<dyn INativeControlHostImpl>>>,
    overlay_surface_provider: RefCell<Option<Rc<crate::browser_overlay_surface_provider::BrowserOverlaySurfaceProvider>>>,
    input_handler: RefCell<Option<Rc<BrowserInputHandler>>>,
    pending_client_size: Cell<Option<Size>>,
    insets_manager: Rc<BrowserInsetsManager>,
    clipboard: Rc<Clipboard>,
    storage_provider: Rc<dyn IStorageProvider>,
    current_cursor: RefCell<String>,
    surface: RefCell<Option<Rc<RenderTargetBrowserSurface>>>,
    /// The surfaces as the thread that renders reads them; see `publish_render_surfaces`.
    render_surfaces: Arc<Mutex<Vec<Arc<dyn IPlatformRenderSurface>>>>,
    top_level_id: i32,
    handle: RefCell<Option<Rc<dyn IPlatformHandle>>>,
    acrylic_compensation_levels: AcrylicPlatformCompensationLevels,
    /// The element bridge of the view, created when a feature first asks for it.
    element_bridge: RefCell<Option<Rc<BrowserElementBridge>>>,
    /// Optional accessibility root factory set via [`ITopLevelImpl::set_accessibility_root`].
    accessibility_root: RefCell<Option<BrowserAccessibilityRootFactory>>,
    /// The passkeys of the view (#1821), created when `CredentialManager` first asks; the
    /// `passkeys` feature.
    #[cfg(feature = "passkeys")]
    credentials: std::cell::OnceCell<Rc<BrowserCredentialImpl>>,
    /// The pickers of the view, created when a control first asks for one; the `system-pickers`
    /// feature.
    #[cfg(feature = "system-pickers")]
    platform_picker: std::cell::OnceCell<Rc<BrowserPlatformPicker>>,

    input: Callback<dyn Fn(Rc<PlatformRawInputEvent>)>,
    paint: Callback<dyn Fn(Rect)>,
    resized: Callback<dyn Fn(Size, WindowResizeReason)>,
    scaling_changed: Callback<dyn Fn(f64)>,
    transparency_level_changed: Callback<dyn Fn(WindowTransparencyLevel)>,
    closed: Callback<dyn Fn()>,
    lost_focus: Callback<dyn Fn()>,
}

impl BrowserTopLevelImpl {
    /// The top-level with the given id, while it is alive.
    pub fn try_get_top_level(id: i32) -> Option<Rc<BrowserTopLevelImpl>> {
        TOP_LEVELS.with(|top_levels| top_levels.borrow().get(&id).and_then(Weak::upgrade))
    }

    fn ensure_global_events_initialized() {
        #[cfg(target_arch = "wasm32")]
        if !GLOBAL_EVENTS_INITIALIZED.with(|initialized| initialized.replace(true)) {
            dom_helper::init_global_dom_events(&BrowserWindowingPlatform::global_this());
            input_helper::initialize_background_handlers(&BrowserWindowingPlatform::global_this());
        }
    }

    fn next_top_level_id() -> i32 {
        LAST_TOP_LEVEL_ID.with(|last| {
            last.set(last.get() + 1);
            last.get()
        })
    }

    fn set_rwh_container(&self, container: Option<JsObject>) {
        self.container_rwh_ptr.set(std::ptr::null_mut());
        *self.container_rwh.borrow_mut() = None;
        if let Some(js) = container {
            let mut boxed = Box::new(js);
            let ptr = (&mut *boxed as *mut JsObject).cast::<c_void>();
            *self.container_rwh.borrow_mut() = Some(boxed);
            self.container_rwh_ptr.set(ptr);
        }
    }

    /// Creates the top-level of `container`.
    ///
    /// `native_control_host` is the element native controls are placed in
    /// and `input_element` the hidden input element of the view.
    pub fn new(container: JsObject, native_control_host: JsObject, input_element: JsObject) -> Rc<Self> {
        Self::ensure_global_events_initialized();
        let top_level_id = Self::next_top_level_id();

        let this = Rc::new_cyclic(|this: &Weak<Self>| {
            TOP_LEVELS.with(|top_levels| top_levels.borrow_mut().insert(top_level_id, this.clone()));

            let input_top_level: Weak<dyn IInputTopLevel> = this.clone();
            let input_handler =
                BrowserInputHandler::new(input_top_level, container.clone(), input_element, top_level_id);

            let opts = FerroLocator::current().get_service::<BrowserPlatformOptions>().unwrap_or_default();
            let surface = RenderTargetBrowserSurface::create(
                &container,
                &opts.renderer.rendering_modes(&opts.rendering_mode),
                top_level_id,
            );

            let mut rwh_box = Box::new(container.clone());
            let rwh_ptr = (&mut *rwh_box as *mut JsObject).cast::<c_void>();

            Self {
                window_id: WindowId::next(),
                weak_self: this.clone(),
                handle: RefCell::new(Some(Rc::new(JsObjectControlHandle::new(container.clone())))),
                container: RefCell::new(Some(container)),
                container_rwh: RefCell::new(Some(rwh_box)),
                container_rwh_ptr: Cell::new(rwh_ptr),
                native_control_host: RefCell::new(Some(BrowserNativeControlHost::new(native_control_host))),
                overlay_surface_provider: RefCell::new(None),
                input_handler: RefCell::new(Some(input_handler)),
                pending_client_size: Cell::new(None),
                insets_manager: Rc::new(BrowserInsetsManager::new()),
                clipboard: Clipboard::new(Rc::new(ClipboardImpl::new())),
                storage_provider: Rc::new(BrowserStorageProvider::new()),
                current_cursor: RefCell::new(CssCursor::DEFAULT.to_string()),
                surface: RefCell::new(Some(surface)),
                render_surfaces: Arc::new(Mutex::new(Vec::new())),
                top_level_id,
                acrylic_compensation_levels: AcrylicPlatformCompensationLevels::new(1.0, 1.0, 1.0),
                element_bridge: RefCell::new(None),
                accessibility_root: RefCell::new(None),
                #[cfg(feature = "passkeys")]
                credentials: std::cell::OnceCell::new(),
                #[cfg(feature = "system-pickers")]
                platform_picker: std::cell::OnceCell::new(),
                input: RefCell::new(None),
                paint: RefCell::new(None),
                resized: RefCell::new(None),
                scaling_changed: RefCell::new(None),
                transparency_level_changed: RefCell::new(None),
                closed: RefCell::new(None),
                lost_focus: RefCell::new(None),
            }
        });

        this.wire_surface_events();
        this
    }

    /// Creates a top-level whose DOM host and canvas will be attached later via
    /// [`attach_host`](Self::attach_host). Used by [`BrowserWindowImpl`](crate::BrowserWindowImpl)
    /// so creating a window does not call `window.open()` until `show()` runs.
    pub(crate) fn new_deferred(initial_size: Size) -> Rc<Self> {
        Self::ensure_global_events_initialized();
        let top_level_id = Self::next_top_level_id();

        let this = Rc::new_cyclic(|this: &Weak<Self>| {
            TOP_LEVELS.with(|top_levels| top_levels.borrow_mut().insert(top_level_id, this.clone()));

            let surface = RenderTargetBrowserSurface::new_deferred();

            Self {
                window_id: WindowId::next(),
                weak_self: this.clone(),
                handle: RefCell::new(None),
                container: RefCell::new(None),
                container_rwh: RefCell::new(None),
                container_rwh_ptr: Cell::new(std::ptr::null_mut()),
                native_control_host: RefCell::new(None),
                overlay_surface_provider: RefCell::new(None),
                input_handler: RefCell::new(None),
                pending_client_size: Cell::new(Some(initial_size)),
                insets_manager: Rc::new(BrowserInsetsManager::new()),
                clipboard: Clipboard::new(Rc::new(ClipboardImpl::new())),
                storage_provider: Rc::new(BrowserStorageProvider::new()),
                current_cursor: RefCell::new(CssCursor::DEFAULT.to_string()),
                surface: RefCell::new(Some(surface)),
                render_surfaces: Arc::new(Mutex::new(Vec::new())),
                top_level_id,
                acrylic_compensation_levels: AcrylicPlatformCompensationLevels::new(1.0, 1.0, 1.0),
                element_bridge: RefCell::new(None),
                accessibility_root: RefCell::new(None),
                #[cfg(feature = "passkeys")]
                credentials: std::cell::OnceCell::new(),
                #[cfg(feature = "system-pickers")]
                platform_picker: std::cell::OnceCell::new(),
                input: RefCell::new(None),
                paint: RefCell::new(None),
                resized: RefCell::new(None),
                scaling_changed: RefCell::new(None),
                transparency_level_changed: RefCell::new(None),
                closed: RefCell::new(None),
                lost_focus: RefCell::new(None),
            }
        });

        this.wire_surface_events();
        this
    }

    fn wire_surface_events(self: &Rc<Self>) {
        if let Some(surface) = self.surface() {
            surface.size_changed({
                let this = Rc::downgrade(self);
                Rc::new(move || {
                    if let Some(this) = this.upgrade() {
                        this.on_size_changed();
                    }
                })
            });
            surface.scaling_changed({
                let this = Rc::downgrade(self);
                Rc::new(move || {
                    if let Some(this) = this.upgrade() {
                        this.on_scaling_changed();
                    }
                })
            });
        }
    }

    /// Attaches a real DOM host to a deferred or previously detached top-level.
    pub(crate) fn attach_host(
        &self,
        container: JsObject,
        native_control_host: JsObject,
        input_element: JsObject,
    ) {
        self.detach_host();

        let input_top_level: Weak<dyn IInputTopLevel> = self.weak_self.clone();
        let input_handler =
            BrowserInputHandler::new(input_top_level, container.clone(), input_element, self.top_level_id);

        *self.container.borrow_mut() = Some(container.clone());
        self.set_rwh_container(Some(container.clone()));
        *self.handle.borrow_mut() = Some(Rc::new(JsObjectControlHandle::new(container.clone())));
        *self.native_control_host.borrow_mut() = Some(BrowserNativeControlHost::new(native_control_host));
        *self.input_handler.borrow_mut() = Some(input_handler);

        let cursor = self.current_cursor.borrow().clone();
        if cursor != CssCursor::DEFAULT {
            input_helper::set_cursor(&container, &cursor);
        }

        if let Some(surface) = self.surface() {
            let opts = FerroLocator::current().get_service::<BrowserPlatformOptions>().unwrap_or_default();
            let modes = opts.renderer.rendering_modes(&opts.rendering_mode);
            surface.attach(&container, &modes, self.top_level_id);
            self.pending_client_size.set(None);
            self.publish_render_surfaces();
            if surface.is_valid() {
                self.on_size_changed();
            }
        }
    }

    /// Detaches the current DOM host, input handler, element bridge, and GPU
    /// render target while keeping the surface alive for re-attachment.
    pub(crate) fn detach_host(&self) {
        let bridge = self.element_bridge.borrow_mut().take();
        if let Some(bridge) = bridge {
            bridge.dispose();
        }
        let handler = self.input_handler.borrow_mut().take();
        if let Some(handler) = handler {
            handler.dispose();
        }
        if let Some(surface) = self.surface() {
            surface.detach();
        }
        *self.native_control_host.borrow_mut() = None;
        *self.handle.borrow_mut() = None;
        *self.container.borrow_mut() = None;
        self.set_rwh_container(None);
        self.publish_render_surfaces();
    }

    pub(crate) fn set_client_size_hint(&self, size: Size) {
        if self.container.borrow().is_none() {
            self.pending_client_size.set(Some(size));
        }
    }

    /// The active container DOM element of this top-level, if attached.
    pub fn container(&self) -> Option<JsObject> {
        self.container.borrow().clone()
    }

    /// Whether a conditional passkey mediation request is currently waiting on this view.
    pub fn is_conditional_passkey_waiting(&self) -> bool {
        #[cfg(feature = "passkeys")]
        {
            self.credentials.get().is_some_and(|credentials| credentials.is_conditional_request_waiting())
        }
        #[cfg(not(feature = "passkeys"))]
        {
            false
        }
    }

    fn on_scaling_changed(&self) {
        if let Some(surface) = self.surface() {
            let scaling_changed = self.scaling_changed.borrow().clone();
            if let Some(scaling_changed) = scaling_changed {
                scaling_changed(surface.scaling());
            }
        }
    }

    fn publish_render_surfaces(&self) {
        let surfaces = ITopLevelImpl::surfaces(self);
        *self.render_surfaces.lock().unwrap_or_else(PoisonError::into_inner) = surfaces;
    }

    /// Called from the resize observer of the view.
    fn on_size_changed(&self) {
        self.publish_render_surfaces();
        if let Some(surface) = self.surface() {
            let client_size = surface.client_size();
            let resized = self.resized.borrow().clone();
            if let Some(resized) = resized {
                resized(client_size, WindowResizeReason::User);
            }
            self.insets_manager.notify_safe_area_padding_changed();
            if RenderWorker::exists() {
                if let Some(compositor) = surface.surface_compositor() {
                    compositor.commit_and_request_frame();
                    return;
                }
            }
            let paint = self.paint.borrow().clone();
            if let Some(paint) = paint {
                paint(Rect::new(0.0, 0.0, client_size.width, client_size.height));
            }
        }
    }

    /// The surface the top-level renders to; `None` once disposed.
    pub fn surface(&self) -> Option<Rc<RenderTargetBrowserSurface>> {
        self.surface.borrow().clone()
    }

    /// The id the script side routes its callbacks by.
    pub fn top_level_id(&self) -> i32 {
        self.top_level_id
    }

    /// The input handler of the top-level, if attached to a DOM host.
    pub fn try_input_handler(&self) -> Option<Rc<BrowserInputHandler>> {
        self.input_handler.borrow().clone()
    }

    /// The input handler of the top-level.
    ///
    /// # Panics
    /// Panics if called on a deferred top-level before a host is attached.
    pub fn input_handler(&self) -> Rc<BrowserInputHandler> {
        self.try_input_handler().expect("BrowserTopLevelImpl has no attached input handler")
    }

    /// The element bridge of the view (`browser_element_bridge.rs`), created
    /// on first use; `None` once the top-level is disposed or while detached.
    pub fn element_bridge(&self) -> Option<Rc<BrowserElementBridge>> {
        let existing = self.element_bridge.borrow().clone();
        if let Some(bridge) = existing {
            return Some(bridge);
        }
        self.surface()?;
        let container = self.container()?;
        let bridge = BrowserElementBridge::new(container, self.top_level_id);
        *self.element_bridge.borrow_mut() = Some(bridge.clone());
        Some(bridge)
    }

    /// The element bridge of the view if a feature has created it.
    pub(crate) fn created_element_bridge(&self) -> Option<Rc<BrowserElementBridge>> {
        self.element_bridge.borrow().clone()
    }

    /// The keyboard focus of the page left the element of the top-level.
    pub(crate) fn on_lost_focus(&self) {
        let lost_focus = self.lost_focus.borrow().clone();
        if let Some(lost_focus) = lost_focus {
            if let Some(handler) = self.try_input_handler() {
                handler.text_input_method().while_focus_leaves_view(|| lost_focus());
            } else {
                lost_focus();
            }
        }
    }

    fn client_screen_origin(&self) -> (f64, f64) {
        match self.container() {
            Some(container) => window_helper::get_viewport_screen_origin_for_element(&container),
            None => (0.0, 0.0),
        }
    }
}

impl HasWindowHandle for BrowserTopLevelImpl {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let ptr = NonNull::new(self.container_rwh_ptr.get()).ok_or(HandleError::Unavailable)?;
        let handle = WebCanvasWindowHandle::new(ptr);
        // SAFETY: `container_rwh_ptr` points to the heap-allocated `JsObject` owned by
        // `self.container_rwh` and remains valid while attached during `&self`.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::WebCanvas(handle)) })
    }
}

impl HasDisplayHandle for BrowserTopLevelImpl {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::web())
    }
}

impl IInputTopLevel for BrowserTopLevelImpl {
    fn window_id(&self) -> WindowId {
        self.window_id
    }

    fn has_input_listener(&self) -> bool {
        self.input.borrow().is_some()
    }

    fn dispatch_input(&self, args: Rc<PlatformRawInputEvent>) {
        let input = self.input.borrow().clone();
        if let Some(input) = input {
            input(args);
        }
    }

    fn page_size(&self) -> Size {
        ITopLevelImpl::client_size(self)
    }
}

impl IDisposable for BrowserTopLevelImpl {
    fn dispose(&self) {
        TOP_LEVELS.with(|top_levels| top_levels.borrow_mut().remove(&self.top_level_id));

        let surface = self.surface.borrow_mut().take();
        if let Some(surface) = surface {
            surface.dispose();
        }
        // The surface is gone: the renderer is handed no surfaces from here on.
        self.publish_render_surfaces();

        // A conditional passkey request ends with the view.
        #[cfg(feature = "passkeys")]
        if let Some(credentials) = self.credentials.get() {
            credentials.dispose();
        }

        // Notify UI-layer dispose hooks (e.g. BrowserAutofill) before tearing down the element bridge.
        let hooks = DISPOSE_HOOKS.with(|list| list.borrow().clone());
        for hook in hooks {
            hook(self.top_level_id);
        }

        // The open picker closes with the view, before the elements of the bridge.
        #[cfg(feature = "system-pickers")]
        if let Some(picker) = self.platform_picker.get() {
            use ferroui_windowing_contracts::platform::IPlatformPickerImpl as _;
            picker.dismiss();
        }

        // The elements of the bridge go with the view; their requests end as released.
        let bridge = self.element_bridge.borrow_mut().take();
        if let Some(bridge) = bridge {
            bridge.dispose();
        }

        let handler = self.input_handler.borrow_mut().take();
        if let Some(handler) = handler {
            handler.dispose();
        }
        *self.native_control_host.borrow_mut() = None;
        *self.handle.borrow_mut() = None;
        *self.container.borrow_mut() = None;
        self.set_rwh_container(None);
    }
}

impl IOptionalFeatureProvider for BrowserTopLevelImpl {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn IStorageProvider>() {
            return Some(Rc::new(self.storage_provider.clone()));
        }

        if feature_type == TypeId::of::<dyn ITextInputMethodImpl>() {
            let handler = self.try_input_handler()?;
            let text_input_method: Rc<dyn ITextInputMethodImpl> = handler.text_input_method().clone();
            return Some(Rc::new(text_input_method));
        }

        if feature_type == TypeId::of::<dyn ISystemNavigationManagerImpl>() {
            let service = FerroLocator::current().get_service::<dyn ISystemNavigationManagerImpl>()?;
            return Some(Rc::new(service));
        }

        if feature_type == TypeId::of::<dyn IScreenImpl>() {
            let service = FerroLocator::current().get_service::<dyn IScreenImpl>()?;
            return Some(Rc::new(service));
        }

        if feature_type == TypeId::of::<dyn INativeControlHostImpl>() {
            let host = self.native_control_host.borrow().clone()?;
            return Some(Rc::new(host));
        }

        if feature_type == TypeId::of::<dyn ferroui_rendering_contracts::rendering::composition::INativeOverlaySurfaceProvider>() {
            let provider = self
                .overlay_surface_provider
                .borrow_mut()
                .get_or_insert_with(|| {
                    crate::browser_overlay_surface_provider::BrowserOverlaySurfaceProvider::new(
                        crate::browser_overlay_surface_provider::BrowserOverlayGraphicsMode::WebGpuSharedDevice,
                    )
                })
                .clone();
            let native_host = self.native_control_host.borrow().clone();
            provider.set_native_host(native_host.and_then(|host| {
                host.as_any().downcast_ref::<BrowserNativeControlHost>().map(|host| host.element().clone())
            }));
            let provider: Rc<dyn ferroui_rendering_contracts::rendering::composition::INativeOverlaySurfaceProvider> =
                provider;
            return Some(Rc::new(provider));
        }

        if feature_type == TypeId::of::<dyn IInsetsManager>() {
            let insets_manager: Rc<dyn IInsetsManager> = self.insets_manager.clone();
            return Some(Rc::new(insets_manager));
        }

        if feature_type == TypeId::of::<dyn IClipboard>() {
            let clipboard: Rc<dyn IClipboard> = self.clipboard.clone();
            return Some(Rc::new(clipboard));
        }

        if feature_type == TypeId::of::<dyn IInputPane>() {
            let handler = self.try_input_handler()?;
            let input_pane: Rc<dyn IInputPane> = handler.input_pane().clone();
            return Some(Rc::new(input_pane));
        }

        if feature_type == TypeId::of::<dyn ILauncher>() {
            let launcher: Rc<dyn ILauncher> = Rc::new(BrowserLauncher::new());
            return Some(Rc::new(launcher));
        }

        #[cfg(feature = "passkeys")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::ICredentialImpl>() {
            let credentials: Rc<dyn ferroui_windowing_contracts::platform::ICredentialImpl> =
                self.credentials.get_or_init(|| Rc::new(BrowserCredentialImpl::new(self.top_level_id))).clone();
            return Some(Rc::new(credentials));
        }

        #[cfg(feature = "haptics")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::IPlatformFeedback>() {
            let feedback: Rc<dyn ferroui_windowing_contracts::platform::IPlatformFeedback> =
                Rc::new(BrowserPlatformFeedback::new());
            return Some(Rc::new(feedback));
        }

        #[cfg(feature = "share")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::IShareImpl>() {
            let share: Rc<dyn ferroui_windowing_contracts::platform::IShareImpl> =
                Rc::new(BrowserShare::new(self.top_level_id));
            return Some(Rc::new(share));
        }

        #[cfg(feature = "system-pickers")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::IPlatformPickerImpl>() {
            self.surface()?;
            let picker: Rc<dyn ferroui_windowing_contracts::platform::IPlatformPickerImpl> =
                self.platform_picker.get_or_init(|| BrowserPlatformPicker::new(self.top_level_id)).clone();
            return Some(Rc::new(picker));
        }

        // Delegate UI-coupled features (`Compositor`, `IPrintProvider`, `IAutofillImpl`) to
        // providers registered by `ferroui-platform-integration`.
        let providers = EXTRA_FEATURE_PROVIDERS.with(|list| list.borrow().clone());
        for provider in providers {
            if let Some(feature) = provider(self, feature_type) {
                return Some(feature);
            }
        }

        None
    }
}

impl ITopLevelImpl for BrowserTopLevelImpl {
    fn window_id(&self) -> WindowId {
        self.window_id
    }

    fn desktop_scaling(&self) -> f64 {
        1.0
    }

    fn handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        self.handle.borrow().clone()
    }

    fn client_size(&self) -> Size {
        if self.container.borrow().is_some() {
            if let Some(surface) = self.surface() {
                if surface.is_valid() {
                    return surface.client_size();
                }
            }
        }
        self.pending_client_size.get().unwrap_or_else(|| Size::new(1.0, 1.0))
    }

    fn render_scaling(&self) -> f64 {
        self.surface().map_or(1.0, |surface| surface.scaling())
    }

    fn surfaces(&self) -> Vec<Arc<dyn IPlatformRenderSurface>> {
        self.surface().map_or_else(Vec::new, |surface| surface.get_render_surfaces())
    }

    fn render_surfaces(&self) -> Arc<dyn Fn() -> Vec<Arc<dyn IPlatformRenderSurface>> + Send + Sync> {
        self.publish_render_surfaces();
        let surfaces = self.render_surfaces.clone();
        Arc::new(move || surfaces.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }

    fn input(&self) -> Option<Rc<dyn Fn(Rc<PlatformRawInputEvent>)>> {
        self.input.borrow().clone()
    }

    fn set_input(&self, value: Option<Rc<dyn Fn(Rc<PlatformRawInputEvent>)>>) {
        *self.input.borrow_mut() = value;
    }

    fn accessibility_root(&self) -> Option<BrowserAccessibilityRootFactory> {
        self.accessibility_root.borrow().clone()
    }

    fn set_accessibility_root(&self, value: Option<BrowserAccessibilityRootFactory>) {
        *self.accessibility_root.borrow_mut() = value;
    }

    fn paint(&self) -> Option<Rc<dyn Fn(Rect)>> {
        self.paint.borrow().clone()
    }

    fn set_paint(&self, value: Option<Rc<dyn Fn(Rect)>>) {
        *self.paint.borrow_mut() = value;
    }

    fn resized(&self) -> Option<Rc<dyn Fn(Size, WindowResizeReason)>> {
        self.resized.borrow().clone()
    }

    fn set_resized(&self, value: Option<Rc<dyn Fn(Size, WindowResizeReason)>>) {
        *self.resized.borrow_mut() = value;
    }

    fn scaling_changed(&self) -> Option<Rc<dyn Fn(f64)>> {
        self.scaling_changed.borrow().clone()
    }

    fn set_scaling_changed(&self, value: Option<Rc<dyn Fn(f64)>>) {
        *self.scaling_changed.borrow_mut() = value;
    }

    fn transparency_level_changed(&self) -> Option<Rc<dyn Fn(WindowTransparencyLevel)>> {
        self.transparency_level_changed.borrow().clone()
    }

    fn set_transparency_level_changed(&self, value: Option<Rc<dyn Fn(WindowTransparencyLevel)>>) {
        *self.transparency_level_changed.borrow_mut() = value;
    }

    fn point_to_client(&self, point: PixelPoint) -> Point {
        let (ox, oy) = self.client_screen_origin();
        Point::new(point.x as f64 - ox, point.y as f64 - oy)
    }

    fn point_to_screen(&self, point: Point) -> PixelPoint {
        let (ox, oy) = self.client_screen_origin();
        PixelPoint::new((ox + point.x).round() as i32, (oy + point.y).round() as i32)
    }

    fn client_to_screen_transform(&self) -> Option<Matrix> {
        let (ox, oy) = self.client_screen_origin();
        Some(Matrix::new(1.0, 0.0, 0.0, 1.0, ox, oy))
    }

    fn set_cursor(&self, cursor: Option<Rc<dyn ICursorImpl>>) {
        let val = cursor
            .as_ref()
            .and_then(|cursor| cursor.as_any().downcast_ref::<CssCursor>())
            .and_then(|cursor| cursor.value().map(str::to_string))
            .unwrap_or_else(|| CssCursor::DEFAULT.to_string());
        if *self.current_cursor.borrow() != val {
            if let Some(container) = self.container() {
                input_helper::set_cursor(&container, &val);
            }
            *self.current_cursor.borrow_mut() = val;
        }
    }

    fn closed(&self) -> Option<Rc<dyn Fn()>> {
        self.closed.borrow().clone()
    }

    fn set_closed(&self, value: Option<Rc<dyn Fn()>>) {
        *self.closed.borrow_mut() = value;
    }

    fn lost_focus(&self) -> Option<Rc<dyn Fn()>> {
        self.lost_focus.borrow().clone()
    }

    fn set_lost_focus(&self, value: Option<Rc<dyn Fn()>>) {
        *self.lost_focus.borrow_mut() = value;
    }

    fn create_popup(&self) -> Option<Rc<dyn IPopupImpl>> {
        None
    }

    fn set_transparency_level_hint(&self, _transparency_levels: &[WindowTransparencyLevel]) {}

    fn transparency_level(&self) -> WindowTransparencyLevel {
        WindowTransparencyLevel::none()
    }

    fn acrylic_compensation_levels(&self) -> AcrylicPlatformCompensationLevels {
        self.acrylic_compensation_levels
    }

    fn set_frame_theme_variant(&self, _theme_variant: Option<PlatformThemeVariant>) {}

    fn as_any(&self) -> &dyn Any {
        self
    }
}
