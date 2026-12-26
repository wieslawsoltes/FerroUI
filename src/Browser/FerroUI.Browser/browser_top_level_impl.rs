use crate::browser_app_builder::BrowserPlatformOptions;
#[cfg(feature = "autofill")]
use crate::browser_autofill::BrowserAutofill;
#[cfg(feature = "passkeys")]
use crate::browser_credential_impl::BrowserCredentialImpl;
use crate::browser_element_bridge::BrowserElementBridge;
use crate::browser_input_handler::{BrowserInputHandler, IInputTopLevel};
use crate::browser_insets_manager::BrowserInsetsManager;
use crate::browser_native_control_host::BrowserNativeControlHost;
#[cfg(feature = "haptics")]
use crate::browser_platform_feedback::BrowserPlatformFeedback;
#[cfg(feature = "share")]
use crate::browser_share::BrowserShare;
#[cfg(feature = "system-pickers")]
use crate::browser_platform_picker::BrowserPlatformPicker;
use crate::clipboard_impl::ClipboardImpl;
use crate::cursor::CssCursor;
#[cfg(target_arch = "wasm32")]
use crate::interop::dom_helper;
use crate::interop::{input_helper, window_helper, JsObject};
use crate::js_object_control_handle::JsObjectControlHandle;
use crate::rendering::{RenderTargetBrowserSurface, RenderWorker};
use crate::storage::BrowserLauncher;
use crate::storage::BrowserStorageProvider;
#[cfg(target_arch = "wasm32")]
use crate::windowing_platform::BrowserWindowingPlatform;
use ferroui_base::input::platform::{Clipboard, IClipboard};
use ferroui_base::input::raw::IRawInputEventArgs;
use ferroui_base::input::text_input::ITextInputMethodImpl;
use ferroui_base::input::IInputRoot;
use ferroui_base::media::MediaContext;
use ferroui_base::platform::storage::{ILauncher, IStorageProvider};
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{ICursorImpl, IOptionalFeatureProvider, ISystemNavigationManagerImpl};
use ferroui_base::reactive::IDisposable;
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::{FerroLocator, LocatorExtensions, Matrix, PixelPoint, Point, Rect, Size};
use ferroui_controls::platform::{
    IInputPane, IInsetsManager, INativeControlHostImpl, IPlatformHandle, IPopupImpl, IScreenImpl, ITopLevelImpl,
    PlatformThemeVariant,
};
use ferroui_controls::{AcrylicPlatformCompensationLevels, WindowResizeReason, WindowTransparencyLevel};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex, PoisonError};

ferroui_base::ferro_thread_local! {
    static LAST_TOP_LEVEL_ID: Cell<i32> = const { Cell::new(0) };
    static TOP_LEVELS: RefCell<HashMap<i32, Weak<BrowserTopLevelImpl>>> = RefCell::new(HashMap::new());
    static GLOBAL_EVENTS_INITIALIZED: Cell<bool> = const { Cell::new(false) };
}

type Callback<T> = RefCell<Option<Rc<T>>>;

/// The top-level of a view or browser window: a canvas inside an element of the
/// main page or a child browser popup window.
pub struct BrowserTopLevelImpl {
    weak_self: Weak<BrowserTopLevelImpl>,
    container: RefCell<Option<JsObject>>,
    native_control_host: RefCell<Option<Rc<dyn INativeControlHostImpl>>>,
    overlay_surface_provider: RefCell<Option<Rc<crate::browser_overlay_surface_provider::BrowserOverlaySurfaceProvider>>>,
    input_handler: RefCell<Option<Rc<BrowserInputHandler>>>,
    pending_input_root: RefCell<Option<Rc<dyn IInputRoot>>>,
    pending_client_size: Cell<Option<Size>>,
    insets_manager: Rc<BrowserInsetsManager>,
    clipboard: Rc<Clipboard>,
    storage_provider: Rc<dyn IStorageProvider>,
    current_cursor: RefCell<String>,
    surface: RefCell<Option<Rc<RenderTargetBrowserSurface>>>,
    /// The surfaces as the thread that renders reads them; see `publish_render_surfaces`.
    render_surfaces: Arc<Mutex<Vec<Arc<dyn IPlatformRenderSurface>>>>,
    top_level_id: i32,
    compositor: Rc<Compositor>,
    handle: RefCell<Option<Rc<dyn IPlatformHandle>>>,
    acrylic_compensation_levels: AcrylicPlatformCompensationLevels,
    /// The element bridge of the view, created when a feature first asks for it.
    element_bridge: RefCell<Option<Rc<BrowserElementBridge>>>,
    /// The autofill of the view, created when a text box that takes part first gets the focus;
    /// the `autofill` feature.
    #[cfg(feature = "autofill")]
    autofill: std::cell::OnceCell<Rc<BrowserAutofill>>,
    /// The passkeys of the view (#1821), created when `CredentialManager` first asks; the
    /// `passkeys` feature.
    #[cfg(feature = "passkeys")]
    credentials: std::cell::OnceCell<Rc<BrowserCredentialImpl>>,
    /// The pickers of the view, created when a control first asks for one; the `system-pickers`
    /// feature.
    #[cfg(feature = "system-pickers")]
    platform_picker: std::cell::OnceCell<Rc<BrowserPlatformPicker>>,

    input: Callback<dyn Fn(Rc<dyn IRawInputEventArgs>)>,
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
        // Once, before the first top-level: the events and the handlers of the page that are not
        // bound to a view.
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

    /// Creates the top-level of `container`.
    ///
    /// `native_control_host` is the element native controls are placed in
    /// and `input_element` the hidden input element of the view.
    pub fn new(container: JsObject, native_control_host: JsObject, input_element: JsObject) -> Rc<Self> {
        Self::ensure_global_events_initialized();
        let top_level_id = Self::next_top_level_id();

        let this = Rc::new_cyclic(|this: &Weak<Self>| {
            TOP_LEVELS.with(|top_levels| top_levels.borrow_mut().insert(top_level_id, this.clone()));

            // The input handler reaches its top-level through a weak reference: the top-level
            // owns the handler.
            let input_top_level: Weak<dyn IInputTopLevel> = this.clone();
            let input_handler =
                BrowserInputHandler::new(input_top_level, container.clone(), input_element, top_level_id);

            let opts = FerroLocator::current().get_service::<BrowserPlatformOptions>().unwrap_or_default();
            let surface = RenderTargetBrowserSurface::create(
                &container,
                &opts.renderer.rendering_modes(&opts.rendering_mode),
                top_level_id,
            );
            let compositor = surface.compositor();

            Self {
                weak_self: this.clone(),
                handle: RefCell::new(Some(Rc::new(JsObjectControlHandle::new(container.clone())))),
                container: RefCell::new(Some(container)),
                native_control_host: RefCell::new(Some(BrowserNativeControlHost::new(native_control_host))),
                overlay_surface_provider: RefCell::new(None),
                input_handler: RefCell::new(Some(input_handler)),
                pending_input_root: RefCell::new(None),
                pending_client_size: Cell::new(None),
                insets_manager: Rc::new(BrowserInsetsManager::new()),
                clipboard: Clipboard::new(Rc::new(ClipboardImpl::new())),
                storage_provider: Rc::new(BrowserStorageProvider::new()),
                current_cursor: RefCell::new(CssCursor::DEFAULT.to_string()),
                surface: RefCell::new(Some(surface)),
                render_surfaces: Arc::new(Mutex::new(Vec::new())),
                top_level_id,
                compositor,
                acrylic_compensation_levels: AcrylicPlatformCompensationLevels::new(1.0, 1.0, 1.0),
                element_bridge: RefCell::new(None),
                #[cfg(feature = "autofill")]
                autofill: std::cell::OnceCell::new(),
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

    /// Creates a top-level with a live compositor whose DOM host and canvas will
    /// be attached later via [`attach_host`](Self::attach_host). Used by
    /// [`BrowserWindowImpl`](crate::BrowserWindowImpl) so `Window::new()` does
    /// not call `window.open()` until `Window::show()` runs inside a user gesture.
    pub(crate) fn new_deferred(initial_size: Size) -> Rc<Self> {
        Self::ensure_global_events_initialized();
        let top_level_id = Self::next_top_level_id();

        let this = Rc::new_cyclic(|this: &Weak<Self>| {
            TOP_LEVELS.with(|top_levels| top_levels.borrow_mut().insert(top_level_id, this.clone()));

            let surface = RenderTargetBrowserSurface::new_deferred();
            let compositor = surface.compositor();

            Self {
                weak_self: this.clone(),
                handle: RefCell::new(None),
                container: RefCell::new(None),
                native_control_host: RefCell::new(None),
                overlay_surface_provider: RefCell::new(None),
                input_handler: RefCell::new(None),
                pending_input_root: RefCell::new(None),
                pending_client_size: Cell::new(Some(initial_size)),
                insets_manager: Rc::new(BrowserInsetsManager::new()),
                clipboard: Clipboard::new(Rc::new(ClipboardImpl::new())),
                storage_provider: Rc::new(BrowserStorageProvider::new()),
                current_cursor: RefCell::new(CssCursor::DEFAULT.to_string()),
                surface: RefCell::new(Some(surface)),
                render_surfaces: Arc::new(Mutex::new(Vec::new())),
                top_level_id,
                compositor,
                acrylic_compensation_levels: AcrylicPlatformCompensationLevels::new(1.0, 1.0, 1.0),
                element_bridge: RefCell::new(None),
                #[cfg(feature = "autofill")]
                autofill: std::cell::OnceCell::new(),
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

    /// Attaches a real DOM host (main page container, popup window host, or
    /// in-page overlay container) to a deferred or previously detached top-level.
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
        let pending_input_root = self.pending_input_root.borrow().clone();
        if let Some(input_root) = pending_input_root {
            input_handler.set_input_root(input_root);
        }

        *self.container.borrow_mut() = Some(container.clone());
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
    /// render target while keeping the compositor alive for re-attachment.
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
        self.publish_render_surfaces();
    }

    pub(crate) fn set_client_size_hint(&self, size: Size) {
        if self.container.borrow().is_none() {
            self.pending_client_size.set(Some(size));
        }
    }

    pub(crate) fn container(&self) -> Option<JsObject> {
        self.container.borrow().clone()
    }

    fn on_scaling_changed(&self) {
        if let Some(surface) = self.surface() {
            let scaling_changed = self.scaling_changed.borrow().clone();
            if let Some(scaling_changed) = scaling_changed {
                scaling_changed(surface.scaling());
            }
        }
    }

    /// Writes the surfaces the top-level has now to the cell the renderer reads.
    ///
    /// The reference reads `Surfaces` of the top-level whenever the renderer creates its render
    /// target, and the list changes: it is empty once the top-level is disposed. (Until the
    /// render target of the canvas exists the list has the surface, which is not ready; the
    /// reference has an empty list then.) The renderer cannot reach the top-level here
    /// (its function may be called by another thread), so the top-level publishes the list when
    /// it can have changed: when the renderer asks for the function, when the canvas changes
    /// its size, and when the top-level is disposed.
    fn publish_render_surfaces(&self) {
        let surfaces = ITopLevelImpl::surfaces(self);
        *self.render_surfaces.lock().unwrap_or_else(PoisonError::into_inner) = surfaces;
    }

    /// Called from the resize observer of the view, which the browser runs after its layout and
    /// before it paints the frame.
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
                MediaContext::instance().commit_and_request_frame(&surface.compositor());
            } else {
                let paint = self.paint.borrow().clone();
                if let Some(paint) = paint {
                    paint(Rect::new(0.0, 0.0, client_size.width, client_size.height));
                }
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

    /// The input handler of the top-level: what turns the events of the
    /// page into raw input events.
    ///
    /// # Panics
    /// Panics if called on a deferred top-level before a host is attached.
    pub fn input_handler(&self) -> Rc<BrowserInputHandler> {
        self.try_input_handler().expect("BrowserTopLevelImpl has no attached input handler")
    }

    /// The input root the top-level delivers input to.
    pub fn input_root(&self) -> Option<Rc<dyn IInputRoot>> {
        self.try_input_handler()
            .and_then(|handler| handler.input_root())
            .or_else(|| self.pending_input_root.borrow().clone())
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

    /// The autofill of the view if a text box has asked for it (`browser_autofill.rs`).
    #[cfg(feature = "autofill")]
    pub(crate) fn created_autofill(&self) -> Option<Rc<BrowserAutofill>> {
        self.autofill.get().cloned()
    }

    /// The keyboard focus of the page left the element of the top-level.
    // Differs from the original, where the lost-focus notification is never raised.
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

impl IInputTopLevel for BrowserTopLevelImpl {
    fn dispatch_input(&self, args: Rc<dyn IRawInputEventArgs>) {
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

        // A conditional passkey request ends with the view, before the forms whose fields it
        // lists passkeys for.
        #[cfg(feature = "passkeys")]
        if let Some(credentials) = self.credentials.get() {
            credentials.dispose();
        }

        // The forms of the autofill go with the view, before the elements of the bridge they use.
        #[cfg(feature = "autofill")]
        if let Some(autofill) = self.autofill.get() {
            autofill.dispose();
        }

        // The open picker closes with the view, before the elements of the bridge.
        #[cfg(feature = "system-pickers")]
        if let Some(picker) = self.platform_picker.get() {
            use ferroui_base::platform::IPlatformPickerImpl as _;
            picker.dismiss();
        }

        // The elements of the bridge go with the view; their requests end as released.
        let bridge = self.element_bridge.borrow_mut().take();
        if let Some(bridge) = bridge {
            bridge.dispose();
        }

        // Differs from the original, which leaves the listeners of the element in place: a
        // disposed top-level no longer receives the input of the page.
        let handler = self.input_handler.borrow_mut().take();
        if let Some(handler) = handler {
            handler.dispose();
        }
        *self.native_control_host.borrow_mut() = None;
        *self.handle.borrow_mut() = None;
        *self.container.borrow_mut() = None;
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

        if feature_type == TypeId::of::<dyn ferroui_base::rendering::composition::INativeOverlaySurfaceProvider>() {
            let provider: Rc<dyn ferroui_base::rendering::composition::INativeOverlaySurfaceProvider> = self
                .overlay_surface_provider
                .borrow_mut()
                .get_or_insert_with(|| {
                    crate::browser_overlay_surface_provider::BrowserOverlaySurfaceProvider::new(
                        crate::browser_overlay_surface_provider::BrowserOverlayGraphicsMode::WebGpuSharedDevice,
                    )
                })
                .clone();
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

        // The browser's print dialog (#1892), created when the print provider of the top level
        // is first asked for. Only with the feature `printing`.
        #[cfg(feature = "printing")]
        if feature_type == TypeId::of::<dyn ferroui_printing::IPrintProvider>() {
            let graphics = self.compositor.platform_graphics();
            let provider: Rc<dyn ferroui_printing::IPrintProvider> =
                Rc::new(crate::printing::BrowserPrintProvider::new(graphics));
            return Some(Rc::new(provider));
        }

        // Passkeys through navigator.credentials (#1821), created on use; one per view, which
        // holds its conditional request. With the `passkeys` feature only: this arm names the
        // passkeys, so an application built without the feature links none of it.
        #[cfg(feature = "passkeys")]
        if feature_type == TypeId::of::<dyn ferroui_base::platform::ICredentialImpl>() {
            let credentials: Rc<dyn ferroui_base::platform::ICredentialImpl> =
                self.credentials.get_or_init(|| Rc::new(BrowserCredentialImpl::new(self.top_level_id))).clone();
            return Some(Rc::new(credentials));
        }

        // Not in the original: the autofill of the browser (#1820), asked for when a text box that
        // takes part first gets the focus, and made then; with the `autofill` feature only: this
        // arm names the autofill, so an application built without the feature links none of it.
        #[cfg(feature = "autofill")]
        if feature_type == TypeId::of::<dyn ferroui_base::platform::IAutofillImpl>() {
            self.surface()?;
            let container = self.container()?;
            let autofill: Rc<dyn ferroui_base::platform::IAutofillImpl> = self
                .autofill
                .get_or_init(|| {
                    let autofill = BrowserAutofill::new(container, self.top_level_id);
                    // A conditional passkey request may wait already (#1821, the `passkeys`
                    // feature).
                    #[cfg(feature = "passkeys")]
                    autofill.set_conditional_mediation(
                        self.credentials.get().is_some_and(|credentials| credentials.is_conditional_request_waiting()),
                    );
                    autofill
                })
                .clone();
            return Some(Rc::new(autofill));
        }

        // Not in the original: the haptic feedback of the browser (#1838), made when a control
        // plays one; it keeps nothing. With the `haptics` feature only: this arm names it, so an
        // application built without the feature links none of it.
        #[cfg(feature = "haptics")]
        if feature_type == TypeId::of::<dyn ferroui_controls::platform::IPlatformFeedback>() {
            let feedback: Rc<dyn ferroui_controls::platform::IPlatformFeedback> =
                Rc::new(BrowserPlatformFeedback::new());
            return Some(Rc::new(feedback));
        }

        // Not in the original: the share UI of the browser, `navigator.share` (#1848), made when
        // the application shares; it keeps nothing. With the `share` feature only: this arm names
        // the share, so an application built without the feature links none of it.
        #[cfg(feature = "share")]
        if feature_type == TypeId::of::<dyn ferroui_base::platform::IShareImpl>() {
            let share: Rc<dyn ferroui_base::platform::IShareImpl> = Rc::new(BrowserShare::new(self.top_level_id));
            return Some(Rc::new(share));
        }

        // Not in the original: the pickers of the input elements and of `<select>` (#1855), made
        // when a control first asks for one. With the `system-pickers` feature only: this arm
        // names the pickers, so an application built without the feature links none of them.
        #[cfg(feature = "system-pickers")]
        if feature_type == TypeId::of::<dyn ferroui_base::platform::IPlatformPickerImpl>() {
            self.surface()?;
            let picker: Rc<dyn ferroui_base::platform::IPlatformPickerImpl> =
                self.platform_picker.get_or_init(|| BrowserPlatformPicker::new(self.top_level_id)).clone();
            return Some(Rc::new(picker));
        }

        None
    }
}

impl ITopLevelImpl for BrowserTopLevelImpl {
    /// Browser screen and window geometry APIs (`screen.availWidth`, `window.screenX/Y`,
    /// `moveTo`, `resizeTo`, `MouseEvent.screenX/Y`) operate in CSS logical pixels (1.0 per DIP),
    /// matching macOS (`FerroUI.Native`). Backing render targets still render at `render_scaling()`
    /// (`devicePixelRatio`).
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

    fn compositor(&self) -> Option<Rc<Compositor>> {
        Some(self.compositor.clone())
    }

    fn input(&self) -> Option<Rc<dyn Fn(Rc<dyn IRawInputEventArgs>)>> {
        self.input.borrow().clone()
    }

    fn set_input(&self, value: Option<Rc<dyn Fn(Rc<dyn IRawInputEventArgs>)>>) {
        *self.input.borrow_mut() = value;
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

    fn set_input_root(&self, input_root: Rc<dyn IInputRoot>) {
        *self.pending_input_root.borrow_mut() = Some(input_root.clone());
        if let Some(handler) = self.try_input_handler() {
            handler.set_input_root(input_root);
        }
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
