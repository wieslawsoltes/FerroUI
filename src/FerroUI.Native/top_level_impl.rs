//! The top-level implementation shared by windows, popups and embeddable
//! top-levels, its native handle and the receiver of the native top-level
//! events.

#[cfg(feature = "platform-wheel-delta")]
use ferroui_windowing_contracts::input::PlatformWheelDelta;
use crate::clipboard_data_transfer::ClipboardDataTransfer;
use crate::clipboard_read_session::ClipboardReadSession;
use crate::cursor::FerroNativeCursor;
use crate::deferred_framebuffer::DeferredFramebuffer;
use crate::ferro_native_drag_source::{data_transfer_from_handle, free_data_transfer_handle};
use crate::ferro_native_text_input_method::FerroNativeTextInputMethod;
#[cfg(feature = "trackpad-scroll")]
use crate::mac_os_scroll_phase::TrackpadScroll;
#[cfg(feature = "alerts")]
use crate::mac_os_platform_dialog::MacPlatformDialogs;
#[cfg(feature = "haptics")]
use crate::mac_os_platform_feedback::MacPlatformFeedback;
#[cfg(feature = "share")]
use crate::mac_os_share::MacShare;
#[cfg(feature = "system-pickers")]
use crate::mac_os_platform_pickers::MacPlatformPickers;
#[cfg(feature = "platform-menu")]
use crate::mac_os_platform_menu::MacPlatformMenu;
#[cfg(feature = "text-menu")]
use crate::mac_os_text_menu::MacTextMenu;
use crate::frn_automation_peer::FrnAutomationPeer;
use crate::helpers::*;
use crate::interop::*;
use crate::ferro_native_gl_platform_graphics::GlPlatformSurface;
use crate::metal::MetalPlatformSurface;
use crate::native_control_host_impl::NativeControlHostImpl;
use crate::platform_behavior_inhibition::PlatformBehaviorInhibition;
use ferroui_accessibility_contracts::IAccessibilityNode;
use ferroui_geometry::{Matrix, PixelPoint, Point, Rect, Size, Vector};
use ferroui_graphics_contracts::platform::surfaces::{
    FramebufferLockProperties, IFramebufferPlatformSurface, IFramebufferRenderTarget, IPlatformRenderSurface,
    IPlatformRenderSurfaceRenderTarget,
};
use ferroui_graphics_contracts::platform::{ILockedFramebuffer, RenderTargetSceneInfo};
#[cfg(any(feature = "text-editor", feature = "platform-wheel-delta", feature = "trackpad-scroll"))]
use ferroui_microcom::{make_com_with, InterfaceEntry};
use ferroui_microcom::{ComPtr, HResult, ImplementedBy};
use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority};
use ferroui_platform_core::utilities::ThreadBound;
use ferroui_platform_core::{IDisposable, IPlatformHandle};
use ferroui_windowing_contracts::input::platform::{IClipboard, PlatformDataTransfer};
use ferroui_windowing_contracts::input::raw::{
    InputDeviceId, InputDeviceKind, PlatformRawDragEvent, PlatformRawGestureEvent, PlatformRawInputEvent,
    PlatformRawInputEventKind, PlatformRawKeyEvent, PlatformRawPointerEvent, PlatformRawTextEvent,
    PlatformRawWheelEvent, RawPointerEventType, RawPointerPoint,
};
use ferroui_windowing_contracts::input::text_input::ITextInputMethodImpl;
use ferroui_windowing_contracts::input::{
    DragDropEffects, IDataTransfer, KeyDeviceType, KnownPlatformKeyInfoFormats, PlatformKeyInfo, StandardCursorType,
    WindowDecorationsElementRole, WindowId,
};
use ferroui_windowing_contracts::platform::{
    ICursorFactory, ICursorImpl, IMacOSTopLevelPlatformHandle, INativeControlHostImpl, IPlatformBehaviorInhibition,
    IPopupImpl, IScreenImpl, ITopLevelImpl, PlatformThemeVariant,
};
use ferroui_windowing_contracts::system_backdrops::{
    DesktopAcrylicKind, MicaKind, PlatformSystemBackdrop, PlatformSystemBackdropKind, SystemBackdropSupport,
    SystemBackdropTheme,
};
use ferroui_windowing_contracts::{AcrylicPlatformCompensationLevels, WindowResizeReason, WindowTransparencyLevel};
use raw_window_handle::{
    AppKitDisplayHandle, AppKitWindowHandle, DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle,
    RawDisplayHandle, RawWindowHandle, WindowHandle,
};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::ffi::{c_void, CStr};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

type PaintWrapperFn = Rc<dyn Fn(&mut dyn FnMut())>;
type LostFocusCaptureHook = Rc<dyn Fn(&TopLevelImpl, bool)>;
type ExtraFeatureProvider = Rc<dyn Fn(&TopLevelImpl, TypeId) -> Option<Rc<dyn Any>>>;

ferroui_platform_core::ferro_thread_local! {
    static PAINT_WRAPPER: RefCell<Option<PaintWrapperFn>> = RefCell::new(None);
    static LOST_FOCUS_CAPTURE_HOOK: RefCell<Option<LostFocusCaptureHook>> = RefCell::new(None);
    static EXTRA_FEATURE_PROVIDERS: RefCell<Vec<ExtraFeatureProvider>> = RefCell::new(Vec::new());
}

/// Registers an optional wrapper invoked around [`TopLevelImpl::on_paint`]
/// (for example, FerroUI's `MediaContext::paint_with_render_pass`).
pub fn register_paint_wrapper(wrapper: Option<PaintWrapperFn>) {
    PAINT_WRAPPER.with(|slot| *slot.borrow_mut() = wrapper);
}

/// Registers an optional hook invoked when a macOS top-level loses focus
/// (`implicit_only = true`) or is disabled (`implicit_only = false`), allowing
/// higher-level UI layers to release pointer capture.
pub fn register_lost_focus_capture_hook(hook: Option<LostFocusCaptureHook>) {
    LOST_FOCUS_CAPTURE_HOOK.with(|slot| *slot.borrow_mut() = hook);
}

/// Registers an optional feature provider consulted by [`TopLevelImpl::try_get_feature`]
/// when a requested feature is not provided directly by `ferroui-native` (for example,
/// FerroUI's `Compositor` or `IPrintProvider`).
pub fn register_extra_feature_provider(provider: ExtraFeatureProvider) {
    EXTRA_FEATURE_PROVIDERS.with(|providers| providers.borrow_mut().push(provider));
}

/// The platform handle of a top-level of this backend.
///
/// A handle obtained from `ITopLevelImpl::handle` of this backend can be
/// downcast (through `as_any`) to this type, which implements
/// [`IMacOSTopLevelPlatformHandle`], [`HasWindowHandle`], and [`HasDisplayHandle`].
pub struct MacOSTopLevelHandle {
    native: ComPtr<IFrnTopLevel>,
    window_base: Option<ComPtr<IFrnWindowBase>>,
    handle: isize,
    handle_descriptor: &'static str,
}

impl MacOSTopLevelHandle {
    /// The handle of a top-level without a window; describes its `NSView`.
    pub(crate) fn from_top_level(native: ComPtr<IFrnTopLevel>) -> Rc<Self> {
        let mut this = Self { native, window_base: None, handle: 0, handle_descriptor: "NSView" };
        this.handle = this.ns_view();
        Rc::new(this)
    }

    /// The handle of a window or popup; describes its `NSWindow`.
    pub(crate) fn from_window_base(native: ComPtr<IFrnWindowBase>) -> Rc<Self> {
        let top_level = ComPtr::<IFrnTopLevel>::from_ref(&native);
        let mut this =
            Self { native: top_level, window_base: Some(native), handle: 0, handle_descriptor: "NSWindow" };
        this.handle = this.ns_window();
        Rc::new(this)
    }

    pub(crate) fn native(&self) -> &ComPtr<IFrnTopLevel> {
        &self.native
    }

    pub(crate) fn window_base(&self) -> Option<&ComPtr<IFrnWindowBase>> {
        self.window_base.as_ref()
    }
}

impl IMacOSTopLevelPlatformHandle for MacOSTopLevelHandle {
    fn ns_view(&self) -> isize {
        self.native.obtain_ns_view_handle().check() as isize
    }

    fn get_ns_view_retained(&self) -> isize {
        self.native.obtain_ns_view_handle_retained().check() as isize
    }

    fn ns_window(&self) -> isize {
        self.window_base.as_ref().map_or(0, |native| native.obtain_ns_window_handle().check() as isize)
    }

    fn get_ns_window_retained(&self) -> isize {
        self.window_base.as_ref().map_or(0, |native| native.obtain_ns_window_handle_retained().check() as isize)
    }
}

impl IPlatformHandle for MacOSTopLevelHandle {
    fn handle(&self) -> isize {
        self.handle
    }

    fn handle_descriptor(&self) -> Option<&str> {
        Some(self.handle_descriptor)
    }

    fn raw_window_handle(&self) -> Option<RawWindowHandle> {
        let ptr = NonNull::new(self.ns_view() as *mut c_void)?;
        Some(RawWindowHandle::AppKit(AppKitWindowHandle::new(ptr)))
    }

    fn raw_display_handle(&self) -> Option<RawDisplayHandle> {
        Some(RawDisplayHandle::AppKit(AppKitDisplayHandle::new()))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl HasWindowHandle for MacOSTopLevelHandle {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let ptr = NonNull::new(self.ns_view() as *mut c_void).ok_or(HandleError::Unavailable)?;
        let handle = AppKitWindowHandle::new(ptr);
        // SAFETY: `self.native` retains the native top-level and its `NSView` for `&self`.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(handle)) })
    }
}

impl HasDisplayHandle for MacOSTopLevelHandle {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        let handle = AppKitDisplayHandle::new();
        // SAFETY: `AppKitDisplayHandle` is a zero-sized marker valid on macOS.
        Ok(unsafe { DisplayHandle::borrow_raw(RawDisplayHandle::AppKit(handle)) })
    }
}

/// What the concrete top-level types (window, popup, embeddable top-level)
/// provide to the shared code: the base object and the members the
/// reference implementation overrides per type.
pub(crate) trait TopLevelParent: 'static {
    /// The shared top-level state.
    fn top_level(&self) -> &Rc<TopLevelImpl>;

    /// Releases the native top-level.
    fn dispose_top_level(&self) {
        self.top_level().dispose();
    }

    /// Lets a window handle a pointer event on its chrome; `true` swallows
    /// the event.
    fn chrome_hit_test(&self, _timestamp: u64, _position: Point, _event_type: RawPointerEventType) -> bool {
        false
    }

    /// Creates a popup that belongs to the top-level.
    fn create_popup_core(&self) -> Option<Rc<dyn IPopupImpl>>;

    fn set_frame_theme_variant_core(&self, _theme_variant: Option<PlatformThemeVariant>) {
        // no-op
    }

    fn try_get_feature_core(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        self.top_level().try_get_feature(feature_type)
    }
}

/// Explicit platform service handles injected into [`TopLevelImpl`] from
/// [`FerroNativePlatform`](crate::ferro_native_platform::FerroNativePlatform)
/// so top-levels resolve clipboard, screens, and cursors without touching `FerroLocator`.
#[derive(Clone, Default)]
pub(crate) struct TopLevelServices {
    pub(crate) clipboard: Option<Rc<dyn IClipboard>>,
    pub(crate) screens: Option<Rc<dyn IScreenImpl>>,
    pub(crate) cursor_factory: Option<Rc<dyn ICursorFactory>>,
}

/// The state and behaviour every top-level of this backend shares.
///
/// Deviation (DEVIATIONS.md, Native backend): in the reference the top-level
/// is its own software (framebuffer) render surface. Here that is
/// [`TopLevelFramebufferSurface`]: a render surface is shared with the thread
/// that renders, and the top-level is an object of the UI thread.
pub struct TopLevelImpl {
    window_id: WindowId,
    native_control_host: RefCell<Option<Rc<NativeControlHostImpl>>>,
    overlay_surface_provider: RefCell<Option<Rc<crate::overlay_surface_provider::MacOverlaySurfaceProvider>>>,
    platform_behavior_inhibition: RefCell<Option<Rc<PlatformBehaviorInhibition>>>,
    input_method: RefCell<Option<Rc<FerroNativeTextInputMethod>>>,
    /// The scroll gestures of the trackpad (#1842); the `trackpad-scroll` feature.
    #[cfg(feature = "trackpad-scroll")]
    trackpad_scroll: TrackpadScroll,
    /// The alerts of text-only dialogs as sheets (#1864), made when a dialog first asks; the
    /// `alerts` feature.
    #[cfg(feature = "alerts")]
    dialogs: RefCell<Option<Rc<MacPlatformDialogs>>>,
    /// The haptic feedback of the trackpad (#1837), made when a control first asks for it; the
    /// `haptics` feature.
    #[cfg(feature = "haptics")]
    feedback: RefCell<Option<Rc<MacPlatformFeedback>>>,
    /// The sharing service picker (#1848), made when the share UI is first asked for; the
    /// `share` feature.
    #[cfg(feature = "share")]
    share: RefCell<Option<Rc<MacShare>>>,
    /// The color and font panels as pickers (#1855), made when a control first asks for them;
    /// the `system-pickers` feature.
    #[cfg(feature = "system-pickers")]
    pickers: RefCell<Option<Rc<MacPlatformPickers>>>,
    /// The context menu of a text view (#1797), made when a text control first asks for it; the
    /// `text-menu` feature.
    #[cfg(feature = "text-menu")]
    text_menu: RefCell<Option<Rc<MacTextMenu>>>,
    /// The `NSMenu`s of `MenuFlyout` and `ContextMenu` (#1858), made when a menu first asks; the
    /// `platform-menu` feature.
    #[cfg(feature = "platform-menu")]
    platform_menu: RefCell<Option<Rc<MacPlatformMenu>>>,

    cursor_factory: Option<Rc<dyn ICursorFactory>>,
    clipboard: Option<Rc<dyn IClipboard>>,
    screens: RefCell<Option<Rc<dyn IScreenImpl>>>,

    factory: ComPtr<IFerroNativeFactory>,

    saved_logical_size: Cell<Size>,
    saved_scaling: Cell<f64>,
    transparency_level: Cell<WindowTransparencyLevel>,
    /// Whether a system backdrop is drawn behind the window (winui-materials.md).
    system_backdrop_active: Cell<bool>,

    handle: RefCell<Option<Rc<MacOSTopLevelHandle>>>,

    /// The render surfaces, in a cell the thread that renders reads too
    /// (`render_surfaces`): filled by `init`, emptied by `dispose`.
    surfaces: SharedSurfaces,
    gl_surface: RefCell<Option<Arc<GlPlatformSurface>>>,
    metal_surface: RefCell<Option<Arc<MetalPlatformSurface>>>,
    #[cfg(feature = "dawn")]
    dawn_surface: RefCell<Option<Arc<crate::dawn::MacOSDawnSurface>>>,
    framebuffer_surface: RefCell<Option<Arc<TopLevelFramebufferSurface>>>,

    input: RefCell<Option<Rc<dyn Fn(Rc<PlatformRawInputEvent>)>>>,
    chrome_hit_test: RefCell<Option<Rc<dyn Fn(Point) -> Option<WindowDecorationsElementRole>>>>,
    accessibility_root: RefCell<Option<Rc<dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>>>>,
    paint: RefCell<Option<Rc<dyn Fn(Rect)>>>,
    resized: RefCell<Option<Rc<dyn Fn(Size, WindowResizeReason)>>>,
    scaling_changed: RefCell<Option<Rc<dyn Fn(f64)>>>,
    transparency_level_changed: RefCell<Option<Rc<dyn Fn(WindowTransparencyLevel)>>>,
    closed: RefCell<Option<Rc<dyn Fn()>>>,
    lost_focus: RefCell<Option<Rc<dyn Fn()>>>,
}

impl TopLevelImpl {
    #[cfg(test)]
    pub(crate) fn new(factory: ComPtr<IFerroNativeFactory>) -> Rc<TopLevelImpl> {
        Self::with_services(factory, TopLevelServices::default())
    }

    pub(crate) fn with_services(factory: ComPtr<IFerroNativeFactory>, services: TopLevelServices) -> Rc<TopLevelImpl> {
        Rc::new(TopLevelImpl {
            window_id: WindowId::next(),
            native_control_host: RefCell::new(None),
            overlay_surface_provider: RefCell::new(None),
            platform_behavior_inhibition: RefCell::new(None),
            input_method: RefCell::new(None),
            #[cfg(feature = "trackpad-scroll")]
            trackpad_scroll: TrackpadScroll::new(),
            #[cfg(feature = "alerts")]
            dialogs: RefCell::new(None),
            #[cfg(feature = "haptics")]
            feedback: RefCell::new(None),
            #[cfg(feature = "share")]
            share: RefCell::new(None),
            #[cfg(feature = "system-pickers")]
            pickers: RefCell::new(None),
            #[cfg(feature = "text-menu")]
            text_menu: RefCell::new(None),
            #[cfg(feature = "platform-menu")]
            platform_menu: RefCell::new(None),
            cursor_factory: services.cursor_factory,
            clipboard: services.clipboard,
            screens: RefCell::new(services.screens),
            factory,
            saved_logical_size: Cell::new(Size::default()),
            saved_scaling: Cell::new(0.0),
            transparency_level: Cell::new(WindowTransparencyLevel::none()),
            system_backdrop_active: Cell::new(false),
            handle: RefCell::new(None),
            surfaces: Arc::new(Mutex::new(Vec::new())),
            gl_surface: RefCell::new(None),
            metal_surface: RefCell::new(None),
            #[cfg(feature = "dawn")]
            dawn_surface: RefCell::new(None),
            framebuffer_surface: RefCell::new(None),
            input: RefCell::new(None),
            chrome_hit_test: RefCell::new(None),
            accessibility_root: RefCell::new(None),
            paint: RefCell::new(None),
            resized: RefCell::new(None),
            scaling_changed: RefCell::new(None),
            transparency_level_changed: RefCell::new(None),
            closed: RefCell::new(None),
            lost_focus: RefCell::new(None),
        })
    }

    pub fn window_id(&self) -> WindowId {
        self.window_id
    }

    pub(crate) fn init(&self, handle: Rc<MacOSTopLevelHandle>) {
        let native = handle.native().clone();
        *self.handle.borrow_mut() = Some(handle);
        self.saved_logical_size.set(self.client_size());
        self.saved_scaling.set(native.get_scaling().check());
        *self.native_control_host.borrow_mut() = Some(NativeControlHostImpl::new(native.create_native_control_host().check()));
        *self.platform_behavior_inhibition.borrow_mut() = self
            .factory
            .create_platform_behavior_inhibition()
            .check()
            .map(|native| Rc::new(PlatformBehaviorInhibition::new(native)));

        *self.input_method.borrow_mut() = Some(FerroNativeTextInputMethod::new(&native));
        let gl_surface = GlPlatformSurface::new(native.clone());
        let metal_surface = MetalPlatformSurface::new(native.clone());
        let framebuffer_surface =
            TopLevelFramebufferSurface::new(native.clone(), self.saved_logical_size.get(), self.saved_scaling.get());
        *self.gl_surface.borrow_mut() = Some(gl_surface.clone());
        *self.metal_surface.borrow_mut() = Some(metal_surface.clone());
        *self.framebuffer_surface.borrow_mut() = Some(framebuffer_surface.clone());
        let gl_surface: Arc<dyn IPlatformRenderSurface> = gl_surface;
        let metal_surface: Arc<dyn IPlatformRenderSurface> = metal_surface;
        let framebuffer_surface: Arc<dyn IPlatformRenderSurface> = framebuffer_surface;
        #[cfg(feature = "dawn")]
        let surfaces = {
            let logical = self.saved_logical_size.get();
            let scaling = self.saved_scaling.get();
            let pixel_size = ferroui_geometry::PixelSize::new(
                ((logical.width * scaling).round() as i32).max(1),
                ((logical.height * scaling).round() as i32).max(1),
            );
            let ns_view = native.obtain_ns_view_handle().check() as *mut c_void;
            let hooks = FerroLocator::current()
                .get_service::<Arc<dyn crate::dawn::MacOSDawnSurfaceHooks>>()
                .map(|h| (*h).clone());
            let dawn_surface = crate::dawn::MacOSDawnSurface::with_hooks(
                std::ptr::null_mut(),
                ns_view,
                crate::dawn::MacOSDawnLayerConfig { size: pixel_size, scaling, ..Default::default() },
                hooks,
                None,
            );
            *self.dawn_surface.borrow_mut() = Some(dawn_surface.clone());
            let dawn_surface: Arc<dyn IPlatformRenderSurface> = dawn_surface;
            vec![gl_surface, metal_surface, dawn_surface, framebuffer_surface]
        };
        #[cfg(not(feature = "dawn"))]
        let surfaces = vec![gl_surface, metal_surface, framebuffer_surface];
        *lock_shared(&self.surfaces) = surfaces;
    }

    /// Hands the size and the scaling the top-level saved to its software
    /// surface, which is what a frame of the thread that renders reads.
    fn update_surface_metrics(&self) {
        if let Some(surface) = self.framebuffer_surface.borrow().as_ref() {
            surface.set_metrics(self.saved_logical_size.get(), self.saved_scaling.get());
        }
        #[cfg(feature = "dawn")]
        if let Some(dawn_surface) = self.dawn_surface.borrow().as_ref() {
            let logical = self.saved_logical_size.get();
            let scaling = self.saved_scaling.get();
            let pixel_size = ferroui_geometry::PixelSize::new(
                ((logical.width * scaling).round() as i32).max(1),
                ((logical.height * scaling).round() as i32).max(1),
            );
            dawn_surface.update_metrics(pixel_size, scaling);
        }
    }

    pub(crate) fn begin_dragging_session(
        &self,
        effects: FrnDragDropEffects,
        point: FrnPoint,
        source: &IFrnClipboardDataSource,
        callback: &IFrnDndResultCallback,
        source_handle: *mut c_void,
    ) {
        match self.native() {
            // SAFETY: `source_handle` is an opaque value for native code,
            // which hands it back in drag events and to the handle
            // deallocator.
            Some(native) => unsafe {
                native.begin_drag_and_drop_operation(effects, point, Some(source), Some(callback), source_handle)
            }
            .check(),
            // Nothing took the handle over.
            // SAFETY: the handle was made for this call and is not used again.
            None => unsafe { free_data_transfer_handle(source_handle) },
        }
    }

    /// The text input method of the top-level.
    pub fn input_method(&self) -> Option<Rc<FerroNativeTextInputMethod>> {
        self.input_method.borrow().clone()
    }

    pub(crate) fn set_input_method(&self, value: Option<Rc<FerroNativeTextInputMethod>>) {
        let old = self.input_method.replace(value);
        drop(old);
    }

    pub(crate) fn invoke_chrome_hit_test(&self, point: Point) -> Option<WindowDecorationsElementRole> {
        let cb = self.chrome_hit_test.borrow().clone()?;
        cb(point)
    }

    pub(crate) fn notify_capture_lost(&self, implicit_only: bool) {
        let hook = LOST_FOCUS_CAPTURE_HOOK.with(|h| h.borrow().clone());
        if let Some(hook) = hook {
            hook(self, implicit_only);
        }
    }

    fn on_drag_event(
        &self,
        type_: FrnDragEventType,
        position: FrnPoint,
        modifiers: FrnInputModifiers,
        effects: FrnDragDropEffects,
        clipboard: Option<&IFrnClipboard>,
        data_transfer_handle: *mut c_void,
    ) -> FrnDragDropEffects {
        if self.input.borrow().is_none() {
            return FrnDragDropEffects::None;
        }

        // SAFETY: a non-null handle in a drag event is the handle the drag
        // source of this backend started the operation with.
        let data_transfer = unsafe { data_transfer_from_handle(data_transfer_handle) };

        // The dragging pasteboard, read for the duration of the event.
        let clipboard_data_transfer = clipboard.map(|clipboard| {
            let change_count = clipboard.get_change_count().check();
            ClipboardDataTransfer::new(ClipboardReadSession::new(ComPtr::from_ref(clipboard), change_count))
        });
        struct DisposeOnExit(Option<Rc<PlatformDataTransfer>>);
        impl Drop for DisposeOnExit {
            fn drop(&mut self) {
                if let Some(data_transfer) = self.0.take() {
                    data_transfer.dispose();
                }
            }
        }
        let _dispose = DisposeOnExit(clipboard_data_transfer.clone());

        let data_transfer: Rc<dyn IDataTransfer> = match (data_transfer, clipboard_data_transfer) {
            (Some(data_transfer), _) => data_transfer,
            (None, Some(clipboard_data_transfer)) => clipboard_data_transfer,
            // The native side always passes the dragging pasteboard.
            (None, None) => return FrnDragDropEffects::None,
        };

        let event = Rc::new(PlatformRawInputEvent::new(
            self.window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::DragDrop,
            0,
            PlatformRawInputEventKind::Drag(PlatformRawDragEvent {
                event_type: to_raw_drag_event_type(type_),
                location: Cell::new(to_ferro_point(position)),
                data_transfer,
                effects: Cell::new(DragDropEffects::from_bits_retain(effects.0)),
                input_modifiers: to_raw_input_modifiers(modifiers),
            }),
        ));
        self.invoke_input(event.clone());
        FrnDragDropEffects(event.drag_effects().unwrap_or(DragDropEffects::NONE).bits())
    }

    pub(crate) fn factory(&self) -> &ComPtr<IFerroNativeFactory> {
        &self.factory
    }

    pub fn desktop_scaling(&self) -> f64 {
        1.0
    }

    /// The native top-level; `None` once it is disposed.
    pub fn native(&self) -> Option<ComPtr<IFrnTopLevel>> {
        self.handle.borrow().as_ref().map(|handle| handle.native().clone())
    }

    /// The native window base, when the top-level is a window or a popup
    /// and is not disposed.
    pub(crate) fn native_window_base(&self) -> Option<ComPtr<IFrnWindowBase>> {
        self.handle.borrow().as_ref().and_then(|handle| handle.window_base().cloned())
    }

    /// The platform handle with its concrete type.
    pub fn mac_os_handle(&self) -> Option<Rc<MacOSTopLevelHandle>> {
        self.handle.borrow().clone()
    }

    pub fn handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        self.mac_os_handle().map(|handle| handle as Rc<dyn IPlatformHandle>)
    }

    pub fn client_size(&self) -> Size {
        match self.native() {
            None => Size::default(),
            Some(native) => to_ferro_size(native.get_client_size().check()),
        }
    }

    pub fn render_scaling(&self) -> f64 {
        self.saved_scaling.get()
    }

    pub fn surfaces(&self) -> Vec<Arc<dyn IPlatformRenderSurface>> {
        lock_shared(&self.surfaces).clone()
    }

    /// The surfaces as the thread that renders asks for them: the function
    /// reads the cell the top-level publishes its surfaces in, and never
    /// reaches the top-level itself.
    ///
    /// Deviation (DEVIATIONS.md, Native backend): `Surfaces` of the reference
    /// keeps returning the surfaces of a disposed top-level, whose native
    /// object then fails every call. Here the surfaces are gone once the
    /// top-level is disposed: they gave their native top-level back on the
    /// UI thread, and a render target can no longer be created for them.
    pub fn render_surfaces(&self) -> Arc<dyn Fn() -> Vec<Arc<dyn IPlatformRenderSurface>> + Send + Sync> {
        let surfaces = self.surfaces.clone();
        Arc::new(move || lock_shared(&surfaces).clone())
    }

    pub fn transparency_level(&self) -> WindowTransparencyLevel {
        self.transparency_level.get()
    }

    fn set_transparency_level(&self, value: WindowTransparencyLevel) {
        if self.transparency_level.get() != value {
            self.transparency_level.set(value);
            let changed = self.transparency_level_changed.borrow().clone();
            if let Some(changed) = changed {
                changed(value);
            }
        }
    }

    pub fn acrylic_compensation_levels(&self) -> AcrylicPlatformCompensationLevels {
        AcrylicPlatformCompensationLevels::new(1.0, 0.0, 0.0)
    }

    fn invoke_input(&self, event: Rc<PlatformRawInputEvent>) {
        let input = self.input.borrow().clone();
        if let Some(input) = input {
            input(event);
        }
    }

    /// Runs the dispatcher jobs that must not be overtaken by input.
    fn run_jobs_before_input() {
        Dispatcher::ui_thread()
            .run_jobs(Some(DispatcherPriority::from_value(DispatcherPriority::INPUT.value() + 1)));
    }

    /// The accessibility root node of the top-level, if registered.
    pub fn get_accessibility_root(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        let provider = self.accessibility_root.borrow().clone()?;
        provider()
    }

    fn raw_text_input_event(&self, time_stamp: u64, text: &str, from_input_method: bool) -> bool {
        if self.input.borrow().is_none() {
            return false;
        }

        Self::run_jobs_before_input();

        let event = Rc::new(PlatformRawInputEvent::new(
            self.window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Keyboard,
            time_stamp,
            PlatformRawInputEventKind::Text(PlatformRawTextEvent {
                text: text.to_owned(),
                from_input_method,
                input_method_commit: None,
            }),
        ));

        self.invoke_input(event.clone());

        event.handled()
    }

    pub fn raw_key_event(
        &self,
        type_: FrnRawKeyEventType,
        time_stamp: u64,
        modifiers: FrnInputModifiers,
        key: FrnKey,
        physical_key: FrnPhysicalKey,
        key_symbol: Option<String>,
        key_text: Option<String>,
        alternate_key_text: Option<String>,
        info: FrnKeyEventInfo,
    ) -> bool {
        if self.input.borrow().is_none() {
            return false;
        }

        Self::run_jobs_before_input();

        let consumed_modifiers = info.has_consumed_modifiers.then(|| to_raw_input_modifiers(info.consumed_modifiers));
        let platform_key_info = info.has_native_key_code.then(|| PlatformKeyInfo {
            format: KnownPlatformKeyInfoFormats::MACOS,
            scan_code: Some(info.native_key_code as u32),
            virtual_key: None,
            modifiers: Some(info.native_modifiers),
        });
        let event = Rc::new(PlatformRawInputEvent::new(
            self.window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Keyboard,
            time_stamp,
            PlatformRawInputEventKind::Key(PlatformRawKeyEvent {
                event_type: to_raw_key_event_type(type_),
                key: to_key(key),
                modifiers: to_raw_input_modifiers(modifiers),
                physical_key: to_physical_key(physical_key),
                key_device_type: KeyDeviceType::Keyboard,
                key_symbol,
                key_text,
                alternate_key_text,
                consumed_modifiers,
                platform_key_info,
                platform_event_cookie: None,
                platform_cookie_data: None,
            }),
        ));

        self.invoke_input(event.clone());

        event.handled()
    }

    #[cfg(feature = "platform-wheel-delta")]
    pub(crate) fn raw_mouse_wheel_event(
        &self,
        time_stamp: u64,
        modifiers: FrnInputModifiers,
        point: FrnPoint,
        delta: FrnVector,
        platform_delta: FrnVector,
        is_precise: bool,
    ) {
        if self.input.borrow().is_none() {
            return;
        }
        Self::run_jobs_before_input();
        let mut wheel = PlatformRawWheelEvent::new(
            RawPointerPoint::at(to_ferro_point(point)),
            Vector::new(delta.x, delta.y),
            to_raw_input_modifiers(modifiers),
        );
        wheel.platform_delta =
            Some(PlatformWheelDelta::MacOS { delta: Vector::new(platform_delta.x, platform_delta.y), is_precise });
        self.invoke_input(Rc::new(PlatformRawInputEvent::new(
            self.window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Mouse,
            time_stamp,
            PlatformRawInputEventKind::Wheel(wheel),
        )));
    }

    /// A wheel event with the phases of the scroll gesture of a trackpad (#1842): the gesture of
    /// the event (`PointerWheelGesture`), which the scroll viewers scroll and rubber-band by. The
    /// `trackpad-scroll` feature.
    #[cfg(feature = "trackpad-scroll")]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn raw_scroll_wheel_event(
        &self,
        time_stamp: u64,
        modifiers: FrnInputModifiers,
        point: FrnPoint,
        delta: FrnVector,
        platform_delta: FrnVector,
        is_precise: bool,
        phase: i32,
        momentum_phase: i32,
    ) {
        let platform_vector = Vector::new(platform_delta.x, platform_delta.y);
        let gesture = self.trackpad_scroll.on_wheel(phase, momentum_phase, platform_vector, time_stamp);
        let delta = Vector::new(delta.x, delta.y);
        // An end that belongs to no gesture and scrolls by nothing is nothing.
        if delta == Vector::default() && gesture.is_none() {
            return;
        }
        if self.input.borrow().is_none() {
            return;
        }
        Self::run_jobs_before_input();
        let mut wheel = PlatformRawWheelEvent::new(
            RawPointerPoint::at(to_ferro_point(point)),
            delta,
            to_raw_input_modifiers(modifiers),
        );
        #[cfg(feature = "platform-wheel-delta")]
        {
            wheel.platform_delta = Some(PlatformWheelDelta::MacOS { delta: platform_vector, is_precise });
        }
        #[cfg(not(feature = "platform-wheel-delta"))]
        let _ = is_precise;
        wheel.gesture = gesture;
        self.invoke_input(Rc::new(PlatformRawInputEvent::new(
            self.window_id,
            InputDeviceId::PRIMARY,
            InputDeviceKind::Mouse,
            time_stamp,
            PlatformRawInputEventKind::Wheel(wheel),
        )));
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn raw_mouse_event(
        &self,
        type_: FrnRawMouseEventType,
        device_type: FrnPointerDeviceType,
        time_stamp: u64,
        modifiers: FrnInputModifiers,
        point: FrnPoint,
        delta: FrnVector,
        pressure: f32,
        x_tilt: f32,
        y_tilt: f32,
        chrome_hit_test: &dyn Fn(u64, Point, RawPointerEventType) -> bool,
    ) {
        if self.input.borrow().is_none() {
            return;
        }

        Self::run_jobs_before_input();

        let position = to_ferro_point(point);
        let delta = Vector::new(delta.x, delta.y);
        let modifiers = to_raw_input_modifiers(modifiers);

        if type_ == FrnRawMouseEventType::Wheel {
            self.invoke_input(Rc::new(PlatformRawInputEvent::new(
                self.window_id,
                InputDeviceId::PRIMARY,
                InputDeviceKind::Mouse,
                time_stamp,
                PlatformRawInputEventKind::Wheel(PlatformRawWheelEvent::new(
                    RawPointerPoint::at(position),
                    delta,
                    modifiers,
                )),
            )));
        } else if type_ == FrnRawMouseEventType::Magnify {
            self.invoke_input(Rc::new(PlatformRawInputEvent::new(
                self.window_id,
                InputDeviceId::PRIMARY,
                InputDeviceKind::Mouse,
                time_stamp,
                PlatformRawInputEventKind::Gesture(PlatformRawGestureEvent {
                    event_type: RawPointerEventType::Magnify,
                    position,
                    delta,
                    input_modifiers: modifiers,
                }),
            )));
        } else if type_ == FrnRawMouseEventType::Rotate {
            self.invoke_input(Rc::new(PlatformRawInputEvent::new(
                self.window_id,
                InputDeviceId::PRIMARY,
                InputDeviceKind::Mouse,
                time_stamp,
                PlatformRawInputEventKind::Gesture(PlatformRawGestureEvent {
                    event_type: RawPointerEventType::Rotate,
                    position,
                    delta,
                    input_modifiers: modifiers,
                }),
            )));
        } else if type_ == FrnRawMouseEventType::Swipe {
            self.invoke_input(Rc::new(PlatformRawInputEvent::new(
                self.window_id,
                InputDeviceId::PRIMARY,
                InputDeviceKind::Mouse,
                time_stamp,
                PlatformRawInputEventKind::Gesture(PlatformRawGestureEvent {
                    event_type: RawPointerEventType::Swipe,
                    position,
                    delta,
                    input_modifiers: modifiers,
                }),
            )));
        } else {
            // A value the toolkit does not know has nothing to be delivered as.
            let Some(type_) = to_raw_pointer_event_type(type_) else {
                return;
            };
            let device_kind =
                if device_type == FrnPointerDeviceType::Pen { InputDeviceKind::Pen } else { InputDeviceKind::Mouse };
            let mut raw_point = RawPointerPoint::new();
            raw_point.position = position;
            raw_point.pressure = pressure;
            raw_point.x_tilt = x_tilt;
            raw_point.y_tilt = y_tilt;

            if !chrome_hit_test(time_stamp, position, type_) {
                self.invoke_input(Rc::new(PlatformRawInputEvent::new(
                    self.window_id,
                    InputDeviceId::PRIMARY,
                    device_kind,
                    time_stamp,
                    PlatformRawInputEventKind::Pointer(PlatformRawPointerEvent::new(type_, raw_point, modifiers)),
                )));
            }
        }
    }

    pub fn invalidate(&self) {
        if let Some(native) = self.native() {
            native.invalidate().check();
        }
    }

    pub fn point_to_client(&self, point: PixelPoint) -> Point {
        match self.native() {
            Some(native) => to_ferro_point(native.point_to_client(pixel_point_to_frn_point(point)).check()),
            None => Point::default(),
        }
    }

    pub fn point_to_screen(&self, point: Point) -> PixelPoint {
        match self.native() {
            Some(native) => to_ferro_pixel_point(native.point_to_screen(to_frn_point(point)).check()),
            None => PixelPoint::default(),
        }
    }

    pub fn client_to_screen_transform(&self) -> Option<Matrix> {
        let native = self.native()?;
        let origin = to_ferro_point(native.point_to_screen(to_frn_point(Point::default())).check());
        Some(Matrix::new(1.0, 0.0, 0.0, 1.0, origin.x, origin.y))
    }

    pub fn set_cursor(&self, cursor: Option<Rc<dyn ICursorImpl>>) {
        let Some(native) = self.native() else {
            return;
        };

        let native_cursor = match cursor.as_deref().and_then(FerroNativeCursor::from_cursor_impl) {
            Some(new_cursor) => new_cursor.cursor(),
            None => self.cursor_factory.as_ref().and_then(|cursor_factory| {
                let arrow = cursor_factory.get_cursor(StandardCursorType::Arrow);
                FerroNativeCursor::from_cursor_impl(&*arrow).and_then(FerroNativeCursor::cursor)
            }),
        };
        native.set_cursor(native_cursor.as_deref()).check();
    }

    /// Draws a system backdrop behind the window with the blur view of the
    /// native window: the `NSVisualEffectView` material that corresponds to
    /// the material of WinUI (winui-materials.md, section 6.3).
    pub fn set_system_backdrop(&self, backdrop: Option<&PlatformSystemBackdrop>) -> SystemBackdropSupport {
        let Some(native) = self.native() else { return SystemBackdropSupport::None };
        // The optional extension of a window of the native library (an older library, or a top
        // level that is not a window, has none: the backdrop is not drawn natively).
        let Ok(blur) = native.cast::<IFrnWindowBlurMaterial>() else { return SystemBackdropSupport::None };
        match backdrop {
            Some(backdrop) => {
                // NSVisualEffectMaterial: windowBackground (12), underWindowBackground (21),
                // menu (5), sidebar (7).
                let material = match backdrop.kind {
                    PlatformSystemBackdropKind::Mica(MicaKind::Base) => 12,
                    PlatformSystemBackdropKind::Mica(MicaKind::BaseAlt) => 21,
                    PlatformSystemBackdropKind::DesktopAcrylic(DesktopAcrylicKind::Thin) => 7,
                    PlatformSystemBackdropKind::DesktopAcrylic(_) => 5,
                };
                let appearance = match backdrop.theme {
                    SystemBackdropTheme::Default => 0,
                    SystemBackdropTheme::Light => 1,
                    SystemBackdropTheme::Dark => 2,
                };
                blur.set_blur_material(material, appearance).check();
                native.set_transparency_mode(FrnWindowTransparencyMode::Blur).check();
                self.system_backdrop_active.set(true);
                SystemBackdropSupport::Native
            }
            None => {
                if self.system_backdrop_active.replace(false) {
                    blur.set_blur_material(-1, 0).check();
                    let level = self.transparency_level();
                    let mode = if level == WindowTransparencyLevel::transparent() {
                        FrnWindowTransparencyMode::Transparent
                    } else if level == WindowTransparencyLevel::acrylic_blur() {
                        FrnWindowTransparencyMode::Blur
                    } else {
                        FrnWindowTransparencyMode::Opaque
                    };
                    native.set_transparency_mode(mode).check();
                }
                SystemBackdropSupport::None
            }
        }
    }

    pub fn set_transparency_level_hint(&self, transparency_levels: &[WindowTransparencyLevel]) {
        for &level in transparency_levels {
            let mut mode = None;

            if level == WindowTransparencyLevel::none() {
                mode = Some(FrnWindowTransparencyMode::Opaque);
            }
            if level == WindowTransparencyLevel::transparent() {
                mode = Some(FrnWindowTransparencyMode::Transparent);
            } else if level == WindowTransparencyLevel::acrylic_blur() {
                mode = Some(FrnWindowTransparencyMode::Blur);
            }

            if let Some(mode) = mode {
                if level != self.transparency_level() {
                    if let Some(native) = self.native() {
                        native.set_transparency_mode(mode).check();
                    }
                    self.set_transparency_level(level);
                    return;
                }
            }
        }

        // If we get here, we didn't find a supported level. Use the default of None.
        if self.transparency_level() != WindowTransparencyLevel::none() {
            if let Some(native) = self.native() {
                native.set_transparency_mode(FrnWindowTransparencyMode::Opaque).check();
            }
            self.set_transparency_level(WindowTransparencyLevel::none());
        }
    }

    /// The optional features of every top-level of this backend.
    pub fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn ITextInputMethodImpl>() {
            let input_method: Rc<dyn ITextInputMethodImpl> = self.input_method()?;
            return Some(Rc::new(input_method));
        }

        // The autofill of the platform is the input method of the top level (#1819), with the
        // `autofill` feature only: this arm names the autofill, so an application built without
        // the feature links none of it.
        #[cfg(feature = "autofill")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::IAutofillImpl>() {
            let autofill: Rc<dyn ferroui_windowing_contracts::platform::IAutofillImpl> = self.input_method()?;
            return Some(Rc::new(autofill));
        }

        if feature_type == TypeId::of::<dyn INativeControlHostImpl>() {
            let native_control_host: Rc<dyn INativeControlHostImpl> = self.native_control_host.borrow().clone()?;
            return Some(Rc::new(native_control_host));
        }

        if feature_type == TypeId::of::<dyn ferroui_rendering_contracts::rendering::composition::INativeOverlaySurfaceProvider>() {
            let provider = self
                .overlay_surface_provider
                .borrow_mut()
                .get_or_insert_with(|| {
                    crate::overlay_surface_provider::MacOverlaySurfaceProvider::new(
                        crate::overlay_surface_provider::MacOverlayLayerKind::CaMetalLayer,
                    )
                })
                .clone();
            provider.set_native_host(self.native_control_host.borrow().as_ref().and_then(|host| host.input_region()));
            let provider: Rc<dyn ferroui_rendering_contracts::rendering::composition::INativeOverlaySurfaceProvider> =
                provider;
            return Some(Rc::new(provider));
        }

        if feature_type == TypeId::of::<dyn IClipboard>() {
            let clipboard = self.clipboard.clone()?;
            return Some(Rc::new(clipboard));
        }

        if feature_type == TypeId::of::<dyn IPlatformBehaviorInhibition>() {
            let inhibition: Rc<dyn IPlatformBehaviorInhibition> = self.platform_behavior_inhibition.borrow().clone()?;
            return Some(Rc::new(inhibition));
        }

        if feature_type == TypeId::of::<dyn IScreenImpl>() {
            let screens = self.screens();
            return Some(Rc::new(screens));
        }

        // The alerts with the `alerts` feature only: this arm names them, so an application built
        // without the feature links none of it.
        #[cfg(feature = "alerts")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::IPlatformDialogImpl>() {
            let dialogs: Rc<dyn ferroui_windowing_contracts::platform::IPlatformDialogImpl> = self.dialogs()?;
            return Some(Rc::new(dialogs));
        }

        // The passkeys of AuthenticationServices (#1821), made for each request of the feature;
        // with the `passkeys` feature only: this arm names the passkeys, so an application built
        // without the feature links none of it.
        #[cfg(feature = "passkeys")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::ICredentialImpl>() {
            let credentials: Rc<dyn ferroui_windowing_contracts::platform::ICredentialImpl> =
                Rc::new(crate::mac_os_credentials::MacCredentials::new(&self.factory, self.native()?)?);
            return Some(Rc::new(credentials));
        }

        // The haptic feedback with the `haptics` feature only: this arm names it, so an application
        // built without the feature links none of it.
        #[cfg(feature = "haptics")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::IPlatformFeedback>() {
            let feedback: Rc<dyn ferroui_windowing_contracts::platform::IPlatformFeedback> = self.feedback()?;
            return Some(Rc::new(feedback));
        }

        // The share UI with the `share` feature only: this arm names the share, so an
        // application built without the feature links none of it.
        #[cfg(feature = "share")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::IShareImpl>() {
            let share: Rc<dyn ferroui_windowing_contracts::platform::IShareImpl> = self.share()?;
            return Some(Rc::new(share));
        }

        // The panels with the `system-pickers` feature only: this arm names them, so an
        // application built without the feature links none of them.
        #[cfg(feature = "system-pickers")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::IPlatformPickerImpl>() {
            let pickers: Rc<dyn ferroui_windowing_contracts::platform::IPlatformPickerImpl> = self.pickers()?;
            return Some(Rc::new(pickers));
        }

        // Without the `text-menu` feature the text controls show the menus of the framework.
        #[cfg(feature = "text-menu")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::ITextMenuImpl>() {
            let text_menu: Rc<dyn ferroui_windowing_contracts::platform::ITextMenuImpl> = self.text_menu()?;
            return Some(Rc::new(text_menu));
        }

        #[cfg(feature = "platform-menu")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::IPlatformMenuImpl>() {
            let platform_menu: Rc<dyn ferroui_windowing_contracts::platform::IPlatformMenuImpl> = self.platform_menu()?;
            return Some(Rc::new(platform_menu));
        }

        let providers = EXTRA_FEATURE_PROVIDERS.with(|p| p.borrow().clone());
        for provider in providers {
            if let Some(feature) = provider(self, feature_type) {
                return Some(feature);
            }
        }

        None
    }

    /// The alerts of the text-only dialogs of the top-level (#1864); `None` once it is disposed
    /// or for a native library without them.
    #[cfg(feature = "alerts")]
    fn dialogs(&self) -> Option<Rc<MacPlatformDialogs>> {
        if let Some(dialogs) = self.dialogs.borrow().clone() {
            return Some(dialogs);
        }
        let native = self.native()?.cast::<IFrnAlerts>().ok()?;
        let dialogs = MacPlatformDialogs::for_native(native);
        *self.dialogs.borrow_mut() = Some(dialogs.clone());
        Some(dialogs)
    }

    /// The haptic feedback of the trackpad for the controls of the top-level (#1837); `None` once
    /// it is disposed or for a native library without it.
    #[cfg(feature = "haptics")]
    fn feedback(&self) -> Option<Rc<MacPlatformFeedback>> {
        if let Some(feedback) = self.feedback.borrow().clone() {
            return Some(feedback);
        }
        let native = self.native()?.cast::<IFrnHapticFeedback>().ok()?;
        let feedback = Rc::new(MacPlatformFeedback::new(Box::new(native)));
        *self.feedback.borrow_mut() = Some(feedback.clone());
        Some(feedback)
    }

    /// The share UI of the top-level (#1848); `None` once it is disposed or for a native library
    /// without the picker.
    #[cfg(feature = "share")]
    fn share(&self) -> Option<Rc<MacShare>> {
        if let Some(share) = self.share.borrow().clone() {
            return Some(share);
        }
        let native = self.native()?.cast::<IFrnSharePicker>().ok()?;
        let share = MacShare::for_native(native);
        *self.share.borrow_mut() = Some(share.clone());
        Some(share)
    }

    /// The color and font panels as the pickers of the controls of the top-level (#1855);
    /// `None` once it is disposed or for a native library without them.
    #[cfg(feature = "system-pickers")]
    fn pickers(&self) -> Option<Rc<MacPlatformPickers>> {
        if let Some(pickers) = self.pickers.borrow().clone() {
            return Some(pickers);
        }
        let native = self.native()?.cast::<IFrnPickerPanels>().ok()?;
        let pickers = MacPlatformPickers::for_native(native);
        *self.pickers.borrow_mut() = Some(pickers.clone());
        Some(pickers)
    }

    /// The context menu of a text view of the top-level (#1797); `None` once it is disposed or
    /// for a native library without it.
    #[cfg(feature = "text-menu")]
    fn text_menu(&self) -> Option<Rc<MacTextMenu>> {
        if let Some(text_menu) = self.text_menu.borrow().clone() {
            return Some(text_menu);
        }
        let native = self.native()?.cast::<IFrnTextMenu>().ok()?;
        let text_menu = MacTextMenu::for_native(native);
        *self.text_menu.borrow_mut() = Some(text_menu.clone());
        Some(text_menu)
    }

    /// The `NSMenu`s of the menus of the framework of the top level (#1858); `None` once it is
    /// disposed or for a native library without them.
    #[cfg(feature = "platform-menu")]
    fn platform_menu(&self) -> Option<Rc<MacPlatformMenu>> {
        if let Some(platform_menu) = self.platform_menu.borrow().clone() {
            return Some(platform_menu);
        }
        let top_level = self.native()?;
        let native = top_level.cast::<IFrnPlatformMenu>().ok()?;
        let platform_menu = MacPlatformMenu::for_native(native, top_level);
        *self.platform_menu.borrow_mut() = Some(platform_menu.clone());
        Some(platform_menu)
    }

    /// Explicit service handles inherited by popups created from this top-level.
    pub(crate) fn services(&self) -> TopLevelServices {
        TopLevelServices {
            clipboard: self.clipboard.clone(),
            screens: self.screens.borrow().clone(),
            cursor_factory: self.cursor_factory.clone(),
        }
    }

    /// The screens service, as the top-level feature.
    pub(crate) fn screens(&self) -> Rc<dyn IScreenImpl> {
        if let Some(screens) = self.screens.borrow().clone() {
            return screens;
        }
        let factory = self.factory.clone();
        let screens: Rc<dyn IScreenImpl> =
            crate::screen_impl::ScreenImpl::new(move |events| factory.create_screens(Some(events)).check());
        *self.screens.borrow_mut() = Some(screens.clone());
        screens
    }

    pub(crate) fn dispose(&self) {
        // The surfaces stop being handed out and give back the native
        // top-level they hold, here on the UI thread: a surface that the
        // thread that renders drops last cannot release it there.
        lock_shared(&self.surfaces).clear();
        let gl_surface = self.gl_surface.borrow_mut().take();
        if let Some(gl_surface) = gl_surface {
            gl_surface.close();
        }
        let metal_surface = self.metal_surface.borrow_mut().take();
        if let Some(metal_surface) = metal_surface {
            metal_surface.close();
        }
        #[cfg(feature = "dawn")]
        if let Some(dawn_surface) = self.dawn_surface.borrow_mut().take() {
            dawn_surface.close();
        }
        let framebuffer_surface = self.framebuffer_surface.borrow_mut().take();
        if let Some(framebuffer_surface) = framebuffer_surface {
            framebuffer_surface.close();
        }

        let handle = self.handle.borrow_mut().take();
        drop(handle);

        let native_control_host = self.native_control_host.borrow_mut().take();
        if let Some(native_control_host) = native_control_host {
            native_control_host.dispose();
        }

        // The alerts hold the native top-level; an open alert closes without a choice.
        #[cfg(feature = "alerts")]
        {
            use ferroui_windowing_contracts::platform::IPlatformDialogImpl as _;
            let dialogs = self.dialogs.borrow_mut().take();
            if let Some(dialogs) = dialogs {
                dialogs.dismiss();
            }
        }

        // The feedback holds the native top-level.
        #[cfg(feature = "haptics")]
        {
            let feedback = self.feedback.borrow_mut().take();
            drop(feedback);
        }

        // The share UI holds the native top-level.
        #[cfg(feature = "share")]
        {
            let share = self.share.borrow_mut().take();
            drop(share);
        }

        // The pickers hold the native top-level; an open panel is dismissed.
        #[cfg(feature = "system-pickers")]
        {
            use ferroui_windowing_contracts::platform::IPlatformPickerImpl as _;
            let pickers = self.pickers.borrow_mut().take();
            if let Some(pickers) = pickers {
                pickers.dismiss();
            }
        }

        // The menu holds the native top-level.
        #[cfg(feature = "text-menu")]
        {
            let text_menu = self.text_menu.borrow_mut().take();
            if let Some(text_menu) = text_menu {
                ferroui_windowing_contracts::platform::ITextMenuImpl::hide(&*text_menu);
            }
        }

        #[cfg(feature = "platform-menu")]
        {
            let platform_menu = self.platform_menu.borrow_mut().take();
            if let Some(platform_menu) = platform_menu {
                ferroui_windowing_contracts::platform::IPlatformMenuImpl::hide(&*platform_menu);
            }
        }
    }

    /// The host of native controls of the top-level; `None` once it is
    /// disposed.
    pub fn native_control_host(&self) -> Option<Rc<dyn INativeControlHostImpl>> {
        let native_control_host: Rc<dyn INativeControlHostImpl> = self.native_control_host.borrow().clone()?;
        Some(native_control_host)
    }

    // --- the native events that only touch the shared state ---------------

    /// Called from `updateLayer`, where dispatcher jobs must not run.
    fn on_paint(&self) {
        let paint = self.paint.borrow().clone();
        if let Some(paint) = paint {
            let mut do_paint = || {
                let s = self.client_size();
                paint(Rect::new(0.0, 0.0, s.width, s.height));
            };
            let wrapper = PAINT_WRAPPER.with(|w| w.borrow().clone());
            if let Some(wrapper) = wrapper {
                wrapper(&mut do_paint);
            } else {
                do_paint();
            }
        }
    }

    fn on_resized(&self, size: &FrnSize, reason: FrnPlatformResizeReason) {
        if self.native().is_none() {
            return;
        }

        let s = Size::new(size.width, size.height);
        self.saved_logical_size.set(s);
        self.update_surface_metrics();
        let resized = self.resized.borrow().clone();
        if let Some(resized) = resized {
            resized(s, to_window_resize_reason(reason));
        }
    }

    fn on_scaling_changed(&self, scaling: f64) {
        self.saved_scaling.set(scaling);
        self.update_surface_metrics();
        let scaling_changed = self.scaling_changed.borrow().clone();
        if let Some(scaling_changed) = scaling_changed {
            scaling_changed(scaling);
        }
    }

    fn on_lost_focus(&self) {
        let lost_focus = self.lost_focus.borrow().clone();
        if let Some(lost_focus) = lost_focus {
            lost_focus();
        }

        // macOS doesn't have the concept of mouse capture. If we're losing the focus during an implicit capture
        // (standard mouse down), we should release it to avoid mouse events going to an old window.
        self.notify_capture_lost(true);
    }
}

impl HasWindowHandle for TopLevelImpl {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let ns_view = self.handle.borrow().as_ref().map(|h| h.ns_view()).unwrap_or(0);
        let ptr = NonNull::new(ns_view as *mut c_void).ok_or(HandleError::Unavailable)?;
        let handle = AppKitWindowHandle::new(ptr);
        // SAFETY: `self.handle` retains the native top-level and its `NSView` for `&self`.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(handle)) })
    }
}

impl HasDisplayHandle for TopLevelImpl {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        let handle = AppKitDisplayHandle::new();
        // SAFETY: `AppKitDisplayHandle` is a zero-sized marker valid on macOS.
        Ok(unsafe { DisplayHandle::borrow_raw(RawDisplayHandle::AppKit(handle)) })
    }
}

macro_rules! callback_property {
    ($getter:ident, $setter:ident, $field:ident, $ty:ty) => {
        pub fn $getter(&self) -> Option<Rc<$ty>> {
            self.$field.borrow().clone()
        }

        pub fn $setter(&self, value: Option<Rc<$ty>>) {
            let old = self.$field.replace(value);
            drop(old);
        }
    };
}
pub(crate) use callback_property;

impl TopLevelImpl {
    callback_property!(input, set_input, input, dyn Fn(Rc<PlatformRawInputEvent>));
    callback_property!(
        chrome_hit_test,
        set_chrome_hit_test,
        chrome_hit_test,
        dyn Fn(Point) -> Option<WindowDecorationsElementRole>
    );
    callback_property!(
        accessibility_root,
        set_accessibility_root,
        accessibility_root,
        dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>
    );
    callback_property!(paint, set_paint, paint, dyn Fn(Rect));
    callback_property!(resized, set_resized, resized, dyn Fn(Size, WindowResizeReason));
    callback_property!(scaling_changed, set_scaling_changed, scaling_changed, dyn Fn(f64));
    callback_property!(
        transparency_level_changed,
        set_transparency_level_changed,
        transparency_level_changed,
        dyn Fn(WindowTransparencyLevel)
    );
    callback_property!(closed, set_closed, closed, dyn Fn());
    callback_property!(lost_focus, set_lost_focus, lost_focus, dyn Fn());
}

/// The cell a top-level publishes its render surfaces in.
type SharedSurfaces = Arc<Mutex<Vec<Arc<dyn IPlatformRenderSurface>>>>;

/// Locks a mutex of the surfaces. A panic of a frame (a failed native call)
/// leaves nothing half-written behind these locks, so a poisoned lock is
/// entered all the same.
fn lock_shared<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The native top-level as a render surface holds it.
///
/// A render surface is shared with the thread that renders, and the native
/// top-level (`IFrnTopLevel`) belongs to the UI thread: its members touch the
/// view, the two that create a render target (`CreateSoftwareRenderTarget`,
/// `CreateMetalRenderTarget` in `native/FerroUI.Native/src/OSX/TopLevelImpl.mm`)
/// return `COR_E_INVALIDOPERATION` off the main thread, and the reference
/// counts of the native objects are plain integers (`ComObject::AddRef` and
/// `Release` in `native/FerroUI.Native/inc/comimpl.h`), so not even a
/// reference may be taken or given back by another thread. The pointer is
/// therefore bound to the UI thread: any other thread sees none.
pub(crate) struct SurfaceTopLevel(ThreadBound<RefCell<Option<ComPtr<IFrnTopLevel>>>>);

impl SurfaceTopLevel {
    /// Binds the native top-level to the current thread, the UI thread.
    pub(crate) fn new(native: ComPtr<IFrnTopLevel>) -> Self {
        Self(ThreadBound::new(RefCell::new(Some(native))))
    }

    /// The native top-level; `None` on any thread but the UI thread and once
    /// it is released.
    pub(crate) fn get(&self) -> Option<ComPtr<IFrnTopLevel>> {
        if !self.0.is_on_thread() {
            return None;
        }
        self.0.get().borrow().clone()
    }

    /// Gives the reference back. Called on the UI thread by the top-level
    /// when it is disposed: a surface dropped by another thread leaves what
    /// is bound to the UI thread behind.
    pub(crate) fn release(&self) {
        if !self.0.is_on_thread() {
            return;
        }
        let native = self.0.get().borrow_mut().take();
        drop(native);
    }
}

/// What the software surface of a top-level shares with its render targets:
/// the part of the reference top-level a frame reads.
struct FramebufferSurfaceState {
    /// `_syncRoot` of the reference: held while a frame is handed to the
    /// native render target and while a render target is released. Unlike
    /// the lock of the reference it cannot be entered twice by one thread;
    /// nothing under it calls back into the render target.
    sync_root: Mutex<()>,
    /// Whether the native top-level is alive (`Native != null` in the
    /// reference); cleared when the top-level is disposed.
    alive: AtomicBool,
    /// `_savedLogicalSize` and `_savedScaling` of the top-level.
    metrics: Mutex<(Size, f64)>,
}

impl FramebufferSurfaceState {
    fn new(logical_size: Size, scaling: f64) -> Arc<Self> {
        Arc::new(Self {
            sync_root: Mutex::new(()),
            alive: AtomicBool::new(true),
            metrics: Mutex::new((logical_size, scaling)),
        })
    }
}

/// The software (framebuffer) render surface of a top-level.
///
/// The surface is shared with the thread that renders. The rule of the
/// reference is kept: the render target is created on the UI thread only
/// (the first show and every resize are rendered by the UI thread), and the
/// frames of the render thread reuse it.
pub struct TopLevelFramebufferSurface {
    top_level: SurfaceTopLevel,
    state: Arc<FramebufferSurfaceState>,
}

impl TopLevelFramebufferSurface {
    pub(crate) fn new(native: ComPtr<IFrnTopLevel>, logical_size: Size, scaling: f64) -> Arc<Self> {
        Arc::new(Self {
            top_level: SurfaceTopLevel::new(native),
            state: FramebufferSurfaceState::new(logical_size, scaling),
        })
    }

    /// The size and the scaling the next frame is sized with.
    pub(crate) fn set_metrics(&self, logical_size: Size, scaling: f64) {
        *lock_shared(&self.state.metrics) = (logical_size, scaling);
    }

    /// The top-level is disposed: no frame is presented any more and the
    /// native top-level is given back. Called on the UI thread.
    pub(crate) fn close(&self) {
        // Not under `sync_root`, as `Dispose` of the reference top-level: a
        // frame that is being presented finishes.
        self.state.alive.store(false, Ordering::Release);
        self.top_level.release();
    }
}

impl IPlatformRenderSurface for TopLevelFramebufferSurface {
    /// Deviation (DEVIATIONS.md, Native backend): the reference throws
    /// `RenderTargetNotReadyException` from `CreateFramebufferRenderTarget`
    /// off the UI thread and the composition target catches it; here the
    /// surface answers that it is not ready (off the UI thread, and once the
    /// top-level is disposed), which the composition target treats the same
    /// way, without a panic to catch.
    fn is_ready(&self) -> bool {
        self.top_level.get().is_some()
    }

    fn as_framebuffer_surface(&self) -> Option<&dyn IFramebufferPlatformSurface> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IFramebufferPlatformSurface for TopLevelFramebufferSurface {
    /// # Panics
    /// Panics when called off the UI thread or when the top-level has no
    /// native render target (it is closed): the render target is not ready.
    fn create_framebuffer_render_target(&self) -> Rc<dyn IFramebufferRenderTarget> {
        if !Dispatcher::ui_thread().check_access() {
            panic!("The render target is not ready.");
        }

        let native_render_target =
            self.top_level.get().and_then(|native| native.create_software_render_target().check());

        let Some(native_render_target) = native_render_target else {
            panic!("The render target is not ready.");
        };

        Rc::new(FramebufferRenderTarget::new(self.state.clone(), native_render_target))
    }
}

/// The native software render target, as the render target of a top-level
/// owns it: the only reference to the native object.
struct SoftwareRenderTargetPtr(ComPtr<IFrnSoftwareRenderTarget>);

// SAFETY: the pointer may be used, and released, by a thread other than the
// one that received it, because of what the native object is and of how it
// is held here.
//
// The native object is `FrnSoftwareRenderTarget`
// (`native/FerroUI.Native/src/OSX/rendertarget.mm`). Its one member,
// `SetFrame`, forwards to `-[IOSurfaceRenderTarget setSwFrame:]`, which runs
// under `@synchronized (lock)` and is written for both threads
// (`getNextSurfaceInSafeContext` and `presentSurfaceInSafeContext` branch on
// `[NSThread isMainThread]`; off the main thread the surface is queued and a
// callback is posted to the main thread). Its destructor only lets go of the
// Objective-C render target, whose retain count is atomic.
//
// What the native object does not make safe is its reference count:
// `ComObject::AddRef` and `Release` (`native/FerroUI.Native/inc/comimpl.h`)
// are plain increments, and `SetFrame` takes and returns a reference to
// itself (`START_COM_CALL`). That is covered here: native code hands out a
// new object with one reference (`CreateSoftwareRenderTarget` in
// `rendertarget.mm`) and keeps none, this wrapper is not `Clone` and never
// lends the `ComPtr`, and every use of it, the release included, happens
// under `sync_root` of the surface (or by the last owner of the cell it
// lives in). So no two threads ever touch the object, or its count, at the
// same time. This is the discipline of the reference, which holds one proxy
// for the native object and locks `_syncRoot` around `SetFrame` and
// `Dispose`.
//
// `Sync` is not claimed: the wrapper is only reached through a mutex.
unsafe impl Send for SoftwareRenderTargetPtr {}

/// The software render target of a top-level.
///
/// It is created by a frame of the UI thread and locked by whichever thread
/// renders a frame, so what it holds is shared and locked rather than kept
/// in cells.
struct FramebufferRenderTarget {
    parent: Arc<FramebufferSurfaceState>,
    /// Guarded by `sync_root` of the parent, which is taken first.
    target: Arc<Mutex<Option<SoftwareRenderTargetPtr>>>,
}

impl FramebufferRenderTarget {
    fn new(parent: Arc<FramebufferSurfaceState>, target: ComPtr<IFrnSoftwareRenderTarget>) -> Self {
        Self { parent, target: Arc::new(Mutex::new(Some(SoftwareRenderTargetPtr(target)))) }
    }
}

impl IPlatformRenderSurfaceRenderTarget for FramebufferRenderTarget {}

impl IFramebufferRenderTarget for FramebufferRenderTarget {
    fn lock(&self, _scene_info: &RenderTargetSceneInfo) -> (Rc<dyn ILockedFramebuffer>, FramebufferLockProperties) {
        if lock_shared(&self.target).is_none() {
            panic!("Cannot access a disposed object: FramebufferRenderTarget");
        }
        let (size, scaling) = *lock_shared(&self.parent.metrics);
        let w = (size.width * scaling).max(1.0);
        let h = (size.height * scaling).max(1.0);
        let dpi = scaling * 96.0;

        let parent = self.parent.clone();
        let current_target = self.target.clone();
        let framebuffer = DeferredFramebuffer::new(
            Box::new(move |cb: &mut dyn FnMut(&IFrnSoftwareRenderTarget)| {
                let _sync_root = lock_shared(&parent.sync_root);
                if parent.alive.load(Ordering::Acquire) {
                    if let Some(target) = lock_shared(&current_target).as_ref() {
                        cb(&*target.0);
                    }
                }
            }),
            w as i32,
            h as i32,
            Vector::new(dpi, dpi),
        );
        (Rc::new(framebuffer), FramebufferLockProperties::default())
    }

    fn retains_frame_contents(&self) -> bool {
        false
    }

    fn dispose(&self) {
        let _sync_root = lock_shared(&self.parent.sync_root);
        let target = lock_shared(&self.target).take();
        drop(target);
    }
}

/// Receives the events of a native top-level for the top-level `P`.
///
/// One type serves every kind of top-level: it implements the window base
/// and window event interfaces when `P` provides the matching members.
pub(crate) struct TopLevelEvents<P>(pub(crate) Rc<P>);

impl<P: TopLevelParent> TopLevelEvents<P> {
    /// The events object of a top-level. With the `text-editor` feature it also answers
    /// `IFrnTextInputMethodEvents`, through which the view tags the text an input method
    /// commits; without it the view sends every commit as a text input event, as on main.
    /// With the `platform-wheel-delta` feature it also answers `IFrnTopLevelWheelEvents`,
    /// through which the view sends the platform wheel data; without it the view sends wheel
    /// events without it, as on main.
    /// With the `trackpad-scroll` feature it also answers `IFrnTopLevelScrollPhaseEvents`,
    /// through which the view sends the wheel events with the phases of a trackpad gesture
    /// (#1842), in the place of `IFrnTopLevelWheelEvents`; without it the view sends wheel events
    /// without phases, as on main.
    pub(crate) fn for_parent<I: ImplementedBy<Self>>(parent: Rc<P>) -> ComPtr<I> {
        // The events object with the extension interfaces of the features of the build.
        #[cfg(any(feature = "text-editor", feature = "platform-wheel-delta", feature = "trackpad-scroll"))]
        macro_rules! with_extensions {
            ($($extension:ty),+) => {
                make_com_with(Self(parent), [$(InterfaceEntry::of::<$extension>()),+])
            };
        }
        #[cfg(all(feature = "trackpad-scroll", feature = "text-editor", feature = "platform-wheel-delta"))]
        return with_extensions!(IFrnTopLevelScrollPhaseEvents, IFrnTextInputMethodEvents, IFrnTopLevelWheelEvents);
        #[cfg(all(feature = "trackpad-scroll", feature = "text-editor", not(feature = "platform-wheel-delta")))]
        return with_extensions!(IFrnTopLevelScrollPhaseEvents, IFrnTextInputMethodEvents);
        #[cfg(all(feature = "trackpad-scroll", not(feature = "text-editor"), feature = "platform-wheel-delta"))]
        return with_extensions!(IFrnTopLevelScrollPhaseEvents, IFrnTopLevelWheelEvents);
        #[cfg(all(feature = "trackpad-scroll", not(feature = "text-editor"), not(feature = "platform-wheel-delta")))]
        return with_extensions!(IFrnTopLevelScrollPhaseEvents);
        #[cfg(all(not(feature = "trackpad-scroll"), feature = "text-editor", feature = "platform-wheel-delta"))]
        return with_extensions!(IFrnTextInputMethodEvents, IFrnTopLevelWheelEvents);
        #[cfg(all(not(feature = "trackpad-scroll"), feature = "text-editor", not(feature = "platform-wheel-delta")))]
        return with_extensions!(IFrnTextInputMethodEvents);
        #[cfg(all(not(feature = "trackpad-scroll"), not(feature = "text-editor"), feature = "platform-wheel-delta"))]
        return with_extensions!(IFrnTopLevelWheelEvents);
        #[cfg(not(any(feature = "trackpad-scroll", feature = "text-editor", feature = "platform-wheel-delta")))]
        ferroui_microcom::make_com(Self(parent))
    }

    fn dispatch_text(&self, time_stamp: u64, text: Option<&CStr>, from_input_method: bool) -> bool {
        crate::callback_base::guard(false, || {
            let text = c_str_to_string(text).unwrap_or_default();
            self.0.top_level().raw_text_input_event(time_stamp, &text, from_input_method)
        })
    }
}

#[cfg(feature = "text-editor")]
impl<P: TopLevelParent> IFrnTextInputMethodEventsImpl for TopLevelEvents<P> {
    fn raw_text_input_method_commit(&self, time_stamp: u64, text: Option<&CStr>) -> bool {
        self.dispatch_text(time_stamp, text, true)
    }
}

/// Disposes the top-level when the `Closed` callback is done, whether it
/// returned or panicked.
struct DisposeOnExit<'a, P: TopLevelParent> {
    parent: &'a P,
    native: Option<ComPtr<IFrnTopLevel>>,
}

impl<P: TopLevelParent> Drop for DisposeOnExit<'_, P> {
    fn drop(&mut self) {
        self.parent.dispose_top_level();
        drop(self.native.take());
    }
}

fn c_str_to_string(s: Option<&CStr>) -> Option<String> {
    s.map(|s| s.to_string_lossy().into_owned())
}

#[cfg(feature = "trackpad-scroll")]
impl<P: TopLevelParent> IFrnTopLevelScrollPhaseEventsImpl for TopLevelEvents<P> {
    fn raw_scroll_wheel_event(
        &self,
        time_stamp: u64,
        modifiers: FrnInputModifiers,
        point: FrnPoint,
        delta: FrnVector,
        platform_delta: FrnVector,
        is_precise: bool,
        phase: i32,
        momentum_phase: i32,
    ) {
        crate::callback_base::guard((), || {
            self.0.top_level().raw_scroll_wheel_event(
                time_stamp,
                modifiers,
                point,
                delta,
                platform_delta,
                is_precise,
                phase,
                momentum_phase,
            )
        });
    }
}

#[cfg(feature = "platform-wheel-delta")]
impl<P: TopLevelParent> IFrnTopLevelWheelEventsImpl for TopLevelEvents<P> {
    fn raw_mouse_wheel_event(
        &self, time_stamp: u64, modifiers: FrnInputModifiers, point: FrnPoint,
        delta: FrnVector, platform_delta: FrnVector, is_precise: bool,
    ) {
        crate::callback_base::guard((), || self.0.top_level().raw_mouse_wheel_event(
            time_stamp, modifiers, point, delta, platform_delta, is_precise,
        ));
    }
}

impl<P: TopLevelParent> IFrnTopLevelEventsImpl for TopLevelEvents<P> {
    fn closed(&self) {
        crate::callback_base::guard((), || {
            let top_level = self.0.top_level();
            let _dispose = DisposeOnExit { parent: &*self.0, native: top_level.native() };
            let closed = top_level.closed();
            if let Some(closed) = closed {
                closed();
            }
        })
    }

    fn paint(&self) -> Result<(), HResult> {
        crate::callback_base::guard(Ok(()), || {
            self.0.top_level().on_paint();
            Ok(())
        })
    }

    fn resized(&self, size: &FrnSize, reason: FrnPlatformResizeReason) {
        crate::callback_base::guard((), || self.0.top_level().on_resized(size, reason))
    }

    fn raw_mouse_event(
        &self,
        type_: FrnRawMouseEventType,
        device_type: FrnPointerDeviceType,
        time_stamp: u64,
        modifiers: FrnInputModifiers,
        point: FrnPoint,
        delta: FrnVector,
        pressure: f32,
        x_tilt: f32,
        y_tilt: f32,
    ) {
        crate::callback_base::guard((), || {
            self.0.top_level().raw_mouse_event(
                type_,
                device_type,
                time_stamp,
                modifiers,
                point,
                delta,
                pressure,
                x_tilt,
                y_tilt,
                &|ts, pos, ev_type| self.0.chrome_hit_test(ts, pos, ev_type),
            )
        })
    }

    fn raw_key_event(
        &self,
        type_: FrnRawKeyEventType,
        time_stamp: u64,
        modifiers: FrnInputModifiers,
        key: FrnKey,
        physical_key: FrnPhysicalKey,
        key_symbol: Option<&CStr>,
        key_text: Option<&IFrnString>,
        alternate_key_text: Option<&IFrnString>,
        info: FrnKeyEventInfo,
    ) -> bool {
        crate::callback_base::guard(false, || {
            self.0.top_level().raw_key_event(
                type_,
                time_stamp,
                modifiers,
                key,
                physical_key,
                c_str_to_string(key_symbol),
                key_text.and_then(crate::frn_string::frn_string_to_string),
                alternate_key_text.and_then(crate::frn_string::frn_string_to_string),
                info,
            )
        })
    }

    fn raw_text_input_event(&self, time_stamp: u64, text: Option<&CStr>) -> bool {
        self.dispatch_text(time_stamp, text, false)
    }

    fn scaling_changed(&self, scaling: f64) {
        crate::callback_base::guard((), || self.0.top_level().on_scaling_changed(scaling))
    }

    fn lost_focus(&self) {
        crate::callback_base::guard((), || self.0.top_level().on_lost_focus())
    }

    fn get_automation_peer(&self) -> Option<ComPtr<IFrnAutomationPeer>> {
        crate::callback_base::guard(None, || {
            let root = self.0.top_level().get_accessibility_root();

            FrnAutomationPeer::wrap_native(root)
        })
    }

    fn drag_event(
        &self,
        type_: FrnDragEventType,
        position: FrnPoint,
        modifiers: FrnInputModifiers,
        effects: FrnDragDropEffects,
        clipboard: Option<&IFrnClipboard>,
        data_transfer_handle: *mut c_void,
    ) -> FrnDragDropEffects {
        crate::callback_base::guard(FrnDragDropEffects::None, || {
            self.0.top_level().on_drag_event(type_, position, modifiers, effects, clipboard, data_transfer_handle)
        })
    }
}

/// Implements `IOptionalFeatureProvider`, `IDisposable`, `ITopLevelImpl`,
/// `HasWindowHandle`, and `HasDisplayHandle` for a type that is a [`TopLevelParent`];
/// the braces take the `as_*` overrides of the type.
macro_rules! impl_top_level_contract {
    ($ty:ty { $($extra:tt)* }) => {
        impl raw_window_handle::HasWindowHandle for $ty {
            fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
                $crate::top_level_impl::TopLevelParent::top_level(self).window_handle()
            }
        }

        impl raw_window_handle::HasDisplayHandle for $ty {
            fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
                $crate::top_level_impl::TopLevelParent::top_level(self).display_handle()
            }
        }

        impl ferroui_platform_core::IOptionalFeatureProvider for $ty {
            fn try_get_feature(&self, feature_type: std::any::TypeId) -> Option<std::rc::Rc<dyn std::any::Any>> {
                $crate::top_level_impl::TopLevelParent::try_get_feature_core(self, feature_type)
            }
        }

        impl ferroui_platform_core::IDisposable for $ty {
            fn dispose(&self) {
                $crate::top_level_impl::TopLevelParent::dispose_top_level(self)
            }
        }

        impl ferroui_windowing_contracts::platform::ITopLevelImpl for $ty {
            fn window_id(&self) -> ferroui_windowing_contracts::input::WindowId {
                $crate::top_level_impl::TopLevelParent::top_level(self).window_id()
            }

            fn desktop_scaling(&self) -> f64 {
                $crate::top_level_impl::TopLevelParent::top_level(self).desktop_scaling()
            }

            fn handle(&self) -> Option<std::rc::Rc<dyn ferroui_platform_core::IPlatformHandle>> {
                $crate::top_level_impl::TopLevelParent::top_level(self).handle()
            }

            fn client_size(&self) -> ferroui_geometry::Size {
                $crate::top_level_impl::TopLevelParent::top_level(self).client_size()
            }

            fn render_scaling(&self) -> f64 {
                $crate::top_level_impl::TopLevelParent::top_level(self).render_scaling()
            }

            fn surfaces(
                &self,
            ) -> Vec<std::sync::Arc<dyn ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface>> {
                $crate::top_level_impl::TopLevelParent::top_level(self).surfaces()
            }

            fn render_surfaces(
                &self,
            ) -> std::sync::Arc<
                dyn Fn() -> Vec<std::sync::Arc<dyn ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface>>
                    + Send
                    + Sync,
            > {
                $crate::top_level_impl::TopLevelParent::top_level(self).render_surfaces()
            }

            fn input(
                &self,
            ) -> Option<std::rc::Rc<dyn Fn(std::rc::Rc<ferroui_windowing_contracts::input::raw::PlatformRawInputEvent>)>> {
                $crate::top_level_impl::TopLevelParent::top_level(self).input()
            }

            fn set_input(
                &self,
                value: Option<std::rc::Rc<dyn Fn(std::rc::Rc<ferroui_windowing_contracts::input::raw::PlatformRawInputEvent>)>>,
            ) {
                $crate::top_level_impl::TopLevelParent::top_level(self).set_input(value)
            }

            fn chrome_hit_test(
                &self,
            ) -> Option<std::rc::Rc<dyn Fn(ferroui_geometry::Point) -> Option<ferroui_windowing_contracts::input::WindowDecorationsElementRole>>> {
                $crate::top_level_impl::TopLevelParent::top_level(self).chrome_hit_test()
            }

            fn set_chrome_hit_test(
                &self,
                value: Option<std::rc::Rc<dyn Fn(ferroui_geometry::Point) -> Option<ferroui_windowing_contracts::input::WindowDecorationsElementRole>>>,
            ) {
                $crate::top_level_impl::TopLevelParent::top_level(self).set_chrome_hit_test(value)
            }

            fn accessibility_root(
                &self,
            ) -> Option<std::rc::Rc<dyn Fn() -> Option<std::rc::Rc<dyn ferroui_accessibility_contracts::IAccessibilityNode>>>> {
                $crate::top_level_impl::TopLevelParent::top_level(self).accessibility_root()
            }

            fn set_accessibility_root(
                &self,
                value: Option<std::rc::Rc<dyn Fn() -> Option<std::rc::Rc<dyn ferroui_accessibility_contracts::IAccessibilityNode>>>>,
            ) {
                $crate::top_level_impl::TopLevelParent::top_level(self).set_accessibility_root(value)
            }

            fn paint(&self) -> Option<std::rc::Rc<dyn Fn(ferroui_geometry::Rect)>> {
                $crate::top_level_impl::TopLevelParent::top_level(self).paint()
            }

            fn set_paint(&self, value: Option<std::rc::Rc<dyn Fn(ferroui_geometry::Rect)>>) {
                $crate::top_level_impl::TopLevelParent::top_level(self).set_paint(value)
            }

            fn resized(
                &self,
            ) -> Option<std::rc::Rc<dyn Fn(ferroui_geometry::Size, ferroui_windowing_contracts::WindowResizeReason)>> {
                $crate::top_level_impl::TopLevelParent::top_level(self).resized()
            }

            fn set_resized(
                &self,
                value: Option<std::rc::Rc<dyn Fn(ferroui_geometry::Size, ferroui_windowing_contracts::WindowResizeReason)>>,
            ) {
                $crate::top_level_impl::TopLevelParent::top_level(self).set_resized(value)
            }

            fn scaling_changed(&self) -> Option<std::rc::Rc<dyn Fn(f64)>> {
                $crate::top_level_impl::TopLevelParent::top_level(self).scaling_changed()
            }

            fn set_scaling_changed(&self, value: Option<std::rc::Rc<dyn Fn(f64)>>) {
                $crate::top_level_impl::TopLevelParent::top_level(self).set_scaling_changed(value)
            }

            fn transparency_level_changed(
                &self,
            ) -> Option<std::rc::Rc<dyn Fn(ferroui_windowing_contracts::WindowTransparencyLevel)>> {
                $crate::top_level_impl::TopLevelParent::top_level(self).transparency_level_changed()
            }

            fn set_transparency_level_changed(
                &self,
                value: Option<std::rc::Rc<dyn Fn(ferroui_windowing_contracts::WindowTransparencyLevel)>>,
            ) {
                $crate::top_level_impl::TopLevelParent::top_level(self).set_transparency_level_changed(value)
            }

            fn point_to_client(&self, point: ferroui_geometry::PixelPoint) -> ferroui_geometry::Point {
                $crate::top_level_impl::TopLevelParent::top_level(self).point_to_client(point)
            }

            fn point_to_screen(&self, point: ferroui_geometry::Point) -> ferroui_geometry::PixelPoint {
                $crate::top_level_impl::TopLevelParent::top_level(self).point_to_screen(point)
            }

            fn client_to_screen_transform(&self) -> Option<ferroui_geometry::Matrix> {
                $crate::top_level_impl::TopLevelParent::top_level(self).client_to_screen_transform()
            }

            fn set_cursor(&self, cursor: Option<std::rc::Rc<dyn ferroui_windowing_contracts::platform::ICursorImpl>>) {
                $crate::top_level_impl::TopLevelParent::top_level(self).set_cursor(cursor)
            }

            fn closed(&self) -> Option<std::rc::Rc<dyn Fn()>> {
                $crate::top_level_impl::TopLevelParent::top_level(self).closed()
            }

            fn set_closed(&self, value: Option<std::rc::Rc<dyn Fn()>>) {
                $crate::top_level_impl::TopLevelParent::top_level(self).set_closed(value)
            }

            fn lost_focus(&self) -> Option<std::rc::Rc<dyn Fn()>> {
                $crate::top_level_impl::TopLevelParent::top_level(self).lost_focus()
            }

            fn set_lost_focus(&self, value: Option<std::rc::Rc<dyn Fn()>>) {
                $crate::top_level_impl::TopLevelParent::top_level(self).set_lost_focus(value)
            }

            fn create_popup(&self) -> Option<std::rc::Rc<dyn ferroui_windowing_contracts::platform::IPopupImpl>> {
                $crate::top_level_impl::TopLevelParent::create_popup_core(self)
            }

            fn set_transparency_level_hint(&self, transparency_levels: &[ferroui_windowing_contracts::WindowTransparencyLevel]) {
                $crate::top_level_impl::TopLevelParent::top_level(self)
                    .set_transparency_level_hint(transparency_levels)
            }

            fn transparency_level(&self) -> ferroui_windowing_contracts::WindowTransparencyLevel {
                $crate::top_level_impl::TopLevelParent::top_level(self).transparency_level()
            }

            fn set_system_backdrop(
                &self,
                backdrop: Option<&ferroui_windowing_contracts::system_backdrops::PlatformSystemBackdrop>,
            ) -> ferroui_windowing_contracts::system_backdrops::SystemBackdropSupport {
                $crate::top_level_impl::TopLevelParent::top_level(self).set_system_backdrop(backdrop)
            }

            fn acrylic_compensation_levels(&self) -> ferroui_windowing_contracts::AcrylicPlatformCompensationLevels {
                $crate::top_level_impl::TopLevelParent::top_level(self).acrylic_compensation_levels()
            }

            fn set_frame_theme_variant(
                &self,
                theme_variant: Option<ferroui_windowing_contracts::platform::PlatformThemeVariant>,
            ) {
                $crate::top_level_impl::TopLevelParent::set_frame_theme_variant_core(self, theme_variant)
            }

            fn as_any(&self) -> &dyn std::any::Any {
                self
            }

            $($extra)*
        }
    };
}
pub(crate) use impl_top_level_contract;

/// The shared top-level state of a top-level implementation of this
/// backend; `None` for an implementation of another backend.
pub fn top_level_of(top_level: &dyn ITopLevelImpl) -> Option<&Rc<TopLevelImpl>> {
    let any = top_level.as_any();
    if let Some(window) = any.downcast_ref::<crate::window_impl::WindowImpl>() {
        return Some(window.top_level());
    }
    if let Some(popup) = any.downcast_ref::<crate::popup_impl::PopupImpl>() {
        return Some(popup.top_level());
    }
    if let Some(embeddable) = any.downcast_ref::<crate::embeddable_top_level_impl::EmbeddableTopLevelImpl>() {
        return Some(embeddable.top_level());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_platform_core::FerroLocator;
    use ferroui_windowing_contracts::input::raw::{RawKeyEventType, RawPointerEventType};
    use ferroui_windowing_contracts::input::{Key, PhysicalKey, RawInputModifiers};

    /// A top-level without a native object (as after it is disposed), with
    /// an optional input callback that records what it is given. Creating the
    /// factory does not need a window server.
    fn top_level(with_input: bool) -> (Rc<TopLevelImpl>, Rc<RefCell<Vec<Rc<PlatformRawInputEvent>>>>) {
        let top_level = TopLevelImpl::new(create_ferro_native().expect("factory"));
        let received = Rc::new(RefCell::new(Vec::new()));
        if with_input {
            let sink = received.clone();
            top_level.set_input(Some(Rc::new(move |e| sink.borrow_mut().push(e))));
        }
        (top_level, received)
    }

    fn mouse(top_level: &TopLevelImpl, type_: FrnRawMouseEventType, device: FrnPointerDeviceType, swallow: bool) {
        top_level.raw_mouse_event(
            type_,
            device,
            42,
            FrnInputModifiers::Shift | FrnInputModifiers::LeftMouseButton,
            FrnPoint { x: 10.5, y: 20.25 },
            FrnVector { x: 1.0, y: -2.0 },
            0.75,
            0.1,
            0.2,
            &|_, _, _| swallow,
        );
    }

    #[test]
    fn pointer_events_become_raw_pointer_args() {
        let _dispatcher = Dispatcher::unit_test_scope();
        let _scope = FerroLocator::enter_scope();
        let (top_level, received) = top_level(true);

        mouse(&top_level, FrnRawMouseEventType::LeftButtonDown, FrnPointerDeviceType::Mouse, false);

        let received = received.borrow();
        assert_eq!(received.len(), 1);
        let PlatformRawInputEventKind::Pointer(e) = received[0].kind() else {
            panic!("pointer args");
        };
        assert_eq!(e.event_type, RawPointerEventType::LeftButtonDown);
        assert_eq!(e.point.position, Point::new(10.5, 20.25));
        assert_eq!(e.input_modifiers, RawInputModifiers::SHIFT | RawInputModifiers::LEFT_MOUSE_BUTTON);
        assert_eq!(received[0].timestamp(), 42);
        assert_eq!(e.point.pressure, 0.75);
        assert_eq!(e.point.x_tilt, 0.1);
        assert_eq!(e.point.y_tilt, 0.2);
        assert_eq!(received[0].device_kind(), InputDeviceKind::Mouse);
    }

    #[test]
    fn pen_events_come_from_the_pen_device() {
        let _dispatcher = Dispatcher::unit_test_scope();
        let _scope = FerroLocator::enter_scope();
        let (top_level, received) = top_level(true);

        mouse(&top_level, FrnRawMouseEventType::Move, FrnPointerDeviceType::Pen, false);

        let received = received.borrow();
        let PlatformRawInputEventKind::Pointer(e) = received[0].kind() else {
            panic!("pointer args");
        };
        assert_eq!(e.event_type, RawPointerEventType::Move);
        assert_eq!(received[0].device_kind(), InputDeviceKind::Pen);
    }

    #[test]
    #[cfg(feature = "platform-wheel-delta")]
    fn platform_wheel_extension_preserves_bits_and_emits_once() {
        let _dispatcher = Dispatcher::unit_test_scope();
        let _scope = FerroLocator::enter_scope();
        let (top_level, received) = top_level(true);
        struct Parent(Rc<TopLevelImpl>);
        impl TopLevelParent for Parent {
            fn top_level(&self) -> &Rc<TopLevelImpl> { &self.0 }
            fn create_popup_core(&self) -> Option<Rc<dyn IPopupImpl>> { None }
        }
        let callbacks: ComPtr<IFrnTopLevelEvents> = ferroui_microcom::make_com_with(
            TopLevelEvents(Rc::new(Parent(top_level))),
            [ferroui_microcom::InterfaceEntry::of::<IFrnTopLevelWheelEvents>()],
        );
        let extension = callbacks.cast::<IFrnTopLevelWheelEvents>().expect("optional wheel extension");
        let below = f64::from_bits(15.0_f64.to_bits() - 1);
        for (index, (y, precise)) in [(15.0, true), (below, true), (-2.25, false)].into_iter().enumerate() {
            let speed = if precise { 50.0 } else { 5.0 };
            extension.raw_mouse_wheel_event(
                index as u64, FrnInputModifiers::Shift, FrnPoint { x: 1.5, y: 2.5 },
                FrnVector { x: 1.0 / speed, y: y / speed },
                FrnVector { x: 1.0, y }, precise,
            );
        }
        let received = received.borrow();
        assert_eq!(received.len(), 3);
        for (index, (y, precise)) in [(15.0, true), (below, true), (-2.25, false)].into_iter().enumerate() {
            let PlatformRawInputEventKind::Wheel(e) = received[index].kind() else {
                panic!("wheel event");
            };
            let speed = if precise { 50.0 } else { 5.0 };
            assert_eq!(e.delta, Vector::new(1.0 / speed, y / speed));
            assert_eq!(e.platform_delta, Some(PlatformWheelDelta::MacOS { delta: Vector::new(1.0, y), is_precise: precise }));
            assert_eq!(received[index].timestamp(), index as u64);
            assert_eq!(e.point.position, Point::new(1.5, 2.5));
            assert_eq!(e.input_modifiers, RawInputModifiers::SHIFT);
        }
    }

    #[test]
    #[cfg(feature = "platform-wheel-delta")]
    fn platform_wheel_extension_ignores_missing_input_callback() {
        let _dispatcher = Dispatcher::unit_test_scope();
        let _scope = FerroLocator::enter_scope();
        let (top_level, received) = top_level(false);
        top_level.raw_mouse_wheel_event(0, FrnInputModifiers(0),
            FrnPoint { x: 0.0, y: 0.0 }, FrnVector { x: 0.3, y: 0.3 },
            FrnVector { x: 15.0, y: 15.0 }, true);
        assert!(received.borrow().is_empty());
    }

    #[cfg(feature = "trackpad-scroll")]
    #[test]
    fn scroll_phase_events_carry_the_gesture_of_the_trackpad() {
        use ferroui_windowing_contracts::input::PointerWheelPhase;
        let _dispatcher = Dispatcher::unit_test_scope();
        let _scope = FerroLocator::enter_scope();
        let (top_level, received) = top_level(true);
        struct Parent(Rc<TopLevelImpl>);
        impl TopLevelParent for Parent {
            fn top_level(&self) -> &Rc<TopLevelImpl> {
                &self.0
            }
            fn create_popup_core(&self) -> Option<Rc<dyn IPopupImpl>> {
                None
            }
        }
        // The events object of every top level answers the scroll phase extension.
        let callbacks = TopLevelEvents::for_parent::<IFrnTopLevelEvents>(Rc::new(Parent(top_level)));
        let extension = callbacks.cast::<IFrnTopLevelScrollPhaseEvents>().expect("scroll phase extension");
        let send = |time: u64, dy: f64, phase: i32, momentum: i32| {
            extension.raw_scroll_wheel_event(
                time,
                FrnInputModifiers(0),
                FrnPoint { x: 1.0, y: 2.0 },
                FrnVector { x: 0.0, y: dy / 50.0 },
                FrnVector { x: 0.0, y: dy },
                true,
                phase,
                momentum,
            );
        };
        // A mouse wheel, a contact (began, changed, ended without a delta) and an end that
        // belongs to no gesture and scrolls by nothing, which is dropped.
        send(1, 10.0, 0, 0);
        send(2, 5.0, 1, 0);
        send(18, 5.0, 4, 0);
        send(26, 0.0, 8, 0);
        send(30, 0.0, 0, 8);
        let received = received.borrow();
        assert_eq!(received.len(), 4);
        let wheel = |index: usize| match received[index].kind() {
            PlatformRawInputEventKind::Wheel(w) => w,
            _ => panic!("wheel event"),
        };
        assert_eq!(wheel(0).gesture, None);
        assert_eq!(wheel(0).delta, Vector::new(0.0, 0.2));
        let began = wheel(1).gesture.expect("began");
        assert_eq!(began.phase, PointerWheelPhase::Began);
        assert_eq!(wheel(2).gesture.map(|g| (g.id, g.phase)), Some((began.id, PointerWheelPhase::Changed)));
        assert_eq!(wheel(2).gesture.map(|g| g.velocity), Some(Vector::new(0.0, 5.0 / 0.016)));
        assert_eq!(wheel(3).gesture.map(|g| (g.id, g.phase)), Some((began.id, PointerWheelPhase::Ended)));
        assert_eq!(wheel(3).delta, Vector::default());
    }

    #[test]
    fn wheel_and_gesture_events_carry_their_delta() {
        let _dispatcher = Dispatcher::unit_test_scope();
        let _scope = FerroLocator::enter_scope();
        let (top_level, received) = top_level(true);

        // Wheel and gestures are never offered to the chrome hit test.
        mouse(&top_level, FrnRawMouseEventType::Wheel, FrnPointerDeviceType::Mouse, true);
        mouse(&top_level, FrnRawMouseEventType::Magnify, FrnPointerDeviceType::Mouse, true);
        mouse(&top_level, FrnRawMouseEventType::Rotate, FrnPointerDeviceType::Mouse, true);
        mouse(&top_level, FrnRawMouseEventType::Swipe, FrnPointerDeviceType::Mouse, true);

        let received = received.borrow();
        assert_eq!(received.len(), 4);
        let PlatformRawInputEventKind::Wheel(wheel) = received[0].kind() else {
            panic!("wheel args");
        };
        assert_eq!(wheel.delta, Vector::new(1.0, -2.0));
        assert_eq!(wheel.platform_delta, None);
        assert_eq!(wheel.point.position, Point::new(10.5, 20.25));
        for (index, type_) in
            [(1, RawPointerEventType::Magnify), (2, RawPointerEventType::Rotate), (3, RawPointerEventType::Swipe)]
        {
            let PlatformRawInputEventKind::Gesture(gesture) = received[index].kind() else {
                panic!("gesture args");
            };
            assert_eq!(gesture.event_type, type_);
            assert_eq!(gesture.delta, Vector::new(1.0, -2.0));
        }
    }

    #[test]
    fn chrome_hit_test_can_swallow_pointer_events() {
        let _dispatcher = Dispatcher::unit_test_scope();
        let _scope = FerroLocator::enter_scope();
        let (top_level, received) = top_level(true);

        mouse(&top_level, FrnRawMouseEventType::LeftButtonDown, FrnPointerDeviceType::Mouse, true);
        assert!(received.borrow().is_empty());

        // A type the toolkit does not know is dropped.
        mouse(&top_level, FrnRawMouseEventType(99), FrnPointerDeviceType::Mouse, false);
        assert!(received.borrow().is_empty());
    }

    #[test]
    fn key_and_text_events_report_whether_they_were_handled() {
        let _dispatcher = Dispatcher::unit_test_scope();
        let _scope = FerroLocator::enter_scope();
        let (top_level, received) = top_level(true);

        let handled = top_level.raw_key_event(
            FrnRawKeyEventType::KeyUp,
            7,
            FrnInputModifiers::Windows,
            FrnKey::FrnKeyA,
            FrnPhysicalKey::FrnPhysicalKeyA,
            Some("a".to_string()),
            None,
            None,
            FrnKeyEventInfo {
                has_consumed_modifiers: false,
                consumed_modifiers: FrnInputModifiers::FrnInputModifiersNone,
                has_native_key_code: false,
                native_key_code: 0,
                native_modifiers: 0,
            },
        );
        assert!(!handled);
        assert!(!top_level.raw_text_input_event(8, "ä", false));

        {
            let received = received.borrow();
            let PlatformRawInputEventKind::Key(key) = received[0].kind() else {
                panic!("key args");
            };
            assert_eq!(key.event_type, RawKeyEventType::KeyUp);
            assert_eq!(key.key, Key::A);
            assert_eq!(key.physical_key, PhysicalKey::A);
            assert_eq!(key.modifiers, RawInputModifiers::META);
            assert_eq!(key.key_symbol.as_deref(), Some("a"));
            assert_eq!(received[0].timestamp(), 7);
            let PlatformRawInputEventKind::Text(text) = received[1].kind() else {
                panic!("text args");
            };
            assert_eq!(text.text, "ä");
        }

        top_level.set_input(Some(Rc::new(|e| e.set_handled(true))));
        assert!(top_level.raw_key_event(
            FrnRawKeyEventType::KeyDown,
            9,
            FrnInputModifiers::FrnInputModifiersNone,
            FrnKey::FrnKeyEscape,
            FrnPhysicalKey::FrnPhysicalKeyNone,
            None,
            None,
            None,
            FrnKeyEventInfo {
                has_consumed_modifiers: false,
                consumed_modifiers: FrnInputModifiers::FrnInputModifiersNone,
                has_native_key_code: false,
                native_key_code: 0,
                native_modifiers: 0,
            },
        ));
        assert!(top_level.raw_text_input_event(10, "x", false));
    }

    #[test]
    fn drag_events_need_a_data_transfer() {
        let _dispatcher = Dispatcher::unit_test_scope();
        let _scope = FerroLocator::enter_scope();
        let (top_level, received) = top_level(true);

        let effects = top_level.on_drag_event(
            FrnDragEventType::Enter,
            FrnPoint { x: 1.0, y: 2.0 },
            FrnInputModifiers::FrnInputModifiersNone,
            FrnDragDropEffects::Copy,
            None,
            std::ptr::null_mut(),
        );
        assert_eq!(effects, FrnDragDropEffects::None);
        assert!(received.borrow().is_empty());
    }

    #[test]
    fn nothing_is_delivered_without_an_input_callback() {
        let _dispatcher = Dispatcher::unit_test_scope();
        let _scope = FerroLocator::enter_scope();
        let (top_level, received) = top_level(false);

        mouse(&top_level, FrnRawMouseEventType::Move, FrnPointerDeviceType::Mouse, false);
        assert!(!top_level.raw_text_input_event(1, "x", false));
        assert!(!top_level.raw_key_event(
            FrnRawKeyEventType::KeyDown,
            1,
            FrnInputModifiers::FrnInputModifiersNone,
            FrnKey::FrnKeyA,
            FrnPhysicalKey::FrnPhysicalKeyA,
            None,
            None,
            None,
            FrnKeyEventInfo {
                has_consumed_modifiers: false,
                consumed_modifiers: FrnInputModifiers::FrnInputModifiersNone,
                has_native_key_code: false,
                native_key_code: 0,
                native_modifiers: 0,
            },
        ));
        assert!(received.borrow().is_empty());
    }

    #[test]
    fn transparency_level_hint_picks_the_first_supported_level() {
        let _dispatcher = Dispatcher::unit_test_scope();
        let _scope = FerroLocator::enter_scope();
        let (top_level, _received) = top_level(false);
        let changes = Rc::new(RefCell::new(Vec::new()));
        let sink = changes.clone();
        top_level.set_transparency_level_changed(Some(Rc::new(move |level| sink.borrow_mut().push(level))));

        // Mica and Blur are not supported on macOS; AcrylicBlur is.
        top_level.set_transparency_level_hint(&[
            WindowTransparencyLevel::mica(),
            WindowTransparencyLevel::blur(),
            WindowTransparencyLevel::acrylic_blur(),
            WindowTransparencyLevel::transparent(),
        ]);
        assert_eq!(top_level.transparency_level(), WindowTransparencyLevel::acrylic_blur());

        // The current level is skipped, so the next supported one is taken.
        top_level
            .set_transparency_level_hint(&[WindowTransparencyLevel::acrylic_blur(), WindowTransparencyLevel::transparent()]);
        assert_eq!(top_level.transparency_level(), WindowTransparencyLevel::transparent());

        // Nothing supported: back to None.
        top_level.set_transparency_level_hint(&[WindowTransparencyLevel::mica()]);
        assert_eq!(top_level.transparency_level(), WindowTransparencyLevel::none());

        // Already None: no change is reported.
        top_level.set_transparency_level_hint(&[WindowTransparencyLevel::none()]);
        assert_eq!(
            *changes.borrow(),
            [
                WindowTransparencyLevel::acrylic_blur(),
                WindowTransparencyLevel::transparent(),
                WindowTransparencyLevel::none()
            ]
        );
    }

    #[test]
    fn a_top_level_without_native_object_answers_with_defaults() {
        let _dispatcher = Dispatcher::unit_test_scope();
        let _scope = FerroLocator::enter_scope();
        let (top_level, _received) = top_level(false);

        assert_eq!(top_level.desktop_scaling(), 1.0);
        assert!(top_level.native().is_none());
        assert!(top_level.handle().is_none());
        assert_eq!(top_level.client_size(), Size::default());
        assert!(top_level.surfaces().is_empty());
        assert!((top_level.render_surfaces())().is_empty());
        assert_eq!(top_level.point_to_client(PixelPoint::new(3, 4)), Point::default());
        assert_eq!(top_level.point_to_screen(Point::new(3.0, 4.0)), PixelPoint::default());
        assert_eq!(top_level.acrylic_compensation_levels(), AcrylicPlatformCompensationLevels::new(1.0, 0.0, 0.0));
        // No-ops without a native object.
        top_level.invalidate();
        top_level.set_cursor(None);
    }

    #[test]
    fn accessibility_root_returns_registered_node() {
        let _dispatcher = Dispatcher::unit_test_scope();
        let _scope = FerroLocator::enter_scope();
        let (top_level, _) = top_level(false);
        assert!(top_level.get_accessibility_root().is_none());

        let root = ferroui_controls::Border::new();
        let expected = ferroui_controls::automation::accessibility_node_for_peer(
            &ferroui_controls::automation::peers::ControlAutomationPeer::create_peer_for_element(&root),
        );
        let node = expected.clone();
        top_level.set_accessibility_root(Some(Rc::new(move || Some(node.clone()))));
        assert_eq!(top_level.get_accessibility_root().map(|n| n.node_id()), Some(expected.node_id()));
    }

    // Not from upstream: the surfaces of a top-level are objects of their
    // own, shared with the thread that renders.
    #[test]
    fn the_render_surfaces_are_shared_between_threads() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<TopLevelFramebufferSurface>();
        assert_send_sync::<MetalPlatformSurface>();
    }

    struct CountingRenderTarget(Rc<Cell<u32>>);

    impl IFrnSoftwareRenderTargetImpl for CountingRenderTarget {
        fn set_frame(&self, _fb: *mut FrnFramebuffer) -> Result<(), HResult> {
            self.0.set(self.0.get() + 1);
            Ok(())
        }
    }

    fn scene_info() -> RenderTargetSceneInfo {
        RenderTargetSceneInfo::new(
            ferroui_geometry::PixelSize::new(1, 1),
            1.0,
            ferroui_graphics_contracts::CompositionTransparencyLevel::None,
        )
    }

    // Not from upstream: the framebuffer render target sizes a frame with
    // what the top-level saved in the surface.
    #[test]
    fn a_frame_is_sized_with_the_metrics_of_the_surface() {
        let frames = Rc::new(Cell::new(0));
        let state = FramebufferSurfaceState::new(Size::new(10.0, 5.0), 2.0);
        let target = FramebufferRenderTarget::new(
            state.clone(),
            IFrnSoftwareRenderTarget::from_impl(CountingRenderTarget(frames.clone())),
        );

        let (framebuffer, properties) = target.lock(&scene_info());
        assert_eq!(framebuffer.size(), ferroui_geometry::PixelSize::new(20, 10));
        assert_eq!(framebuffer.dpi(), Vector::new(192.0, 192.0));
        assert_eq!(properties, FramebufferLockProperties::default());
        assert!(!target.retains_frame_contents());
        assert_eq!(frames.get(), 0);
        framebuffer.dispose();
        assert_eq!(frames.get(), 1);

        *lock_shared(&state.metrics) = (Size::new(0.0, 0.0), 1.0);
        let (framebuffer, _) = target.lock(&scene_info());
        assert_eq!(framebuffer.size(), ferroui_geometry::PixelSize::new(1, 1));
        framebuffer.dispose();
        assert_eq!(frames.get(), 2);
    }

    #[test]
    fn a_frame_is_not_presented_once_the_top_level_is_gone_or_the_target_is_disposed() {
        let frames = Rc::new(Cell::new(0));
        let state = FramebufferSurfaceState::new(Size::new(4.0, 4.0), 1.0);
        let target = FramebufferRenderTarget::new(
            state.clone(),
            IFrnSoftwareRenderTarget::from_impl(CountingRenderTarget(frames.clone())),
        );

        // The top-level is disposed while a frame is being drawn.
        let (framebuffer, _) = target.lock(&scene_info());
        state.alive.store(false, Ordering::Release);
        framebuffer.dispose();
        assert_eq!(frames.get(), 0);

        // The render target is disposed while a frame is being drawn.
        state.alive.store(true, Ordering::Release);
        let (framebuffer, _) = target.lock(&scene_info());
        target.dispose();
        framebuffer.dispose();
        assert_eq!(frames.get(), 0);
    }

    #[test]
    #[should_panic(expected = "Cannot access a disposed object: FramebufferRenderTarget")]
    fn a_disposed_framebuffer_render_target_cannot_be_locked() {
        let state = FramebufferSurfaceState::new(Size::new(4.0, 4.0), 1.0);
        let target = FramebufferRenderTarget::new(
            state,
            IFrnSoftwareRenderTarget::from_impl(CountingRenderTarget(Rc::new(Cell::new(0)))),
        );
        target.dispose();
        let _ = target.lock(&scene_info());
    }
}
