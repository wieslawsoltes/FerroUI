//! WPE WebKit on Linux, for the `GpuSurface` and `Offscreen` modes (#1753, docs/webview.md).
//!
//! WPE WebKit is the port of WebKit made for embedding without a toolkit. Its view backend of
//! WPEBackend-fdo hands out each frame the web process rendered as the buffer of a nested Wayland
//! compositor; with linux-dmabuf the buffer is a DMA-BUF (`export_dmabuf_resource`), which this
//! engine publishes as a frame of the media stack and the renderer of the window imports
//! (`DMA_BUF_FILE_DESCRIPTOR`: EGL for Skia and Vello on OpenGL, the Vulkan and wgpu imports for
//! Vello and ProGPU). Nothing is read back to the CPU: a frame in shared memory is refused.
//!
//! The libraries (`libWPEWebKit-2.0`, `-1.1` or `-1.0`, `libwpe-1.0`, `libWPEBackend-fdo-1.0`,
//! GLib and EGL) are opened when the first web view asks for a frame mode, with `RTLD_LOCAL` so
//! they never clash with WebKitGTK; without them the factory reports `Embedded` only and the view
//! keeps WebKitGTK. WPE runs on a thread of its own with a GLib main context: commands go there in
//! order, and what WebKit reports comes back to the UI thread addressed by the number of the
//! engine. Built with the `wpe` feature of the crate.
//!
//! On X11 the native control host holds an unmapped window of the engine's own; on Wayland the
//! window's host gives the window itself as the parent (`FerroUI.WaylandFrameHost`) and the
//! engine's control is a handle with nothing behind it (`FerroUI.FrameOnly`). The caret of the
//! focused editable element is reported by a script of the top document (`CARET_SCRIPT`), so the
//! control offers the input method and places its candidates there.
//!
//! Left for later (recorded in docs/webview.md): the composition of an input method shown in the
//! page (committed text is inserted), snapshots, a proxy and a profile of the view's own,
//! accessibility (WPE has its own AT-SPI tree, not attached to the window's), and frames paced by
//! the presentation rather than a timer.

use super::bridge;
use super::wpe_input::{self, WpePointer};
use crate::engine::{
    CoreWebView2EnvironmentOptions, CoreWebView2WebErrorStatus, IWebViewEngine, IWebViewEngineEvents,
    IWebViewEngineFactory, ScriptCompletion, WebViewAirspaceMode, WebViewCapabilities, WebViewError,
    WebViewNavigation,
};
use crate::frames::{IWebViewFrameProducer, WebViewKeyEvent, WebViewPointerEvent, WebViewViewport};
use ferroui_base::input::StandardCursorType;
use ferroui_base::native_functions;
use ferroui_base::platform::native_library::{NativeLibrary, NativeLibraryError};
use ferroui_base::platform::{
    KnownPlatformGraphicsExternalImageHandleTypes, LeasedPlatformHandle, PlatformGraphicsExternalImageDmaBufProperties,
    PlatformGraphicsExternalImageProperties,
};
use ferroui_base::rendering::composition::frames::*;
use ferroui_base::rendering::composition::ICompositionGpuInterop;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_controls::platform::{INativeControlHostDestroyableControlHandle, IPlatformHandle};
use ferroui_media::{MediaError, MediaErrorKind};
use ferroui_media_controls::{ImportedTextureFrame, TextureFrameImporter};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void, CStr, CString};
use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

const MESSAGE_HANDLER: &CStr = c"ferrouiWebView";
const MESSAGE_SIGNAL: &CStr = c"script-message-received::ferrouiWebView";
/// The handler of the caret reports of the top document.
const CARET_HANDLER: &CStr = c"ferrouiCaret";
const CARET_SIGNAL: &CStr = c"script-message-received::ferrouiCaret";
/// The descriptor of the parent the native control host of a Wayland window gives.
const WAYLAND_FRAME_HOST: &str = "FerroUI.WaylandFrameHost";
/// The descriptor of a control with no native surface, which that host holds.
const FRAME_ONLY: &str = "FerroUI.FrameOnly";
const POST_MESSAGE: &str = "function(text){window.webkit.messageHandlers.ferrouiWebView.postMessage(text);}";

const INJECT_ALL_FRAMES: c_int = 0;
const INJECT_TOP_FRAME: c_int = 1;
const INJECT_AT_DOCUMENT_START: c_int = 0;
const POLICY_NAVIGATION_ACTION: c_int = 0;
const NAVIGATION_TYPE_LINK: c_int = 0;
const NAVIGATION_TYPE_FORM: c_int = 1;
const LOAD_COMMITTED: c_int = 2;
const LOAD_FINISHED: c_int = 3;
const NETWORK_ERROR_CANCELLED: c_int = 302;
const G_PRIORITY_DEFAULT: c_int = 0;
/// `wpe_view_activity_state_visible`, `_focused`, `_in_window`.
const ACTIVITY_VISIBLE: u32 = 1 << 0;
const ACTIVITY_FOCUSED: u32 = 1 << 1;
const ACTIVITY_IN_WINDOW: u32 = 1 << 2;
/// `EGL_PLATFORM_SURFACELESS_MESA`.
const EGL_PLATFORM_SURFACELESS_MESA: c_uint = 0x31DD;
/// The time between two frames the engine lets WebKit render: about 60 a second.
const FRAME_INTERVAL_MS: c_uint = 16;
/// The source number of the frames of web views in the frame identities.
const SOURCE: u64 = 0x5745_4256; // "WEBV"

native_functions! {
    /// The functions, as C declares them (a `gboolean` is an `int`). The script message handler
    /// functions take the world name of the 2.0 API, which the 1.x APIs ignore as an extra
    /// argument.
    pub(crate) struct WpeApi(webkit, wpe, fdo, gobject, glib, egl, x11) {
        glib::g_main_context_new: unsafe extern "C" fn() -> *mut c_void;
        glib::g_main_context_push_thread_default: unsafe extern "C" fn(*mut c_void);
        glib::g_main_loop_new: unsafe extern "C" fn(*mut c_void, c_int) -> *mut c_void;
        glib::g_main_loop_run: unsafe extern "C" fn(*mut c_void);
        glib::g_main_context_invoke_full:
            unsafe extern "C" fn(*mut c_void, c_int, *const c_void, *mut c_void, *const c_void);
        glib::g_timeout_source_new: unsafe extern "C" fn(c_uint) -> *mut c_void;
        glib::g_source_set_callback: unsafe extern "C" fn(*mut c_void, *const c_void, *mut c_void, *const c_void);
        glib::g_source_attach: unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_uint;
        glib::g_source_unref: unsafe extern "C" fn(*mut c_void);
        glib::g_free: unsafe extern "C" fn(*mut c_void);
        glib::g_error_free: unsafe extern "C" fn(*mut GError);
        gobject::g_signal_connect_data:
            unsafe extern "C" fn(*mut c_void, *const c_char, *const c_void, *mut c_void, *const c_void, c_int) -> c_ulong;
        gobject::g_signal_handler_disconnect: unsafe extern "C" fn(*mut c_void, c_ulong);
        gobject::g_object_ref: unsafe extern "C" fn(*mut c_void) -> *mut c_void;
        gobject::g_object_unref: unsafe extern "C" fn(*mut c_void);
        gobject::g_object_new: unsafe extern "C" fn(usize, *const c_char, ...) -> *mut c_void;
        egl::eglGetDisplay: unsafe extern "C" fn(*mut c_void) -> *mut c_void;
        egl::eglInitialize: unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int) -> c_uint;
        x11::XOpenDisplay: unsafe extern "C" fn(*const c_char) -> *mut c_void;
        x11::XDefaultRootWindow: unsafe extern "C" fn(*mut c_void) -> c_ulong;
        x11::XCreateSimpleWindow:
            unsafe extern "C" fn(*mut c_void, c_ulong, c_int, c_int, c_uint, c_uint, c_uint, c_ulong, c_ulong) -> c_ulong;
        x11::XDestroyWindow: unsafe extern "C" fn(*mut c_void, c_ulong) -> c_int;
        x11::XFlush: unsafe extern "C" fn(*mut c_void) -> c_int;
        wpe::wpe_loader_init: unsafe extern "C" fn(*const c_char) -> bool;
        wpe::wpe_view_backend_dispatch_set_size: unsafe extern "C" fn(*mut c_void, u32, u32);
        wpe::wpe_view_backend_dispatch_set_device_scale_factor: unsafe extern "C" fn(*mut c_void, f32);
        wpe::wpe_view_backend_add_activity_state: unsafe extern "C" fn(*mut c_void, u32);
        wpe::wpe_view_backend_remove_activity_state: unsafe extern "C" fn(*mut c_void, u32);
        wpe::wpe_view_backend_dispatch_pointer_event: unsafe extern "C" fn(*mut c_void, *mut WpePointerEvent);
        wpe::wpe_view_backend_dispatch_axis_event: unsafe extern "C" fn(*mut c_void, *mut WpeAxisEvent);
        wpe::wpe_view_backend_dispatch_keyboard_event: unsafe extern "C" fn(*mut c_void, *mut WpeKeyboardEvent);
        fdo::wpe_fdo_initialize_for_egl_display: unsafe extern "C" fn(*mut c_void) -> bool;
        fdo::wpe_view_backend_exportable_fdo_create:
            unsafe extern "C" fn(*const ExportableClient, *mut c_void, u32, u32) -> *mut c_void;
        fdo::wpe_view_backend_exportable_fdo_get_view_backend: unsafe extern "C" fn(*mut c_void) -> *mut c_void;
        fdo::wpe_view_backend_exportable_fdo_dispatch_frame_complete: unsafe extern "C" fn(*mut c_void);
        fdo::wpe_view_backend_exportable_fdo_dispatch_release_buffer: unsafe extern "C" fn(*mut c_void, *mut c_void);
        fdo::wpe_view_backend_exportable_fdo_dispatch_release_shm_exported_buffer:
            unsafe extern "C" fn(*mut c_void, *mut c_void);
        fdo::wpe_view_backend_exportable_fdo_destroy: unsafe extern "C" fn(*mut c_void);
        webkit::webkit_web_view_backend_new: unsafe extern "C" fn(*mut c_void, *const c_void, *mut c_void) -> *mut c_void;
        webkit::webkit_web_view_get_type: unsafe extern "C" fn() -> usize;
        webkit::webkit_web_view_load_uri: unsafe extern "C" fn(*mut c_void, *const c_char);
        webkit::webkit_web_view_load_html: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char);
        webkit::webkit_web_view_reload: unsafe extern "C" fn(*mut c_void);
        webkit::webkit_web_view_stop_loading: unsafe extern "C" fn(*mut c_void);
        webkit::webkit_web_view_go_back: unsafe extern "C" fn(*mut c_void);
        webkit::webkit_web_view_go_forward: unsafe extern "C" fn(*mut c_void);
        webkit::webkit_web_view_can_go_back: unsafe extern "C" fn(*mut c_void) -> c_int;
        webkit::webkit_web_view_can_go_forward: unsafe extern "C" fn(*mut c_void) -> c_int;
        webkit::webkit_web_view_get_uri: unsafe extern "C" fn(*mut c_void) -> *const c_char;
        webkit::webkit_web_view_get_title: unsafe extern "C" fn(*mut c_void) -> *const c_char;
        webkit::webkit_web_view_evaluate_javascript: unsafe extern "C" fn(
            *mut c_void, *const c_char, isize, *const c_char, *const c_char, *mut c_void, *const c_void, *mut c_void,
        );
        webkit::webkit_web_view_evaluate_javascript_finish:
            unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> *mut c_void;
        webkit::webkit_web_view_execute_editing_command_with_argument:
            unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char);
        webkit::jsc_value_to_string: unsafe extern "C" fn(*mut c_void) -> *mut c_char;
        webkit::webkit_user_content_manager_new: unsafe extern "C" fn() -> *mut c_void;
        webkit::webkit_user_content_manager_add_script: unsafe extern "C" fn(*mut c_void, *mut c_void);
        webkit::webkit_user_content_manager_register_script_message_handler:
            unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
        webkit::webkit_user_content_manager_unregister_script_message_handler:
            unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char);
        webkit::webkit_user_script_new:
            unsafe extern "C" fn(*const c_char, c_int, c_int, *const *const c_char, *const *const c_char) -> *mut c_void;
        webkit::webkit_user_script_unref: unsafe extern "C" fn(*mut c_void);
        webkit::webkit_hit_test_result_context_is_link: unsafe extern "C" fn(*mut c_void) -> c_int;
        webkit::webkit_hit_test_result_context_is_editable: unsafe extern "C" fn(*mut c_void) -> c_int;
        webkit::webkit_hit_test_result_get_link_uri: unsafe extern "C" fn(*mut c_void) -> *const c_char;
        webkit::webkit_navigation_policy_decision_get_navigation_action: unsafe extern "C" fn(*mut c_void) -> *mut c_void;
        webkit::webkit_navigation_action_get_request: unsafe extern "C" fn(*mut c_void) -> *mut c_void;
        webkit::webkit_navigation_action_get_navigation_type: unsafe extern "C" fn(*mut c_void) -> c_int;
        webkit::webkit_navigation_action_is_redirect: unsafe extern "C" fn(*mut c_void) -> c_int;
        webkit::webkit_uri_request_get_uri: unsafe extern "C" fn(*mut c_void) -> *const c_char;
        webkit::webkit_policy_decision_use: unsafe extern "C" fn(*mut c_void);
        webkit::webkit_policy_decision_ignore: unsafe extern "C" fn(*mut c_void);
        webkit::webkit_network_error_quark: unsafe extern "C" fn() -> c_uint;
    }
}

/// `GError` of GLib.
#[repr(C)]
pub(crate) struct GError {
    domain: c_uint,
    code: c_int,
    message: *mut c_char,
}

/// `struct wpe_input_pointer_event` of libwpe 1.x.
#[repr(C)]
pub(crate) struct WpePointerEvent {
    kind: u32,
    time: u32,
    x: c_int,
    y: c_int,
    button: u32,
    state: u32,
    modifiers: u32,
}

/// `struct wpe_input_axis_2d_event`: the axis event of libwpe with the two distances after it.
#[repr(C)]
pub(crate) struct WpeAxisEvent {
    kind: u32,
    time: u32,
    x: c_int,
    y: c_int,
    axis: u32,
    value: i32,
    modifiers: u32,
    x_axis: f64,
    y_axis: f64,
}

/// `struct wpe_input_keyboard_event`.
#[repr(C)]
pub(crate) struct WpeKeyboardEvent {
    time: u32,
    key_code: u32,
    hardware_key_code: u32,
    pressed: bool,
    modifiers: u32,
}

/// `struct wpe_view_backend_exportable_fdo_client` of WPEBackend-fdo 1.6 and later.
#[repr(C)]
pub(crate) struct ExportableClient {
    export_buffer_resource: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    export_dmabuf_resource: Option<unsafe extern "C" fn(*mut c_void, *const DmaBufResource)>,
    export_shm_buffer: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    reserved0: Option<unsafe extern "C" fn()>,
    reserved1: Option<unsafe extern "C" fn()>,
}

/// `struct wpe_view_backend_exportable_fdo_dmabuf_resource`.
#[repr(C)]
pub(crate) struct DmaBufResource {
    buffer_resource: *mut c_void,
    width: u32,
    height: u32,
    format: u32,
    n_planes: u8,
    fds: [i32; 4],
    strides: [u32; 4],
    offsets: [u32; 4],
    modifiers: [u64; 4],
}

static CLIENT: ExportableClient = ExportableClient {
    export_buffer_resource: Some(on_export_buffer_resource),
    export_dmabuf_resource: Some(on_export_dmabuf_resource),
    export_shm_buffer: Some(on_export_shm_buffer),
    reserved0: None,
    reserved1: None,
};

/// The libraries, and what differs between the API versions of WPE WebKit.
pub(crate) struct WpeLibraries {
    api: WpeApi,
    /// `webkit_javascript_result_get_js_value` of the 1.x APIs, whose script messages are
    /// `WebKitJavascriptResult`s; the 2.0 API passes the `JSCValue` itself.
    javascript_result_value: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    /// `eglGetPlatformDisplay` of EGL 1.5, for a surfaceless display.
    get_platform_display: Option<unsafe extern "C" fn(c_uint, *mut c_void, *const isize) -> *mut c_void>,
}

impl std::ops::Deref for WpeLibraries {
    type Target = WpeApi;
    fn deref(&self) -> &WpeApi {
        &self.api
    }
}

const FDO_BACKEND: &CStr = c"libWPEBackend-fdo-1.0.so.1";

/// `RTLD_LAZY`, `RTLD_LOCAL` and `RTLD_DEEPBIND` of glibc: WPE WebKit keeps its symbols to itself
/// and binds to its own first, so that it never meets the `webkit_*` symbols of WebKitGTK, which
/// the `Embedded` engine loads globally.
const RTLD_LAZY: c_int = 0x0001;
const RTLD_LOCAL: c_int = 0;
const RTLD_DEEPBIND: c_int = 0x0008;

fn open_local(name: &'static CStr) -> Result<NativeLibrary, NativeLibraryError> {
    NativeLibrary::open_with_flags(name, RTLD_LAZY | RTLD_LOCAL | RTLD_DEEPBIND)
}

fn libraries() -> Result<&'static WpeLibraries, WebViewError> {
    static LIBRARIES: OnceLock<Result<WpeLibraries, NativeLibraryError>> = OnceLock::new();
    LIBRARIES
        .get_or_init(|| {
            let webkit = open_local(c"libWPEWebKit-2.0.so.1")
                .or_else(|_| open_local(c"libWPEWebKit-1.1.so.0"))
                .or_else(|_| open_local(c"libWPEWebKit-1.0.so.3"))?;
            let wpe = open_local(c"libwpe-1.0.so.1")?;
            let fdo = open_local(FDO_BACKEND)?;
            let gobject = NativeLibrary::open(c"libgobject-2.0.so.0")?;
            let glib = NativeLibrary::open(c"libglib-2.0.so.0")?;
            let egl = NativeLibrary::open(c"libEGL.so.1")?;
            let x11 = NativeLibrary::open(c"libX11.so.6")?;
            let api = WpeApi::load(&webkit, &wpe, &fdo, &gobject, &glib, &egl, &x11)?;
            // SAFETY: the symbols, when present, have these C declarations.
            let javascript_result_value = webkit
                .symbol("webkit_javascript_result_get_js_value")
                .ok()
                .map(|address| unsafe { std::mem::transmute::<*const c_void, unsafe extern "C" fn(*mut c_void) -> *mut c_void>(address) });
            let get_platform_display = egl.symbol("eglGetPlatformDisplay").ok().map(|address| unsafe {
                std::mem::transmute::<*const c_void, unsafe extern "C" fn(c_uint, *mut c_void, *const isize) -> *mut c_void>(
                    address,
                )
            });
            Ok(WpeLibraries { api, javascript_result_value, get_platform_display })
        })
        .as_ref()
        .map_err(|error| WebViewError::Unavailable(format!("WPE WebKit could not be loaded: {error}")))
}

/// The thread of WPE: its GLib main context, on which every call of WPE is made.
struct WpeThread {
    context: usize,
}

fn wpe_thread() -> Result<&'static WpeThread, WebViewError> {
    static THREAD: OnceLock<Result<WpeThread, String>> = OnceLock::new();
    THREAD
        .get_or_init(|| {
            let libraries = libraries().map_err(|error| error.to_string())?;
            let (sender, receiver) = std::sync::mpsc::channel::<Result<usize, String>>();
            std::thread::Builder::new()
                .name("ferroui-wpe".to_owned())
                .spawn(move || {
                    // SAFETY: a new main context, the default of this thread for good; the
                    // backend is initialized once, before any view.
                    unsafe {
                        let context = (libraries.g_main_context_new)();
                        (libraries.g_main_context_push_thread_default)(context);
                        if let Err(error) = initialize_backend(libraries) {
                            let _ = sender.send(Err(error));
                            return;
                        }
                        let main_loop = (libraries.g_main_loop_new)(context, 0);
                        let _ = sender.send(Ok(context as usize));
                        (libraries.g_main_loop_run)(main_loop);
                    }
                })
                .map_err(|error| error.to_string())?;
            receiver.recv().map_err(|error| error.to_string())?.map(|context| WpeThread { context })
        })
        .as_ref()
        .map_err(|error| WebViewError::Unavailable(format!("WPE WebKit could not be started: {error}")))
}

/// Chooses WPEBackend-fdo for libwpe and gives it an EGL display (a surfaceless one where Mesa
/// has it), through which it offers linux-dmabuf to the web process.
///
/// # Safety
/// Called once, on the thread of WPE.
unsafe fn initialize_backend(libraries: &WpeLibraries) -> Result<(), String> {
    if !(libraries.wpe_loader_init)(FDO_BACKEND.as_ptr()) {
        return Err("libwpe did not take WPEBackend-fdo".to_owned());
    }
    let display = match libraries.get_platform_display {
        Some(get) => get(EGL_PLATFORM_SURFACELESS_MESA, std::ptr::null_mut(), std::ptr::null()),
        None => std::ptr::null_mut(),
    };
    let display = if display.is_null() { (libraries.eglGetDisplay)(std::ptr::null_mut()) } else { display };
    if display.is_null() || (libraries.eglInitialize)(display, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
        return Err("no EGL display".to_owned());
    }
    if !(libraries.wpe_fdo_initialize_for_egl_display)(display) {
        return Err("WPEBackend-fdo did not take the EGL display".to_owned());
    }
    Ok(())
}

type WpeAction = Box<dyn FnOnce(&'static WpeLibraries) + Send>;

unsafe extern "C" fn run_action(data: *mut c_void) -> c_int {
    let slot = &mut *(data as *mut Option<WpeAction>);
    if let (Some(action), Ok(libraries)) = (slot.take(), libraries()) {
        action(libraries);
    }
    0 // G_SOURCE_REMOVE
}

unsafe extern "C" fn free_action(data: *mut c_void) {
    drop(Box::from_raw(data as *mut Option<WpeAction>));
}

/// Runs an action on the thread of WPE, after those given before it.
fn on_wpe(action: impl FnOnce(&'static WpeLibraries) + Send + 'static) {
    let (Ok(libraries), Ok(thread)) = (libraries(), wpe_thread()) else {
        return;
    };
    let slot: Box<Option<WpeAction>> = Box::new(Some(Box::new(action)));
    // SAFETY: the context of the thread lives for the process; the slot is taken by `run_action`
    // and freed by `free_action`, once.
    unsafe {
        (libraries.g_main_context_invoke_full)(
            thread.context as *mut c_void,
            G_PRIORITY_DEFAULT,
            run_action as *const c_void,
            Box::into_raw(slot).cast(),
            free_action as *const c_void,
        );
    }
}

/// Runs an action on the thread of WPE and waits for its result. Only used to make a view: the
/// thread of WPE never waits for the UI thread.
fn on_wpe_and_wait<T: Send + 'static>(action: impl FnOnce(&'static WpeLibraries) -> T + Send + 'static) -> Option<T> {
    let (sender, receiver) = std::sync::mpsc::channel();
    on_wpe(move |libraries| {
        let _ = sender.send(action(libraries));
    });
    receiver.recv().ok()
}

/// Text for C: an interior NUL ends it, as it would in the page.
fn c_text(text: &str) -> CString {
    let end = text.find('\0').unwrap_or(text.len());
    CString::new(&text[..end]).expect("the text was cut at its first NUL")
}

/// # Safety
/// `text` is null or a terminated string.
unsafe fn text_of(text: *const c_char) -> String {
    if text.is_null() {
        String::new()
    } else {
        CStr::from_ptr(text).to_string_lossy().into_owned()
    }
}

// --- Frames ----------------------------------------------------------------------------------

/// The frames of one view: shared by the thread of WPE, which publishes them, and the frames
/// themselves, which give their buffers back when they are retired.
pub(crate) struct ViewFrames {
    mailbox: Arc<FrameMailbox>,
    budget: FrameBudget,
    sequence: AtomicU64,
    active: AtomicBool,
    /// The exportable of the view; 0 once it is destroyed (read and written on the thread of WPE).
    exportable: AtomicUsize,
    /// Whether a completion of the frame is scheduled.
    completion_scheduled: AtomicBool,
}

impl ViewFrames {
    fn new() -> Arc<ViewFrames> {
        Arc::new(ViewFrames {
            mailbox: Arc::new(FrameMailbox::new(SOURCE, 1)),
            budget: FrameBudget::new(FrameBudgetLimits::default()),
            sequence: AtomicU64::new(0),
            active: AtomicBool::new(false),
            exportable: AtomicUsize::new(0),
            completion_scheduled: AtomicBool::new(false),
        })
    }

    /// Lets WebKit render the next frame after the frame interval (about 60 frames a second).
    ///
    /// # Safety
    /// On the thread of WPE.
    unsafe fn schedule_frame_complete(self: &Arc<Self>, libraries: &WpeLibraries) {
        if self.completion_scheduled.swap(true, Ordering::AcqRel) {
            return;
        }
        let source = (libraries.g_timeout_source_new)(FRAME_INTERVAL_MS);
        let data = Arc::into_raw(self.clone()) as *mut c_void;
        (libraries.g_source_set_callback)(source, complete_frame as *const c_void, data, release_frames as *const c_void);
        if let Ok(thread) = wpe_thread() {
            (libraries.g_source_attach)(source, thread.context as *mut c_void);
        }
        (libraries.g_source_unref)(source);
    }

    /// Gives a buffer back to the web process.
    ///
    /// # Safety
    /// On the thread of WPE; `buffer` is a buffer resource of this view's exportable.
    unsafe fn release_buffer(&self, libraries: &WpeLibraries, buffer: *mut c_void) {
        let exportable = self.exportable.load(Ordering::Acquire);
        if exportable != 0 && !buffer.is_null() {
            (libraries.wpe_view_backend_exportable_fdo_dispatch_release_buffer)(exportable as *mut c_void, buffer);
        }
    }
}

unsafe extern "C" fn complete_frame(data: *mut c_void) -> c_int {
    let frames = &*(data as *const ViewFrames);
    frames.completion_scheduled.store(false, Ordering::Release);
    let exportable = frames.exportable.load(Ordering::Acquire);
    if let (Ok(libraries), true) = (libraries(), exportable != 0) {
        (libraries.wpe_view_backend_exportable_fdo_dispatch_frame_complete)(exportable as *mut c_void);
    }
    0 // G_SOURCE_REMOVE
}

unsafe extern "C" fn release_frames(data: *mut c_void) {
    drop(Arc::from_raw(data as *const ViewFrames));
}

/// The storage of a published frame: the planes of the DMA-BUF (file descriptors of its own),
/// and the buffer of the web process, given back once the frame is retired.
pub(crate) struct WpeFrame {
    /// The planes' descriptors of the frame's own, closed when it is dropped.
    owned: Vec<OwnedFd>,
    fds: Vec<i32>,
    strides: Vec<u32>,
    offsets: Vec<u32>,
    modifier: u64,
    drm_format: u32,
    buffer: usize,
    frames: Arc<ViewFrames>,
}

impl Drop for WpeFrame {
    fn drop(&mut self) {
        self.fds.clear();
        self.owned.clear();
        let (frames, buffer) = (self.frames.clone(), self.buffer);
        // SAFETY: on the thread of WPE, which destroys the exportable too, so the buffer is one
        // of a live exportable when `exportable` is not 0.
        on_wpe(move |libraries| unsafe { frames.release_buffer(libraries, buffer as *mut c_void) });
    }
}

/// A buffer of the web process: as a DMA-BUF, it becomes a frame.
unsafe extern "C" fn on_export_dmabuf_resource(data: *mut c_void, resource: *const DmaBufResource) {
    let Ok(libraries) = libraries() else { return };
    // SAFETY: the data is the frames of the view, which the exportable holds while it exists.
    Arc::increment_strong_count(data as *const ViewFrames);
    let frames = Arc::from_raw(data as *const ViewFrames);
    let resource = &*resource;
    let buffer = resource.buffer_resource;
    let planes = usize::from(resource.n_planes).min(4);
    let format = wpe_input::frame_format(resource.format);
    let publish = frames.active.load(Ordering::Acquire) && planes > 0 && format.is_some();
    if publish {
        let (frame_format, alpha, _) = format.expect("checked above");
        let (width, height) = (resource.width, resource.height);
        // The budget counts the first plane as a linear image; the import takes the real layout
        // (offsets, strides and modifier of every plane).
        let stride = u64::from(resource.strides[0]).max(u64::from(width) * 4);
        let bytes = stride * u64::from(height);
        let sequence = frames.sequence.load(Ordering::Relaxed) + 1;
        let metadata = FrameMetadata {
            identity: FrameIdentity { source: SOURCE, generation: 1, sequence },
            width,
            height,
            visible: FrameRegion { x: 0, y: 0, width, height },
            format: frame_format,
            color: FrameColor::Srgb,
            alpha,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin: true,
            timestamp: std::time::Duration::ZERO,
            device: None,
            device_generation: 0,
            planes: vec![FramePlane { offset: 0, stride, length: bytes }],
            retained_bytes: bytes,
        };
        if let Ok(reservation) = frames.budget.reserve(metadata) {
            // Descriptors of the frame's own: the buffer's stay with the web process.
            let owned: Result<Vec<OwnedFd>, _> = resource.fds[..planes]
                .iter()
                .map(|fd| BorrowedFd::borrow_raw(*fd).try_clone_to_owned())
                .collect();
            if let Ok(owned) = owned {
                frames.sequence.store(sequence, Ordering::Relaxed);
                let fds = owned.iter().map(AsRawFd::as_raw_fd).collect();
                let lease = reservation.lease(WpeFrame {
                    owned,
                    fds,
                    strides: resource.strides[..planes].to_vec(),
                    offsets: resource.offsets[..planes].to_vec(),
                    modifier: resource.modifiers[0],
                    drm_format: resource.format,
                    buffer: buffer as usize,
                    frames: frames.clone(),
                });
                // The frame gives the buffer back when it is retired, published or not.
                let _ = frames.mailbox.publish(lease);
                frames.schedule_frame_complete(libraries);
                return;
            }
        }
    }
    // Not shown (hidden, a format the import does not take, a full budget): the buffer goes back
    // at once, and WebKit renders on.
    frames.release_buffer(libraries, buffer);
    frames.schedule_frame_complete(libraries);
}

static NON_DMA_BUF_REPORTED: AtomicBool = AtomicBool::new(false);

fn report_non_dma_buf(kind: &str) {
    if !NON_DMA_BUF_REPORTED.swap(true, Ordering::Relaxed) {
        if let Some(logger) = ferroui_base::logging::Logger::try_get(ferroui_base::logging::LogEventLevel::Warning, "WebView")
        {
            logger.log(
                None,
                &format!("WPE WebKit rendered a page into {kind}: only DMA-BUF frames are shown (the GPU path)."),
            );
        }
    }
}

/// A buffer of the web process that is no DMA-BUF (wl_drm): given back, not shown.
unsafe extern "C" fn on_export_buffer_resource(data: *mut c_void, buffer: *mut c_void) {
    let Ok(libraries) = libraries() else { return };
    report_non_dma_buf("a wl_drm buffer");
    Arc::increment_strong_count(data as *const ViewFrames);
    let frames = Arc::from_raw(data as *const ViewFrames);
    frames.release_buffer(libraries, buffer);
    frames.schedule_frame_complete(libraries);
}

/// A buffer in shared memory: the CPU path, which is never shown.
unsafe extern "C" fn on_export_shm_buffer(data: *mut c_void, buffer: *mut c_void) {
    let Ok(libraries) = libraries() else { return };
    report_non_dma_buf("shared memory");
    Arc::increment_strong_count(data as *const ViewFrames);
    let frames = Arc::from_raw(data as *const ViewFrames);
    let exportable = frames.exportable.load(Ordering::Acquire);
    if exportable != 0 {
        (libraries.wpe_view_backend_exportable_fdo_dispatch_release_shm_exported_buffer)(exportable as *mut c_void, buffer);
    }
    frames.schedule_frame_complete(libraries);
}

/// Imports the frames of a WPE view: DMA-BUFs, on a renderer that takes them.
struct WpeFrameImporter;

fn unsupported(message: &str) -> MediaError {
    MediaError::new(MediaErrorKind::Unsupported, message)
}

impl TextureFrameImporter for WpeFrameImporter {
    fn import(&self, interop: &dyn ICompositionGpuInterop, frame: &FrameLease) -> Result<ImportedTextureFrame, MediaError> {
        let handle_type = KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR;
        if !interop.supported_image_handle_types().iter().any(|value| value == handle_type) {
            return Err(unsupported("the renderer takes no DMA-BUF"));
        }
        let Some(page) = frame.resource::<WpeFrame>() else {
            return Err(unsupported("not a frame of a web view"));
        };
        let Some((_, _, format)) = wpe_input::frame_format(page.drm_format) else {
            return Err(unsupported("the format of the frame is not imported"));
        };
        let metadata = frame.metadata();
        let image = interop.import_image(
            Rc::new(LeasedPlatformHandle::new(page.fds[0] as isize, Some(handle_type), frame.clone())),
            PlatformGraphicsExternalImageProperties {
                width: metadata.width as i32,
                height: metadata.height as i32,
                format,
                top_left_origin: true,
                memory_size: metadata.retained_bytes,
                memory_offset: u64::from(page.offsets[0]),
                vulkan_properties: None,
                dma_buf_properties: Some(PlatformGraphicsExternalImageDmaBufProperties {
                    drm_format: page.drm_format,
                    drm_modifier: page.modifier,
                    plane_count: page.fds.len() as i32,
                    plane_fds: Some(page.fds.clone()),
                    plane_strides: Some(page.strides.clone()),
                    plane_offsets: Some(page.offsets.clone()),
                }),
            },
        );
        // The web process attached the buffer once it had rendered it; the kernel's implicit
        // fences of the DMA-BUF order the import after that rendering.
        let producer_ready = GpuCompletion::new();
        producer_ready.complete();
        Ok(ImportedTextureFrame { image, producer_ready })
    }
}

// --- Reports ---------------------------------------------------------------------------------

/// What WebKit reported, on its way to the UI thread.
enum Report {
    Starting { decision: usize, uri: String, is_user_initiated: bool, is_redirected: bool },
    Finished,
    Failed(CoreWebView2WebErrorStatus),
    Source(String),
    History(bool, bool),
    Title(String),
    Message { source: String, json: String },
    Script { id: u64, result: Result<String, String> },
    Status(String),
    Cursor(StandardCursorType),
    Caret(Option<ferroui_base::Rect>),
}

ferroui_base::ferro_thread_local! {
    /// The open engines of the UI thread.
    static ENGINES: RefCell<BTreeMap<u64, Weak<EngineState>>> = const { RefCell::new(BTreeMap::new()) };
}

static NEXT_ENGINE: AtomicU64 = AtomicU64::new(1);

/// Called on the thread of WPE.
fn report(engine: u64, report: Report) {
    Dispatcher::ui_thread().post(move || deliver(engine, report), DispatcherPriority::NORMAL);
}

/// Answers a navigation WebKit is holding, and lets go of it.
fn decide(decision: usize, allow: bool) {
    on_wpe(move |libraries| {
        let decision = decision as *mut c_void;
        // SAFETY: the reference taken in `on_decide_policy`, given back once here.
        unsafe {
            if allow {
                (libraries.webkit_policy_decision_use)(decision);
            } else {
                (libraries.webkit_policy_decision_ignore)(decision);
            }
            (libraries.g_object_unref)(decision);
        }
    });
}

/// On the UI thread.
fn deliver(engine: u64, report: Report) {
    let state = ENGINES.with(|engines| engines.borrow().get(&engine).and_then(Weak::upgrade));
    let Some(state) = state else {
        if let Report::Starting { decision, .. } = report {
            decide(decision, false);
        }
        return;
    };
    match report {
        Report::Starting { decision, uri, is_user_initiated, is_redirected } => {
            let id = if is_redirected { state.navigation.get() } else { state.navigation.get() + 1 };
            let allow =
                state.events.navigation_starting(&WebViewNavigation { id, uri, is_user_initiated, is_redirected });
            if allow {
                state.navigation.set(id);
                state.is_navigating.set(true);
            }
            decide(decision, allow);
        }
        Report::Finished => state.complete(true, CoreWebView2WebErrorStatus::Unknown),
        Report::Failed(status) => state.complete(false, status),
        Report::Source(uri) => state.events.source_changed(&uri),
        Report::History(back, forward) => state.events.history_changed(back, forward),
        Report::Title(title) => state.events.document_title_changed(&title),
        Report::Message { source, json } => state.events.web_message_received(&source, &json),
        Report::Script { id, result } => {
            let completion = state.scripts.borrow_mut().remove(&id);
            if let Some(completion) = completion {
                completion(match result {
                    Ok(text) => bridge::parse_result(&text),
                    Err(message) => Err(WebViewError::Engine(message)),
                });
            }
        }
        Report::Status(text) => state.events.status_text_changed(&text),
        Report::Cursor(cursor) => state.events.cursor_changed(cursor),
        Report::Caret(rect) => state.events.text_input_rect_changed(rect),
    }
}

fn engine_of(data: *mut c_void) -> u64 {
    data as usize as u64
}

fn report_history(libraries: &WpeLibraries, web_view: *mut c_void, engine: u64) {
    // SAFETY: a live web view, on the thread of WPE.
    let (back, forward) = unsafe {
        ((libraries.webkit_web_view_can_go_back)(web_view) != 0, (libraries.webkit_web_view_can_go_forward)(web_view) != 0)
    };
    report(engine, Report::History(back, forward));
}

unsafe extern "C" fn on_decide_policy(_web_view: *mut c_void, decision: *mut c_void, kind: c_int, data: *mut c_void) -> c_int {
    let Ok(libraries) = libraries() else { return 0 };
    if kind != POLICY_NAVIGATION_ACTION {
        return 0;
    }
    let action = (libraries.webkit_navigation_policy_decision_get_navigation_action)(decision);
    let request = (libraries.webkit_navigation_action_get_request)(action);
    let uri = text_of((libraries.webkit_uri_request_get_uri)(request));
    let navigation_type = (libraries.webkit_navigation_action_get_navigation_type)(action);
    let is_redirected = (libraries.webkit_navigation_action_is_redirect)(action) != 0;
    // Held until the UI thread has asked its handlers; `decide` gives the reference back.
    (libraries.g_object_ref)(decision);
    report(
        engine_of(data),
        Report::Starting {
            decision: decision as usize,
            uri,
            is_user_initiated: navigation_type == NAVIGATION_TYPE_LINK || navigation_type == NAVIGATION_TYPE_FORM,
            is_redirected,
        },
    );
    1
}

unsafe extern "C" fn on_load_changed(web_view: *mut c_void, event: c_int, data: *mut c_void) {
    let Ok(libraries) = libraries() else { return };
    if event == LOAD_COMMITTED || event == LOAD_FINISHED {
        report_history(libraries, web_view, engine_of(data));
    }
    if event == LOAD_FINISHED {
        report(engine_of(data), Report::Finished);
    }
}

unsafe extern "C" fn on_load_failed(
    _web_view: *mut c_void,
    _event: c_int,
    _uri: *const c_char,
    error: *mut GError,
    data: *mut c_void,
) -> c_int {
    let Ok(libraries) = libraries() else { return 0 };
    let is_canceled = !error.is_null()
        && (*error).domain == (libraries.webkit_network_error_quark)()
        && (*error).code == NETWORK_ERROR_CANCELLED;
    let status =
        if is_canceled { CoreWebView2WebErrorStatus::OperationCanceled } else { CoreWebView2WebErrorStatus::Unknown };
    report(engine_of(data), Report::Failed(status));
    0
}

unsafe extern "C" fn on_tls_failed(
    _web_view: *mut c_void,
    _uri: *const c_char,
    _certificate: *mut c_void,
    _errors: c_int,
    data: *mut c_void,
) -> c_int {
    report(engine_of(data), Report::Failed(CoreWebView2WebErrorStatus::CertificateInvalid));
    0
}

unsafe extern "C" fn on_uri(web_view: *mut c_void, _property: *mut c_void, data: *mut c_void) {
    let Ok(libraries) = libraries() else { return };
    report(engine_of(data), Report::Source(text_of((libraries.webkit_web_view_get_uri)(web_view))));
    report_history(libraries, web_view, engine_of(data));
}

unsafe extern "C" fn on_title(web_view: *mut c_void, _property: *mut c_void, data: *mut c_void) {
    let Ok(libraries) = libraries() else { return };
    report(engine_of(data), Report::Title(text_of((libraries.webkit_web_view_get_title)(web_view))));
}

/// The link under the pointer is the status text; it and editable text set the cursor, which the
/// page cannot set itself without a native view.
unsafe extern "C" fn on_mouse_target(_web_view: *mut c_void, hit: *mut c_void, _modifiers: c_uint, data: *mut c_void) {
    let Ok(libraries) = libraries() else { return };
    let is_link = !hit.is_null() && (libraries.webkit_hit_test_result_context_is_link)(hit) != 0;
    let is_editable = !hit.is_null() && (libraries.webkit_hit_test_result_context_is_editable)(hit) != 0;
    let text = if is_link { text_of((libraries.webkit_hit_test_result_get_link_uri)(hit)) } else { String::new() };
    let cursor = if is_link {
        StandardCursorType::Hand
    } else if is_editable {
        StandardCursorType::Ibeam
    } else {
        StandardCursorType::Arrow
    };
    report(engine_of(data), Report::Status(text));
    report(engine_of(data), Report::Cursor(cursor));
}

struct MessageData {
    engine: u64,
    web_view: usize,
}

unsafe extern "C" fn on_message(_manager: *mut c_void, result: *mut c_void, data: *mut c_void) {
    let Ok(libraries) = libraries() else { return };
    let data = &*(data as *const MessageData);
    let value = match libraries.javascript_result_value {
        Some(get) => get(result),
        None => result,
    };
    let text = (libraries.jsc_value_to_string)(value);
    let json = text_of(text);
    (libraries.g_free)(text.cast());
    let source = text_of((libraries.webkit_web_view_get_uri)(data.web_view as *mut c_void));
    report(data.engine, Report::Message { source, json });
}

/// A caret report of the top document: `[left, top, width, height]` in CSS pixels of the
/// viewport, or `null` when no editable element has the focus.
unsafe extern "C" fn on_caret_message(_manager: *mut c_void, result: *mut c_void, data: *mut c_void) {
    let Ok(libraries) = libraries() else { return };
    let engine = data as usize as u64;
    let value = match libraries.javascript_result_value {
        Some(get) => get(result),
        None => result,
    };
    let text = (libraries.jsc_value_to_string)(value);
    let report_text = text_of(text);
    (libraries.g_free)(text.cast());
    report(engine, Report::Caret(wpe_input::caret_rect(&report_text)));
}

unsafe extern "C" fn free_message_data(data: *mut c_void, _closure: *mut c_void) {
    drop(Box::from_raw(data as *mut MessageData));
}

struct ScriptRequest {
    engine: u64,
    id: u64,
}

unsafe extern "C" fn on_script_finished(source: *mut c_void, task: *mut c_void, data: *mut c_void) {
    let request = Box::from_raw(data as *mut ScriptRequest);
    let Ok(libraries) = libraries() else { return };
    let mut error = std::ptr::null_mut::<GError>();
    let value = (libraries.webkit_web_view_evaluate_javascript_finish)(source, task, &mut error);
    let outcome = if value.is_null() {
        let message = if error.is_null() { String::new() } else { text_of((*error).message) };
        if !error.is_null() {
            (libraries.g_error_free)(error);
        }
        Err(message)
    } else {
        let text = (libraries.jsc_value_to_string)(value);
        let outcome = text_of(text);
        (libraries.g_free)(text.cast());
        (libraries.g_object_unref)(value);
        Ok(outcome)
    };
    report(request.engine, Report::Script { id: request.id, result: outcome });
}

// --- The view ------------------------------------------------------------------------------

/// The objects of a view, as numbers: they are only touched on the thread of WPE.
#[derive(Clone, Copy)]
struct View {
    web_view: usize,
    manager: usize,
    message_signal: c_ulong,
    caret_signal: c_ulong,
    /// The `wpe_view_backend` of the exportable.
    backend: usize,
}

/// What the web view backend destroys with the view: the exportable, then its frames' reference.
struct BackendOwner {
    exportable: usize,
    frames: *const ViewFrames,
}

unsafe extern "C" fn destroy_backend(data: *mut c_void) {
    let owner = Box::from_raw(data as *mut BackendOwner);
    let frames = Arc::from_raw(owner.frames);
    frames.exportable.store(0, Ordering::Release);
    if let Ok(libraries) = libraries() {
        (libraries.wpe_view_backend_exportable_fdo_destroy)(owner.exportable as *mut c_void);
    }
    drop(frames);
}

/// Makes the view on the thread of WPE.
///
/// # Safety
/// On the thread of WPE, which is initialized.
unsafe fn create_view(libraries: &WpeLibraries, engine: u64, frames: &Arc<ViewFrames>) -> Option<View> {
    let frames_data = Arc::into_raw(frames.clone());
    let exportable = (libraries.wpe_view_backend_exportable_fdo_create)(&CLIENT, frames_data as *mut c_void, 1, 1);
    if exportable.is_null() {
        drop(Arc::from_raw(frames_data));
        return None;
    }
    frames.exportable.store(exportable as usize, Ordering::Release);
    let backend = (libraries.wpe_view_backend_exportable_fdo_get_view_backend)(exportable);
    let owner = Box::into_raw(Box::new(BackendOwner { exportable: exportable as usize, frames: frames_data }));
    let view_backend = (libraries.webkit_web_view_backend_new)(backend, destroy_backend as *const c_void, owner.cast());

    let script = c_text(&bridge::document_script(POST_MESSAGE));
    let data = engine as usize as *mut c_void;
    let manager = (libraries.webkit_user_content_manager_new)();
    let user_script = (libraries.webkit_user_script_new)(
        script.as_ptr(),
        INJECT_ALL_FRAMES,
        INJECT_AT_DOCUMENT_START,
        std::ptr::null(),
        std::ptr::null(),
    );
    (libraries.webkit_user_content_manager_add_script)(manager, user_script);
    (libraries.webkit_user_script_unref)(user_script);
    (libraries.webkit_user_content_manager_register_script_message_handler)(manager, MESSAGE_HANDLER.as_ptr(), std::ptr::null());
    // The caret of the focused editable element, for the input method (top document only: its
    // coordinates are the view's).
    let caret_script = c_text(wpe_input::CARET_SCRIPT);
    let caret_user_script = (libraries.webkit_user_script_new)(
        caret_script.as_ptr(),
        INJECT_TOP_FRAME,
        INJECT_AT_DOCUMENT_START,
        std::ptr::null(),
        std::ptr::null(),
    );
    (libraries.webkit_user_content_manager_add_script)(manager, caret_user_script);
    (libraries.webkit_user_script_unref)(caret_user_script);
    (libraries.webkit_user_content_manager_register_script_message_handler)(manager, CARET_HANDLER.as_ptr(), std::ptr::null());
    // The backend and the content manager are construct properties.
    let web_view = (libraries.g_object_new)(
        (libraries.webkit_web_view_get_type)(),
        c"backend".as_ptr(),
        view_backend,
        c"user-content-manager".as_ptr(),
        manager,
        std::ptr::null::<c_char>(),
    );
    if web_view.is_null() {
        (libraries.g_object_unref)(manager);
        return None;
    }
    let connect = |object: *mut c_void, signal: &CStr, callback: *const c_void| {
        (libraries.g_signal_connect_data)(object, signal.as_ptr(), callback, data, std::ptr::null(), 0)
    };
    connect(web_view, c"decide-policy", on_decide_policy as *const c_void);
    connect(web_view, c"load-changed", on_load_changed as *const c_void);
    connect(web_view, c"load-failed", on_load_failed as *const c_void);
    connect(web_view, c"load-failed-with-tls-errors", on_tls_failed as *const c_void);
    connect(web_view, c"notify::uri", on_uri as *const c_void);
    connect(web_view, c"notify::title", on_title as *const c_void);
    connect(web_view, c"mouse-target-changed", on_mouse_target as *const c_void);
    let message_data = Box::into_raw(Box::new(MessageData { engine, web_view: web_view as usize }));
    let message_signal = (libraries.g_signal_connect_data)(
        manager,
        MESSAGE_SIGNAL.as_ptr(),
        on_message as *const c_void,
        message_data.cast(),
        free_message_data as *const c_void,
        0,
    );
    // The caret reports carry the number of the engine; nothing to free.
    let caret_signal = connect(manager, CARET_SIGNAL, on_caret_message as *const c_void);
    (libraries.wpe_view_backend_add_activity_state)(backend, ACTIVITY_IN_WINDOW);
    Some(View {
        web_view: web_view as usize,
        manager: manager as usize,
        message_signal,
        caret_signal,
        backend: backend as usize,
    })
}

/// The control of a view started from the native control host of a Wayland window: no native
/// surface, the page is drawn from its frames alone.
struct FrameOnlyControl;

impl IPlatformHandle for FrameOnlyControl {
    fn handle(&self) -> isize {
        0
    }

    fn handle_descriptor(&self) -> Option<&str> {
        Some(FRAME_ONLY)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_native_control_host_destroyable_control_handle(&self) -> Option<&dyn INativeControlHostDestroyableControlHandle> {
        Some(self)
    }
}

impl INativeControlHostDestroyableControlHandle for FrameOnlyControl {
    fn destroy(&self) {}
}

/// The window the native control host holds for the view: an unmapped X window of its own. In the
/// frame modes the host keeps it hidden; WPE never draws into it.
struct PlaceholderWindow {
    window: c_ulong,
}

/// The connection of the placeholder windows, opened with the first.
fn placeholder_display(libraries: &WpeLibraries) -> Option<usize> {
    static DISPLAY: OnceLock<usize> = OnceLock::new();
    // SAFETY: opens the display of `DISPLAY` once, kept for the process.
    let display = *DISPLAY.get_or_init(|| unsafe { (libraries.XOpenDisplay)(std::ptr::null()) as usize });
    (display != 0).then_some(display)
}

impl PlaceholderWindow {
    fn create(libraries: &WpeLibraries) -> Option<Rc<PlaceholderWindow>> {
        let display = placeholder_display(libraries)? as *mut c_void;
        // SAFETY: a live display; a 1 by 1 child of the root, never mapped by this code.
        let window = unsafe {
            let root = (libraries.XDefaultRootWindow)(display);
            let window = (libraries.XCreateSimpleWindow)(display, root, 0, 0, 1, 1, 0, 0, 0);
            (libraries.XFlush)(display);
            window
        };
        (window != 0).then(|| Rc::new(PlaceholderWindow { window }))
    }
}

impl Drop for PlaceholderWindow {
    fn drop(&mut self) {
        if let Ok(libraries) = libraries() {
            if let Some(display) = placeholder_display(libraries) {
                // SAFETY: the window of this placeholder, destroyed once.
                unsafe {
                    (libraries.XDestroyWindow)(display as *mut c_void, self.window);
                    (libraries.XFlush)(display as *mut c_void);
                }
            }
        }
    }
}

impl IPlatformHandle for PlaceholderWindow {
    fn handle(&self) -> isize {
        self.window as isize
    }

    fn handle_descriptor(&self) -> Option<&str> {
        Some("XID")
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_native_control_host_destroyable_control_handle(&self) -> Option<&dyn INativeControlHostDestroyableControlHandle> {
        Some(self)
    }
}

impl INativeControlHostDestroyableControlHandle for PlaceholderWindow {
    /// The window is destroyed with the engine.
    fn destroy(&self) {}
}

struct EngineState {
    events: Rc<dyn IWebViewEngineEvents>,
    scripts: RefCell<HashMap<u64, ScriptCompletion>>,
    next_script: Cell<u64>,
    navigation: Cell<u64>,
    is_navigating: Cell<bool>,
}

impl EngineState {
    fn complete(&self, is_success: bool, status: CoreWebView2WebErrorStatus) {
        // WebKit reports a failed load as failed and then as finished.
        if self.is_navigating.replace(false) {
            self.events.navigation_completed(self.navigation.get(), is_success, status);
        }
    }
}

/// What the engine and its frame producer share.
struct Inner {
    id: u64,
    state: Rc<EngineState>,
    view: View,
    frames: Arc<ViewFrames>,
    /// The control the native control host holds: an X placeholder window, or nothing native.
    control: Rc<dyn IPlatformHandle>,
    is_closed: Cell<bool>,
    /// The text of the last key that was given to the page as a key: the text input of that key
    /// that follows is not inserted a second time.
    last_key_text: RefCell<Option<String>>,
    started: Instant,
}

impl Inner {
    fn on_view(&self, action: impl FnOnce(&'static WpeLibraries, View) + Send + 'static) {
        if self.is_closed.get() {
            return;
        }
        let view = self.view;
        on_wpe(move |libraries| action(libraries, view));
    }

    fn time(&self) -> u32 {
        self.started.elapsed().as_millis() as u32
    }

    fn evaluate(&self, script: String, request: Option<ScriptRequest>) {
        self.on_view(move |libraries, view| {
            let source = c_text(&script);
            let (callback, data): (*const c_void, *mut c_void) = match request {
                Some(request) => (on_script_finished as *const c_void, Box::into_raw(Box::new(request)).cast()),
                None => (std::ptr::null(), std::ptr::null_mut()),
            };
            // SAFETY: a live web view; the callback takes the request back, once.
            unsafe {
                (libraries.webkit_web_view_evaluate_javascript)(
                    view.web_view as *mut c_void,
                    source.as_ptr(),
                    -1,
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    callback,
                    data,
                );
            }
        });
    }

    fn set_activity(&self, state: u32, on: bool) {
        // SAFETY: the backend of a live view, on its thread.
        self.on_view(move |libraries, view| unsafe {
            if on {
                (libraries.wpe_view_backend_add_activity_state)(view.backend as *mut c_void, state);
            } else {
                (libraries.wpe_view_backend_remove_activity_state)(view.backend as *mut c_void, state);
            }
        });
    }

    fn close(&self) {
        if self.is_closed.replace(true) {
            return;
        }
        ENGINES.with(|engines| engines.borrow_mut().remove(&self.id));
        self.frames.active.store(false, Ordering::Release);
        self.frames.mailbox.clear();
        let view = self.view;
        on_wpe(move |libraries| {
            // SAFETY: the objects of this engine, released once: `is_closed` guards this call.
            // The view releases its backend, whose destroy notification destroys the exportable.
            unsafe {
                let manager = view.manager as *mut c_void;
                (libraries.g_signal_handler_disconnect)(manager, view.message_signal);
                (libraries.g_signal_handler_disconnect)(manager, view.caret_signal);
                (libraries.webkit_user_content_manager_unregister_script_message_handler)(
                    manager,
                    MESSAGE_HANDLER.as_ptr(),
                    std::ptr::null(),
                );
                (libraries.webkit_user_content_manager_unregister_script_message_handler)(
                    manager,
                    CARET_HANDLER.as_ptr(),
                    std::ptr::null(),
                );
                (libraries.webkit_web_view_stop_loading)(view.web_view as *mut c_void);
                (libraries.g_object_unref)(view.web_view as *mut c_void);
                (libraries.g_object_unref)(manager);
            }
        });
        let scripts = std::mem::take(&mut *self.state.scripts.borrow_mut());
        for (_, completion) in scripts {
            completion(Err(WebViewError::Closed));
        }
    }
}

/// The WPE engine.
struct WpeEngine {
    inner: Rc<Inner>,
    producer: Rc<WpeFrameProducer>,
}

/// The frame producer of the WPE engine.
struct WpeFrameProducer {
    inner: Weak<Inner>,
    mailbox: Arc<FrameMailbox>,
}

impl IWebViewFrameProducer for WpeFrameProducer {
    fn frames(&self) -> Arc<FrameMailbox> {
        self.mailbox.clone()
    }

    fn importer(&self) -> Rc<dyn TextureFrameImporter> {
        Rc::new(WpeFrameImporter)
    }

    fn resize(&self, viewport: WebViewViewport) {
        let Some(inner) = self.inner.upgrade() else { return };
        let (width, height) = wpe_input::logical_size(
            viewport.size.width.max(0) as u32,
            viewport.size.height.max(0) as u32,
            viewport.scale,
        );
        let scale = viewport.scale as f32;
        // SAFETY: the backend of a live view, on its thread.
        inner.on_view(move |libraries, view| unsafe {
            (libraries.wpe_view_backend_dispatch_set_device_scale_factor)(view.backend as *mut c_void, scale);
            (libraries.wpe_view_backend_dispatch_set_size)(view.backend as *mut c_void, width, height);
        });
    }

    fn set_active(&self, active: bool) {
        let Some(inner) = self.inner.upgrade() else { return };
        inner.frames.active.store(active, Ordering::Release);
        if !active {
            inner.frames.mailbox.clear();
        }
        inner.set_activity(ACTIVITY_VISIBLE, active);
    }

    fn pointer_input(&self, event: &WebViewPointerEvent) -> bool {
        let Some(inner) = self.inner.upgrade() else { return false };
        let (x, y) = (event.position.x.round() as c_int, event.position.y.round() as c_int);
        let modifiers = wpe_input::pointer_modifiers(event);
        let time = inner.time();
        match wpe_input::wpe_pointer(event) {
            WpePointer::Pointer { kind, button, state } => {
                // SAFETY: the backend of a live view, on its thread; the event lives for the call.
                inner.on_view(move |libraries, view| unsafe {
                    let mut event = WpePointerEvent { kind, time, x, y, button, state, modifiers };
                    (libraries.wpe_view_backend_dispatch_pointer_event)(view.backend as *mut c_void, &mut event);
                });
                true
            }
            WpePointer::Axis { x: x_axis, y: y_axis } => {
                // SAFETY: as above.
                inner.on_view(move |libraries, view| unsafe {
                    let mut event = WpeAxisEvent {
                        kind: wpe_input::WPE_AXIS_SMOOTH_2D,
                        time,
                        x,
                        y,
                        axis: 0,
                        value: 0,
                        modifiers,
                        x_axis,
                        y_axis,
                    };
                    (libraries.wpe_view_backend_dispatch_axis_event)(view.backend as *mut c_void, &mut event);
                });
                true
            }
            WpePointer::None => false,
        }
    }

    fn key_input(&self, event: &WebViewKeyEvent) -> bool {
        let Some(inner) = self.inner.upgrade() else { return false };
        let key_code = wpe_input::keysym_of(event.key, event.key_symbol.as_deref());
        if key_code == 0 {
            return false;
        }
        if event.is_down && wpe_input::keysym_of_key(event.key).is_none() {
            // WebKit types the text of this key: its text input is not inserted again.
            *inner.last_key_text.borrow_mut() = event.key_symbol.clone();
        }
        let hardware_key_code = wpe_input::hardware_key_code(event.physical_key);
        let modifiers = wpe_input::key_modifiers(event.modifiers);
        let pressed = event.is_down;
        let time = inner.time();
        // SAFETY: the backend of a live view, on its thread; the event lives for the call.
        inner.on_view(move |libraries, view| unsafe {
            let mut event = WpeKeyboardEvent { time, key_code, hardware_key_code, pressed, modifiers };
            (libraries.wpe_view_backend_dispatch_keyboard_event)(view.backend as *mut c_void, &mut event);
        });
        true
    }

    fn text_input(&self, text: &str) {
        let Some(inner) = self.inner.upgrade() else { return };
        let typed = inner.last_key_text.borrow_mut().take();
        if typed.as_deref() == Some(text) {
            return;
        }
        // Committed text of the input method.
        let text = c_text(text);
        // SAFETY: a live web view, on its thread; the texts live for the call.
        inner.on_view(move |libraries, view| unsafe {
            (libraries.webkit_web_view_execute_editing_command_with_argument)(
                view.web_view as *mut c_void,
                c"InsertText".as_ptr(),
                text.as_ptr(),
            );
        });
    }

    fn set_composition(&self, _text: Option<&str>, _cursor: Option<i32>) {
        // The composition stays in the input method until it is committed (docs/webview.md).
    }

    fn focus_changed(&self, focused: bool) {
        if let Some(inner) = self.inner.upgrade() {
            inner.set_activity(ACTIVITY_FOCUSED, focused);
        }
    }
}

impl IWebViewEngine for WpeEngine {
    fn native_control(&self) -> Rc<dyn IPlatformHandle> {
        self.inner.control.clone()
    }

    fn close(&self) {
        self.inner.close();
    }

    fn navigate(&self, uri: &str) {
        let uri = c_text(uri);
        // SAFETY: a live web view, on its thread.
        self.inner.on_view(move |libraries, view| unsafe {
            (libraries.webkit_web_view_load_uri)(view.web_view as *mut c_void, uri.as_ptr())
        });
    }

    fn navigate_to_string(&self, html: &str) {
        let html = c_text(html);
        // SAFETY: a live web view, on its thread; the base address is nullable.
        self.inner.on_view(move |libraries, view| unsafe {
            (libraries.webkit_web_view_load_html)(view.web_view as *mut c_void, html.as_ptr(), std::ptr::null());
        });
    }

    fn reload(&self) {
        // SAFETY: a live web view, on its thread.
        self.inner.on_view(|libraries, view| unsafe { (libraries.webkit_web_view_reload)(view.web_view as *mut c_void) });
    }

    fn stop(&self) {
        // SAFETY: a live web view, on its thread.
        self.inner
            .on_view(|libraries, view| unsafe { (libraries.webkit_web_view_stop_loading)(view.web_view as *mut c_void) });
    }

    fn go_back(&self) {
        // SAFETY: a live web view, on its thread.
        self.inner.on_view(|libraries, view| unsafe { (libraries.webkit_web_view_go_back)(view.web_view as *mut c_void) });
    }

    fn go_forward(&self) {
        // SAFETY: a live web view, on its thread.
        self.inner
            .on_view(|libraries, view| unsafe { (libraries.webkit_web_view_go_forward)(view.web_view as *mut c_void) });
    }

    fn execute_script(&self, script: &str, completion: ScriptCompletion) {
        if self.inner.is_closed.get() {
            completion(Err(WebViewError::Closed));
            return;
        }
        let state = &self.inner.state;
        let id = state.next_script.get();
        state.next_script.set(id + 1);
        state.scripts.borrow_mut().insert(id, completion);
        self.inner.evaluate(bridge::result_script(script), Some(ScriptRequest { engine: self.inner.id, id }));
    }

    fn post_web_message_as_json(&self, json: &str) {
        self.inner.evaluate(bridge::deliver_script(json), None);
    }

    fn capabilities(&self) -> WebViewCapabilities {
        engine_capabilities()
    }

    fn frame_producer(&self) -> Option<Rc<dyn IWebViewFrameProducer>> {
        Some(self.producer.clone())
    }
}

impl Drop for WpeEngine {
    fn drop(&mut self) {
        self.inner.close();
    }
}

/// What a WPE engine can do.
fn engine_capabilities() -> WebViewCapabilities {
    WebViewCapabilities {
        airspace_modes: vec![WebViewAirspaceMode::GpuSurface, WebViewAirspaceMode::Offscreen],
        status_text: true,
        ..WebViewCapabilities::default()
    }
}

/// Whether WPE WebKit can be used: its libraries load and its thread started.
fn is_available() -> bool {
    libraries().is_ok() && wpe_thread().is_ok()
}

fn create_engine(events: Rc<dyn IWebViewEngineEvents>, x11: bool) -> Result<Rc<dyn IWebViewEngine>, WebViewError> {
    let libraries = libraries()?;
    wpe_thread()?;
    let control: Rc<dyn IPlatformHandle> = if x11 {
        PlaceholderWindow::create(libraries)
            .ok_or_else(|| WebViewError::Unavailable("no X display for the window of the web view".to_owned()))?
    } else {
        Rc::new(FrameOnlyControl)
    };
    let id = NEXT_ENGINE.fetch_add(1, Ordering::Relaxed);
    let frames = ViewFrames::new();
    let view_frames = frames.clone();
    // SAFETY: on the thread of WPE, which is initialized. The view is numbers that only that
    // thread dereferences.
    let view = on_wpe_and_wait(move |libraries| unsafe { create_view(libraries, id, &view_frames) })
        .flatten()
        .ok_or_else(|| WebViewError::Engine("the WPE view was not created".to_owned()))?;
    let state = Rc::new(EngineState {
        events: events.clone(),
        scripts: RefCell::new(HashMap::new()),
        next_script: Cell::new(1),
        navigation: Cell::new(0),
        is_navigating: Cell::new(false),
    });
    ENGINES.with(|engines| engines.borrow_mut().insert(id, Rc::downgrade(&state)));
    let mailbox = frames.mailbox.clone();
    let inner = Rc::new(Inner {
        id,
        state,
        view,
        frames,
        control,
        is_closed: Cell::new(false),
        last_key_text: RefCell::new(None),
        started: Instant::now(),
    });
    let producer = Rc::new(WpeFrameProducer { inner: Rc::downgrade(&inner), mailbox });
    let engine = Rc::new(WpeEngine { inner: inner.clone(), producer });
    let weak = Rc::downgrade(&inner);
    Dispatcher::ui_thread().post_local(
        move || {
            if weak.upgrade().is_some_and(|inner| !inner.is_closed.get()) {
                events.initialized(Ok(()));
            }
        },
        DispatcherPriority::NORMAL,
    );
    Ok(engine)
}

/// The engines of Linux: WPE WebKit for the frame modes where it is installed, WebKitGTK for
/// `Embedded` and wherever WPE WebKit is not.
pub(super) struct LinuxFrameEngineFactory {
    gtk: super::linux::LinuxEngineFactory,
}

impl LinuxFrameEngineFactory {
    pub(super) fn new() -> Self {
        Self { gtk: super::linux::LinuxEngineFactory }
    }
}

impl IWebViewEngineFactory for LinuxFrameEngineFactory {
    fn create(
        &self,
        parent: Rc<dyn IPlatformHandle>,
        events: Rc<dyn IWebViewEngineEvents>,
    ) -> Result<Rc<dyn IWebViewEngine>, WebViewError> {
        self.gtk.create(parent, events)
    }

    fn capabilities(&self) -> WebViewCapabilities {
        let mut capabilities = self.gtk.capabilities();
        if is_available() {
            capabilities.airspace_modes.extend(engine_capabilities().airspace_modes);
        }
        capabilities
    }

    fn create_with_options(
        &self,
        parent: Rc<dyn IPlatformHandle>,
        events: Rc<dyn IWebViewEngineEvents>,
        options: &CoreWebView2EnvironmentOptions,
    ) -> Result<Rc<dyn IWebViewEngine>, WebViewError> {
        let descriptor = parent.handle_descriptor();
        let x11 = descriptor == Some("XID");
        if options.airspace_mode != WebViewAirspaceMode::Embedded && (x11 || descriptor == Some(WAYLAND_FRAME_HOST)) {
            match create_engine(events.clone(), x11) {
                Ok(engine) => return Ok(engine),
                Err(error) => {
                    if let Some(logger) =
                        ferroui_base::logging::Logger::try_get(ferroui_base::logging::LogEventLevel::Warning, "WebView")
                    {
                        logger.log(None, &format!("WPE WebKit is not used, the page is embedded: {error}"));
                    }
                }
            }
        }
        // `Embedded`, or WPE WebKit is not there: WebKitGTK, whose capabilities say `Embedded`.
        self.gtk.create_with_options(parent, events, options)
    }
}
