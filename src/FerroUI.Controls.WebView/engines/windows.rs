//! Microsoft Edge WebView2 on Windows.
//!
//! The runtime is reached through `WebView2Loader.dll`, loaded when the first web view is created
//! and shipped next to the application. The interfaces are declared by the slots of their
//! tables, which COM never reorders; see `SLOTS` below.
//!
//! In the `GpuSurface` airspace mode the page is hosted by a composition controller in a
//! DirectComposition visual of the host window (rendered and composed on the GPU), and the host
//! window forwards the mouse to it; otherwise a windowed controller is a child of the host.

use super::bridge;
use super::windows_frames::{FrameHost, WindowsFrameProducer, WindowsFrames};
use crate::frames::{IWebViewFrameProducer, WebViewPointerEvent, WebViewPointerEventKind, WebViewViewport};
use crate::engine::{
    CoreWebView2EnvironmentOptions, CoreWebView2WebErrorStatus, IWebViewEngine, IWebViewEngineEvents,
    IWebViewEngineFactory, ScriptCompletion, SnapshotCompletion, WebViewAirspaceMode, WebViewCapabilities,
    WebViewError, WebViewNavigation,
};
use crate::json;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_controls::platform::{INativeControlHostDestroyableControlHandle, IPlatformHandle};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::ffi::{c_void, OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Once;
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
use windows_sys::Win32::System::Com::{CoTaskMemAlloc, CoTaskMemFree};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, IsWindow, RegisterClassExW,
    SetCursor, SetWindowLongPtrW, GWLP_USERDATA, HTCLIENT, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
    WM_MBUTTONUP, WM_MOUSEFIRST, WM_MOUSEHWHEEL, WM_MOUSELAST, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SETCURSOR, WM_SETFOCUS, WM_SIZE, WM_XBUTTONDBLCLK, WM_XBUTTONDOWN, WM_XBUTTONUP, WNDCLASSEXW,
    WM_LBUTTONDBLCLK, WM_MBUTTONDBLCLK, WM_RBUTTONDBLCLK,
    WS_CHILD, WS_CLIPCHILDREN, WS_VISIBLE,
};

type Hresult = i32;
type Raw = *mut c_void;

const S_OK: Hresult = 0;
const E_NOINTERFACE: Hresult = 0x8000_4002_u32 as i32;
const E_POINTER: Hresult = 0x8000_4003_u32 as i32;
const E_OUTOFMEMORY: Hresult = 0x8007_000e_u32 as i32;
const WM_MOUSELEAVE: u32 = 0x02a3;
/// `COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG`.
const CAPTURE_PNG: i32 = 0;
/// The oldest runtime the environment options ask for: the first stable WebView2. Features of
/// later runtimes are asked for by their interfaces, which an older runtime does not have.
const MINIMUM_RUNTIME: &str = "86.0.616.0";

const IID_IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const IID_ENVIRONMENT_COMPLETED: GUID = GUID::from_u128(0x4e8a3389_c9d8_4bd2_b6b5_124fee6cc14d);
const IID_CONTROLLER_COMPLETED: GUID = GUID::from_u128(0x6c4819f3_c9b7_4260_8127_c9f5bde7f68c);
const IID_NAVIGATION_STARTING: GUID = GUID::from_u128(0x9adbe429_f36d_432b_9ddc_f8881fbd76e3);
const IID_NAVIGATION_COMPLETED: GUID = GUID::from_u128(0xd33a35bf_1c49_4f98_93ab_006e0533fe1c);
const IID_SOURCE_CHANGED: GUID = GUID::from_u128(0x3c067f9f_5388_4772_8b48_79f7ef1ab37c);
const IID_HISTORY_CHANGED: GUID = GUID::from_u128(0xc79a420c_efd9_4058_9295_3e8b4bcab645);
const IID_TITLE_CHANGED: GUID = GUID::from_u128(0xf5f2b923_953e_4042_9f95_f3a118e1afd4);
const IID_WEB_MESSAGE: GUID = GUID::from_u128(0x57213f19_00e6_49fa_8e07_898ea01ecbd2);
const IID_SCRIPT_COMPLETED: GUID = GUID::from_u128(0x49511172_cc67_4bca_9923_137112f4c4cc);
const IID_CAPTURE_PREVIEW_COMPLETED: GUID = GUID::from_u128(0x697e05e9_3d8f_45fa_96f4_8ffe1ededaf5);
const IID_NEW_WINDOW: GUID = GUID::from_u128(0xd4c185fe_c81c_4989_97af_2d3fa7ab5651);
const IID_CORE_12: GUID = GUID::from_u128(0x35d69927_bcfa_4566_9349_6b3e0d154cac);
const IID_STATUS_BAR_TEXT_CHANGED: GUID = GUID::from_u128(0xa5e3b0d0_10df_4156_bfad_3b43867acac6);
const IID_ENVIRONMENT_OPTIONS: GUID = GUID::from_u128(0x2fde08a8_1e9a_4766_8c05_95a9ceb9d1c5);
const IID_ENVIRONMENT_3: GUID = GUID::from_u128(0x80a22ae3_be7c_4ce2_afe1_5a50056cdeeb);
const IID_COMPOSITION_CONTROLLER_COMPLETED: GUID = GUID::from_u128(0x02fab84b_1428_4fb7_ad45_1b2e64736184);
const IID_CONTROLLER: GUID = GUID::from_u128(0x4d00c0d1_9434_4eb6_8078_8697a560334f);
const IID_DCOMPOSITION_DEVICE: GUID = GUID::from_u128(0xc37ea93a_e7aa_450d_b16f_9746cb0407f3);

/// Slots of the interface tables, from the WebView2 SDK header.
mod slots {
    pub const QUERY_INTERFACE: usize = 0;
    pub const RELEASE: usize = 2;
    pub const ADD_REF: usize = 1;

    pub const ENVIRONMENT_CREATE_CONTROLLER: usize = 3;
    /// `ICoreWebView2Environment3::CreateCoreWebView2CompositionController`.
    pub const ENVIRONMENT3_CREATE_COMPOSITION_CONTROLLER: usize = 9;

    pub const COMPOSITION_PUT_ROOT_VISUAL_TARGET: usize = 4;
    pub const COMPOSITION_SEND_MOUSE_INPUT: usize = 5;
    pub const COMPOSITION_GET_CURSOR: usize = 7;

    pub const CONTROLLER_PUT_IS_VISIBLE: usize = 4;
    pub const CONTROLLER_PUT_BOUNDS: usize = 6;
    pub const CONTROLLER_MOVE_FOCUS: usize = 12;
    pub const CONTROLLER_CLOSE: usize = 24;
    pub const CONTROLLER_GET_CORE: usize = 25;

    pub const CORE_GET_SOURCE: usize = 4;
    pub const CORE_NAVIGATE: usize = 5;
    pub const CORE_NAVIGATE_TO_STRING: usize = 6;
    pub const CORE_ADD_NAVIGATION_STARTING: usize = 7;
    pub const CORE_ADD_SOURCE_CHANGED: usize = 11;
    pub const CORE_ADD_HISTORY_CHANGED: usize = 13;
    pub const CORE_ADD_NAVIGATION_COMPLETED: usize = 15;
    pub const CORE_ADD_SCRIPT_ON_DOCUMENT_CREATED: usize = 27;
    pub const CORE_EXECUTE_SCRIPT: usize = 29;
    pub const CORE_CAPTURE_PREVIEW: usize = 30;
    pub const CORE_RELOAD: usize = 31;
    pub const CORE_POST_JSON: usize = 32;
    pub const CORE_ADD_WEB_MESSAGE: usize = 34;
    pub const CORE_GET_CAN_GO_BACK: usize = 38;
    pub const CORE_GET_CAN_GO_FORWARD: usize = 39;
    pub const CORE_GO_BACK: usize = 40;
    pub const CORE_GO_FORWARD: usize = 41;
    pub const CORE_STOP: usize = 43;
    pub const CORE_ADD_NEW_WINDOW_REQUESTED: usize = 44;
    pub const CORE_ADD_TITLE_CHANGED: usize = 46;
    pub const CORE_GET_TITLE: usize = 48;
    /// `ICoreWebView2_12`, after the 99 slots of `ICoreWebView2` to `ICoreWebView2_11`.
    pub const CORE12_ADD_STATUS_BAR_TEXT_CHANGED: usize = 102;
    pub const CORE12_GET_STATUS_BAR_TEXT: usize = 104;

    pub const NEW_WINDOW_GET_URI: usize = 3;
    pub const NEW_WINDOW_PUT_HANDLED: usize = 6;
    pub const NEW_WINDOW_GET_IS_USER: usize = 8;

    pub const STREAM_READ: usize = 3;
    pub const STREAM_SEEK: usize = 5;

    pub const DCOMPOSITION_COMMIT: usize = 3;
    pub const DCOMPOSITION_CREATE_TARGET_FOR_HWND: usize = 6;
    pub const DCOMPOSITION_CREATE_VISUAL: usize = 7;
    pub const DCOMPOSITION_TARGET_SET_ROOT: usize = 3;

    pub const STARTING_GET_URI: usize = 3;
    pub const STARTING_GET_IS_USER: usize = 4;
    pub const STARTING_GET_IS_REDIRECTED: usize = 5;
    pub const STARTING_PUT_CANCEL: usize = 8;
    pub const STARTING_GET_ID: usize = 9;

    pub const COMPLETED_GET_IS_SUCCESS: usize = 3;
    pub const COMPLETED_GET_STATUS: usize = 4;
    pub const COMPLETED_GET_ID: usize = 5;

    pub const MESSAGE_GET_SOURCE: usize = 3;
    pub const MESSAGE_GET_JSON: usize = 4;
}

/// The function in slot `index` of the table of `this`.
///
/// # Safety
/// `this` is a live COM object whose table has a function of type `F` in that slot.
unsafe fn slot<F: Copy>(this: Raw, index: usize) -> F {
    debug_assert_eq!(size_of::<F>(), size_of::<*const c_void>());
    let table = *(this as *const *const *const c_void);
    std::mem::transmute_copy(&*table.add(index))
}

/// An owned reference to a COM object.
struct Com(Raw);

impl Com {
    /// # Safety
    /// `raw` is a live COM object; the new owner takes one more reference.
    unsafe fn add_ref(raw: Raw) -> Self {
        slot::<unsafe extern "system" fn(Raw) -> u32>(raw, slots::ADD_REF)(raw);
        Self(raw)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: this owner holds one reference.
        unsafe { slot::<unsafe extern "system" fn(Raw) -> u32>(self.0, slots::RELEASE)(self.0) };
    }
}

/// Asks `this` for another of its interfaces.
///
/// # Safety
/// `this` is a live COM object.
unsafe fn query(this: Raw, iid: &GUID) -> Option<Com> {
    let mut other = std::ptr::null_mut();
    let result = slot::<unsafe extern "system" fn(Raw, *const GUID, *mut Raw) -> Hresult>(this, slots::QUERY_INTERFACE)(
        this, iid, &mut other,
    );
    (result >= 0 && !other.is_null()).then(|| Com(other))
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text).encode_wide().chain(Some(0)).collect()
}

/// Takes a string the runtime allocated.
///
/// # Safety
/// `text` is null or a terminated string from the COM allocator.
unsafe fn take_string(text: *mut u16) -> String {
    if text.is_null() {
        return String::new();
    }
    let value = borrowed_string(text);
    CoTaskMemFree(text as *const c_void);
    value
}

/// # Safety
/// `text` is null or a terminated string.
unsafe fn borrowed_string(text: *const u16) -> String {
    if text.is_null() {
        return String::new();
    }
    let mut length = 0;
    while *text.add(length) != 0 {
        length += 1;
    }
    OsString::from_wide(std::slice::from_raw_parts(text, length)).to_string_lossy().into_owned()
}

/// Reads a string property.
///
/// # Safety
/// Slot `index` of `this` is `HRESULT (LPWSTR*)`.
unsafe fn get_string(this: Raw, index: usize) -> String {
    let mut value = std::ptr::null_mut::<u16>();
    let result = slot::<unsafe extern "system" fn(Raw, *mut *mut u16) -> Hresult>(this, index)(this, &mut value);
    if result < 0 {
        return String::new();
    }
    take_string(value)
}

/// Reads a `BOOL` property.
///
/// # Safety
/// Slot `index` of `this` is `HRESULT (BOOL*)`.
unsafe fn get_bool(this: Raw, index: usize) -> bool {
    let mut value = 0i32;
    let result = slot::<unsafe extern "system" fn(Raw, *mut i32) -> Hresult>(this, index)(this, &mut value);
    result >= 0 && value != 0
}

/// Reads a `UINT64` property.
///
/// # Safety
/// Slot `index` of `this` is `HRESULT (UINT64*)`.
unsafe fn get_u64(this: Raw, index: usize) -> u64 {
    let mut value = 0u64;
    let _ = slot::<unsafe extern "system" fn(Raw, *mut u64) -> Hresult>(this, index)(this, &mut value);
    value
}

/// Calls a method without arguments.
///
/// # Safety
/// Slot `index` of `this` is `HRESULT ()`.
unsafe fn call(this: Raw, index: usize) -> Hresult {
    slot::<unsafe extern "system" fn(Raw) -> Hresult>(this, index)(this)
}

/// Calls a method taking a string.
///
/// # Safety
/// Slot `index` of `this` is `HRESULT (LPCWSTR)`.
unsafe fn call_with_text(this: Raw, index: usize, text: &str) -> Hresult {
    let text = wide(text);
    slot::<unsafe extern "system" fn(Raw, *const u16) -> Hresult>(this, index)(this, text.as_ptr())
}

/// Every handler interface of WebView2 is `IUnknown` and one `Invoke` of two arguments.
#[repr(C)]
struct CallbackTable<A, B> {
    query_interface: unsafe extern "system" fn(Raw, *const GUID, *mut Raw) -> Hresult,
    add_ref: unsafe extern "system" fn(Raw) -> u32,
    release: unsafe extern "system" fn(Raw) -> u32,
    invoke: unsafe extern "system" fn(Raw, A, B) -> Hresult,
}

#[repr(C)]
struct Callback<A: 'static, B: 'static> {
    table: *const CallbackTable<A, B>,
    references: AtomicU32,
    iid: GUID,
    action: Box<dyn Fn(A, B)>,
}

fn same_guid(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

impl<A: 'static, B: 'static> Callback<A, B> {
    const TABLE: CallbackTable<A, B> = CallbackTable {
        query_interface: Self::query_interface,
        add_ref: Self::add_ref,
        release: Self::release,
        invoke: Self::invoke,
    };

    fn create(iid: GUID, action: impl Fn(A, B) + 'static) -> Com {
        let this = Box::new(Self {
            table: &Self::TABLE,
            references: AtomicU32::new(1),
            iid,
            action: Box::new(action),
        });
        Com(Box::into_raw(this).cast())
    }

    unsafe extern "system" fn query_interface(this: Raw, iid: *const GUID, out: *mut Raw) -> Hresult {
        if out.is_null() || iid.is_null() {
            return E_POINTER;
        }
        let callback = &*(this as *const Self);
        if same_guid(&*iid, &IID_IUNKNOWN) || same_guid(&*iid, &callback.iid) {
            callback.references.fetch_add(1, Ordering::Relaxed);
            *out = this;
            S_OK
        } else {
            *out = std::ptr::null_mut();
            E_NOINTERFACE
        }
    }

    unsafe extern "system" fn add_ref(this: Raw) -> u32 {
        (*(this as *const Self)).references.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn release(this: Raw) -> u32 {
        let left = (*(this as *const Self)).references.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            drop(Box::from_raw(this as *mut Self));
        }
        left
    }

    unsafe extern "system" fn invoke(this: Raw, a: A, b: B) -> Hresult {
        // The object stays alive for the call, also if the action closes the engine.
        let _hold = Com::add_ref(this);
        ((*(this as *const Self)).action)(a, b);
        S_OK
    }
}

/// A handler whose `Invoke` takes one argument (`ICoreWebView2CapturePreviewCompletedHandler`).
#[repr(C)]
struct CallbackTable1<A> {
    query_interface: unsafe extern "system" fn(Raw, *const GUID, *mut Raw) -> Hresult,
    add_ref: unsafe extern "system" fn(Raw) -> u32,
    release: unsafe extern "system" fn(Raw) -> u32,
    invoke: unsafe extern "system" fn(Raw, A) -> Hresult,
}

#[repr(C)]
struct Callback1<A: 'static> {
    table: *const CallbackTable1<A>,
    references: AtomicU32,
    iid: GUID,
    action: Box<dyn Fn(A)>,
}

impl<A: 'static> Callback1<A> {
    const TABLE: CallbackTable1<A> = CallbackTable1 {
        query_interface: Self::query_interface,
        add_ref: Self::add_ref,
        release: Self::release,
        invoke: Self::invoke,
    };

    fn create(iid: GUID, action: impl Fn(A) + 'static) -> Com {
        let this = Box::new(Self {
            table: &Self::TABLE,
            references: AtomicU32::new(1),
            iid,
            action: Box::new(action),
        });
        Com(Box::into_raw(this).cast())
    }

    unsafe extern "system" fn query_interface(this: Raw, iid: *const GUID, out: *mut Raw) -> Hresult {
        if out.is_null() || iid.is_null() {
            return E_POINTER;
        }
        let callback = &*(this as *const Self);
        if same_guid(&*iid, &IID_IUNKNOWN) || same_guid(&*iid, &callback.iid) {
            callback.references.fetch_add(1, Ordering::Relaxed);
            *out = this;
            S_OK
        } else {
            *out = std::ptr::null_mut();
            E_NOINTERFACE
        }
    }

    unsafe extern "system" fn add_ref(this: Raw) -> u32 {
        (*(this as *const Self)).references.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn release(this: Raw) -> u32 {
        let left = (*(this as *const Self)).references.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            drop(Box::from_raw(this as *mut Self));
        }
        left
    }

    unsafe extern "system" fn invoke(this: Raw, a: A) -> Hresult {
        let _hold = Com::add_ref(this);
        ((*(this as *const Self)).action)(a);
        S_OK
    }
}

/// `ICoreWebView2EnvironmentOptions`, implemented here: the loader reads the browser arguments
/// (the proxy), the language and the oldest runtime it may use. Its later versions are not
/// implemented, so the loader keeps their defaults.
#[repr(C)]
struct OptionsTable {
    query_interface: unsafe extern "system" fn(Raw, *const GUID, *mut Raw) -> Hresult,
    add_ref: unsafe extern "system" fn(Raw) -> u32,
    release: unsafe extern "system" fn(Raw) -> u32,
    get_additional_browser_arguments: unsafe extern "system" fn(Raw, *mut *mut u16) -> Hresult,
    put_additional_browser_arguments: unsafe extern "system" fn(Raw, *const u16) -> Hresult,
    get_language: unsafe extern "system" fn(Raw, *mut *mut u16) -> Hresult,
    put_language: unsafe extern "system" fn(Raw, *const u16) -> Hresult,
    get_target_compatible_browser_version: unsafe extern "system" fn(Raw, *mut *mut u16) -> Hresult,
    put_target_compatible_browser_version: unsafe extern "system" fn(Raw, *const u16) -> Hresult,
    get_allow_single_sign_on_using_os_primary_account: unsafe extern "system" fn(Raw, *mut i32) -> Hresult,
    put_allow_single_sign_on_using_os_primary_account: unsafe extern "system" fn(Raw, i32) -> Hresult,
}

#[repr(C)]
struct EnvironmentOptions {
    table: *const OptionsTable,
    references: AtomicU32,
    arguments: String,
}

/// Gives the caller a copy of `text` from the COM allocator.
///
/// # Safety
/// `out` is null or writable.
unsafe fn copy_out(out: *mut *mut u16, text: &str) -> Hresult {
    if out.is_null() {
        return E_POINTER;
    }
    let text = wide(text);
    let memory = CoTaskMemAlloc(text.len() * size_of::<u16>()) as *mut u16;
    if memory.is_null() {
        *out = std::ptr::null_mut();
        return E_OUTOFMEMORY;
    }
    std::ptr::copy_nonoverlapping(text.as_ptr(), memory, text.len());
    *out = memory;
    S_OK
}

impl EnvironmentOptions {
    const TABLE: OptionsTable = OptionsTable {
        query_interface: Self::query_interface,
        add_ref: Self::add_ref,
        release: Self::release,
        get_additional_browser_arguments: Self::arguments,
        put_additional_browser_arguments: Self::ignore_text,
        get_language: Self::language,
        put_language: Self::ignore_text,
        get_target_compatible_browser_version: Self::version,
        put_target_compatible_browser_version: Self::ignore_text,
        get_allow_single_sign_on_using_os_primary_account: Self::single_sign_on,
        put_allow_single_sign_on_using_os_primary_account: Self::ignore_flag,
    };

    fn create(arguments: String) -> Com {
        let this = Box::new(Self {
            table: &Self::TABLE,
            references: AtomicU32::new(1),
            arguments,
        });
        Com(Box::into_raw(this).cast())
    }

    unsafe extern "system" fn query_interface(this: Raw, iid: *const GUID, out: *mut Raw) -> Hresult {
        if out.is_null() || iid.is_null() {
            return E_POINTER;
        }
        if same_guid(&*iid, &IID_IUNKNOWN) || same_guid(&*iid, &IID_ENVIRONMENT_OPTIONS) {
            Self::add_ref(this);
            *out = this;
            S_OK
        } else {
            *out = std::ptr::null_mut();
            E_NOINTERFACE
        }
    }

    unsafe extern "system" fn add_ref(this: Raw) -> u32 {
        (*(this as *const Self)).references.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn release(this: Raw) -> u32 {
        let left = (*(this as *const Self)).references.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            drop(Box::from_raw(this as *mut Self));
        }
        left
    }

    unsafe extern "system" fn arguments(this: Raw, out: *mut *mut u16) -> Hresult {
        copy_out(out, &(*(this as *const Self)).arguments)
    }

    unsafe extern "system" fn language(_this: Raw, out: *mut *mut u16) -> Hresult {
        copy_out(out, "")
    }

    unsafe extern "system" fn version(_this: Raw, out: *mut *mut u16) -> Hresult {
        copy_out(out, MINIMUM_RUNTIME)
    }

    unsafe extern "system" fn single_sign_on(_this: Raw, out: *mut i32) -> Hresult {
        if out.is_null() {
            return E_POINTER;
        }
        *out = 0;
        S_OK
    }

    unsafe extern "system" fn ignore_text(_this: Raw, _text: *const u16) -> Hresult {
        S_OK
    }

    unsafe extern "system" fn ignore_flag(_this: Raw, _value: i32) -> Hresult {
        S_OK
    }
}

/// The DirectComposition objects of the `GpuSurface` mode: a target on the host window and its
/// root visual, which the composition controller renders into.
struct Surface {
    device: Com,
    _target: Com,
    visual: Com,
}

type CreateCompositionDevice = unsafe extern "system" fn(Raw, *const GUID, *mut Raw) -> Hresult;

/// Makes the visual of the `GpuSurface` mode on `host`; `None` without DirectComposition.
fn create_surface(host: HWND) -> Option<Surface> {
    let library = wide("dcomp.dll");
    // SAFETY: the name is a terminated string; the export has the signature of the SDK header;
    // each slot is from the DirectComposition header and each object is live while it is used.
    unsafe {
        let module = LoadLibraryW(library.as_ptr());
        if module.is_null() {
            return None;
        }
        let function = GetProcAddress(module, c"DCompositionCreateDevice2".as_ptr().cast())?;
        let create = std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateCompositionDevice>(function);
        // No rendering device: the visual only holds the content of the web view.
        let mut device = std::ptr::null_mut();
        if create(std::ptr::null_mut(), &IID_DCOMPOSITION_DEVICE, &mut device) < 0 || device.is_null() {
            return None;
        }
        let device = Com(device);
        let mut target = std::ptr::null_mut();
        if slot::<unsafe extern "system" fn(Raw, HWND, i32, *mut Raw) -> Hresult>(
            device.0,
            slots::DCOMPOSITION_CREATE_TARGET_FOR_HWND,
        )(device.0, host, 1, &mut target)
            < 0
            || target.is_null()
        {
            return None;
        }
        let target = Com(target);
        let mut visual = std::ptr::null_mut();
        if slot::<unsafe extern "system" fn(Raw, *mut Raw) -> Hresult>(device.0, slots::DCOMPOSITION_CREATE_VISUAL)(
            device.0,
            &mut visual,
        ) < 0
            || visual.is_null()
        {
            return None;
        }
        let visual = Com(visual);
        slot::<unsafe extern "system" fn(Raw, Raw) -> Hresult>(target.0, slots::DCOMPOSITION_TARGET_SET_ROOT)(
            target.0, visual.0,
        );
        call(device.0, slots::DCOMPOSITION_COMMIT);
        Some(Surface {
            device,
            _target: target,
            visual,
        })
    }
}

/// Reads a whole stream from its start.
///
/// # Safety
/// `stream` is a live `IStream`.
unsafe fn read_stream(stream: Raw) -> Result<Vec<u8>, WebViewError> {
    let result = slot::<unsafe extern "system" fn(Raw, i64, u32, *mut u64) -> Hresult>(stream, slots::STREAM_SEEK)(
        stream,
        0,
        0,
        std::ptr::null_mut(),
    );
    if result < 0 {
        return Err(failure("reading the snapshot", result));
    }
    let mut bytes = Vec::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let mut read = 0u32;
        let result = slot::<unsafe extern "system" fn(Raw, *mut c_void, u32, *mut u32) -> Hresult>(
            stream,
            slots::STREAM_READ,
        )(stream, buffer.as_mut_ptr().cast(), buffer.len() as u32, &mut read);
        if result < 0 {
            return Err(failure("reading the snapshot", result));
        }
        if read == 0 {
            return Ok(bytes);
        }
        bytes.extend_from_slice(&buffer[..read as usize]);
    }
}

fn status_of(value: i32) -> CoreWebView2WebErrorStatus {
    use CoreWebView2WebErrorStatus as Status;
    match value {
        1..=5 => Status::CertificateInvalid,
        6 | 12 => Status::ServerUnreachable,
        7 => Status::Timeout,
        9 | 10 => Status::ConnectionAborted,
        11 => Status::Disconnected,
        13 => Status::HostNameNotResolved,
        14 => Status::OperationCanceled,
        15 => Status::RedirectFailed,
        _ => Status::Unknown,
    }
}

fn failure(what: &str, result: Hresult) -> WebViewError {
    WebViewError::Engine(format!("{what} failed with 0x{:08x}", result as u32))
}

struct EngineState {
    events: Rc<dyn IWebViewEngineEvents>,
    host: HWND,
    controller: RefCell<Option<Com>>,
    core: RefCell<Option<Com>>,
    is_closed: Cell<bool>,
    /// The visual of the `GpuSurface` mode, made with the engine; dropped when the runtime cannot
    /// host into it.
    surface: RefCell<Option<Surface>>,
    /// The composition controller of the `GpuSurface` mode, which takes the mouse.
    composition: RefCell<Option<Com>>,
    is_tracking_mouse: Cell<bool>,
    /// The capture of the page of the frame modes (#1752): the composition controller renders
    /// into its visual instead of the DirectComposition visual of `surface`.
    frames: RefCell<Option<WindowsFrames>>,
    /// The size of the page in device pixels, and its scale, in the frame modes.
    viewport: Cell<Option<WebViewViewport>>,
    /// The cursor last reported to the control, in the frame modes.
    cursor: Cell<isize>,
    /// The script of the application for every document.
    document_script: Option<String>,
}

impl EngineState {
    fn core(&self) -> Option<Raw> {
        self.core.borrow().as_ref().map(|core| core.0)
    }

    fn fit(&self) {
        let controller = self.controller.borrow().as_ref().map(|controller| controller.0);
        let Some(controller) = controller else { return };
        if self.frames.borrow().is_some() {
            // The page is as large as the control says, whatever the hidden host window is.
            if let Some(viewport) = self.viewport.get() {
                let bounds = RECT { left: 0, top: 0, right: viewport.size.width, bottom: viewport.size.height };
                // SAFETY: slot from the SDK header.
                unsafe {
                    slot::<unsafe extern "system" fn(Raw, RECT) -> Hresult>(controller, slots::CONTROLLER_PUT_BOUNDS)(
                        controller, bounds,
                    );
                }
            }
            return;
        }
        let mut bounds = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: the host window is alive while the engine is open; slot from the SDK header.
        unsafe {
            if GetClientRect(self.host, &mut bounds) != 0 {
                slot::<unsafe extern "system" fn(Raw, RECT) -> Hresult>(controller, slots::CONTROLLER_PUT_BOUNDS)(
                    controller, bounds,
                );
            }
        }
    }

    fn focus(&self) {
        let controller = self.controller.borrow().as_ref().map(|controller| controller.0);
        if let Some(controller) = controller {
            // SAFETY: slot from the SDK header; reason 0 is "programmatic".
            unsafe {
                slot::<unsafe extern "system" fn(Raw, i32) -> Hresult>(controller, slots::CONTROLLER_MOVE_FOCUS)(
                    controller, 0,
                );
            }
        }
    }

    /// Forwards a mouse message of the host window to the composition controller. Returns
    /// whether it was forwarded.
    fn forward_mouse(&self, window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
        let composition = self.composition.borrow().as_ref().map(|composition| composition.0);
        let Some(composition) = composition else { return false };
        let mut point = POINT { x: (lparam & 0xffff) as i16 as i32, y: ((lparam >> 16) & 0xffff) as i16 as i32 };
        let high_word = ((wparam >> 16) & 0xffff) as u16;
        let mut data = 0u32;
        // SAFETY: the window is the live host; the slot is from the SDK header.
        unsafe {
            match message {
                WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                    // The wheel reports the point on the screen, and its delta as a signed word.
                    data = high_word as i16 as i32 as u32;
                    ScreenToClient(window, &mut point);
                }
                WM_XBUTTONDOWN | WM_XBUTTONUP | WM_XBUTTONDBLCLK => data = u32::from(high_word),
                WM_MOUSELEAVE => {
                    self.is_tracking_mouse.set(false);
                    point = POINT { x: 0, y: 0 };
                }
                WM_MOUSEMOVE if !self.is_tracking_mouse.replace(true) => {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: window,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut track);
                }
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                    SetFocus(window);
                    SetCapture(window);
                }
                WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
                    ReleaseCapture();
                }
                _ => {}
            }
            // The kinds of COREWEBVIEW2_MOUSE_EVENT_KIND are the window messages, and its virtual
            // keys are those of the low word.
            slot::<unsafe extern "system" fn(Raw, i32, i32, u32, POINT) -> Hresult>(
                composition,
                slots::COMPOSITION_SEND_MOUSE_INPUT,
            )(composition, message as i32, (wparam & 0xffff) as i32, data, point);
        }
        true
    }

    /// Shows the cursor the page asks for, in the `GpuSurface` mode.
    fn set_cursor(&self) -> bool {
        let composition = self.composition.borrow().as_ref().map(|composition| composition.0);
        let Some(composition) = composition else { return false };
        let mut cursor = std::ptr::null_mut::<c_void>();
        // SAFETY: slot from the SDK header; the cursor belongs to the runtime.
        unsafe {
            if slot::<unsafe extern "system" fn(Raw, *mut *mut c_void) -> Hresult>(
                composition,
                slots::COMPOSITION_GET_CURSOR,
            )(composition, &mut cursor)
                < 0
                || cursor.is_null()
            {
                return false;
            }
            SetCursor(cursor);
        }
        true
    }

    /// Makes the controller once the environment exists: a composition controller rendering into
    /// the visual of the `GpuSurface` mode, else a windowed one.
    fn create_controller(self: &Rc<Self>, environment: Raw) -> Hresult {
        let has_surface = self.surface.borrow().is_some() || self.frames.borrow().is_some();
        if has_surface {
            // SAFETY: a live environment from the runtime.
            if let Some(environment3) = unsafe { query(environment, &IID_ENVIRONMENT_3) } {
                let created = self.clone();
                let handler =
                    Callback::create(IID_COMPOSITION_CONTROLLER_COMPLETED, move |result: Hresult, composition: Raw| {
                        created.composition_created(result, composition);
                    });
                // SAFETY: slot from the SDK header; the runtime holds the handler until it ran.
                let result = unsafe {
                    slot::<unsafe extern "system" fn(Raw, HWND, Raw) -> Hresult>(
                        environment3.0,
                        slots::ENVIRONMENT3_CREATE_COMPOSITION_CONTROLLER,
                    )(environment3.0, self.host, handler.0)
                };
                if result >= 0 {
                    return result;
                }
            }
            // The runtime cannot host into a visual: the page is a child window.
            self.surface.borrow_mut().take();
            self.frames.borrow_mut().take();
        }
        let created = self.clone();
        let handler = Callback::create(IID_CONTROLLER_COMPLETED, move |result: Hresult, controller: Raw| {
            created.controller_created(result, controller);
        });
        // SAFETY: a live environment from the runtime; slot from the SDK header.
        unsafe {
            slot::<unsafe extern "system" fn(Raw, HWND, Raw) -> Hresult>(
                environment,
                slots::ENVIRONMENT_CREATE_CONTROLLER,
            )(environment, self.host, handler.0)
        }
    }

    fn composition_created(self: &Rc<Self>, result: Hresult, composition: Raw) {
        if result < 0 || composition.is_null() {
            self.controller_created(result, std::ptr::null_mut());
            return;
        }
        // SAFETY: a live composition controller from the runtime; slots from the SDK headers.
        unsafe {
            let Some(controller) = query(composition, &IID_CONTROLLER) else {
                self.controller_created(E_NOINTERFACE, std::ptr::null_mut());
                return;
            };
            if self.is_closed.get() {
                // Closes the controller, which is not kept.
                self.controller_created(result, controller.0);
                return;
            }
            let frames = self.frames.borrow();
            if let Some(frames) = frames.as_ref() {
                // The visual of the capture (#1752).
                slot::<unsafe extern "system" fn(Raw, Raw) -> Hresult>(
                    composition,
                    slots::COMPOSITION_PUT_ROOT_VISUAL_TARGET,
                )(composition, frames.root_visual());
            }
            drop(frames);
            let surface = self.surface.borrow();
            if let Some(surface) = surface.as_ref() {
                slot::<unsafe extern "system" fn(Raw, Raw) -> Hresult>(
                    composition,
                    slots::COMPOSITION_PUT_ROOT_VISUAL_TARGET,
                )(composition, surface.visual.0);
                call(surface.device.0, slots::DCOMPOSITION_COMMIT);
            }
            drop(surface);
            *self.composition.borrow_mut() = Some(Com::add_ref(composition));
            self.controller_created(result, controller.0);
        }
    }

    fn controller_created(self: &Rc<Self>, result: Hresult, controller: Raw) {
        if self.is_closed.get() {
            if result >= 0 && !controller.is_null() {
                // SAFETY: the runtime passes a live controller; it is not kept.
                unsafe { call(controller, slots::CONTROLLER_CLOSE) };
            }
            return;
        }
        if result < 0 || controller.is_null() {
            self.events.initialized(Err(failure("creating the controller", result)));
            return;
        }
        // SAFETY: a live controller from the runtime; each slot is from the SDK header.
        let core = unsafe {
            let controller = Com::add_ref(controller);
            let mut core = std::ptr::null_mut();
            let got = slot::<unsafe extern "system" fn(Raw, *mut Raw) -> Hresult>(
                controller.0,
                slots::CONTROLLER_GET_CORE,
            )(controller.0, &mut core);
            if got < 0 || core.is_null() {
                self.events.initialized(Err(failure("reading the web view", got)));
                call(controller.0, slots::CONTROLLER_CLOSE);
                return;
            }
            slot::<unsafe extern "system" fn(Raw, i32) -> Hresult>(controller.0, slots::CONTROLLER_PUT_IS_VISIBLE)(
                controller.0,
                1,
            );
            *self.controller.borrow_mut() = Some(controller);
            Com(core)
        };
        let raw = core.0;
        *self.core.borrow_mut() = Some(core);
        self.fit();
        // SAFETY: `raw` is the live web view kept above.
        if let Err(error) = unsafe { self.subscribe(raw) } {
            self.events.initialized(Err(error));
            return;
        }
        if let Some(script) = &self.document_script {
            let script = wide(script);
            // SAFETY: as above; the text lives for the call, and no handler is asked for the
            // identifier of the script, which is never removed. The commands of the control wait
            // for `initialized`, so no document is made before it.
            let result = unsafe {
                slot::<unsafe extern "system" fn(Raw, *const u16, Raw) -> Hresult>(
                    raw,
                    slots::CORE_ADD_SCRIPT_ON_DOCUMENT_CREATED,
                )(raw, script.as_ptr(), std::ptr::null_mut())
            };
            if result < 0 {
                self.events.initialized(Err(failure("adding the script of the documents", result)));
                return;
            }
        }
        self.events.initialized(Ok(()));
    }

    /// # Safety
    /// `core` is a live `ICoreWebView2`.
    unsafe fn subscribe(self: &Rc<Self>, core: Raw) -> Result<(), WebViewError> {
        unsafe fn add(core: Raw, index: usize, handler: Com) -> Result<(), WebViewError> {
            let mut token = 0i64;
            let result = slot::<unsafe extern "system" fn(Raw, Raw, *mut i64) -> Hresult>(core, index)(
                core,
                handler.0,
                &mut token,
            );
            if result < 0 {
                return Err(failure("subscribing to the web view", result));
            }
            Ok(())
        }

        // The handlers hold the events only: the engine owns the state, and closing the
        // controller releases the handlers.
        let events = self.events.clone();
        add(
            core,
            slots::CORE_ADD_NAVIGATION_STARTING,
            Callback::create(IID_NAVIGATION_STARTING, move |_sender: Raw, args: Raw| {
                // SAFETY: the runtime passes live event arguments for the call.
                unsafe {
                    let navigation = WebViewNavigation {
                        id: get_u64(args, slots::STARTING_GET_ID),
                        uri: get_string(args, slots::STARTING_GET_URI),
                        is_user_initiated: get_bool(args, slots::STARTING_GET_IS_USER),
                        is_redirected: get_bool(args, slots::STARTING_GET_IS_REDIRECTED),
                    };
                    if !events.navigation_starting(&navigation) {
                        slot::<unsafe extern "system" fn(Raw, i32) -> Hresult>(args, slots::STARTING_PUT_CANCEL)(
                            args, 1,
                        );
                    }
                }
            }),
        )?;
        let events = self.events.clone();
        add(
            core,
            slots::CORE_ADD_NAVIGATION_COMPLETED,
            Callback::create(IID_NAVIGATION_COMPLETED, move |_sender: Raw, args: Raw| {
                // SAFETY: the runtime passes live event arguments for the call.
                unsafe {
                    let mut status = 0i32;
                    slot::<unsafe extern "system" fn(Raw, *mut i32) -> Hresult>(args, slots::COMPLETED_GET_STATUS)(
                        args,
                        &mut status,
                    );
                    events.navigation_completed(
                        get_u64(args, slots::COMPLETED_GET_ID),
                        get_bool(args, slots::COMPLETED_GET_IS_SUCCESS),
                        status_of(status),
                    );
                }
            }),
        )?;
        let events = self.events.clone();
        add(
            core,
            slots::CORE_ADD_SOURCE_CHANGED,
            Callback::create(IID_SOURCE_CHANGED, move |sender: Raw, _args: Raw| {
                // SAFETY: the sender is the live web view.
                let uri = unsafe { get_string(sender, slots::CORE_GET_SOURCE) };
                events.source_changed(&uri);
            }),
        )?;
        let events = self.events.clone();
        add(
            core,
            slots::CORE_ADD_HISTORY_CHANGED,
            Callback::create(IID_HISTORY_CHANGED, move |sender: Raw, _args: Raw| {
                // SAFETY: the sender is the live web view.
                let (back, forward) = unsafe {
                    (get_bool(sender, slots::CORE_GET_CAN_GO_BACK), get_bool(sender, slots::CORE_GET_CAN_GO_FORWARD))
                };
                events.history_changed(back, forward);
            }),
        )?;
        let events = self.events.clone();
        add(
            core,
            slots::CORE_ADD_TITLE_CHANGED,
            Callback::create(IID_TITLE_CHANGED, move |sender: Raw, _args: Raw| {
                // SAFETY: the sender is the live web view.
                let title = unsafe { get_string(sender, slots::CORE_GET_TITLE) };
                events.document_title_changed(&title);
            }),
        )?;
        let state = Rc::downgrade(self);
        add(
            core,
            slots::CORE_ADD_NEW_WINDOW_REQUESTED,
            Callback::create(IID_NEW_WINDOW, move |_sender: Raw, args: Raw| {
                // SAFETY: the runtime passes live event arguments for the call.
                let (uri, is_user_initiated) = unsafe {
                    let request = (
                        get_string(args, slots::NEW_WINDOW_GET_URI),
                        get_bool(args, slots::NEW_WINDOW_GET_IS_USER),
                    );
                    // WebView2 opens no window of its own: the control decides, after this call.
                    slot::<unsafe extern "system" fn(Raw, i32) -> Hresult>(args, slots::NEW_WINDOW_PUT_HANDLED)(args, 1);
                    request
                };
                let state: Weak<EngineState> = state.clone();
                Dispatcher::ui_thread().post_local(
                    move || {
                        if let Some(state) = state.upgrade().filter(|state| !state.is_closed.get()) {
                            state.events.new_window_requested(&uri, is_user_initiated);
                        }
                    },
                    DispatcherPriority::NORMAL,
                );
            }),
        )?;
        // The status text is in ICoreWebView2_12; an older runtime reports none.
        if let Some(core12) = query(core, &IID_CORE_12) {
            let events = self.events.clone();
            add(
                core12.0,
                slots::CORE12_ADD_STATUS_BAR_TEXT_CHANGED,
                Callback::create(IID_STATUS_BAR_TEXT_CHANGED, move |sender: Raw, _args: Raw| {
                    // SAFETY: the sender is the live web view, which has ICoreWebView2_12.
                    let text = unsafe {
                        query(sender, &IID_CORE_12)
                            .map(|view| get_string(view.0, slots::CORE12_GET_STATUS_BAR_TEXT))
                            .unwrap_or_default()
                    };
                    events.status_text_changed(&text);
                }),
            )?;
        }
        let events = self.events.clone();
        add(
            core,
            slots::CORE_ADD_WEB_MESSAGE,
            Callback::create(IID_WEB_MESSAGE, move |_sender: Raw, args: Raw| {
                // SAFETY: the runtime passes live event arguments for the call.
                let (source, message) =
                    unsafe { (get_string(args, slots::MESSAGE_GET_SOURCE), get_string(args, slots::MESSAGE_GET_JSON)) };
                events.web_message_received(&source, &message);
            }),
        )
    }
}

impl FrameHost for EngineState {
    fn frames(&self) -> Option<std::cell::Ref<'_, WindowsFrames>> {
        std::cell::Ref::filter_map(self.frames.borrow(), Option::as_ref).ok()
    }

    fn resize_controller(&self, viewport: WebViewViewport) {
        self.viewport.set(Some(viewport));
        self.fit();
    }

    fn set_controller_visible(&self, visible: bool) {
        let controller = self.controller.borrow().as_ref().map(|controller| controller.0);
        if let Some(controller) = controller {
            // SAFETY: slot from the SDK header. A hidden controller stops rendering.
            unsafe {
                slot::<unsafe extern "system" fn(Raw, i32) -> Hresult>(controller, slots::CONTROLLER_PUT_IS_VISIBLE)(
                    controller,
                    i32::from(visible),
                );
            }
        }
    }

    fn send_pointer(&self, event: &WebViewPointerEvent) -> bool {
        let composition = self.composition.borrow().as_ref().map(|composition| composition.0);
        let Some(composition) = composition else { return false };
        let scale = self.viewport.get().map_or(1.0, |viewport| viewport.scale);
        let Some((message, data)) = mouse_message(event) else { return false };
        let mut keys = 0i32;
        if event.is_left_button_pressed {
            keys |= 0x0001; // MK_LBUTTON
        }
        if event.is_right_button_pressed {
            keys |= 0x0002; // MK_RBUTTON
        }
        if event.modifiers.contains(ferroui_base::input::KeyModifiers::SHIFT) {
            keys |= 0x0004; // MK_SHIFT
        }
        if event.modifiers.contains(ferroui_base::input::KeyModifiers::CONTROL) {
            keys |= 0x0008; // MK_CONTROL
        }
        if event.is_middle_button_pressed {
            keys |= 0x0010; // MK_MBUTTON
        }
        let point = if message == WM_MOUSELEAVE {
            POINT { x: 0, y: 0 }
        } else {
            POINT { x: (event.position.x * scale).round() as i32, y: (event.position.y * scale).round() as i32 }
        };
        // SAFETY: slot from the SDK header; the kinds of COREWEBVIEW2_MOUSE_EVENT_KIND are the
        // window messages.
        unsafe {
            slot::<unsafe extern "system" fn(Raw, i32, i32, u32, POINT) -> Hresult>(
                composition,
                slots::COMPOSITION_SEND_MOUSE_INPUT,
            )(composition, message as i32, keys, data, point);
        }
        self.report_cursor(composition);
        true
    }

    fn focus_controller(&self, focused: bool) {
        if focused {
            self.focus();
        }
    }
}

impl EngineState {
    /// Tells the control of the cursor the page asks for, when it changed.
    fn report_cursor(&self, composition: Raw) {
        let mut cursor = std::ptr::null_mut::<c_void>();
        // SAFETY: slot from the SDK header; the cursor belongs to the runtime.
        let got = unsafe {
            slot::<unsafe extern "system" fn(Raw, *mut *mut c_void) -> Hresult>(composition, slots::COMPOSITION_GET_CURSOR)(
                composition,
                &mut cursor,
            )
        };
        if got < 0 || cursor.is_null() || self.cursor.replace(cursor as isize) == cursor as isize {
            return;
        }
        self.events.cursor_changed(standard_cursor(cursor));
    }
}

/// The window message of a pointer event, and its mouse data.
fn mouse_message(event: &WebViewPointerEvent) -> Option<(u32, u32)> {
    use ferroui_base::input::MouseButton;
    let double = event.click_count == 2;
    let message = match (event.kind, event.button) {
        (WebViewPointerEventKind::Moved | WebViewPointerEventKind::Entered, _) => WM_MOUSEMOVE,
        (WebViewPointerEventKind::Exited | WebViewPointerEventKind::CaptureLost, _) => WM_MOUSELEAVE,
        (WebViewPointerEventKind::Wheel, _) => {
            let (message, delta) = if event.wheel_delta.y != 0.0 {
                (WM_MOUSEWHEEL, event.wheel_delta.y)
            } else {
                (WM_MOUSEHWHEEL, -event.wheel_delta.x)
            };
            // A line of FerroUI is a notch of the wheel (WHEEL_DELTA).
            return Some((message, ((delta * 120.0).round() as i32) as u32));
        }
        (WebViewPointerEventKind::Pressed, Some(MouseButton::Right)) => {
            if double { WM_RBUTTONDBLCLK } else { WM_RBUTTONDOWN }
        }
        (WebViewPointerEventKind::Pressed, Some(MouseButton::Middle)) => {
            if double { WM_MBUTTONDBLCLK } else { WM_MBUTTONDOWN }
        }
        (WebViewPointerEventKind::Pressed, Some(MouseButton::XButton1)) => {
            return Some((if double { WM_XBUTTONDBLCLK } else { WM_XBUTTONDOWN }, 1));
        }
        (WebViewPointerEventKind::Pressed, Some(MouseButton::XButton2)) => {
            return Some((if double { WM_XBUTTONDBLCLK } else { WM_XBUTTONDOWN }, 2));
        }
        (WebViewPointerEventKind::Pressed, _) => {
            if double { WM_LBUTTONDBLCLK } else { WM_LBUTTONDOWN }
        }
        (WebViewPointerEventKind::Released, Some(MouseButton::Right)) => WM_RBUTTONUP,
        (WebViewPointerEventKind::Released, Some(MouseButton::Middle)) => WM_MBUTTONUP,
        (WebViewPointerEventKind::Released, Some(MouseButton::XButton1)) => return Some((WM_XBUTTONUP, 1)),
        (WebViewPointerEventKind::Released, Some(MouseButton::XButton2)) => return Some((WM_XBUTTONUP, 2)),
        (WebViewPointerEventKind::Released, _) => WM_LBUTTONUP,
    };
    Some((message, 0))
}

/// The cursor of FerroUI for a cursor of the system the page asks for.
fn standard_cursor(cursor: *mut c_void) -> ferroui_base::input::StandardCursorType {
    use ferroui_base::input::StandardCursorType as Cursor;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        LoadCursorW, IDC_APPSTARTING, IDC_ARROW, IDC_CROSS, IDC_HAND, IDC_HELP, IDC_IBEAM, IDC_NO, IDC_SIZEALL,
        IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, IDC_UPARROW, IDC_WAIT,
    };
    let known = [
        (IDC_ARROW, Cursor::Arrow),
        (IDC_IBEAM, Cursor::Ibeam),
        (IDC_HAND, Cursor::Hand),
        (IDC_WAIT, Cursor::Wait),
        (IDC_APPSTARTING, Cursor::AppStarting),
        (IDC_CROSS, Cursor::Cross),
        (IDC_HELP, Cursor::Help),
        (IDC_NO, Cursor::No),
        (IDC_SIZEALL, Cursor::SizeAll),
        (IDC_SIZEWE, Cursor::SizeWestEast),
        (IDC_SIZENS, Cursor::SizeNorthSouth),
        (IDC_SIZENWSE, Cursor::TopLeftCorner),
        (IDC_SIZENESW, Cursor::TopRightCorner),
        (IDC_UPARROW, Cursor::UpArrow),
    ];
    known
        .into_iter()
        // SAFETY: shared cursors of the system; they are not destroyed.
        .find(|(id, _)| unsafe { LoadCursorW(std::ptr::null_mut(), *id) } == cursor)
        .map_or(Cursor::Arrow, |(_, standard)| standard)
}

const HOST_CLASS: &str = "FerroUIWebViewHost";

unsafe extern "system" fn host_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let is_mouse = (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&message) || message == WM_MOUSELEAVE;
    if is_mouse || message == WM_SETCURSOR {
        let state = GetWindowLongPtrW(window, GWLP_USERDATA) as *const EngineState;
        if !state.is_null() {
            // SAFETY: as below.
            if is_mouse && (*state).forward_mouse(window, message, wparam, lparam) {
                return 0;
            }
            if message == WM_SETCURSOR && (lparam & 0xffff) as u32 == HTCLIENT && (*state).set_cursor() {
                return 1;
            }
        }
    }
    if message == WM_SIZE || message == WM_SETFOCUS {
        let state = GetWindowLongPtrW(window, GWLP_USERDATA) as *const EngineState;
        if !state.is_null() {
            // SAFETY: the engine clears this pointer before its state can go away.
            if message == WM_SIZE {
                (*state).fit();
            } else {
                (*state).focus();
            }
            return 0;
        }
    }
    DefWindowProcW(window, message, wparam, lparam)
}

fn create_host(parent: HWND) -> Result<HWND, WebViewError> {
    static REGISTER: Once = Once::new();
    let class = wide(HOST_CLASS);
    // SAFETY: the class name outlives the calls and the parent is a window of the host.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        REGISTER.call_once(|| {
            let mut description: WNDCLASSEXW = std::mem::zeroed();
            description.cbSize = size_of::<WNDCLASSEXW>() as u32;
            description.lpfnWndProc = Some(host_proc);
            description.hInstance = instance;
            description.lpszClassName = class.as_ptr();
            RegisterClassExW(&description);
        });
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
            0,
            0,
            1,
            1,
            parent,
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if window.is_null() {
            return Err(WebViewError::Engine("the host window could not be created".to_owned()));
        }
        Ok(window)
    }
}

/// The folder of the browser profile: the one of the options, else one in the local application
/// data (next to the program it may not be writable). A proxy is an argument of the browser
/// process, which all environments of one folder share, so a web view with a proxy has a folder
/// of its own for that proxy.
fn user_data_folder(options: &CoreWebView2EnvironmentOptions) -> Option<Vec<u16>> {
    let folder = match &options.user_data_folder {
        Some(folder) => folder.clone(),
        None => {
            let base = std::env::var_os("LOCALAPPDATA")?;
            let program = std::env::current_exe().ok()?;
            let name = program.file_stem()?;
            let leaf = match &options.proxy {
                Some(proxy) => format!(
                    "WebView2-proxy-{:016x}",
                    super::stable_hash(&format!("{}|{}", proxy.server, proxy.bypass_list.join(";")))
                ),
                None => "WebView2".to_owned(),
            };
            std::path::Path::new(&base).join(name).join(leaf)
        }
    };
    Some(folder.as_os_str().encode_wide().chain(Some(0)).collect())
}

type CreateEnvironment = unsafe extern "system" fn(*const u16, *const u16, Raw, Raw) -> Hresult;

fn load_create_environment() -> Result<CreateEnvironment, WebViewError> {
    let library = wide("WebView2Loader.dll");
    // SAFETY: the name is a terminated string; the library stays loaded for the process.
    unsafe {
        let module = LoadLibraryW(library.as_ptr());
        if module.is_null() {
            return Err(WebViewError::Unavailable("WebView2Loader.dll was not found".to_owned()));
        }
        let function = GetProcAddress(module, c"CreateCoreWebView2EnvironmentWithOptions".as_ptr().cast());
        match function {
            // SAFETY: this export has the signature of the SDK header.
            Some(function) => Ok(std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateEnvironment>(
                function,
            )),
            None => Err(WebViewError::Unavailable("WebView2Loader.dll has no environment function".to_owned())),
        }
    }
}

struct HostHandle {
    window: Cell<HWND>,
}

impl IPlatformHandle for HostHandle {
    fn handle(&self) -> isize {
        self.window.get() as isize
    }

    fn handle_descriptor(&self) -> Option<&str> {
        Some("HWND")
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_native_control_host_destroyable_control_handle(
        &self,
    ) -> Option<&dyn INativeControlHostDestroyableControlHandle> {
        Some(self)
    }
}

impl INativeControlHostDestroyableControlHandle for HostHandle {
    fn destroy(&self) {
        let window = self.window.replace(std::ptr::null_mut());
        // SAFETY: `IsWindow` accepts any value; the window is destroyed on its own thread.
        unsafe {
            if !window.is_null() && IsWindow(window) != 0 {
                DestroyWindow(window);
            }
        }
    }
}

struct WindowsEngine {
    state: Rc<EngineState>,
    control: Rc<HostHandle>,
}

impl WindowsEngine {
    /// Runs a call on the web view, once it exists. Commands wait in the control until the
    /// engine reported that it is ready, so a missing web view means it is closed.
    fn with_core(&self, action: impl FnOnce(Raw)) {
        if let Some(core) = self.state.core() {
            action(core);
        }
    }
}

impl IWebViewEngine for WindowsEngine {
    fn native_control(&self) -> Rc<dyn IPlatformHandle> {
        self.control.clone()
    }

    fn close(&self) {
        if self.state.is_closed.replace(true) {
            return;
        }
        // SAFETY: the window is alive until `destroy` below; the pointer is cleared first so
        // that no message reaches the state after this.
        unsafe { SetWindowLongPtrW(self.state.host, GWLP_USERDATA, 0) };
        self.state.core.borrow_mut().take();
        self.state.composition.borrow_mut().take();
        self.state.frames.borrow_mut().take();
        let controller = self.state.controller.borrow_mut().take();
        if let Some(controller) = controller {
            // SAFETY: slot from the SDK header; the controller is closed once.
            unsafe { call(controller.0, slots::CONTROLLER_CLOSE) };
        }
        self.control.destroy();
        self.state.surface.borrow_mut().take();
    }

    fn navigate(&self, uri: &str) {
        self.with_core(|core| {
            // SAFETY: slot from the SDK header.
            if unsafe { call_with_text(core, slots::CORE_NAVIGATE, uri) } < 0 {
                self.state.events.navigation_completed(0, false, CoreWebView2WebErrorStatus::Unknown);
            }
        });
    }

    fn navigate_to_string(&self, html: &str) {
        self.with_core(|core| {
            // SAFETY: slot from the SDK header.
            if unsafe { call_with_text(core, slots::CORE_NAVIGATE_TO_STRING, html) } < 0 {
                self.state.events.navigation_completed(0, false, CoreWebView2WebErrorStatus::Unknown);
            }
        });
    }

    fn reload(&self) {
        // SAFETY: slot from the SDK header.
        self.with_core(|core| unsafe {
            call(core, slots::CORE_RELOAD);
        });
    }

    fn stop(&self) {
        // SAFETY: slot from the SDK header.
        self.with_core(|core| unsafe {
            call(core, slots::CORE_STOP);
        });
    }

    fn go_back(&self) {
        // SAFETY: slot from the SDK header.
        self.with_core(|core| unsafe {
            call(core, slots::CORE_GO_BACK);
        });
    }

    fn go_forward(&self) {
        // SAFETY: slot from the SDK header.
        self.with_core(|core| unsafe {
            call(core, slots::CORE_GO_FORWARD);
        });
    }

    fn execute_script(&self, script: &str, completion: ScriptCompletion) {
        let Some(core) = self.state.core() else {
            completion(Err(WebViewError::Closed));
            return;
        };
        let completion = Rc::new(RefCell::new(Some(completion)));
        let answer = completion.clone();
        let handler = Callback::create(IID_SCRIPT_COMPLETED, move |result: Hresult, text: *const u16| {
            let Some(completion) = answer.borrow_mut().take() else { return };
            if result < 0 {
                completion(Err(failure("running the script", result)));
                return;
            }
            // SAFETY: the runtime passes a terminated string for the call.
            let text = unsafe { borrowed_string(text) };
            // The value of the result script is a string, which WebView2 returns as JSON.
            completion(match json::parse_string(&text) {
                Some(value) => bridge::parse_result(&value),
                None => Err(WebViewError::Engine("the script gave no result".to_owned())),
            });
        });
        let source = wide(&bridge::result_script(script));
        // SAFETY: slot from the SDK header; the runtime holds the handler while it needs it.
        let result = unsafe {
            slot::<unsafe extern "system" fn(Raw, *const u16, Raw) -> Hresult>(core, slots::CORE_EXECUTE_SCRIPT)(
                core,
                source.as_ptr(),
                handler.0,
            )
        };
        if result < 0 {
            if let Some(completion) = completion.borrow_mut().take() {
                completion(Err(failure("running the script", result)));
            }
        }
    }

    fn post_web_message_as_json(&self, json: &str) {
        // SAFETY: slot from the SDK header.
        self.with_core(|core| unsafe {
            call_with_text(core, slots::CORE_POST_JSON, json);
        });
    }

    fn capabilities(&self) -> WebViewCapabilities {
        let mut capabilities = factory_capabilities();
        if self.state.frames.borrow().is_some() {
            // The frame path: the page in FerroUI's scene (#1752).
        } else if self.state.surface.borrow().is_some() {
            capabilities.airspace_modes = vec![WebViewAirspaceMode::Embedded, WebViewAirspaceMode::GpuSurface];
        } else {
            capabilities.airspace_modes = vec![WebViewAirspaceMode::Embedded];
        }
        capabilities
    }

    fn frame_producer(&self) -> Option<Rc<dyn IWebViewFrameProducer>> {
        let frames = self.state.frames.borrow();
        let frames = frames.as_ref()?;
        Some(Rc::new(WindowsFrameProducer {
            host: Rc::downgrade(&self.state),
            mailbox: frames.mailbox(),
            importer: frames.importer(),
        }))
    }

    fn capture_preview(&self, completion: SnapshotCompletion) {
        let Some(core) = self.state.core() else {
            completion(Err(WebViewError::Closed));
            return;
        };
        let mut stream = std::ptr::null_mut();
        // SAFETY: a stream on memory of its own, freed with the stream.
        let result = unsafe { CreateStreamOnHGlobal(std::ptr::null_mut(), 1, &mut stream) };
        if result < 0 || stream.is_null() {
            completion(Err(failure("making the stream of the snapshot", result)));
            return;
        }
        let stream = Com(stream);
        let raw_stream = stream.0;
        let completion = Rc::new(RefCell::new(Some(completion)));
        let answer = completion.clone();
        let handler = Callback1::create(IID_CAPTURE_PREVIEW_COMPLETED, move |result: Hresult| {
            let Some(completion) = answer.borrow_mut().take() else { return };
            if result < 0 {
                completion(Err(failure("taking the snapshot", result)));
                return;
            }
            // SAFETY: the handler owns the stream the runtime wrote the image into.
            completion(unsafe { read_stream(stream.0) });
        });
        // SAFETY: slot from the SDK header; the runtime holds the handler and the stream while it
        // needs them.
        let result = unsafe {
            slot::<unsafe extern "system" fn(Raw, i32, Raw, Raw) -> Hresult>(core, slots::CORE_CAPTURE_PREVIEW)(
                core,
                CAPTURE_PNG,
                raw_stream,
                handler.0,
            )
        };
        if result < 0 {
            if let Some(completion) = completion.borrow_mut().take() {
                completion(Err(failure("taking the snapshot", result)));
            }
        }
    }
}

/// What every WebView2 engine can do. The frame modes need a runtime with composition
/// controllers and the capture of visuals (Windows 10 1903 and later); without the capture
/// `GpuSurface` is a DirectComposition visual of the host window, and without composition
/// controllers every mode falls back to `Embedded`.
fn factory_capabilities() -> WebViewCapabilities {
    WebViewCapabilities {
        airspace_modes: vec![
            WebViewAirspaceMode::Embedded,
            WebViewAirspaceMode::GpuSurface,
            WebViewAirspaceMode::Offscreen,
        ],
        snapshot: true,
        status_text: true,
        proxy: true,
        new_window_requests: true,
    }
}

impl Drop for WindowsEngine {
    fn drop(&mut self) {
        self.close();
    }
}

/// Creates WebView2 engines.
pub(super) struct WindowsEngineFactory;

impl IWebViewEngineFactory for WindowsEngineFactory {
    fn create(
        &self,
        parent: Rc<dyn IPlatformHandle>,
        events: Rc<dyn IWebViewEngineEvents>,
    ) -> Result<Rc<dyn IWebViewEngine>, WebViewError> {
        self.create_with_options(parent, events, &CoreWebView2EnvironmentOptions::default())
    }

    fn capabilities(&self) -> WebViewCapabilities {
        factory_capabilities()
    }

    fn create_with_options(
        &self,
        parent: Rc<dyn IPlatformHandle>,
        events: Rc<dyn IWebViewEngineEvents>,
        options: &CoreWebView2EnvironmentOptions,
    ) -> Result<Rc<dyn IWebViewEngine>, WebViewError> {
        if parent.handle_descriptor() != Some("HWND") {
            return Err(WebViewError::Unavailable("WebView2 needs a window handle".to_owned()));
        }
        let create_environment = load_create_environment()?;
        let host = create_host(parent.handle() as HWND)?;
        // The frame modes capture the page into FerroUI's scene; where the system cannot,
        // `GpuSurface` keeps the DirectComposition visual of the host window.
        let frames = (options.airspace_mode != WebViewAirspaceMode::Embedded)
            .then(WindowsFrames::create)
            .flatten();
        let surface = (frames.is_none() && options.airspace_mode == WebViewAirspaceMode::GpuSurface)
            .then(|| create_surface(host))
            .flatten();
        let state = Rc::new(EngineState {
            events,
            host,
            controller: RefCell::new(None),
            core: RefCell::new(None),
            is_closed: Cell::new(false),
            surface: RefCell::new(surface),
            composition: RefCell::new(None),
            is_tracking_mouse: Cell::new(false),
            frames: RefCell::new(frames),
            viewport: Cell::new(None),
            cursor: Cell::new(0),
            document_script: options.document_script.clone(),
        });
        let control = Rc::new(HostHandle { window: Cell::new(host) });
        // SAFETY: the engine clears the pointer in `close`, before the state can go away.
        unsafe { SetWindowLongPtrW(host, GWLP_USERDATA, Rc::as_ptr(&state) as isize) };

        let starting = state.clone();
        let environment_created = Callback::create(IID_ENVIRONMENT_COMPLETED, move |result: Hresult, environment: Raw| {
            if starting.is_closed.get() {
                return;
            }
            if result < 0 || environment.is_null() {
                starting.events.initialized(Err(WebViewError::Unavailable(format!(
                    "the WebView2 runtime could not be started (0x{:08x})",
                    result as u32
                ))));
                return;
            }
            let result = starting.create_controller(environment);
            if result < 0 {
                starting.events.initialized(Err(failure("creating the controller", result)));
            }
        });
        let folder = user_data_folder(options);
        let folder_pointer = folder.as_ref().map_or(std::ptr::null(), |folder| folder.as_ptr());
        let environment_options =
            options.proxy.as_ref().and_then(super::chromium_proxy_arguments).map(EnvironmentOptions::create);
        let options_pointer = environment_options.as_ref().map_or(std::ptr::null_mut(), |options| options.0);
        // SAFETY: the export of the loader; the strings live for the call, the options and the
        // handler are referenced by the runtime while it needs them.
        let result = unsafe { create_environment(std::ptr::null(), folder_pointer, options_pointer, environment_created.0) };
        if result < 0 {
            control.destroy();
            return Err(WebViewError::Unavailable(format!(
                "the WebView2 runtime is not available (0x{:08x})",
                result as u32
            )));
        }
        Ok(Rc::new(WindowsEngine { state, control }))
    }
}
