//! The top-level of a view: a surface view of the Java layer, rendered to
//! through EGL or the buffer of its native window.

use super::framebuffer_manager::FramebufferManager;
use super::invalidation_aware_surface_view::{
    InvalidationAwareSurfaceView, SurfaceProperties, SurfaceShared, SurfaceViewHandle,
};
#[cfg(feature = "autofill")]
use crate::android_platform::AndroidPlatform;
use crate::android_view_control_handle::AndroidViewControlHandle;
use crate::ferro_access_helper::FerroAccessHelper;
use crate::ferro_activity::FerroActivity;
use crate::i_android_navigation_service::IActivityNavigationService;
use crate::i_init_editor_info::InitEditorInfo;
use crate::interop::java::{
    call_static_int, call_static_long, call_static_void, is_instance_of, JavaClass, JavaObject, JavaValue,
};
use crate::interop::natives::{next_handle, sdk_int, FERRO_ACTIVITY, PLATFORM_HELPER};
use crate::interop::ndk::NativeWindow;
#[cfg(feature = "autofill")]
use crate::platform::android_autofill::{AndroidAutofill, ViewAutofill};
#[cfg(feature = "passkeys")]
use crate::platform::android_credentials::AndroidCredentials;
use crate::platform::android_drag_drop::AndroidDragDrop;
use crate::platform::android_insets_manager::{ActivityInsetsWindow, IInsetsTopLevel};
use crate::platform::android_launcher::AndroidLauncher;
#[cfg(feature = "alerts")]
use crate::platform::android_platform_dialog::{AndroidPlatformDialog, ViewAlertHost};
use crate::platform::android_platform_feedback::{AndroidPlatformFeedback, ViewFeedback};
use crate::platform::android_platform_menu::{AndroidPlatformMenu, ViewMenuHost};
#[cfg(feature = "system-pickers")]
use crate::platform::android_platform_pickers::{AndroidPlatformPickers, ViewPickerHost};
#[cfg(feature = "share")]
use crate::platform::android_share::{ActivityShareHost, AndroidShare};
use crate::platform::android_text_magnifier::{AndroidTextMagnifier, ViewMagnifier};
use crate::platform::android_text_menu::{begin_process_text, AndroidTextMenu, ViewTextMenu};
use crate::platform::clipboard_impl::ClipboardImpl;
use crate::platform::input::android_input_method::{AndroidInputMethod, IInputMethodHost, ViewInputMethodHost};
use crate::platform::input::text_edit_buffer::IInputConnectionTopLevel;
use crate::platform::specific::helpers::android_keyboard_events_helper::{
    AndroidKeyboardEventsHelper, IKeyboardEventsTopLevel,
};
use crate::platform::specific::helpers::android_motion_events_helper::{
    AndroidMotionEventsHelper, IMotionEventsTopLevel,
};
use crate::platform::storage::android_storage_provider::AndroidStorageProvider;
use crate::platform::{
    AndroidInsetsManager, AndroidNativeControlHostImpl, AndroidScreens, AndroidSystemNavigationManagerImpl,
};
use ferroui_accessibility_contracts::IAccessibilityNode;
use ferroui_geometry::{PixelPoint, PixelSize, Point, Rect, Size};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_opengl::egl::{
    EglGlPlatformSurface, IEglWindowGlPlatformSurfaceInfo, IEglWindowGlPlatformSurfaceInfoWithWaitPolicy,
};
use ferroui_platform_core::{FerroLocator, IDisposable, IOptionalFeatureProvider, IPlatformHandle, LocatorExtensions};
use ferroui_windowing_contracts::input::platform::{Clipboard, IClipboard};
use ferroui_windowing_contracts::input::text_input::ITextInputMethodImpl;
use ferroui_windowing_contracts::input::{
    InputDeviceId, InputDeviceKind, PlatformRawInputEvent, PlatformRawInputEventKind, PlatformRawTextEvent, WindowId,
};
#[cfg(feature = "alerts")]
use ferroui_windowing_contracts::platform::IPlatformDialogImpl;
#[cfg(feature = "system-pickers")]
use ferroui_windowing_contracts::platform::IPlatformPickerImpl;
use ferroui_windowing_contracts::platform::{
    AcrylicPlatformCompensationLevels, ICursorImpl, IInputPane, IInsetsManager, INativeControlHostImpl,
    IPlatformFeedback, IPlatformMenuImpl, IPlatformSettings, IPopupImpl, IScreenImpl, ISystemNavigationManagerImpl,
    ITextMagnifierImpl, ITextMenuImpl, ITopLevelImpl, PlatformThemeVariant, SystemBarTheme, WindowResizeReason,
    WindowTransparencyLevel,
};
use ferroui_windowing_contracts::storage::{ILauncher, IStorageProvider};
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle,
    RawDisplayHandle, RawWindowHandle, WindowHandle,
};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex, PoisonError};

/// Extra feature provider hook for [`TopLevelImpl::try_get_feature`] (used by
/// `ferroui-platform-integration::android` to expose `Compositor` and `IPrintProvider`).
pub type AndroidExtraFeatureProvider = Rc<dyn Fn(&TopLevelImpl, TypeId) -> Option<Rc<dyn Any>>>;

/// Hook invoked by [`TopLevelImpl::on_surface_redraw_needed_async`] to synchronize async
/// surface redraw completion with a compositor commit. Returns `true` if handled (the hook
/// takes responsibility for invoking `drawing_finished`).
pub type AndroidRedrawNeededAsyncHook = Rc<dyn Fn(&TopLevelImpl, Box<dyn FnOnce() + Send>) -> bool>;

/// Hook invoked when the Android IME requests `IME_ACTION_NEXT` focus advancement on a window.
pub type AndroidMoveFocusNextHook = Rc<dyn Fn(WindowId)>;

ferroui_platform_core::ferro_thread_local! {
    static TOP_LEVELS: RefCell<HashMap<i64, Weak<TopLevelImpl>>> = RefCell::new(HashMap::new());
    static INSETS_MANAGERS: RefCell<HashMap<i64, Weak<AndroidInsetsManager>>> = RefCell::new(HashMap::new());
    static EXTRA_FEATURE_PROVIDERS: RefCell<Vec<AndroidExtraFeatureProvider>> = const { RefCell::new(Vec::new()) };
    static REDRAW_NEEDED_ASYNC_HOOK: RefCell<Option<AndroidRedrawNeededAsyncHook>> = const { RefCell::new(None) };
    static MOVE_FOCUS_NEXT_HOOK: RefCell<Option<AndroidMoveFocusNextHook>> = const { RefCell::new(None) };
}

/// Registers an extra feature provider consulted by [`TopLevelImpl::try_get_feature`].
pub fn register_android_extra_feature_provider(provider: AndroidExtraFeatureProvider) {
    EXTRA_FEATURE_PROVIDERS.with(|providers| providers.borrow_mut().push(provider));
}

/// Clears all registered extra feature providers.
pub fn clear_android_extra_feature_providers() {
    EXTRA_FEATURE_PROVIDERS.with(|providers| providers.borrow_mut().clear());
}

/// Registers (or clears) the hook handling `SurfaceHolder.Callback2.surfaceRedrawNeededAsync`.
pub fn register_android_redraw_needed_async_hook(hook: Option<AndroidRedrawNeededAsyncHook>) {
    REDRAW_NEEDED_ASYNC_HOOK.with(|slot| *slot.borrow_mut() = hook);
}

/// Registers (or clears) the hook invoked when `IME_ACTION_NEXT` asks to move focus forward.
pub fn register_android_move_focus_next_hook(hook: Option<AndroidMoveFocusNextHook>) {
    MOVE_FOCUS_NEXT_HOOK.with(|slot| *slot.borrow_mut() = hook);
}

type Callback<T> = RefCell<Option<Rc<T>>>;

/// The window of the surface as EGL is given it.
///
/// The members are read by the thread that renders. The window, its size
/// and its scaling are remembered from the last time the surface had a
/// window, with a reference to that window: a frame that begins while the
/// surface is being destroyed still names a live window and the size its
/// surface was created with, instead of a window that is gone.
struct EglSurfaceInfo {
    surface: Arc<SurfaceShared>,
    last: Mutex<Option<(NativeWindow, PixelSize, f64)>>,
}

impl EglSurfaceInfo {
    fn current(&self) -> Option<(isize, PixelSize, f64)> {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(window) = self.surface.native_window() {
            *last = Some((window, self.surface.size(), self.surface.scaling()));
        }
        last.as_ref().map(|(window, size, scaling)| (window.handle(), *size, *scaling))
    }

    /// Drops the retained `NativeWindow` reference once `surfaceDestroyed` has completed so the
    /// SurfaceFlinger `BufferQueue` is not pinned while the activity is backgrounded.
    fn clear_last(&self) {
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl IEglWindowGlPlatformSurfaceInfo for EglSurfaceInfo {
    fn handle(&self) -> isize {
        self.current().map_or(0, |(handle, _, _)| handle)
    }

    fn size(&self) -> PixelSize {
        self.current().map_or(PixelSize::default(), |(_, size, _)| size)
    }

    fn scaling(&self) -> f64 {
        self.current().map_or(0.0, |(_, _, scaling)| scaling)
    }

    fn as_info_with_wait_policy(&self) -> Option<&dyn IEglWindowGlPlatformSurfaceInfoWithWaitPolicy> {
        Some(self)
    }
}

impl IEglWindowGlPlatformSurfaceInfoWithWaitPolicy for EglSurfaceInfo {
    fn skip_waits(&self) -> bool {
        true
    }
}

/// The EGL surface of the top-level, which is ready while the surface has a
/// window. (The surface of the OpenGL crate is always ready; a render
/// target is not created for a surface that does not exist yet.)
struct EglWindowSurface {
    surface: Arc<SurfaceShared>,
    gl: Arc<EglGlPlatformSurface>,
}

impl IPlatformRenderSurface for EglWindowSurface {
    fn is_ready(&self) -> bool {
        self.surface.has_native_window()
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        self.gl.try_get_surface_kind(kind)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

pub struct TopLevelImpl {
    window_id: WindowId,
    text_device_id: InputDeviceId,
    id: i64,
    context: JavaObject,
    keyboard_helper: AndroidKeyboardEventsHelper,
    text_input_method: Rc<AndroidInputMethod>,
    text_input_host: Rc<ViewInputMethodHost>,
    system_navigation_manager: Rc<AndroidSystemNavigationManagerImpl>,
    native_control_host: Rc<AndroidNativeControlHostImpl>,
    overlay_surface_provider: RefCell<Option<Rc<crate::platform::AndroidOverlaySurfaceProvider>>>,
    feedback: Rc<AndroidPlatformFeedback>,
    /// The floating text toolbar of the system (#1793).
    text_menu: Rc<AndroidTextMenu>,
    /// The autofill framework of the system (#1818), created when a text box first takes part;
    /// the `autofill` feature.
    #[cfg(feature = "autofill")]
    autofill: std::cell::OnceCell<Rc<AndroidAutofill>>,
    /// The magnifier of the system over dragged text handles, from API 28 (#1794).
    text_magnifier: Option<Rc<AndroidTextMagnifier>>,
    clipboard: Rc<Clipboard>,
    /// The drags over the surface view and the drags it starts.
    drag_drop: RefCell<Option<Rc<AndroidDragDrop>>>,
    storage_provider: Option<Rc<dyn IStorageProvider>>,
    launcher: Option<Rc<AndroidLauncher>>,
    pointer_helper: AndroidMotionEventsHelper,
    insets_manager: Option<Rc<AndroidInsetsManager>>,
    /// The Java view of the top level, for the services created on first use.
    ferro_view: JavaObject,
    /// The theme variant of the frame the application asked for (`set_frame_theme_variant`);
    /// `None` follows the system.
    frame_theme_variant: Rc<Cell<Option<PlatformThemeVariant>>>,
    /// The dialogs of the platform, created on first use (#1864); the `alerts` feature.
    #[cfg(feature = "alerts")]
    platform_dialog: std::cell::OnceCell<Rc<AndroidPlatformDialog>>,
    /// The menus of the platform, created on first use (#1860).
    platform_menu: std::cell::OnceCell<Rc<AndroidPlatformMenu>>,
    /// The Sharesheet of the platform, created on first use (#1847); the `share` feature.
    #[cfg(feature = "share")]
    share: std::cell::OnceCell<Rc<AndroidShare>>,
    /// The pickers of the platform, created on first use (#1853); the `system-pickers` feature.
    #[cfg(feature = "system-pickers")]
    pickers: std::cell::OnceCell<Rc<AndroidPlatformPickers>>,
    screens: Rc<AndroidScreens>,
    view: RefCell<Option<Rc<InvalidationAwareSurfaceView>>>,
    transparency_level: Cell<WindowTransparencyLevel>,
    surfaces: Vec<Arc<dyn IPlatformRenderSurface>>,
    handle: Rc<dyn IPlatformHandle>,
    access_helper: RefCell<Option<Weak<FerroAccessHelper>>>,
    accessibility_root: Callback<dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>>,
    /// Where the view is on the screen, in pixels, from its last layout.
    position: Cell<PixelPoint>,
    // The two fields of the surface view class of the reference.
    old_size: Cell<Size>,
    old_scaling: Cell<f64>,
    focus_change: Callback<dyn Fn(bool)>,

    input: Callback<dyn Fn(Rc<PlatformRawInputEvent>)>,
    paint: Callback<dyn Fn(Rect)>,
    resized: Callback<dyn Fn(Size, WindowResizeReason)>,
    scaling_changed: Callback<dyn Fn(f64)>,
    transparency_level_changed: Callback<dyn Fn(WindowTransparencyLevel)>,
    closed: Callback<dyn Fn()>,
    lost_focus: Callback<dyn Fn()>,
}

impl TopLevelImpl {
    /// The Android `Context` associated with this top-level.
    pub fn context(&self) -> &JavaObject {
        &self.context
    }

    /// The Java `FerroView` associated with this top-level.
    pub fn ferro_view(&self) -> &JavaObject {
        &self.ferro_view
    }

    /// Wires the view's accessibility helper so [`ITopLevelImpl::set_accessibility_root`] updates it.
    pub(crate) fn set_access_helper(&self, helper: Weak<FerroAccessHelper>) {
        *self.access_helper.borrow_mut() = Some(helper);
    }

    /// The view was laid out at `position` on the screen (`getLocationOnScreen`), which the
    /// conversions between the screen and the client area use.
    pub(crate) fn set_position_on_screen(&self, position: PixelPoint) {
        self.position.set(position);
    }

    /// The floating text toolbar of this top level (#1793).
    pub(crate) fn text_menu(&self) -> &Rc<AndroidTextMenu> {
        &self.text_menu
    }

    /// The autofill of this top level (#1818), when a text box has taken part.
    #[cfg(feature = "autofill")]
    pub(crate) fn autofill_if_created(&self) -> Option<&Rc<AndroidAutofill>> {
        self.autofill.get()
    }

    /// The autofill of this top level, created on first use; `None` below Android 8.0 (API 26),
    /// which has no autofill framework.
    #[cfg(feature = "autofill")]
    fn autofill_service(&self) -> Option<&Rc<AndroidAutofill>> {
        if sdk_int() < 26 {
            return None;
        }
        Some(self.autofill.get_or_init(|| {
            let web_domain = AndroidPlatform::options().and_then(|options| options.autofill_web_domain.clone());
            Rc::new(AndroidAutofill::new(Box::new(ViewAutofill::new(self.ferro_view.clone())), web_domain))
        }))
    }

    /// A text action of another application starts from the toolbar (#1808): the request code to
    /// start it for a result with, or `0` to start it read-only.
    pub(crate) fn begin_process_text(&self) -> i32 {
        begin_process_text(&self.text_menu, &self.context)
    }

    /// Creates the top-level of the Java view `ferro_view` in `context`,
    /// with its surface view.
    pub(crate) fn new(ferro_view: &JavaObject, context: &JavaObject, place_on_top: bool) -> Rc<TopLevelImpl> {
        let id = next_handle();
        let view = InvalidationAwareSurfaceView::new(context, id, place_on_top);
        let shared = view.shared().clone();

        let is_activity = is_instance_of(context, "android/app/Activity");
        // `context as IActivityNavigationService`: the activity of this backend the context is.
        let navigation_service = FerroActivity::from_java(context)
            .map(|activity| activity as Rc<dyn IActivityNavigationService>);
        let system_navigation_manager = AndroidSystemNavigationManagerImpl::new(navigation_service);
        let text_input_host = Rc::new(ViewInputMethodHost::new(ferro_view.clone(), context));
        let text_input_method = {
            let host: Rc<dyn IInputMethodHost> = text_input_host.clone();
            AndroidInputMethod::new(host, sdk_int())
        };

        let feedback =
            Rc::new(AndroidPlatformFeedback::new(Box::new(ViewFeedback::new(ferro_view.clone())), sdk_int()));
        let text_menu = Rc::new(AndroidTextMenu::new(Box::new(ViewTextMenu::new(ferro_view.clone()))));
        let text_magnifier = AndroidTextMagnifier::is_supported(sdk_int())
            .then(|| Rc::new(AndroidTextMagnifier::new(Box::new(ViewMagnifier::new(ferro_view.clone())))));
        let clipboard = Clipboard::new(ClipboardImpl::new(context));
        let storage_provider: Option<Rc<dyn IStorageProvider>> =
            is_activity.then(|| AndroidStorageProvider::new(context.clone()) as Rc<dyn IStorageProvider>);
        let launcher = is_activity.then(|| Rc::new(AndroidLauncher::new(context.clone())));

        let this = Rc::new_cyclic(|this: &Weak<TopLevelImpl>| {
            let native_control_host = AndroidNativeControlHostImpl::new(ferro_view.clone(), context.clone(), {
                let this = this.clone();
                Box::new(move || this.upgrade().map_or(1.0, |this| ITopLevelImpl::render_scaling(&*this)))
            });
            let keyboard_top_level: Weak<dyn IKeyboardEventsTopLevel> = this.clone();
            let motion_top_level: Weak<dyn IMotionEventsTopLevel> = this.clone();
            let insets_manager = is_activity.then(|| {
                let insets_top_level: Weak<dyn IInsetsTopLevel> = this.clone();
                let handle = next_handle();
                let manager = AndroidInsetsManager::new(
                    Box::new(ActivityInsetsWindow::new(context.clone(), handle)),
                    insets_top_level,
                );
                INSETS_MANAGERS.with(|managers| managers.borrow_mut().insert(handle, Rc::downgrade(&manager)));
                manager
            });

            let egl_info = Arc::new(EglSurfaceInfo {
                surface: shared.clone(),
                last: Mutex::new(None),
            });
            {
                let egl_info = egl_info.clone();
                view.surface_window_destroyed(Rc::new(move || egl_info.clear_last()));
            }
            let gl: Arc<dyn IPlatformRenderSurface> = Arc::new(EglWindowSurface {
                surface: shared.clone(),
                gl: EglGlPlatformSurface::new(egl_info),
            });
            let framebuffer: Arc<dyn IPlatformRenderSurface> = Arc::new(FramebufferManager::new(shared.clone()));
            let native_window: Arc<dyn IPlatformRenderSurface> = Arc::new(SurfaceViewHandle::new(shared.clone()));

            TopLevelImpl {
                window_id: WindowId::next(),
                text_device_id: InputDeviceId::PRIMARY,
                id,
                context: context.clone(),
                keyboard_helper: AndroidKeyboardEventsHelper::new(keyboard_top_level, sdk_int()),
                text_input_method,
                text_input_host,
                system_navigation_manager,
                native_control_host,
                overlay_surface_provider: RefCell::new(None),
                feedback,
                text_menu,
                #[cfg(feature = "autofill")]
                autofill: std::cell::OnceCell::new(),
                text_magnifier,
                clipboard,
                drag_drop: RefCell::new(None),
                storage_provider,
                launcher,
                pointer_helper: AndroidMotionEventsHelper::new(motion_top_level),
                insets_manager,
                ferro_view: ferro_view.clone(),
                frame_theme_variant: Rc::new(Cell::new(None)),
                #[cfg(feature = "alerts")]
                platform_dialog: std::cell::OnceCell::new(),
                platform_menu: std::cell::OnceCell::new(),
                #[cfg(feature = "share")]
                share: std::cell::OnceCell::new(),
                #[cfg(feature = "system-pickers")]
                pickers: std::cell::OnceCell::new(),
                screens: AndroidScreens::new(context),
                handle: Rc::new(AndroidViewControlHandle::new(view.view().clone())),
                view: RefCell::new(Some(view)),
                transparency_level: Cell::new(WindowTransparencyLevel::none()),
                surfaces: vec![gl, framebuffer, native_window],
                access_helper: RefCell::new(None),
                accessibility_root: RefCell::new(None),
                position: Cell::new(PixelPoint::default()),
                old_size: Cell::new(Size::default()),
                old_scaling: Cell::new(0.0),
                focus_change: RefCell::new(None),
                input: RefCell::new(None),
                paint: RefCell::new(None),
                resized: RefCell::new(None),
                scaling_changed: RefCell::new(None),
                transparency_level_changed: RefCell::new(None),
                closed: RefCell::new(None),
                lost_focus: RefCell::new(None),
            }
        });
        TOP_LEVELS.with(|top_levels| top_levels.borrow_mut().insert(id, Rc::downgrade(&this)));
        if let Some(view) = this.view() {
            *this.drag_drop.borrow_mut() = Some(AndroidDragDrop::new(Rc::downgrade(&this), id, &view, context));
        }
        this
    }

    /// The drag and drop of the surface view; `None` once disposed.
    pub(crate) fn drag_drop(&self) -> Option<Rc<AndroidDragDrop>> {
        self.drag_drop.borrow().clone()
    }

    /// The top-level whose surface view calls back with `handle`.
    pub(crate) fn from_handle(handle: i64) -> Option<Rc<TopLevelImpl>> {
        TOP_LEVELS.with(|top_levels| top_levels.borrow().get(&handle).and_then(Weak::upgrade))
    }

    /// The insets manager the window reports applied insets to with `handle`.
    pub(crate) fn insets_manager_from_handle(handle: i64) -> Option<Rc<AndroidInsetsManager>> {
        INSETS_MANAGERS.with(|managers| managers.borrow().get(&handle).and_then(Weak::upgrade))
    }

    /// The Java surface view; `None` once the top-level is disposed.
    pub fn view(&self) -> Option<JavaObject> {
        self.view.borrow().as_ref().map(|view| view.view().clone())
    }

    pub(crate) fn internal_view(&self) -> Option<Rc<InvalidationAwareSurfaceView>> {
        self.view.borrow().clone()
    }

    fn on_resized(&self, size: Size) {
        let resized = self.resized.borrow().clone();
        if let Some(resized) = resized {
            resized(size, WindowResizeReason::Unspecified);
        }
    }

    pub(crate) fn resize(&self, size: Size) {
        let resized = self.resized.borrow().clone();
        if let Some(resized) = resized {
            resized(size, WindowResizeReason::Layout);
        }
    }

    pub(crate) fn insets_manager(&self) -> Option<&Rc<AndroidInsetsManager>> {
        self.insets_manager.as_ref()
    }

    /// What the input method said the next input connection of the view is
    /// made with (the field of the view class of the reference).
    pub(crate) fn editor_info_init(&self) -> Option<InitEditorInfo> {
        self.text_input_host.editor_info_init()
    }

    pub(crate) fn keyboard_helper(&self) -> &AndroidKeyboardEventsHelper {
        &self.keyboard_helper
    }

    pub(crate) fn pointer_helper(&self) -> &AndroidMotionEventsHelper {
        &self.pointer_helper
    }

    pub(crate) fn screens(&self) -> &Rc<AndroidScreens> {
        &self.screens
    }

    /// Sets what the focus change of the surface view calls
    /// (`View.FocusChange +=`).
    pub(crate) fn set_focus_change(&self, handler: Option<Rc<dyn Fn(bool)>>) {
        *self.focus_change.borrow_mut() = handler;
    }

    // ---- the callbacks of the surface view (`SurfaceViewImpl` of the reference) ----

    pub(crate) fn on_surface_created(&self, properties: &SurfaceProperties) {
        if let Some(view) = self.internal_view() {
            view.surface_created(properties);
        }
    }

    pub(crate) fn on_surface_changed(&self, properties: &SurfaceProperties, format: i32, width: i32, height: i32) {
        let Some(view) = self.internal_view() else {
            return;
        };
        view.surface_changed(properties, format, width, height);

        let new_scaling = view.scaling();
        let new_size = view.size().to_size(new_scaling);

        if new_scaling != self.old_scaling.get() {
            self.old_scaling.set(new_scaling);
            let scaling_changed = self.scaling_changed.borrow().clone();
            if let Some(scaling_changed) = scaling_changed {
                scaling_changed(new_scaling);
            }
        }
        if new_size != self.old_size.get() {
            self.old_size.set(new_size);
            self.on_resized(new_size);
        }
    }

    pub(crate) fn on_surface_destroyed(&self) {
        if let Some(view) = self.internal_view() {
            view.surface_destroyed();
        }
    }

    pub(crate) fn on_surface_redraw_needed(&self) {
        let Some(view) = self.internal_view() else {
            return;
        };
        // The compositor renderer handles the paint event in sync, which is perfect for a
        // synchronous redraw request.
        let paint = self.paint.borrow().clone();
        if let Some(paint) = paint {
            paint(Rect::from_position_size(Point::default(), view.size().to_size(view.scaling())));
        }
        view.surface_redraw_needed();
    }

    /// `drawing_finished` is the `java.lang.Runnable` the system waits for: until it runs, the
    /// system keeps showing the surface as it was (the frame of the old size, after a resize).
    pub(crate) fn on_surface_redraw_needed_async(&self, drawing_finished: JavaObject) {
        let Some(view) = self.internal_view() else {
            crate::interop::java::call_void(&drawing_finished, "run", "()V", &[]);
            return;
        };
        let hook = REDRAW_NEEDED_ASYNC_HOOK.with(|slot| slot.borrow().clone());
        let handled = if let Some(hook) = hook {
            let runnable = drawing_finished.clone();
            hook(self, Box::new(move || crate::interop::java::call_void(&runnable, "run", "()V", &[])))
        } else {
            false
        };
        if !handled {
            let paint = self.paint.borrow().clone();
            if let Some(paint) = paint {
                paint(Rect::from_position_size(Point::default(), view.size().to_size(view.scaling())));
            }
            crate::interop::java::call_void(&drawing_finished, "run", "()V", &[]);
        }
        view.surface_redraw_needed_async();
    }

    pub(crate) fn on_view_focus_changed(&self, has_focus: bool) {
        let focus_change = self.focus_change.borrow().clone();
        if let Some(focus_change) = focus_change {
            focus_change(has_focus);
        }
    }

    fn set_transparency_level(&self, value: WindowTransparencyLevel) {
        if self.transparency_level.get() != value {
            self.transparency_level.set(value);
            let transparency_level_changed = self.transparency_level_changed.borrow().clone();
            if let Some(transparency_level_changed) = transparency_level_changed {
                transparency_level_changed(value);
            }
        }
    }

    fn is_supported(level: WindowTransparencyLevel) -> bool {
        if level == WindowTransparencyLevel::none() {
            return true;
        }
        if level == WindowTransparencyLevel::transparent() {
            return sdk_int() >= 30;
        }
        if level == WindowTransparencyLevel::blur() {
            return sdk_int() >= 31;
        }
        false
    }

    /// Applies a transparency level to the window of the activity: 0 none,
    /// 1 transparent, 2 blur.
    fn apply_window_transparency(&self, level: i32) {
        call_static_void(
            &JavaClass::find(PLATFORM_HELPER),
            "setWindowTransparency",
            "(Landroid/app/Activity;I)V",
            &[JavaValue::Object(Some(&self.context)), JavaValue::Int(level)],
        );
    }

    /// Text the input method commits: a raw text input event at the time of
    /// the uptime clock.
    pub(crate) fn text_input(&self, text: &str) {
        let input = self.input.borrow().clone();
        if let Some(input) = input {
            let uptime_millis =
                call_static_long(&JavaClass::find("android/os/SystemClock"), "uptimeMillis", "()J", &[]);
            let event = Rc::new(PlatformRawInputEvent::new(
                self.window_id,
                self.text_device_id,
                InputDeviceKind::Keyboard,
                uptime_millis as u64,
                PlatformRawInputEventKind::Text(PlatformRawTextEvent {
                    text: text.to_string(),
                    from_input_method: true,
                    input_method_commit: None,
                }),
            ));
            input(event);
        }
    }

    /// The id of the display the surface view is on.
    pub(crate) fn display_id(&self) -> Option<i32> {
        let view = self.view()?;
        let id = call_static_int(
            &JavaClass::find(PLATFORM_HELPER),
            "getDisplayId",
            "(Landroid/view/View;)I",
            &[JavaValue::Object(Some(&view))],
        );
        (id >= 0).then_some(id)
    }
}

impl HasDisplayHandle for TopLevelImpl {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        let raw = RawDisplayHandle::Android(AndroidDisplayHandle::new());
        // SAFETY: `AndroidDisplayHandle` is an empty marker handle valid for the borrow lifetime.
        Ok(unsafe { DisplayHandle::borrow_raw(raw) })
    }
}

impl HasWindowHandle for TopLevelImpl {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let native_window = self
            .internal_view()
            .and_then(|view| view.shared().native_window())
            .ok_or(HandleError::Unavailable)?;
        let ptr = NonNull::new(native_window.handle() as *mut c_void).ok_or(HandleError::Unavailable)?;
        let raw = RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(ptr));
        // SAFETY: `ptr` is a non-null `ANativeWindow*` owned by the live surface while borrowed.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

impl IMotionEventsTopLevel for TopLevelImpl {
    fn motion_window_id(&self) -> WindowId {
        self.window_id
    }

    fn motion_has_input(&self) -> bool {
        self.input.borrow().is_some()
    }

    fn dispatch_input(&self, event: Rc<PlatformRawInputEvent>) {
        let input = self.input.borrow().clone();
        if let Some(input) = input {
            input(event);
        }
    }

    fn motion_render_scaling(&self) -> f64 {
        self.render_scaling()
    }
}

impl IKeyboardEventsTopLevel for TopLevelImpl {
    fn key_window_id(&self) -> WindowId {
        self.window_id
    }

    fn key_has_input(&self) -> bool {
        self.input.borrow().is_some()
    }

    fn dispatch_key_input(&self, event: Rc<PlatformRawInputEvent>) {
        let input = self.input.borrow().clone();
        if let Some(input) = input {
            input(event);
        }
    }
}

impl IInputConnectionTopLevel for TopLevelImpl {
    fn text_input(&self, text: &str) {
        TopLevelImpl::text_input(self, text);
    }

    fn try_move_focus_next(&self) {
        if let Some(hook) = MOVE_FOCUS_NEXT_HOOK.with(|slot| slot.borrow().clone()) {
            hook(self.window_id);
        }
    }

    fn uptime_millis(&self) -> i64 {
        call_static_long(&JavaClass::find("android/os/SystemClock"), "uptimeMillis", "()J", &[])
    }

    fn get_caps_mode(&self, text: &str, off: i32, req_modes: i32) -> i32 {
        call_static_int(
            &JavaClass::find("android/text/TextUtils"),
            "getCapsMode",
            "(Ljava/lang/CharSequence;II)I",
            &[JavaValue::String(text), JavaValue::Int(off), JavaValue::Int(req_modes)],
        )
    }
}

impl IInsetsTopLevel for TopLevelImpl {
    fn top_level_render_scaling(&self) -> f64 {
        self.render_scaling()
    }

    fn top_level_client_size(&self) -> Size {
        self.client_size()
    }
}

impl IDisposable for TopLevelImpl {
    fn dispose(&self) {
        #[cfg(feature = "alerts")]
        if let Some(dialog) = self.platform_dialog.get() {
            dialog.dismiss();
        }
        if let Some(menu) = self.platform_menu.get() {
            menu.hide();
        }
        self.system_navigation_manager.dispose();
        self.pointer_helper.dispose();
        let drag_drop = self.drag_drop.borrow_mut().take();
        if let Some(drag_drop) = drag_drop {
            drag_drop.dispose();
        }
        // The keyboard helper ignores the key events that still arrive after the top level is gone.
        self.keyboard_helper.dispose();
        #[cfg(feature = "system-pickers")]
        if let Some(pickers) = self.pickers.get() {
            pickers.dismiss();
        }
        let view = self.view.borrow_mut().take();
        if let Some(view) = view {
            view.dispose();
        }
        TOP_LEVELS.with(|top_levels| top_levels.borrow_mut().remove(&self.id));
    }
}

impl IOptionalFeatureProvider for TopLevelImpl {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn ITextInputMethodImpl>() {
            let text_input_method: Rc<dyn ITextInputMethodImpl> = self.text_input_method.clone();
            return Some(Rc::new(text_input_method));
        }

        if feature_type == TypeId::of::<dyn ISystemNavigationManagerImpl>() {
            let system_navigation_manager: Rc<dyn ISystemNavigationManagerImpl> = self.system_navigation_manager.clone();
            return Some(Rc::new(system_navigation_manager));
        }

        if feature_type == TypeId::of::<dyn IStorageProvider>() {
            return Some(Rc::new(self.storage_provider.clone()?));
        }

        if feature_type == TypeId::of::<dyn IClipboard>() {
            let clipboard: Rc<dyn IClipboard> = self.clipboard.clone();
            return Some(Rc::new(clipboard));
        }

        if feature_type == TypeId::of::<dyn ILauncher>() {
            let launcher: Rc<dyn ILauncher> = self.launcher.clone()?;
            return Some(Rc::new(launcher));
        }

        if feature_type == TypeId::of::<dyn INativeControlHostImpl>() {
            let native_control_host: Rc<dyn INativeControlHostImpl> = self.native_control_host.clone();
            return Some(Rc::new(native_control_host));
        }

        if feature_type == TypeId::of::<dyn ferroui_rendering_contracts::rendering::composition::INativeOverlaySurfaceProvider>() {
            let provider: Rc<dyn ferroui_rendering_contracts::rendering::composition::INativeOverlaySurfaceProvider> = self
                .overlay_surface_provider
                .borrow_mut()
                .get_or_insert_with(|| crate::platform::AndroidOverlaySurfaceProvider::for_api_level(sdk_int()))
                .clone();
            return Some(Rc::new(provider));
        }

        if feature_type == TypeId::of::<dyn ITextMenuImpl>() {
            let text_menu: Rc<dyn ITextMenuImpl> = self.text_menu.clone();
            return Some(Rc::new(text_menu));
        }

        // The autofill framework with the `autofill` feature only: this arm names the autofill,
        // so an application built without the feature links none of it.
        #[cfg(feature = "autofill")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::IAutofillImpl>() {
            let autofill: Rc<dyn ferroui_windowing_contracts::platform::IAutofillImpl> = self.autofill_service()?.clone();
            return Some(Rc::new(autofill));
        }

        if feature_type == TypeId::of::<dyn ITextMagnifierImpl>() {
            let text_magnifier: Rc<dyn ITextMagnifierImpl> = self.text_magnifier.clone()?;
            return Some(Rc::new(text_magnifier));
        }

        if feature_type == TypeId::of::<dyn IPlatformFeedback>() {
            let feedback: Rc<dyn IPlatformFeedback> = self.feedback.clone();
            return Some(Rc::new(feedback));
        }

        if feature_type == TypeId::of::<dyn IInsetsManager>() {
            let insets_manager: Rc<dyn IInsetsManager> = self.insets_manager.clone()?;
            return Some(Rc::new(insets_manager));
        }

        if feature_type == TypeId::of::<dyn IInputPane>() {
            let input_pane: Rc<dyn IInputPane> = self.insets_manager.clone()?;
            return Some(Rc::new(input_pane));
        }

        // Passkeys (#1821) with the `passkeys` feature only: this arm names the credential
        // manager, so an application built without the feature links none of it.
        #[cfg(feature = "passkeys")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::ICredentialImpl>() {
            // The credential manager of the system shows its UI over an activity; created when it
            // is asked for.
            if !is_instance_of(&self.context, "android/app/Activity") {
                return None;
            }
            let credentials: Rc<dyn ferroui_windowing_contracts::platform::ICredentialImpl> =
                Rc::new(AndroidCredentials::new(self.context.clone()));
            return Some(Rc::new(credentials));
        }

        if feature_type == TypeId::of::<dyn IScreenImpl>() {
            let screens: Rc<dyn IScreenImpl> = self.screens.clone();
            return Some(Rc::new(screens));
        }

        // The AlertDialog with the `alerts` feature only: this arm names the dialogs, so an
        // application built without the feature links none of it.
        #[cfg(feature = "alerts")]
        if feature_type == TypeId::of::<dyn IPlatformDialogImpl>() {
            let dialog: Rc<dyn IPlatformDialogImpl> =
                self.platform_dialog.get_or_init(|| self.create_platform_dialog()).clone();
            return Some(Rc::new(dialog));
        }

        if feature_type == TypeId::of::<dyn IPlatformMenuImpl>() {
            let menu: Rc<dyn IPlatformMenuImpl> =
                self.platform_menu.get_or_init(|| self.create_platform_menu()).clone();
            return Some(Rc::new(menu));
        }

        // The Sharesheet with the `share` feature only: this arm names the share, so an
        // application built without the feature links none of it.
        #[cfg(feature = "share")]
        if feature_type == TypeId::of::<dyn ferroui_windowing_contracts::platform::IShareImpl>() {
            let share: Rc<dyn ferroui_windowing_contracts::platform::IShareImpl> = self
                .share
                .get_or_init(|| AndroidShare::new(Box::new(ActivityShareHost::new(self.context.clone()))))
                .clone();
            return Some(Rc::new(share));
        }

        // The pickers with the `system-pickers` feature only: this arm names them, so an
        // application built without the feature links none of them.
        #[cfg(feature = "system-pickers")]
        if feature_type == TypeId::of::<dyn IPlatformPickerImpl>() {
            let pickers: Rc<dyn IPlatformPickerImpl> =
                self.pickers.get_or_init(|| self.create_pickers()).clone();
            return Some(Rc::new(pickers));
        }

        let providers = EXTRA_FEATURE_PROVIDERS.with(|providers| providers.borrow().clone());
        for provider in providers {
            if let Some(feature) = provider(self, feature_type) {
                return Some(feature);
            }
        }

        None
    }
}

#[cfg(feature = "alerts")]
impl TopLevelImpl {
    /// The dialogs of the platform (#1864), in the theme the frame shows.
    fn create_platform_dialog(&self) -> Rc<AndroidPlatformDialog> {
        let theme = self.frame_theme_variant.clone();
        AndroidPlatformDialog::new(
            Box::new(ViewAlertHost::new(self.ferro_view.clone())),
            Box::new(move || is_dark_theme(theme.get())),
        )
    }
}

impl TopLevelImpl {
    /// The menus of the platform (#1860), in the theme the frame shows.
    fn create_platform_menu(&self) -> Rc<AndroidPlatformMenu> {
        let theme = self.frame_theme_variant.clone();
        let view = self.view.borrow().as_ref().map(Rc::downgrade);
        AndroidPlatformMenu::new(
            Box::new(ViewMenuHost::new(self.ferro_view.clone())),
            Box::new(move || is_dark_theme(theme.get())),
            Box::new(move || view.as_ref().and_then(Weak::upgrade).map_or(1.0, |view| view.scaling())),
        )
    }
}

#[cfg(feature = "system-pickers")]
impl TopLevelImpl {
    /// The pickers of the platform (#1853), in the theme the frame shows.
    fn create_pickers(&self) -> Rc<AndroidPlatformPickers> {
        let theme = self.frame_theme_variant.clone();
        AndroidPlatformPickers::new(
            Box::new(ViewPickerHost::new(self.ferro_view.clone())),
            Box::new(move || is_dark_theme(theme.get())),
        )
    }
}

/// Whether the frame shows a dark theme: the variant the application asked for, else the night
/// mode of the system.
fn is_dark_theme(frame_theme_variant: Option<PlatformThemeVariant>) -> bool {
    let variant = frame_theme_variant.or_else(|| {
        FerroLocator::current()
            .get_service::<dyn IPlatformSettings>()
            .map(|settings| settings.get_color_values().theme_variant())
    });
    variant == Some(PlatformThemeVariant::Dark)
}

impl ITopLevelImpl for TopLevelImpl {
    fn window_id(&self) -> WindowId {
        self.window_id
    }

    fn desktop_scaling(&self) -> f64 {
        self.render_scaling()
    }

    fn handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        Some(self.handle.clone())
    }

    fn client_size(&self) -> Size {
        self.internal_view().map_or(Size::default(), |view| view.size().to_size(view.scaling()))
    }

    fn render_scaling(&self) -> f64 {
        self.internal_view().map_or(1.0, |view| view.scaling())
    }

    fn surfaces(&self) -> Vec<Arc<dyn IPlatformRenderSurface>> {
        self.surfaces.clone()
    }

    fn input(&self) -> Option<Rc<dyn Fn(Rc<PlatformRawInputEvent>)>> {
        self.input.borrow().clone()
    }

    fn set_input(&self, value: Option<Rc<dyn Fn(Rc<PlatformRawInputEvent>)>>) {
        *self.input.borrow_mut() = value;
    }

    fn accessibility_root(&self) -> Option<Rc<dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>>> {
        self.accessibility_root.borrow().clone()
    }

    fn set_accessibility_root(&self, value: Option<Rc<dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>>>) {
        let root_node = value.as_ref().and_then(|provider| provider());
        *self.accessibility_root.borrow_mut() = value;
        if let Some(helper) = self.access_helper.borrow().as_ref().and_then(Weak::upgrade) {
            helper.set_root_node(root_node);
        }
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
        (point - self.position.get()).to_point(self.render_scaling())
    }

    fn point_to_screen(&self, point: Point) -> PixelPoint {
        self.position.get() + PixelPoint::from_point(point, self.render_scaling())
    }

    fn set_cursor(&self, cursor: Option<Rc<dyn ICursorImpl>>) {
        let Some(view) = self.view.borrow().clone() else {
            return;
        };
        // No cursor is the arrow, which is the default icon of the view.
        let icon = cursor.as_ref().and_then(|cursor| {
            cursor.as_any().downcast_ref::<crate::cursor_factory::CursorImpl>()?.pointer_icon.clone()
        });
        call_static_void(
            &JavaClass::find(PLATFORM_HELPER),
            "setPointerIcon",
            "(Landroid/view/View;Ljava/lang/Object;)V",
            &[
                JavaValue::Object(Some(view.view())),
                JavaValue::Object(match &icon {
                    Some(icon) => Some(icon),
                    None => None,
                }),
            ],
        );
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

    fn set_transparency_level_hint(&self, transparency_levels: &[WindowTransparencyLevel]) {
        if self.view.borrow().is_none() || !is_instance_of(&self.context, FERRO_ACTIVITY) {
            return;
        }

        for level in transparency_levels {
            if !Self::is_supported(*level) {
                continue;
            }

            if *level == self.transparency_level.get() {
                return;
            }

            if *level == WindowTransparencyLevel::none() {
                self.apply_window_transparency(0);
            } else if *level == WindowTransparencyLevel::transparent() {
                if sdk_int() >= 30 {
                    self.apply_window_transparency(1);
                }
            } else if *level == WindowTransparencyLevel::blur() && sdk_int() >= 31 {
                self.apply_window_transparency(2);
            }

            self.set_transparency_level(*level);
            return;
        }

        // If we get here, we didn't find a supported level. Use the default of None.
        self.apply_window_transparency(0);
    }

    fn transparency_level(&self) -> WindowTransparencyLevel {
        self.transparency_level.get()
    }

    fn acrylic_compensation_levels(&self) -> AcrylicPlatformCompensationLevels {
        AcrylicPlatformCompensationLevels::new(1.0, 1.0, 1.0)
    }

    fn set_frame_theme_variant(&self, theme_variant: Option<PlatformThemeVariant>) {
        self.frame_theme_variant.set(theme_variant);
        if let Some(insets_manager) = &self.insets_manager {
            insets_manager.set_system_bar_theme(match theme_variant {
                Some(PlatformThemeVariant::Light) => Some(SystemBarTheme::Light),
                Some(PlatformThemeVariant::Dark) => Some(SystemBarTheme::Dark),
                None => None,
            });
        }

        // The reference also sets the local night mode of an AppCompat activity here. The
        // activities of the port are activities of the platform, which have no local night
        // mode (docs/porting/android-platform.md, section 3.3).
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
