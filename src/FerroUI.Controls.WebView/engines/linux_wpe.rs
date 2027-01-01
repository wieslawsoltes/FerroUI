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
//! The composition of the input method is shown in the page through a `WebKitInputMethodContext`
//! of the engine's own, a subclass registered at run time against the class layout of the WebKit
//! that is loaded (`input_method_type`; without a known layout committed text is inserted as
//! before). Snapshots (`webkit_web_view_get_snapshot`, WebKit 2.52 and later), a proxy and a
//! profile folder of the view's own (a network session of the 2.0 API, a web context of the 1.x
//! APIs) and requests for new windows (`create`) are as in WebKitGTK.
//!
//! Left for later (recorded in docs/webview.md): accessibility (WPE has its own AT-SPI tree, not
//! attached to the window's). Frame completion is paced by compositor presentation via
//! `IWebViewFrameProducer::frame_presented` with a watchdog fallback timer.

use super::bridge;
use super::wpe_input::{self, Preedit, PreeditSignal, WpePointer};
use crate::engine::{
    CoreWebView2EnvironmentOptions, CoreWebView2WebErrorStatus, IWebViewEngine, IWebViewEngineEvents,
    IWebViewEngineFactory, ScriptCompletion, SnapshotCompletion, WebViewAirspaceMode, WebViewCapabilities,
    WebViewError, WebViewNavigation,
};
use crate::frames::{
    IWebViewFrameProducer, WebViewKeyEvent, WebViewPointerEvent, WebViewPointerEventKind, WebViewViewport,
};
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
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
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
/// `WEBKIT_SNAPSHOT_REGION_VISIBLE` and `WEBKIT_SNAPSHOT_OPTIONS_NONE`.
const SNAPSHOT_REGION_VISIBLE: c_int = 0;
const SNAPSHOT_OPTIONS_NONE: c_int = 0;
/// `WEBKIT_NETWORK_PROXY_MODE_CUSTOM`.
const NETWORK_PROXY_MODE_CUSTOM: c_int = 2;
/// `wpe_view_activity_state_visible`, `_focused`, `_in_window`.
const ACTIVITY_VISIBLE: u32 = 1 << 0;
const ACTIVITY_FOCUSED: u32 = 1 << 1;
const ACTIVITY_IN_WINDOW: u32 = 1 << 2;
/// `EGL_PLATFORM_DEVICE_EXT`, `EGL_PLATFORM_SURFACELESS_MESA`, and DRM device query constants.
const EGL_PLATFORM_DEVICE_EXT: c_uint = 0x313F;
const EGL_PLATFORM_SURFACELESS_MESA: c_uint = 0x31DD;
const EGL_DRM_DEVICE_FILE_EXT: c_int = 0x3233;
const EGL_DRM_RENDER_NODE_FILE_EXT: c_int = 0x3377;
/// Fallback interval for unpublished/hidden frames: about 60 a second.
const FRAME_INTERVAL_MS: c_uint = 16;
/// Watchdog fallback if compositor presentation stalls (minimized/throttled window).
const WATCHDOG_FRAME_INTERVAL_MS: c_uint = 50;
/// The source number of the frames of web views in the frame identities.
const SOURCE: u64 = 0x5745_4256; // "WEBV"

native_functions! {
    /// Common WebKit, GObject, and GLib functions shared by both the modern WPE Platform 2.0 API
    /// (WPE WebKit 2.50+) and the legacy `libwpe-1.0` + `WPEBackend-fdo` API.
    pub(crate) struct WpeApi(webkit, gobject, glib) {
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
        gobject::g_object_get_type: unsafe extern "C" fn() -> usize;
        gobject::g_type_query: unsafe extern "C" fn(usize, *mut GTypeQuery);
        gobject::g_type_check_instance_is_a: unsafe extern "C" fn(*mut c_void, usize) -> c_int;
        gobject::g_type_register_static_simple:
            unsafe extern "C" fn(usize, *const c_char, c_uint, *const c_void, c_uint, *const c_void, c_int) -> usize;
        gobject::g_signal_emit_by_name: unsafe extern "C" fn(*mut c_void, *const c_char, ...);
        glib::g_strdup: unsafe extern "C" fn(*const c_char) -> *mut c_char;
        glib::g_list_append: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        glib::g_bytes_get_data: unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_void;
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
        webkit::webkit_navigation_action_is_user_gesture: unsafe extern "C" fn(*mut c_void) -> c_int;
        webkit::webkit_network_proxy_settings_new:
            unsafe extern "C" fn(*const c_char, *const *const c_char) -> *mut c_void;
        webkit::webkit_network_proxy_settings_free: unsafe extern "C" fn(*mut c_void);
        webkit::webkit_uri_request_get_uri: unsafe extern "C" fn(*mut c_void) -> *const c_char;
        webkit::webkit_policy_decision_use: unsafe extern "C" fn(*mut c_void);
        webkit::webkit_policy_decision_ignore: unsafe extern "C" fn(*mut c_void);
        webkit::webkit_network_error_quark: unsafe extern "C" fn() -> c_uint;
    }
}

native_functions! {
    /// Modern WPE Platform 2.0 API built directly into `libWPEWebKit-2.0.so.1` (WPE WebKit 2.50+):
    /// headless DRM/DMA-BUF display, `WPEView`, `WPEBufferDMABuf`, and `WPEEvent`.
    pub(crate) struct WpePlatformApi(webkit) {
        webkit::wpe_display_headless_new: unsafe extern "C" fn() -> *mut c_void;
        webkit::wpe_display_connect: unsafe extern "C" fn(*mut c_void, *mut *mut GError) -> c_int;
        webkit::webkit_web_view_get_wpe_view: unsafe extern "C" fn(*mut c_void) -> *mut c_void;
        webkit::wpe_view_get_toplevel: unsafe extern "C" fn(*mut c_void) -> *mut c_void;
        webkit::wpe_view_map: unsafe extern "C" fn(*mut c_void);
        webkit::wpe_view_unmap: unsafe extern "C" fn(*mut c_void);
        webkit::wpe_view_closed: unsafe extern "C" fn(*mut c_void);
        webkit::wpe_view_set_visible: unsafe extern "C" fn(*mut c_void, c_int);
        webkit::wpe_view_resized: unsafe extern "C" fn(*mut c_void, c_int, c_int);
        webkit::wpe_view_focus_in: unsafe extern "C" fn(*mut c_void);
        webkit::wpe_view_focus_out: unsafe extern "C" fn(*mut c_void);
        webkit::wpe_view_buffer_rendered: unsafe extern "C" fn(*mut c_void, *mut c_void);
        webkit::wpe_view_buffer_released: unsafe extern "C" fn(*mut c_void, *mut c_void);
        webkit::wpe_view_event: unsafe extern "C" fn(*mut c_void, *mut c_void);
        webkit::wpe_view_compute_press_count: unsafe extern "C" fn(*mut c_void, f64, f64, u32, u32) -> u32;
        webkit::wpe_buffer_get_width: unsafe extern "C" fn(*mut c_void) -> c_int;
        webkit::wpe_buffer_get_height: unsafe extern "C" fn(*mut c_void) -> c_int;
        webkit::wpe_buffer_dma_buf_get_type: unsafe extern "C" fn() -> usize;
        webkit::wpe_buffer_dma_buf_get_format: unsafe extern "C" fn(*mut c_void) -> u32;
        webkit::wpe_buffer_dma_buf_get_n_planes: unsafe extern "C" fn(*mut c_void) -> u32;
        webkit::wpe_buffer_dma_buf_get_fd: unsafe extern "C" fn(*mut c_void, u32) -> c_int;
        webkit::wpe_buffer_dma_buf_get_offset: unsafe extern "C" fn(*mut c_void, u32) -> u32;
        webkit::wpe_buffer_dma_buf_get_stride: unsafe extern "C" fn(*mut c_void, u32) -> u32;
        webkit::wpe_buffer_dma_buf_get_modifier: unsafe extern "C" fn(*mut c_void) -> u64;
        webkit::wpe_event_pointer_move_new:
            unsafe extern "C" fn(c_int, *mut c_void, c_int, u32, u32, f64, f64, f64, f64) -> *mut c_void;
        webkit::wpe_event_pointer_button_new:
            unsafe extern "C" fn(c_int, *mut c_void, c_int, u32, u32, u32, f64, f64, u32) -> *mut c_void;
        webkit::wpe_event_scroll_new:
            unsafe extern "C" fn(*mut c_void, c_int, u32, u32, f64, f64, c_int, c_int, f64, f64) -> *mut c_void;
        webkit::wpe_event_keyboard_new:
            unsafe extern "C" fn(c_int, *mut c_void, c_int, u32, u32, u32, u32) -> *mut c_void;
        webkit::wpe_event_unref: unsafe extern "C" fn(*mut c_void);
    }
}

native_functions! {
    /// Legacy `libwpe-1.0` + `WPEBackend-fdo-1.0` + EGL backend functions (WPE WebKit 1.x / 2.40–2.48).
    pub(crate) struct WpeFdoApi(webkit, wpe, fdo, egl) {
        egl::eglGetDisplay: unsafe extern "C" fn(*mut c_void) -> *mut c_void;
        egl::eglInitialize: unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int) -> c_uint;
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
    }
}

/// Active WPE view/frame backend: prefers built-in WPE Platform 2.0 (WPE WebKit 2.50+), falling
/// back to legacy `libwpe-1.0` + `WPEBackend-fdo` on older distributions.
pub(crate) enum WpeBackendApi {
    Platform {
        api: WpePlatformApi,
        toplevel_resize: Option<unsafe extern "C" fn(*mut c_void, c_int, c_int)>,
        toplevel_scale_changed: Option<unsafe extern "C" fn(*mut c_void, f64)>,
    },
    Fdo {
        api: WpeFdoApi,
        /// `eglGetPlatformDisplay` of EGL 1.5, for DRM device / surfaceless displays.
        get_platform_display: Option<unsafe extern "C" fn(c_uint, *mut c_void, *const isize) -> *mut c_void>,
        /// `eglGetProcAddress` for EGL device enumeration (`EGL_EXT_device_enumeration`).
        egl_get_proc_address: Option<unsafe extern "C" fn(*const c_char) -> *const c_void>,
    },
}

/// `GError` of GLib.
#[repr(C)]
pub(crate) struct GError {
    domain: c_uint,
    code: c_int,
    message: *mut c_char,
}

/// `GTypeQuery` of GObject.
#[repr(C)]
pub(crate) struct GTypeQuery {
    _type: usize,
    _type_name: *const c_char,
    class_size: c_uint,
    instance_size: c_uint,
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

native_functions! {
    /// Optional X11 functions, loaded only when `libX11.so.6` is present (not required on pure Wayland).
    pub(crate) struct X11Api(x11) {
        x11::XOpenDisplay: unsafe extern "C" fn(*const c_char) -> *mut c_void;
        x11::XDefaultRootWindow: unsafe extern "C" fn(*mut c_void) -> c_ulong;
        x11::XCreateSimpleWindow:
            unsafe extern "C" fn(*mut c_void, c_ulong, c_int, c_int, c_uint, c_uint, c_uint, c_ulong, c_ulong) -> c_ulong;
        x11::XDestroyWindow: unsafe extern "C" fn(*mut c_void, c_ulong) -> c_int;
        x11::XFlush: unsafe extern "C" fn(*mut c_void) -> c_int;
    }
}

/// The libraries, and what differs between the API versions of WPE WebKit.
pub(crate) struct WpeLibraries {
    api: WpeApi,
    /// Active WPE backend (WPE Platform 2.0 or legacy WPEBackend-fdo).
    backend: WpeBackendApi,
    /// Optional X11 functions for X11 placeholder windows (`None` on pure Wayland systems).
    x11: Option<X11Api>,
    /// `webkit_javascript_result_get_js_value` of the 1.x APIs, whose script messages are
    /// `WebKitJavascriptResult`s; the 2.0 API passes the `JSCValue` itself.
    javascript_result_value: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    /// `WebKitInputMethodContext` (WebKit 2.28 and later).
    input_method: Option<InputMethodApi>,
    /// Snapshots as `WebKitImage`s (the 2.0 API, WebKit 2.52 and later).
    snapshot: Option<SnapshotApi>,
    /// What a view of its own is made with: a proxy and a profile folder.
    session: Option<SessionApi>,
    /// Optional default `WebKitWebContext` and `WebKitNetworkSession` getters, retained once on
    /// the WPE thread so WebKit's `atexit` static unref never runs `~WebProcessPool` on the
    /// process main thread (which trips `WTF::isMainRunLoop()`).
    web_context_get_default: Option<unsafe extern "C" fn() -> *mut c_void>,
    network_session_get_default: Option<unsafe extern "C" fn() -> *mut c_void>,
}

/// The functions of `WebKitInputMethodContext`.
pub(crate) struct InputMethodApi {
    get_type: unsafe extern "C" fn() -> usize,
    set_context: unsafe extern "C" fn(*mut c_void, *mut c_void),
    underline_new: unsafe extern "C" fn(c_uint, c_uint) -> *mut c_void,
}

/// The functions of a snapshot of the 2.0 API.
pub(crate) struct SnapshotApi {
    get: unsafe extern "C" fn(*mut c_void, c_int, c_int, *mut c_void, *const c_void, *mut c_void),
    finish: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> *mut c_void,
    width: unsafe extern "C" fn(*mut c_void) -> c_uint,
    height: unsafe extern "C" fn(*mut c_void) -> c_uint,
    stride: unsafe extern "C" fn(*mut c_void) -> c_uint,
    as_bytes: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
}

/// How a view of its own gets its proxy and its profile folder.
pub(crate) enum SessionApi {
    /// The 2.0 API: a `WebKitNetworkSession`, the `network-session` of the view.
    Network {
        new: unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_void,
        set_proxy: unsafe extern "C" fn(*mut c_void, c_int, *mut c_void),
    },
    /// The 1.x APIs: a `WebKitWebContext` (with a `WebKitWebsiteDataManager` for a profile), the
    /// `web-context` of the view.
    Context {
        data_manager_new: unsafe extern "C" fn(*const c_char, ...) -> *mut c_void,
        new_with_data_manager: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
        new: unsafe extern "C" fn() -> *mut c_void,
        set_proxy: unsafe extern "C" fn(*mut c_void, c_int, *mut c_void),
    },
}

impl InputMethodApi {
    /// # Safety
    /// `webkit` is WPE WebKit.
    unsafe fn load(webkit: &NativeLibrary) -> Option<Self> {
        Some(Self {
            get_type: optional(webkit, "webkit_input_method_context_get_type")?,
            set_context: optional(webkit, "webkit_web_view_set_input_method_context")?,
            underline_new: optional(webkit, "webkit_input_method_underline_new")?,
        })
    }
}

impl SnapshotApi {
    /// # Safety
    /// `webkit` is WPE WebKit.
    unsafe fn load(webkit: &NativeLibrary) -> Option<Self> {
        // `WebKitImage` came with the snapshots of the 2.0 API.
        Some(Self {
            get: optional(webkit, "webkit_web_view_get_snapshot")?,
            finish: optional(webkit, "webkit_web_view_get_snapshot_finish")?,
            width: optional(webkit, "webkit_image_get_width")?,
            height: optional(webkit, "webkit_image_get_height")?,
            stride: optional(webkit, "webkit_image_get_stride")?,
            as_bytes: optional(webkit, "webkit_image_as_bytes")?,
        })
    }
}

impl SessionApi {
    /// The network session where the API has it, else the web context.
    ///
    /// # Safety
    /// `webkit` is WPE WebKit.
    unsafe fn load(webkit: &NativeLibrary) -> Option<Self> {
        if let (Some(new), Some(set_proxy)) = (
            optional(webkit, "webkit_network_session_new"),
            optional(webkit, "webkit_network_session_set_proxy_settings"),
        ) {
            return Some(Self::Network { new, set_proxy });
        }
        Some(Self::Context {
            data_manager_new: optional(webkit, "webkit_website_data_manager_new")?,
            new_with_data_manager: optional(webkit, "webkit_web_context_new_with_website_data_manager")?,
            new: optional(webkit, "webkit_web_context_new")?,
            set_proxy: optional(webkit, "webkit_web_context_set_network_proxy_settings")?,
        })
    }
}

/// A symbol of `library` that a version of the library may lack, as a function.
///
/// # Safety
/// `F` is a function pointer type of the C declaration of the symbol.
unsafe fn optional<F: Copy>(library: &NativeLibrary, name: &str) -> Option<F> {
    let address = library.symbol(name).ok()?;
    (!address.is_null()).then(|| std::mem::transmute_copy::<*const c_void, F>(&address))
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
        .or_else(|_| NativeLibrary::open_with_flags(name, RTLD_LAZY | RTLD_LOCAL))
}

fn libraries() -> Result<&'static WpeLibraries, WebViewError> {
    static LIBRARIES: OnceLock<Result<WpeLibraries, NativeLibraryError>> = OnceLock::new();
    LIBRARIES
        .get_or_init(|| {
            let webkit = open_local(c"libWPEWebKit-2.0.so.1")
                .or_else(|_| open_local(c"libWPEWebKit-1.1.so.0"))
                .or_else(|_| open_local(c"libWPEWebKit-1.0.so.3"))?;
            let gobject = NativeLibrary::open(c"libgobject-2.0.so.0")?;
            let glib = NativeLibrary::open(c"libglib-2.0.so.0")?;
            let api = WpeApi::load(&webkit, &gobject, &glib)?;
            // Prefer built-in WPE Platform 2.0 (WPE WebKit 2.50+); fall back to legacy libwpe + FDO.
            let backend = match WpePlatformApi::load(&webkit) {
                Ok(platform) => {
                    // SAFETY: optional WPE Platform toplevel symbols, when exported.
                    let (toplevel_resize, toplevel_scale_changed) = unsafe {
                        (
                            optional(&webkit, "wpe_toplevel_resize"),
                            optional(&webkit, "wpe_toplevel_scale_changed"),
                        )
                    };
                    WpeBackendApi::Platform { api: platform, toplevel_resize, toplevel_scale_changed }
                }
                Err(_) => {
                    let wpe = open_local(c"libwpe-1.0.so.1")?;
                    let fdo = open_local(FDO_BACKEND)?;
                    let egl = NativeLibrary::open(c"libEGL.so.1")?;
                    let fdo_api = WpeFdoApi::load(&webkit, &wpe, &fdo, &egl)?;
                    let get_platform_display = egl.symbol("eglGetPlatformDisplay").ok().map(|address| unsafe {
                        std::mem::transmute::<
                            *const c_void,
                            unsafe extern "C" fn(c_uint, *mut c_void, *const isize) -> *mut c_void,
                        >(address)
                    });
                    let egl_get_proc_address = egl.symbol("eglGetProcAddress").ok().map(|address| unsafe {
                        std::mem::transmute::<*const c_void, unsafe extern "C" fn(*const c_char) -> *const c_void>(
                            address,
                        )
                    });
                    WpeBackendApi::Fdo { api: fdo_api, get_platform_display, egl_get_proc_address }
                }
            };
            let x11 = NativeLibrary::open(c"libX11.so.6").ok().and_then(|lib| X11Api::load(&lib).ok());
            // SAFETY: the symbols, when present, have these C declarations.
            let javascript_result_value = webkit.symbol("webkit_javascript_result_get_js_value").ok().map(|address| {
                unsafe {
                    std::mem::transmute::<*const c_void, unsafe extern "C" fn(*mut c_void) -> *mut c_void>(address)
                }
            });
            // SAFETY: the function types are the C declarations of these symbols.
            let (input_method, snapshot, session, web_context_get_default, network_session_get_default) = unsafe {
                (
                    InputMethodApi::load(&webkit),
                    SnapshotApi::load(&webkit),
                    SessionApi::load(&webkit),
                    optional(&webkit, "webkit_web_context_get_default"),
                    optional(&webkit, "webkit_network_session_get_default"),
                )
            };
            Ok(WpeLibraries {
                api,
                backend,
                x11,
                javascript_result_value,
                input_method,
                snapshot,
                session,
                web_context_get_default,
                network_session_get_default,
            })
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

/// Shared headless `WPEDisplay*` used on the WPE thread when running the WPE Platform 2.0 API.
static PLATFORM_DISPLAY: AtomicUsize = AtomicUsize::new(0);

/// Attempts to initialize `WPEBackend-fdo` on a hardware DRM render-node EGL display via
/// `EGL_EXT_device_enumeration` + `EGL_PLATFORM_DEVICE_EXT`, so WPE exports real hardware DMA-BUFs
/// even when surfaceless EGL would bind a software device.
///
/// # Safety
/// Called once, on the thread of WPE.
unsafe fn try_initialize_drm_device_display(
    fdo: &WpeFdoApi,
    get_platform_display: Option<unsafe extern "C" fn(c_uint, *mut c_void, *const isize) -> *mut c_void>,
    egl_get_proc_address: Option<unsafe extern "C" fn(*const c_char) -> *const c_void>,
) -> bool {
    let (Some(get_platform_display), Some(get_proc)) = (get_platform_display, egl_get_proc_address) else {
        return false;
    };
    let query_devices_ptr = get_proc(c"eglQueryDevicesEXT".as_ptr());
    let query_device_string_ptr = get_proc(c"eglQueryDeviceStringEXT".as_ptr());
    if query_devices_ptr.is_null() {
        return false;
    }
    let query_devices: unsafe extern "C" fn(c_int, *mut *mut c_void, *mut c_int) -> c_uint =
        std::mem::transmute(query_devices_ptr);
    let query_device_string: Option<unsafe extern "C" fn(*mut c_void, c_int) -> *const c_char> =
        (!query_device_string_ptr.is_null()).then(|| std::mem::transmute(query_device_string_ptr));

    let mut devices = [std::ptr::null_mut::<c_void>(); 16];
    let mut num_devices: c_int = 0;
    if query_devices(devices.len() as c_int, devices.as_mut_ptr(), &mut num_devices) == 0 || num_devices <= 0 {
        return false;
    }
    let count = (num_devices as usize).min(devices.len());
    // Prefer devices that expose a DRM render node (hardware GPU), then other DRM devices.
    for prefer_render_node in [true, false] {
        for &dev in &devices[..count] {
            if dev.is_null() {
                continue;
            }
            let has_drm = if let Some(query_str) = query_device_string {
                let render = query_str(dev, EGL_DRM_RENDER_NODE_FILE_EXT);
                let primary = query_str(dev, EGL_DRM_DEVICE_FILE_EXT);
                if prefer_render_node {
                    !render.is_null()
                } else {
                    !primary.is_null() && render.is_null()
                }
            } else {
                !prefer_render_node
            };
            if !has_drm {
                continue;
            }
            let display = get_platform_display(EGL_PLATFORM_DEVICE_EXT, dev, std::ptr::null());
            if !display.is_null()
                && (fdo.eglInitialize)(display, std::ptr::null_mut(), std::ptr::null_mut()) != 0
                && (fdo.wpe_fdo_initialize_for_egl_display)(display)
            {
                return true;
            }
        }
    }
    false
}

/// Initializes either the modern WPE Platform 2.0 headless DRM display or the legacy
/// `WPEBackend-fdo` EGL display on the WPE thread.
///
/// # Safety
/// Called once, on the thread of WPE.
unsafe fn initialize_backend(libraries: &WpeLibraries) -> Result<(), String> {
    match &libraries.backend {
        WpeBackendApi::Platform { api, .. } => {
            let display = (api.wpe_display_headless_new)();
            if display.is_null() {
                return Err("wpe_display_headless_new returned null".to_owned());
            }
            let mut error = std::ptr::null_mut::<GError>();
            if (api.wpe_display_connect)(display, &mut error) == 0 {
                let message = if error.is_null() {
                    "wpe_display_connect failed".to_owned()
                } else {
                    let msg = text_of((*error).message);
                    (libraries.g_error_free)(error);
                    msg
                };
                (libraries.g_object_unref)(display);
                return Err(message);
            }
            PLATFORM_DISPLAY.store(display as usize, Ordering::Release);
            Ok(())
        }
        WpeBackendApi::Fdo { api, get_platform_display, egl_get_proc_address } => {
            if !(api.wpe_loader_init)(FDO_BACKEND.as_ptr()) {
                return Err("libwpe did not take WPEBackend-fdo".to_owned());
            }
            if try_initialize_drm_device_display(api, *get_platform_display, *egl_get_proc_address) {
                return Ok(());
            }
            let display = match get_platform_display {
                Some(get) => get(EGL_PLATFORM_SURFACELESS_MESA, std::ptr::null_mut(), std::ptr::null()),
                None => std::ptr::null_mut(),
            };
            let display = if display.is_null() { (api.eglGetDisplay)(std::ptr::null_mut()) } else { display };
            if display.is_null() || (api.eglInitialize)(display, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
                return Err("no EGL display".to_owned());
            }
            if !(api.wpe_fdo_initialize_for_egl_display)(display) {
                return Err("WPEBackend-fdo did not take the EGL display".to_owned());
            }
            Ok(())
        }
    }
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

/// Map from `WPEView*` pointer (as `usize`) to its `ViewFrames` when using WPE Platform 2.0.
fn platform_views() -> &'static Mutex<HashMap<usize, Arc<ViewFrames>>> {
    static VIEWS: OnceLock<Mutex<HashMap<usize, Arc<ViewFrames>>>> = OnceLock::new();
    VIEWS.get_or_init(|| Mutex::new(HashMap::new()))
}

type PlatformRenderBufferFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_void, u32, *mut *mut GError) -> c_int;

/// Original `WPEViewHeadless::render_buffer` vfunc saved before installing our interceptor.
static PREV_PLATFORM_RENDER_BUFFER: OnceLock<Option<PlatformRenderBufferFn>> = OnceLock::new();

/// Installs `on_platform_render_buffer` on `WPEViewClass::render_buffer` once, preserving the
/// original vfunc for any view not registered in `platform_views()`.
///
/// # Safety
/// Called on the WPE thread with a live `WPEView*` instance.
unsafe fn install_platform_render_buffer_hook(libraries: &WpeLibraries, wpe_view: *mut c_void) {
    let klass = *(wpe_view as *const *mut u8);
    if klass.is_null() {
        return;
    }
    let mut query = GTypeQuery { _type: 0, _type_name: std::ptr::null(), class_size: 0, instance_size: 0 };
    (libraries.g_type_query)((libraries.g_object_get_type)(), &mut query);
    if query.class_size == 0 {
        return;
    }
    // `WPEViewClass` layout (`WPEView.h`): `GObjectClass parent_class`, `buffers_changed` ptr,
    // then `render_buffer` ptr.
    let offset = query.class_size as usize + std::mem::size_of::<*const c_void>();
    let slot = klass.add(offset) as *mut Option<PlatformRenderBufferFn>;
    PREV_PLATFORM_RENDER_BUFFER.get_or_init(|| {
        let prev = *slot;
        *slot = Some(on_platform_render_buffer);
        prev
    });
}

/// The frames of one view: shared by the thread of WPE, which publishes them, and the frames
/// themselves, which give their buffers back when they are retired.
pub(crate) struct ViewFrames {
    mailbox: Arc<FrameMailbox>,
    budget: FrameBudget,
    sequence: AtomicU64,
    active: AtomicBool,
    /// In FDO mode: `wpe_view_backend_exportable_fdo*`; in Platform 2.0 mode: `WPEView*`.
    /// 0 once destroyed (read and written on the thread of WPE).
    exportable: AtomicUsize,
    /// In Platform 2.0 mode: `WPEBuffer*` (holding an extra `g_object_ref`) awaiting
    /// `wpe_view_buffer_rendered` dispatch.
    pending_platform_buffer: AtomicUsize,
    /// Whether a fallback/watchdog completion timer is currently scheduled.
    completion_scheduled: AtomicBool,
    /// Latest published frame sequence waiting for compositor presentation.
    pending_presentation_seq: AtomicU64,
    /// Highest published sequence for which frame_complete has already been dispatched.
    last_completed_seq: AtomicU64,
    /// Monotonic origin for frame timestamps (`FrameMetadata::timestamp`).
    started: Instant,
    /// Active renderer identity and generation from `ICompositionGpuInterop`.
    interop_target: Mutex<(Option<ferroui_base::rendering::composition::frames::DeviceIdentity>, u64)>,
}

impl ViewFrames {
    fn new() -> Arc<ViewFrames> {
        Arc::new(ViewFrames {
            mailbox: Arc::new(FrameMailbox::new(SOURCE, 1)),
            budget: FrameBudget::new(FrameBudgetLimits::default()),
            sequence: AtomicU64::new(0),
            active: AtomicBool::new(false),
            exportable: AtomicUsize::new(0),
            pending_platform_buffer: AtomicUsize::new(0),
            completion_scheduled: AtomicBool::new(false),
            pending_presentation_seq: AtomicU64::new(0),
            last_completed_seq: AtomicU64::new(0),
            started: Instant::now(),
            interop_target: Mutex::new((None, 0)),
        })
    }

    fn set_interop(&self, interop: &dyn ICompositionGpuInterop) {
        use ferroui_base::rendering::composition::frames::DeviceIdentity;
        let device = interop
            .device_uuid()
            .map(DeviceIdentity::Uuid)
            .or_else(|| interop.device_luid().map(DeviceIdentity::Luid))
            .or_else(|| interop.shared_context_id().map(DeviceIdentity::Context));
        let generation = interop.shared_context_generation();
        *self.interop_target.lock().unwrap_or_else(PoisonError::into_inner) = (device, generation);
    }

    /// Dispatches frame-complete (`wpe_view_buffer_rendered` in Platform 2.0 mode, or
    /// `wpe_view_backend_exportable_fdo_dispatch_frame_complete` in FDO mode).
    ///
    /// # Safety
    /// Called on the thread of WPE.
    unsafe fn dispatch_frame_complete(&self, libraries: &WpeLibraries) {
        let target = self.exportable.load(Ordering::Acquire);
        match &libraries.backend {
            WpeBackendApi::Platform { api, .. } => {
                let buf = self.pending_platform_buffer.swap(0, Ordering::AcqRel);
                if buf != 0 {
                    if target != 0 {
                        (api.wpe_view_buffer_rendered)(target as *mut c_void, buf as *mut c_void);
                    }
                    (libraries.g_object_unref)(buf as *mut c_void);
                }
            }
            WpeBackendApi::Fdo { api, .. } => {
                if target != 0 {
                    (api.wpe_view_backend_exportable_fdo_dispatch_frame_complete)(target as *mut c_void);
                }
            }
        }
    }

    /// Dispatches frame completion to WPE immediately when the compositor has presented `sequence`,
    /// deduplicating against the watchdog fallback timer.
    fn frame_presented(self: &Arc<Self>, sequence: u64) {
        let mut prev = self.last_completed_seq.load(Ordering::Acquire);
        loop {
            if sequence <= prev {
                return;
            }
            match self.last_completed_seq.compare_exchange_weak(
                prev,
                sequence,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(actual) => prev = actual,
            }
        }
        let frames = self.clone();
        on_wpe(move |libraries| {
            // SAFETY: called on the WPE thread for this view.
            unsafe { frames.dispatch_frame_complete(libraries) };
        });
    }

    /// Schedules a timer completion on the WPE thread (`delay_ms`: 16ms for skipped/hidden frames,
    /// `WATCHDOG_FRAME_INTERVAL_MS` as a watchdog when waiting for compositor presentation).
    ///
    /// # Safety
    /// On the thread of WPE.
    unsafe fn schedule_frame_complete(self: &Arc<Self>, libraries: &WpeLibraries, delay_ms: c_uint) {
        if self.completion_scheduled.swap(true, Ordering::AcqRel) {
            return;
        }
        let source = (libraries.g_timeout_source_new)(delay_ms);
        let data = Arc::into_raw(self.clone()) as *mut c_void;
        (libraries.g_source_set_callback)(source, complete_frame as *const c_void, data, release_frames as *const c_void);
        if let Ok(thread) = wpe_thread() {
            (libraries.g_source_attach)(source, thread.context as *mut c_void);
        }
        (libraries.g_source_unref)(source);
    }

    /// Gives a buffer back to the web process once its GPU lease retires.
    ///
    /// # Safety
    /// On the thread of WPE; `buffer` is a buffer resource of this view's exportable or a
    /// ref-counted `WPEBuffer*` in Platform 2.0 mode.
    unsafe fn release_buffer(&self, libraries: &WpeLibraries, buffer: *mut c_void) {
        if buffer.is_null() {
            return;
        }
        let target = self.exportable.load(Ordering::Acquire);
        match &libraries.backend {
            WpeBackendApi::Platform { api, .. } => {
                if target != 0 {
                    (api.wpe_view_buffer_released)(target as *mut c_void, buffer);
                }
                (libraries.g_object_unref)(buffer);
            }
            WpeBackendApi::Fdo { api, .. } => {
                if target != 0 {
                    (api.wpe_view_backend_exportable_fdo_dispatch_release_buffer)(target as *mut c_void, buffer);
                }
            }
        }
    }

    /// Clones DMA-BUF plane fds, reserves frame budget, and publishes the GPU frame into the
    /// mailbox. Returns `true` if published (caller retains `buffer` until `WpeFrame::drop`).
    ///
    /// # Safety
    /// Called on the thread of WPE; `raw_fds` are valid open file descriptors (or `< 0`).
    unsafe fn publish_dmabuf(
        self: &Arc<Self>,
        width: u32,
        height: u32,
        drm_format: u32,
        raw_fds: &[i32],
        strides: &[u32],
        offsets: &[u32],
        modifier: u64,
        buffer: *mut c_void,
    ) -> bool {
        let format = wpe_input::frame_format(drm_format);
        if !(self.active.load(Ordering::Acquire) && !raw_fds.is_empty() && width > 0 && height > 0) {
            return false;
        }
        let Some((frame_format, alpha, _)) = format else {
            return false;
        };
        let stride = u64::from(strides[0]).max(u64::from(width) * 4);
        let bytes = stride * u64::from(height);
        let sequence = self.sequence.load(Ordering::Relaxed) + 1;
        let (device, device_generation) = self
            .interop_target
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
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
            timestamp: self.started.elapsed(),
            device,
            device_generation,
            planes: vec![FramePlane { offset: 0, stride, length: bytes }],
            retained_bytes: bytes,
        };
        let Ok(reservation) = self.budget.reserve(metadata) else {
            return false;
        };
        let owned: Result<Vec<OwnedFd>, std::io::Error> = raw_fds
            .iter()
            .map(|fd| {
                if *fd < 0 {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "negative DMA-BUF plane fd",
                    ));
                }
                // SAFETY: `*fd >= 0` is a valid file descriptor borrowed for this callback.
                BorrowedFd::borrow_raw(*fd).try_clone_to_owned()
            })
            .collect();
        let Ok(owned) = owned else {
            return false;
        };
        self.sequence.store(sequence, Ordering::Relaxed);
        let fds = owned.iter().map(AsRawFd::as_raw_fd).collect();
        let lease = reservation.lease(WpeFrame {
            owned,
            fds,
            strides: strides.to_vec(),
            offsets: offsets.to_vec(),
            modifier,
            drm_format,
            buffer: buffer as usize,
            frames: self.clone(),
        });
        self.pending_presentation_seq.store(sequence, Ordering::Release);
        let _ = self.mailbox.publish(lease);
        true
    }
}

unsafe extern "C" fn complete_frame(data: *mut c_void) -> c_int {
    let frames = &*(data as *const ViewFrames);
    frames.completion_scheduled.store(false, Ordering::Release);
    let pending = frames.pending_presentation_seq.load(Ordering::Acquire);
    let completed = frames.last_completed_seq.load(Ordering::Acquire);
    // If a published frame was already completed by compositor presentation, skip duplicate dispatch.
    if pending > 0 && pending <= completed {
        return 0;
    }
    if pending > completed {
        let _ = frames.last_completed_seq.compare_exchange(
            completed,
            pending,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }
    if let Ok(libraries) = libraries() {
        frames.dispatch_frame_complete(libraries);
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
        // SAFETY: on the thread of WPE, which destroys the exportable/view too.
        on_wpe(move |libraries| unsafe { frames.release_buffer(libraries, buffer as *mut c_void) });
    }
}

/// WPE Platform 2.0 `WPEViewClass::render_buffer` interceptor: exports `WPEBufferDMABuf` frames
/// with presentation-paced `wpe_view_buffer_rendered` and GPU-lease-retired `wpe_view_buffer_released`.
unsafe extern "C" fn on_platform_render_buffer(
    view: *mut c_void,
    buffer: *mut c_void,
    damage_rects: *const c_void,
    n_damage_rects: u32,
    error: *mut *mut GError,
) -> c_int {
    let frames = platform_views()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&(view as usize))
        .cloned();
    let Some(frames) = frames else {
        return match PREV_PLATFORM_RENDER_BUFFER.get().copied().flatten() {
            Some(prev) => prev(view, buffer, damage_rects, n_damage_rects, error),
            None => 0,
        };
    };
    let Ok(libraries) = libraries() else { return 0 };
    let WpeBackendApi::Platform { api, .. } = &libraries.backend else { return 0 };
    if buffer.is_null() {
        return 0;
    }
    let is_dmabuf = (libraries.g_type_check_instance_is_a)(buffer, (api.wpe_buffer_dma_buf_get_type)()) != 0;
    if !is_dmabuf {
        report_non_dma_buf("a non-DMA-BUF WPE Platform buffer");
        (api.wpe_view_buffer_rendered)(view, buffer);
        (api.wpe_view_buffer_released)(view, buffer);
        return 1;
    }
    let width = (api.wpe_buffer_get_width)(buffer).max(0) as u32;
    let height = (api.wpe_buffer_get_height)(buffer).max(0) as u32;
    let drm_format = (api.wpe_buffer_dma_buf_get_format)(buffer);
    let planes = ((api.wpe_buffer_dma_buf_get_n_planes)(buffer) as usize).min(4);
    let modifier = (api.wpe_buffer_dma_buf_get_modifier)(buffer);
    let mut raw_fds = [0i32; 4];
    let mut strides = [0u32; 4];
    let mut offsets = [0u32; 4];
    for plane in 0..planes {
        raw_fds[plane] = (api.wpe_buffer_dma_buf_get_fd)(buffer, plane as u32);
        strides[plane] = (api.wpe_buffer_dma_buf_get_stride)(buffer, plane as u32);
        offsets[plane] = (api.wpe_buffer_dma_buf_get_offset)(buffer, plane as u32);
    }
    // Hold a ref for `WpeFrame` (released in `WpeFrame::drop` -> `release_buffer`).
    (libraries.g_object_ref)(buffer);
    if frames.publish_dmabuf(
        width,
        height,
        drm_format,
        &raw_fds[..planes],
        &strides[..planes],
        &offsets[..planes],
        modifier,
        buffer,
    ) {
        // Hold a second ref for presentation-paced `wpe_view_buffer_rendered` dispatch.
        (libraries.g_object_ref)(buffer);
        let prev = frames.pending_platform_buffer.swap(buffer as usize, Ordering::AcqRel);
        if prev != 0 {
            (api.wpe_view_buffer_rendered)(view, prev as *mut c_void);
            (libraries.g_object_unref)(prev as *mut c_void);
        }
        frames.schedule_frame_complete(libraries, WATCHDOG_FRAME_INTERVAL_MS);
        return 1;
    }
    // Not shown (hidden, unsupported format, or full budget): release immediately so WebKit can continue.
    (libraries.g_object_unref)(buffer);
    (api.wpe_view_buffer_rendered)(view, buffer);
    (api.wpe_view_buffer_released)(view, buffer);
    1
}

/// A buffer of the web process (legacy FDO): as a DMA-BUF, it becomes a frame.
unsafe extern "C" fn on_export_dmabuf_resource(data: *mut c_void, resource: *const DmaBufResource) {
    let Ok(libraries) = libraries() else { return };
    // SAFETY: the data is the frames of the view, which the exportable holds while it exists.
    Arc::increment_strong_count(data as *const ViewFrames);
    let frames = Arc::from_raw(data as *const ViewFrames);
    let resource = &*resource;
    let buffer = resource.buffer_resource;
    let planes = usize::from(resource.n_planes).min(4);
    if frames.publish_dmabuf(
        resource.width,
        resource.height,
        resource.format,
        &resource.fds[..planes],
        &resource.strides[..planes],
        &resource.offsets[..planes],
        resource.modifiers[0],
        buffer,
    ) {
        frames.schedule_frame_complete(libraries, WATCHDOG_FRAME_INTERVAL_MS);
        return;
    }
    // Not shown (hidden, a format the import does not take, a full budget): the buffer goes back
    // at once, and WebKit renders on.
    frames.release_buffer(libraries, buffer);
    frames.schedule_frame_complete(libraries, FRAME_INTERVAL_MS);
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
    frames.schedule_frame_complete(libraries, FRAME_INTERVAL_MS);
}

/// A buffer in shared memory: the CPU path, which is never shown.
unsafe extern "C" fn on_export_shm_buffer(data: *mut c_void, buffer: *mut c_void) {
    let Ok(libraries) = libraries() else { return };
    report_non_dma_buf("shared memory");
    Arc::increment_strong_count(data as *const ViewFrames);
    let frames = Arc::from_raw(data as *const ViewFrames);
    let exportable = frames.exportable.load(Ordering::Acquire);
    if let (WpeBackendApi::Fdo { api, .. }, true) = (&libraries.backend, exportable != 0) {
        (api.wpe_view_backend_exportable_fdo_dispatch_release_shm_exported_buffer)(exportable as *mut c_void, buffer);
    }
    frames.schedule_frame_complete(libraries, FRAME_INTERVAL_MS);
}

/// Imports the frames of a WPE view: DMA-BUFs, on a renderer that takes them.
struct WpeFrameImporter {
    frames: Arc<ViewFrames>,
}

fn unsupported(message: &str) -> MediaError {
    MediaError::new(MediaErrorKind::Unsupported, message)
}

impl TextureFrameImporter for WpeFrameImporter {
    fn import(&self, interop: &dyn ICompositionGpuInterop, frame: &FrameLease) -> Result<ImportedTextureFrame, MediaError> {
        self.frames.set_interop(interop);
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
    NewWindow { uri: String, is_user_initiated: bool },
    Snapshot { id: u64, result: Result<Vec<u8>, String> },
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
        Report::NewWindow { uri, is_user_initiated } => {
            state.events.new_window_requested(&uri, is_user_initiated);
        }
        Report::Snapshot { id, result } => {
            let completion = state.snapshots.borrow_mut().remove(&id);
            if let Some(completion) = completion {
                completion(result.map_err(WebViewError::Engine));
            }
        }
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

/// A request for a new window: reported, and no view is made for it (the control decides).
unsafe extern "C" fn on_create(_web_view: *mut c_void, action: *mut c_void, data: *mut c_void) -> *mut c_void {
    let Ok(libraries) = libraries() else { return std::ptr::null_mut() };
    let request = (libraries.webkit_navigation_action_get_request)(action);
    let uri = text_of((libraries.webkit_uri_request_get_uri)(request));
    let is_user_initiated = (libraries.webkit_navigation_action_is_user_gesture)(action) != 0;
    report(engine_of(data), Report::NewWindow { uri, is_user_initiated });
    std::ptr::null_mut()
}

struct SnapshotRequest {
    engine: u64,
    id: u64,
}

/// A snapshot of the visible part of the page: a `WebKitImage` (BGRA8888), written as a PNG.
unsafe extern "C" fn on_snapshot_finished(source: *mut c_void, task: *mut c_void, data: *mut c_void) {
    let request = Box::from_raw(data as *mut SnapshotRequest);
    let Ok(libraries) = libraries() else { return };
    let Some(snapshot) = libraries.snapshot.as_ref() else {
        report(request.engine, Report::Snapshot { id: request.id, result: Err("no snapshots".to_owned()) });
        return;
    };
    let mut error = std::ptr::null_mut::<GError>();
    let image = (snapshot.finish)(source, task, &mut error);
    let result = if image.is_null() {
        let message = if error.is_null() {
            "the snapshot failed".to_owned()
        } else {
            let message = text_of((*error).message);
            (libraries.g_error_free)(error);
            message
        };
        Err(message)
    } else {
        let (width, height, stride) = ((snapshot.width)(image), (snapshot.height)(image), (snapshot.stride)(image));
        // The bytes belong to the image.
        let bytes = (snapshot.as_bytes)(image);
        let mut length = 0usize;
        let pixels = if bytes.is_null() { std::ptr::null() } else { (libraries.g_bytes_get_data)(bytes, &mut length) };
        let pixels: &[u8] =
            if pixels.is_null() { &[] } else { std::slice::from_raw_parts(pixels as *const u8, length) };
        let png = wpe_input::png_of_bgra(width, height, stride as usize, pixels)
            .ok_or_else(|| "the snapshot has fewer pixels than its size".to_owned());
        (libraries.g_object_unref)(image);
        png
    };
    report(request.engine, Report::Snapshot { id: request.id, result });
}

// --- The input method context ----------------------------------------------------------------

struct PreeditEntry {
    engine: u64,
    preedit: Preedit,
}

/// The compositions of the input method contexts of the views, by context; touched on the thread
/// of WPE only.
fn preedits() -> &'static Mutex<HashMap<usize, PreeditEntry>> {
    static PREEDITS: OnceLock<Mutex<HashMap<usize, PreeditEntry>>> = OnceLock::new();
    PREEDITS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Runs `action` on the composition of `context`, if it is one of the engine's.
fn with_preedit<T>(context: *mut c_void, action: impl FnOnce(&mut Preedit) -> T) -> Option<T> {
    preedits()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_mut(&(context as usize))
        .map(|entry| action(&mut entry.preedit))
}

fn preedit_engine(context: *mut c_void) -> Option<u64> {
    preedits()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&(context as usize))
        .map(|entry| entry.engine)
}

/// The slots of `WebKitInputMethodContextClass` the class of the engine fills.
static INPUT_METHOD_SLOTS: OnceLock<[usize; 13]> = OnceLock::new();

/// The type of the input method context of the engine, registered once: a subclass of
/// `WebKitInputMethodContext` whose virtual functions give WebKit the composition of the input
/// method of the window. `None` without `WebKitInputMethodContext` or in a class layout the engine
/// does not know.
///
/// # Safety
/// On the thread of WPE.
unsafe fn input_method_type(libraries: &WpeLibraries) -> Option<usize> {
    static TYPE: OnceLock<Option<usize>> = OnceLock::new();
    *TYPE.get_or_init(|| {
        let api = libraries.input_method.as_ref()?;
        let parent = (api.get_type)();
        let query = |type_: usize| {
            let mut query = GTypeQuery { _type: 0, _type_name: std::ptr::null(), class_size: 0, instance_size: 0 };
            (libraries.g_type_query)(type_, &mut query);
            query
        };
        let (object, context) = (query((libraries.g_object_get_type)()), query(parent));
        let slots = wpe_input::input_method_class_slots(
            object.class_size as usize,
            context.class_size as usize,
            std::mem::size_of::<usize>(),
        )?;
        if context.instance_size == 0 {
            return None;
        }
        let _ = INPUT_METHOD_SLOTS.set(slots);
        let type_ = (libraries.g_type_register_static_simple)(
            parent,
            c"FerroUIWpeInputMethodContext".as_ptr(),
            context.class_size,
            input_method_class_init as *const c_void,
            context.instance_size,
            std::ptr::null(),
            0,
        );
        (type_ != 0).then_some(type_)
    })
}

unsafe extern "C" fn input_method_class_init(class: *mut c_void, _data: *mut c_void) {
    let Some(slots) = INPUT_METHOD_SLOTS.get() else { return };
    // A slot of the class, whose size the type system reported and the layout check accepted.
    let set = |slot: usize, function: *const c_void| {
        *(class as *mut u8).add(slots[slot]).cast::<*const c_void>() = function;
    };
    set(wpe_input::IM_SET_ENABLE_PREEDIT, im_set_enable_preedit as *const c_void);
    set(wpe_input::IM_GET_PREEDIT, im_get_preedit as *const c_void);
    set(wpe_input::IM_FILTER_KEY_EVENT, im_filter_key_event as *const c_void);
    set(wpe_input::IM_NOTIFY_FOCUS_IN, im_nothing as *const c_void);
    set(wpe_input::IM_NOTIFY_FOCUS_OUT, im_notify_focus_out as *const c_void);
    set(wpe_input::IM_NOTIFY_CURSOR_AREA, im_notify_cursor_area as *const c_void);
    set(wpe_input::IM_NOTIFY_SURROUNDING, im_notify_surrounding as *const c_void);
    set(wpe_input::IM_RESET, im_reset as *const c_void);
}

/// WebKit takes or refuses compositions; a refused one is dropped (WebKit ended it itself).
unsafe extern "C" fn im_set_enable_preedit(context: *mut c_void, enabled: c_int) {
    let _ = with_preedit(context, |preedit| preedit.set_enabled(enabled != 0));
}

/// The composition WebKit shows: its text, underlined as a whole, and the cursor in characters.
unsafe extern "C" fn im_get_preedit(
    context: *mut c_void,
    text: *mut *mut c_char,
    underlines: *mut *mut c_void,
    cursor: *mut c_uint,
) {
    let (composition, offset) =
        with_preedit(context, |preedit| (preedit.text().to_owned(), preedit.cursor())).unwrap_or_default();
    let Ok(libraries) = libraries() else { return };
    if !text.is_null() {
        *text = (libraries.g_strdup)(c_text(&composition).as_ptr());
    }
    if !underlines.is_null() {
        *underlines = std::ptr::null_mut();
        if let (false, Some(api)) = (composition.is_empty(), libraries.input_method.as_ref()) {
            let underline = (api.underline_new)(0, composition.chars().count() as c_uint);
            *underlines = (libraries.g_list_append)(std::ptr::null_mut(), underline);
        }
    }
    if !cursor.is_null() {
        *cursor = offset;
    }
}

/// The keys reach the page after the input method of the window took what it composes.
unsafe extern "C" fn im_filter_key_event(_context: *mut c_void, _event: *mut c_void) -> c_int {
    0
}

unsafe extern "C" fn im_nothing(_context: *mut c_void) {}

/// Focus left an editable element in WebKit: clear preedit state and caret area.
unsafe extern "C" fn im_notify_focus_out(context: *mut c_void) {
    let _ = with_preedit(context, Preedit::reset);
    if let Some(engine) = preedit_engine(context) {
        report(engine, Report::Caret(None));
    }
}

/// Reports the native WebKit IME cursor area (covering iframes and shadow DOM in addition to
/// `CARET_SCRIPT`) so the window input method places candidates at the caret.
unsafe extern "C" fn im_notify_cursor_area(
    context: *mut c_void,
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
) {
    if width > 0 || height > 0 {
        if let Some(engine) = preedit_engine(context) {
            report(
                engine,
                Report::Caret(Some(ferroui_base::Rect::new(
                    f64::from(x),
                    f64::from(y),
                    f64::from(width.max(1)),
                    f64::from(height.max(1)),
                ))),
            );
        }
    }
}

/// The text of the page stays in the engine (`supports_surrounding_text` is `false`).
unsafe extern "C" fn im_notify_surrounding(
    _context: *mut c_void,
    _text: *const c_char,
    _length: c_uint,
    _cursor: c_uint,
    _selection: c_uint,
) {
}

/// WebKit dropped the composition (the focus moved in the page).
unsafe extern "C" fn im_reset(context: *mut c_void) {
    let _ = with_preedit(context, Preedit::reset);
}

/// Emits the signals of a change of the composition of `context`.
///
/// # Safety
/// On the thread of WPE; `context` is a live input method context of the engine. No lock of the
/// compositions is held: WebKit reads the composition back within the signal.
unsafe fn emit_preedit(libraries: &WpeLibraries, context: *mut c_void, signals: &[PreeditSignal]) {
    for signal in signals {
        let name = match signal {
            PreeditSignal::Started => c"preedit-started",
            PreeditSignal::Changed => c"preedit-changed",
            PreeditSignal::Finished => c"preedit-finished",
        };
        (libraries.g_signal_emit_by_name)(context, name.as_ptr());
    }
}

// --- A view of its own: proxy and profile ------------------------------------------------------

/// What a view of its own is made with, sent to the thread of WPE.
#[derive(Default)]
struct ViewOptions {
    /// The proxy address and the hosts that do not go through it.
    proxy: Option<(CString, Vec<CString>)>,
    /// The data and cache folders of the profile.
    folders: Option<(CString, CString)>,
    /// The script of the application for every document.
    script: Option<String>,
}

impl ViewOptions {
    fn of(options: &CoreWebView2EnvironmentOptions) -> Self {
        let proxy = options.proxy.as_ref().and_then(|proxy| {
            let (uri, ignore) = wpe_input::proxy_settings(&proxy.server, &proxy.bypass_list)?;
            Some((c_text(&uri), ignore.iter().map(|host| c_text(host)).collect()))
        });
        let folders = options.user_data_folder.as_deref().map(|folder| {
            let (data, cache) = wpe_input::profile_folders(folder);
            (c_text(&data), c_text(&cache))
        });
        Self { proxy, folders, script: options.document_script.clone() }
    }

    /// The network session (2.0 API) or web context (1.x APIs) of a view with these options, and
    /// the construct property of the view it goes in; `None` for the defaults of WebKit or
    /// without the functions. The caller owns the object.
    ///
    /// # Safety
    /// On the thread of WPE.
    unsafe fn create_session(&self, libraries: &WpeLibraries) -> Option<(&'static CStr, *mut c_void)> {
        if self.proxy.is_none() && self.folders.is_none() {
            return None;
        }
        let (data, cache) = match &self.folders {
            Some((data, cache)) => (data.as_ptr(), cache.as_ptr()),
            None => (std::ptr::null(), std::ptr::null()),
        };
        let (property, session, set_proxy) = match libraries.session.as_ref()? {
            SessionApi::Network { new, set_proxy } => (c"network-session", (*new)(data, cache), *set_proxy),
            SessionApi::Context { data_manager_new, new_with_data_manager, new, set_proxy } => {
                let context = if data.is_null() {
                    (*new)()
                } else {
                    let manager = (*data_manager_new)(
                        c"base-data-directory".as_ptr(),
                        data,
                        c"base-cache-directory".as_ptr(),
                        cache,
                        std::ptr::null::<c_char>(),
                    );
                    let context = (*new_with_data_manager)(manager);
                    (libraries.g_object_unref)(manager);
                    context
                };
                (c"web-context", context, *set_proxy)
            }
        };
        if session.is_null() {
            return None;
        }
        if let Some((uri, ignore)) = &self.proxy {
            let mut hosts: Vec<*const c_char> = ignore.iter().map(|host| host.as_ptr()).collect();
            hosts.push(std::ptr::null());
            let settings = (libraries.webkit_network_proxy_settings_new)(uri.as_ptr(), hosts.as_ptr());
            set_proxy(session, NETWORK_PROXY_MODE_CUSTOM, settings);
            (libraries.webkit_network_proxy_settings_free)(settings);
        }
        Some((property, session))
    }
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
    /// The input method context of the engine's own, 0 without one.
    input_method: usize,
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
        if let WpeBackendApi::Fdo { api, .. } = &libraries.backend {
            (api.wpe_view_backend_exportable_fdo_destroy)(owner.exportable as *mut c_void);
        }
    }
    drop(frames);
}

/// Makes the view on the thread of WPE.
///
/// # Safety
/// On the thread of WPE, which is initialized.
unsafe fn create_view(
    libraries: &WpeLibraries,
    engine: u64,
    frames: &Arc<ViewFrames>,
    options: &ViewOptions,
) -> Option<View> {
    let script = c_text(&bridge::document_script_with(POST_MESSAGE, options.script.as_deref()));
    // Retain WebKit's default singletons once for process lifetime so their C++ `atexit`
    // destructors do not run on the wrong thread during process exit (each `WebKitWebView` is
    // still explicitly closed and unref'd on the WPE thread).
    static DEFAULT_SINGLETONS_PINNED: AtomicBool = AtomicBool::new(false);
    if !DEFAULT_SINGLETONS_PINNED.swap(true, Ordering::AcqRel) {
        if let Some(get_ctx) = libraries.web_context_get_default {
            let ctx = get_ctx();
            if !ctx.is_null() {
                (libraries.g_object_ref)(ctx);
            }
        }
        if let Some(get_session) = libraries.network_session_get_default {
            let ns = get_session();
            if !ns.is_null() {
                (libraries.g_object_ref)(ns);
            }
        }
    }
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
    // The backend/display, content manager and network session/web context are construct properties.
    let session = options.create_session(libraries);
    let (session_property, session_object) = match session {
        Some((property, object)) => (property.as_ptr(), object),
        None => (std::ptr::null(), std::ptr::null_mut()),
    };

    let (web_view, backend) = match &libraries.backend {
        WpeBackendApi::Platform { api, .. } => {
            let display = PLATFORM_DISPLAY.load(Ordering::Acquire) as *mut c_void;
            if display.is_null() {
                if !session_object.is_null() {
                    (libraries.g_object_unref)(session_object);
                }
                (libraries.g_object_unref)(manager);
                return None;
            }
            let web_view = (libraries.g_object_new)(
                (libraries.webkit_web_view_get_type)(),
                c"display".as_ptr(),
                display,
                c"user-content-manager".as_ptr(),
                manager,
                session_property,
                session_object,
                std::ptr::null::<c_char>(),
            );
            if !session_object.is_null() {
                (libraries.g_object_unref)(session_object);
            }
            if web_view.is_null() {
                (libraries.g_object_unref)(manager);
                return None;
            }
            let wpe_view = (api.webkit_web_view_get_wpe_view)(web_view);
            if wpe_view.is_null() {
                (libraries.g_object_unref)(web_view);
                (libraries.g_object_unref)(manager);
                return None;
            }
            install_platform_render_buffer_hook(libraries, wpe_view);
            platform_views()
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(wpe_view as usize, frames.clone());
            frames.exportable.store(wpe_view as usize, Ordering::Release);
            (api.wpe_view_map)(wpe_view);
            (web_view, wpe_view)
        }
        WpeBackendApi::Fdo { api, .. } => {
            let frames_data = Arc::into_raw(frames.clone());
            let exportable = (api.wpe_view_backend_exportable_fdo_create)(&CLIENT, frames_data as *mut c_void, 1, 1);
            if exportable.is_null() {
                drop(Arc::from_raw(frames_data));
                if !session_object.is_null() {
                    (libraries.g_object_unref)(session_object);
                }
                (libraries.g_object_unref)(manager);
                return None;
            }
            frames.exportable.store(exportable as usize, Ordering::Release);
            let backend = (api.wpe_view_backend_exportable_fdo_get_view_backend)(exportable);
            let owner = Box::into_raw(Box::new(BackendOwner { exportable: exportable as usize, frames: frames_data }));
            let view_backend =
                (api.webkit_web_view_backend_new)(backend, destroy_backend as *const c_void, owner.cast());
            if view_backend.is_null() {
                destroy_backend(owner.cast());
                if !session_object.is_null() {
                    (libraries.g_object_unref)(session_object);
                }
                (libraries.g_object_unref)(manager);
                return None;
            }
            let web_view = (libraries.g_object_new)(
                (libraries.webkit_web_view_get_type)(),
                c"backend".as_ptr(),
                view_backend,
                c"user-content-manager".as_ptr(),
                manager,
                session_property,
                session_object,
                std::ptr::null::<c_char>(),
            );
            if !session_object.is_null() {
                (libraries.g_object_unref)(session_object);
            }
            if web_view.is_null() {
                (libraries.g_object_unref)(manager);
                return None;
            }
            (api.wpe_view_backend_add_activity_state)(backend, ACTIVITY_IN_WINDOW);
            (web_view, backend)
        }
    };
    // The composition of the input method, shown in the page.
    let input_method = match (input_method_type(libraries), libraries.input_method.as_ref()) {
        (Some(type_), Some(api)) => {
            let context = (libraries.g_object_new)(type_, std::ptr::null::<c_char>());
            if !context.is_null() {
                preedits()
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(context as usize, PreeditEntry { engine, preedit: Preedit::default() });
                (api.set_context)(web_view, context);
                // The view holds it.
                (libraries.g_object_unref)(context);
            }
            context as usize
        }
        _ => 0,
    };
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
    connect(web_view, c"create", on_create as *const c_void);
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
    Some(View {
        web_view: web_view as usize,
        manager: manager as usize,
        message_signal,
        caret_signal,
        backend: backend as usize,
        input_method,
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
    let x11 = libraries.x11.as_ref()?;
    // SAFETY: opens the display of `DISPLAY` once, kept for the process.
    let display = *DISPLAY.get_or_init(|| unsafe { (x11.XOpenDisplay)(std::ptr::null()) as usize });
    (display != 0).then_some(display)
}

impl PlaceholderWindow {
    fn create(libraries: &WpeLibraries) -> Option<Rc<PlaceholderWindow>> {
        let x11 = libraries.x11.as_ref()?;
        let display = placeholder_display(libraries)? as *mut c_void;
        // SAFETY: a live display; a 1 by 1 child of the root, never mapped by this code.
        let window = unsafe {
            let root = (x11.XDefaultRootWindow)(display);
            let window = (x11.XCreateSimpleWindow)(display, root, 0, 0, 1, 1, 0, 0, 0);
            (x11.XFlush)(display);
            window
        };
        (window != 0).then(|| Rc::new(PlaceholderWindow { window }))
    }
}

impl Drop for PlaceholderWindow {
    fn drop(&mut self) {
        if let Ok(libraries) = libraries() {
            if let (Some(x11), Some(display)) = (libraries.x11.as_ref(), placeholder_display(libraries)) {
                // SAFETY: the window of this placeholder, destroyed once.
                unsafe {
                    (x11.XDestroyWindow)(display as *mut c_void, self.window);
                    (x11.XFlush)(display as *mut c_void);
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
    snapshots: RefCell<HashMap<u64, SnapshotCompletion>>,
    next_snapshot: Cell<u64>,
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
        // SAFETY: the backend/view of a live view, on its thread.
        self.on_view(move |libraries, view| unsafe {
            let target = view.backend as *mut c_void;
            match &libraries.backend {
                WpeBackendApi::Platform { api, .. } => {
                    if state == ACTIVITY_VISIBLE {
                        (api.wpe_view_set_visible)(target, c_int::from(on));
                    } else if state == ACTIVITY_FOCUSED {
                        if on {
                            (api.wpe_view_focus_in)(target);
                        } else {
                            (api.wpe_view_focus_out)(target);
                        }
                    }
                }
                WpeBackendApi::Fdo { api, .. } => {
                    if on {
                        (api.wpe_view_backend_add_activity_state)(target, state);
                    } else {
                        (api.wpe_view_backend_remove_activity_state)(target, state);
                    }
                }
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
        let frames = self.frames.clone();
        on_wpe(move |libraries| {
            // SAFETY: the objects of this engine, released once: `is_closed` guards this call.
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
                if let WpeBackendApi::Platform { api, .. } = &libraries.backend {
                    platform_views().lock().unwrap_or_else(PoisonError::into_inner).remove(&view.backend);
                    frames.dispatch_frame_complete(libraries);
                    frames.exportable.store(0, Ordering::Release);
                    let wpe_view = view.backend as *mut c_void;
                    (api.wpe_view_set_visible)(wpe_view, 0);
                    (api.wpe_view_unmap)(wpe_view);
                }
                // The context goes with the view; its composition goes now.
                preedits().lock().unwrap_or_else(PoisonError::into_inner).remove(&view.input_method);
                (libraries.g_object_unref)(view.web_view as *mut c_void);
                (libraries.g_object_unref)(manager);
            }
        });
        let scripts = std::mem::take(&mut *self.state.scripts.borrow_mut());
        for (_, completion) in scripts {
            completion(Err(WebViewError::Closed));
        }
        let snapshots = std::mem::take(&mut *self.state.snapshots.borrow_mut());
        for (_, completion) in snapshots {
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
        let frames = self
            .inner
            .upgrade()
            .map(|inner| inner.frames.clone())
            .unwrap_or_else(ViewFrames::new);
        Rc::new(WpeFrameImporter { frames })
    }

    fn configure_interop(&self, interop: &dyn ICompositionGpuInterop) {
        if let Some(inner) = self.inner.upgrade() {
            inner.frames.set_interop(interop);
        }
    }

    fn frame_presented(&self, sequence: u64) {
        if let Some(inner) = self.inner.upgrade() {
            inner.frames.frame_presented(sequence);
        }
    }

    fn resize(&self, viewport: WebViewViewport) {
        let Some(inner) = self.inner.upgrade() else { return };
        let (width, height) = wpe_input::logical_size(
            viewport.size.width.max(0) as u32,
            viewport.size.height.max(0) as u32,
            viewport.scale,
        );
        let scale = if viewport.scale.is_finite() && viewport.scale > 0.0 { viewport.scale } else { 1.0 };
        // SAFETY: the backend/view of a live view, on its thread.
        inner.on_view(move |libraries, view| unsafe {
            let target = view.backend as *mut c_void;
            match &libraries.backend {
                WpeBackendApi::Platform { api, toplevel_resize, toplevel_scale_changed } => {
                    let toplevel = (api.wpe_view_get_toplevel)(target);
                    if !toplevel.is_null() {
                        if let Some(set_scale) = toplevel_scale_changed {
                            set_scale(toplevel, scale);
                        }
                        if let Some(resize_tl) = toplevel_resize {
                            resize_tl(toplevel, width as c_int, height as c_int);
                        }
                    }
                    (api.wpe_view_resized)(target, width as c_int, height as c_int);
                }
                WpeBackendApi::Fdo { api, .. } => {
                    (api.wpe_view_backend_dispatch_set_device_scale_factor)(target, scale as f32);
                    (api.wpe_view_backend_dispatch_set_size)(target, width, height);
                }
            }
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
        let (fx, fy) = (event.position.x, event.position.y);
        let (x, y) = (fx.round() as c_int, fy.round() as c_int);
        let modifiers = wpe_input::pointer_modifiers(event);
        let platform_modifiers = wpe_input::platform_pointer_modifiers(event);
        let platform_button = wpe_input::platform_pointer_button(event.button);
        let event_kind = event.kind;
        let time = inner.time();
        match wpe_input::wpe_pointer(event) {
            WpePointer::Pointer { kind, button, state } => {
                // SAFETY: the backend/view of a live view, on its thread; the event lives for the call.
                inner.on_view(move |libraries, view| unsafe {
                    let target = view.backend as *mut c_void;
                    match &libraries.backend {
                        WpeBackendApi::Platform { api, .. } => {
                            let ev = match event_kind {
                                WebViewPointerEventKind::Moved => (api.wpe_event_pointer_move_new)(
                                    wpe_input::WPE_PLATFORM_EVENT_POINTER_MOVE,
                                    target,
                                    wpe_input::WPE_PLATFORM_INPUT_SOURCE_MOUSE,
                                    time,
                                    platform_modifiers,
                                    fx,
                                    fy,
                                    0.0,
                                    0.0,
                                ),
                                WebViewPointerEventKind::Pressed | WebViewPointerEventKind::Released => {
                                    let Some(btn) = platform_button else { return };
                                    let ev_type = if event_kind == WebViewPointerEventKind::Pressed {
                                        wpe_input::WPE_PLATFORM_EVENT_POINTER_DOWN
                                    } else {
                                        wpe_input::WPE_PLATFORM_EVENT_POINTER_UP
                                    };
                                    let press_count = if event_kind == WebViewPointerEventKind::Pressed {
                                        (api.wpe_view_compute_press_count)(target, fx, fy, btn, time).max(1)
                                    } else {
                                        0
                                    };
                                    (api.wpe_event_pointer_button_new)(
                                        ev_type,
                                        target,
                                        wpe_input::WPE_PLATFORM_INPUT_SOURCE_MOUSE,
                                        time,
                                        platform_modifiers,
                                        btn,
                                        fx,
                                        fy,
                                        press_count,
                                    )
                                }
                                _ => std::ptr::null_mut(),
                            };
                            if !ev.is_null() {
                                (api.wpe_view_event)(target, ev);
                                (api.wpe_event_unref)(ev);
                            }
                        }
                        WpeBackendApi::Fdo { api, .. } => {
                            let mut event = WpePointerEvent { kind, time, x, y, button, state, modifiers };
                            (api.wpe_view_backend_dispatch_pointer_event)(target, &mut event);
                        }
                    }
                });
                true
            }
            WpePointer::Axis { x: x_axis, y: y_axis } => {
                // SAFETY: as above.
                inner.on_view(move |libraries, view| unsafe {
                    let target = view.backend as *mut c_void;
                    match &libraries.backend {
                        WpeBackendApi::Platform { api, .. } => {
                            let ev = (api.wpe_event_scroll_new)(
                                target,
                                wpe_input::WPE_PLATFORM_INPUT_SOURCE_MOUSE,
                                time,
                                platform_modifiers,
                                x_axis,
                                y_axis,
                                1,
                                0,
                                fx,
                                fy,
                            );
                            if !ev.is_null() {
                                (api.wpe_view_event)(target, ev);
                                (api.wpe_event_unref)(ev);
                            }
                        }
                        WpeBackendApi::Fdo { api, .. } => {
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
                            (api.wpe_view_backend_dispatch_axis_event)(target, &mut event);
                        }
                    }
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
        // SAFETY: the backend/view of a live view, on its thread; the event lives for the call.
        inner.on_view(move |libraries, view| unsafe {
            let target = view.backend as *mut c_void;
            match &libraries.backend {
                WpeBackendApi::Platform { api, .. } => {
                    let ev_type = if pressed {
                        wpe_input::WPE_PLATFORM_EVENT_KEYBOARD_KEY_DOWN
                    } else {
                        wpe_input::WPE_PLATFORM_EVENT_KEYBOARD_KEY_UP
                    };
                    let ev = (api.wpe_event_keyboard_new)(
                        ev_type,
                        target,
                        wpe_input::WPE_PLATFORM_INPUT_SOURCE_KEYBOARD,
                        time,
                        modifiers,
                        hardware_key_code,
                        key_code,
                    );
                    if !ev.is_null() {
                        (api.wpe_view_event)(target, ev);
                        (api.wpe_event_unref)(ev);
                    }
                }
                WpeBackendApi::Fdo { api, .. } => {
                    let mut event = WpeKeyboardEvent { time, key_code, hardware_key_code, pressed, modifiers };
                    (api.wpe_view_backend_dispatch_keyboard_event)(target, &mut event);
                }
            }
        });
        true
    }

    fn text_input(&self, text: &str) {
        let Some(inner) = self.inner.upgrade() else { return };
        let typed = inner.last_key_text.borrow_mut().take();
        if typed.as_deref() == Some(text) {
            return;
        }
        // Committed text of the input method: it replaces the composition shown in the page, or
        // is inserted.
        let text = c_text(text);
        // SAFETY: a live web view and its input method context, on its thread; the texts live
        // for the call.
        inner.on_view(move |libraries, view| unsafe {
            let context = view.input_method as *mut c_void;
            if view.input_method != 0 && with_preedit(context, Preedit::commit) == Some(true) {
                (libraries.g_signal_emit_by_name)(context, c"committed".as_ptr(), text.as_ptr());
            } else {
                (libraries.webkit_web_view_execute_editing_command_with_argument)(
                    view.web_view as *mut c_void,
                    c"InsertText".as_ptr(),
                    text.as_ptr(),
                );
            }
        });
    }

    fn set_composition(&self, text: Option<&str>, cursor: Option<i32>) {
        let Some(inner) = self.inner.upgrade() else { return };
        if inner.view.input_method == 0 {
            // Without a context of the engine's own the composition stays in the input method
            // until it is committed.
            return;
        }
        let text = text.map(str::to_owned);
        // SAFETY: the input method context of a live view, on its thread. The lock is released
        // before the signals, in which WebKit reads the composition.
        inner.on_view(move |libraries, view| unsafe {
            let context = view.input_method as *mut c_void;
            let signals = with_preedit(context, |preedit| preedit.set(text.as_deref(), cursor)).unwrap_or_default();
            emit_preedit(libraries, context, &signals);
        });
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

    fn capture_preview(&self, completion: SnapshotCompletion) {
        if self.inner.is_closed.get() {
            completion(Err(WebViewError::Closed));
            return;
        }
        if !libraries().is_ok_and(|libraries| libraries.snapshot.is_some()) {
            completion(Err(WebViewError::Unavailable("snapshots need WPE WebKit 2.52 or later".to_owned())));
            return;
        }
        let state = &self.inner.state;
        let id = state.next_snapshot.get();
        state.next_snapshot.set(id + 1);
        state.snapshots.borrow_mut().insert(id, completion);
        let request = SnapshotRequest { engine: self.inner.id, id };
        self.inner.on_view(move |libraries, view| {
            let Some(snapshot) = libraries.snapshot.as_ref() else { return };
            let data = Box::into_raw(Box::new(request));
            // SAFETY: a live web view on its thread; the callback takes the request back, once.
            // WebKit renders the snapshot itself: the frames of the view stay on the GPU.
            unsafe {
                (snapshot.get)(
                    view.web_view as *mut c_void,
                    SNAPSHOT_REGION_VISIBLE,
                    SNAPSHOT_OPTIONS_NONE,
                    std::ptr::null_mut(),
                    on_snapshot_finished as *const c_void,
                    data.cast(),
                );
            }
        });
    }
}

impl Drop for WpeEngine {
    fn drop(&mut self) {
        self.inner.close();
    }
}

/// What a WPE engine can do.
fn engine_capabilities() -> WebViewCapabilities {
    let libraries = libraries().ok();
    WebViewCapabilities {
        airspace_modes: vec![WebViewAirspaceMode::GpuSurface, WebViewAirspaceMode::Offscreen],
        snapshot: libraries.is_some_and(|libraries| libraries.snapshot.is_some()),
        status_text: true,
        proxy: libraries.is_some_and(|libraries| libraries.session.is_some()),
        new_window_requests: true,
    }
}

/// Whether WPE WebKit libraries are installed (lazy check that avoids spawning the WPE thread
/// until a frame mode is actually requested).
fn is_available() -> bool {
    libraries().is_ok()
}

fn create_engine(
    events: Rc<dyn IWebViewEngineEvents>,
    x11: bool,
    options: &CoreWebView2EnvironmentOptions,
) -> Result<Rc<dyn IWebViewEngine>, WebViewError> {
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
    let view_options = ViewOptions::of(options);
    // SAFETY: on the thread of WPE, which is initialized. The view is numbers that only that
    // thread dereferences.
    let view = on_wpe_and_wait(move |libraries| unsafe { create_view(libraries, id, &view_frames, &view_options) })
        .flatten()
        .ok_or_else(|| WebViewError::Engine("the WPE view was not created".to_owned()))?;
    let state = Rc::new(EngineState {
        events: events.clone(),
        scripts: RefCell::new(HashMap::new()),
        next_script: Cell::new(1),
        snapshots: RefCell::new(HashMap::new()),
        next_snapshot: Cell::new(1),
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
            match create_engine(events.clone(), x11, options) {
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

#[cfg(test)]
mod wpe_runtime_tests {
    use super::*;
    use crate::engine::{CoreWebView2WebErrorStatus, WebViewNavigation};
    use ferroui_base::input::KeyModifiers;
    use ferroui_base::{PixelSize, Point};
    use std::time::Duration;

    struct TestEvents;
    impl IWebViewEngineEvents for TestEvents {
        fn initialized(&self, _result: Result<(), WebViewError>) {}
        fn navigation_starting(&self, _navigation: &WebViewNavigation) -> bool { true }
        fn navigation_completed(&self, _navigation_id: u64, _is_success: bool, _status: CoreWebView2WebErrorStatus) {}
        fn source_changed(&self, _uri: &str) {}
        fn history_changed(&self, _can_go_back: bool, _can_go_forward: bool) {}
        fn document_title_changed(&self, _title: &str) {}
        fn web_message_received(&self, _source: &str, _json: &str) {}
    }

    #[test]
    fn real_wpe_dmabuf_frame_delivery_resize_and_pacing() {
        if !is_available() {
            eprintln!("skipped: WPE WebKit not installed on this host");
            return;
        }
        let mut options = CoreWebView2EnvironmentOptions::default();
        options.airspace_mode = WebViewAirspaceMode::GpuSurface;
        let engine = create_engine(Rc::new(TestEvents), false, &options)
            .expect("create WPE engine");
        let producer = engine.frame_producer().expect("WPE frame producer");
        producer.set_active(true);
        producer.resize(WebViewViewport { size: PixelSize::new(320, 240), scale: 1.0 });

        let start = Instant::now();
        engine.navigate_to_string(
            "<body style='margin:0;background:#1e64c8;color:white'><h1>FerroUI WPE</h1>\
             <div id='c' style='font:bold 48px sans-serif'>0</div>\
             <script>let n=0;const el=document.getElementById('c');\
             function f(){n++;el.textContent=n;document.body.style.background='hsl('+(n*7%360)+',65%,40%)';\
             requestAnimationFrame(f);}requestAnimationFrame(f);</script></body>",
        );

        let mailbox = producer.frames();
        let mut first_frame = None;
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            Dispatcher::ui_thread().run_jobs(None);
            if let Some(frame) = mailbox.latest() {
                first_frame = Some(frame);
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let frame = first_frame.expect("WPE delivered at least one real DMA-BUF frame");
        let first_frame_ms = start.elapsed().as_secs_f64() * 1000.0;
        let meta = frame.metadata();
        let wpe_frame = frame.resource::<WpeFrame>().expect("WpeFrame DMA-BUF resource");
        assert_eq!((meta.width, meta.height), (320, 240));
        assert!(!wpe_frame.fds.is_empty());
        assert!(wpe_frame.fds.iter().all(|fd| *fd >= 0));
        assert!(meta.timestamp > Duration::ZERO);
        eprintln!(
            "wpe real DMA-BUF frame #1: {}x{} fourcc=0x{:08x} planes={} mod=0x{:x} first_frame={:.2}ms",
            meta.width, meta.height, wpe_frame.drm_format, wpe_frame.fds.len(), wpe_frame.modifier, first_frame_ms
        );

        // Exercise presentation pacing + resize + pointer input.
        let first_seq = meta.identity.sequence;
        drop(frame);
        producer.frame_presented(first_seq);
        let pointer = WebViewPointerEvent {
            kind: WebViewPointerEventKind::Moved,
            pointer_id: 1,
            pointer_type: ferroui_base::input::PointerType::Mouse,
            position: Point::new(80.0, 60.0),
            button: None,
            wheel_delta: ferroui_base::Vector::ZERO,
            modifiers: KeyModifiers::NONE,
            is_left_button_pressed: false,
            is_right_button_pressed: false,
            is_middle_button_pressed: false,
            click_count: 0,
            pressure: 0.0,
        };
        assert!(producer.pointer_input(&pointer));
        producer.resize(WebViewViewport { size: PixelSize::new(400, 300), scale: 1.0 });

        let mut resized = false;
        let resize_deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < resize_deadline {
            Dispatcher::ui_thread().run_jobs(None);
            if let Some(next) = mailbox.latest() {
                let seq = next.metadata().identity.sequence;
                let dims = (next.metadata().width, next.metadata().height);
                drop(next);
                producer.frame_presented(seq);
                if dims == (400, 300) {
                    resized = true;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(resized, "WPE delivered resized 400x300 DMA-BUF frame");

        // Measure steady-state animated frame delivery with presentation pacing.
        let mut last_seq = mailbox.latest().map(|f| f.metadata().identity.sequence).unwrap_or(0);
        let mut intervals_ms = Vec::with_capacity(20);
        let mut prev_t = Instant::now();
        let anim_deadline = Instant::now() + Duration::from_secs(5);
        while intervals_ms.len() < 20 && Instant::now() < anim_deadline {
            Dispatcher::ui_thread().run_jobs(None);
            if let Some(next) = mailbox.latest() {
                let seq = next.metadata().identity.sequence;
                drop(next);
                if seq != last_seq {
                    let now = Instant::now();
                    intervals_ms.push(now.duration_since(prev_t).as_secs_f64() * 1000.0);
                    prev_t = now;
                    last_seq = seq;
                    producer.frame_presented(seq);
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            !intervals_ms.is_empty(),
            "WPE delivered steady-state animated DMA-BUF frames under presentation pacing"
        );
        {
            let mut sorted = intervals_ms.clone();
            sorted.sort_by(|a, b| a.total_cmp(b));
            let mean = sorted.iter().sum::<f64>() / sorted.len() as f64;
            let p50 = sorted[sorted.len() / 2];
            let p95 = sorted[(sorted.len() * 95 / 100).min(sorted.len() - 1)];
            eprintln!(
                "wpe real DMA-BUF steady-state ({} frames): mean={:.2}ms p50={:.2}ms p95={:.2}ms (~{:.1} fps)",
                sorted.len(),
                mean,
                p50,
                p95,
                1000.0 / mean.max(0.001)
            );
        }
        engine.close();
        Dispatcher::ui_thread().run_jobs(None);
        on_wpe_and_wait(|_| {});
        std::thread::sleep(Duration::from_millis(50));
        Dispatcher::ui_thread().run_jobs(None);
        on_wpe_and_wait(|_| {});
    }
}
