//! WKWebView on macOS and iOS. WebKit is loaded when the first web view is created, so an
//! application that links this crate and shows no web view does not pay for it at start-up.
//!
//! Beyond the commands every engine has: snapshots (`takeSnapshotWithConfiguration`), the
//! address of the link under the pointer as the status text (a script, WebKit reports none),
//! requests for new windows (`WKUIDelegate`), a proxy and a profile of the web view's own (a
//! `WKWebsiteDataStore` per identifier with its `proxyConfigurations`, macOS 14 and iOS 17), and
//! sign-in sessions of the system (`ASWebAuthenticationSession`).

use super::{bridge, SystemAuthenticationCompletion, SystemAuthenticationOutcome};
use crate::engine::{
    CoreWebView2EnvironmentOptions, CoreWebView2WebErrorStatus, IWebViewEngine,
    IWebViewEngineEvents, IWebViewEngineFactory, ScriptCompletion, SnapshotCompletion,
    WebViewCapabilities, WebViewError, WebViewNavigation, WebViewProxy,
};
use block2::{DynBlock, RcBlock};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_controls::platform::{INativeControlHostDestroyableControlHandle, IPlatformHandle};
use objc2::encode::{Encode, Encoding, RefEncode};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::rc::Rc;

const MESSAGE_HANDLER: &str = "ferrouiWebView";
const STATUS_HANDLER: &str = "ferrouiStatus";
const AUTHENTICATION_SERVICES_PATH: &CStr =
    c"/System/Library/Frameworks/AuthenticationServices.framework/AuthenticationServices";
const NETWORK_PATH: &CStr = c"/System/Library/Frameworks/Network.framework/Network";
/// `ASWebAuthenticationSessionErrorCodeCanceledLogin`.
const AUTHENTICATION_CANCELED: isize = 1;
#[cfg(not(target_os = "ios"))]
const BITMAP_PNG: usize = 4;
const OBSERVED_KEYS: [&str; 4] = ["URL", "title", "canGoBack", "canGoForward"];
const WEBKIT_PATH: &CStr = c"/System/Library/Frameworks/WebKit.framework/WebKit";

#[cfg(target_os = "ios")]
const VIEW_DESCRIPTOR: &str = "UIView";
#[cfg(not(target_os = "ios"))]
const VIEW_DESCRIPTOR: &str = "NSView";

const UTF8: usize = 4;
const POLICY_CANCEL: isize = 0;
const POLICY_ALLOW: isize = 1;
const NAVIGATION_LINK: isize = 0;
const NAVIGATION_FORM: isize = 1;
const USER_SCRIPT_AT_START: isize = 0;
const KVO_NEW: usize = 1;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

// SAFETY: the layouts of Core Graphics on the 64-bit platforms, with `CGFloat` a `double`.
unsafe impl Encode for CGPoint {
    const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
}
// SAFETY: as above.
unsafe impl Encode for CGSize {
    const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
}
// SAFETY: as above.
unsafe impl Encode for CGRect {
    const ENCODING: Encoding = Encoding::Struct("CGRect", &[CGPoint::ENCODING, CGSize::ENCODING]);
}
// SAFETY: a pointer to the structure above.
unsafe impl RefEncode for CGRect {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}

fn class(name: &CStr) -> Result<&'static AnyClass, WebViewError> {
    AnyClass::get(name).ok_or_else(|| {
        WebViewError::Unavailable(format!("{} is not available", name.to_string_lossy()))
    })
}

fn ns_string(text: &str) -> Retained<AnyObject> {
    let class =
        AnyClass::get(c"NSString").expect("Foundation is loaded with the Objective-C runtime");
    // SAFETY: the bytes are valid UTF-8 of the given length and are copied by the initializer.
    unsafe {
        let allocated: objc2::rc::Allocated<AnyObject> = msg_send![class, alloc];
        msg_send![allocated, initWithBytes: text.as_ptr().cast::<c_void>(), length: text.len(), encoding: UTF8]
    }
}

/// # Safety
/// `value` is null or an `NSString`.
unsafe fn string_of(value: *mut AnyObject) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let text: *const c_char = msg_send![value, UTF8String];
    (!text.is_null()).then(|| CStr::from_ptr(text).to_string_lossy().into_owned())
}

/// # Safety
/// `url` is null or an `NSURL`.
unsafe fn absolute_string(url: *mut AnyObject) -> Option<String> {
    if url.is_null() {
        return None;
    }
    let text: *mut AnyObject = msg_send![url, absoluteString];
    string_of(text)
}

/// The bytes of an `NSData`.
///
/// # Safety
/// `data` is null or an `NSData`.
unsafe fn bytes_of(data: *mut AnyObject) -> Option<Vec<u8>> {
    if data.is_null() {
        return None;
    }
    let length: usize = msg_send![data, length];
    let bytes: *const c_void = msg_send![data, bytes];
    if bytes.is_null() {
        return (length == 0).then(Vec::new);
    }
    Some(std::slice::from_raw_parts(bytes.cast::<u8>(), length).to_vec())
}

/// The PNG image of a snapshot (an `NSImage`).
///
/// # Safety
/// `image` is an `NSImage`.
#[cfg(not(target_os = "ios"))]
unsafe fn png_of(image: *mut AnyObject) -> Option<Vec<u8>> {
    let tiff: *mut AnyObject = msg_send![image, TIFFRepresentation];
    if tiff.is_null() {
        return None;
    }
    let representation: *mut AnyObject =
        msg_send![AnyClass::get(c"NSBitmapImageRep")?, imageRepWithData: tiff];
    if representation.is_null() {
        return None;
    }
    let properties: *mut AnyObject = msg_send![AnyClass::get(c"NSDictionary")?, dictionary];
    let png: *mut AnyObject =
        msg_send![representation, representationUsingType: BITMAP_PNG, properties: properties];
    bytes_of(png)
}

/// The PNG image of a snapshot (a `UIImage`).
///
/// # Safety
/// `image` is a `UIImage`.
#[cfg(target_os = "ios")]
unsafe fn png_of(image: *mut AnyObject) -> Option<Vec<u8>> {
    type Representation = unsafe extern "C" fn(*mut AnyObject) -> *mut AnyObject;
    let function = libc::dlsym(libc::RTLD_DEFAULT, c"UIImagePNGRepresentation".as_ptr());
    if function.is_null() {
        return None;
    }
    let representation = std::mem::transmute::<*mut c_void, Representation>(function);
    bytes_of(representation(image))
}

/// The key window of the application, where a sign-in session is shown.
///
/// # Safety
/// On the main thread.
unsafe fn key_window() -> *mut AnyObject {
    #[cfg(target_os = "ios")]
    let application_class = AnyClass::get(c"UIApplication");
    #[cfg(not(target_os = "ios"))]
    let application_class = AnyClass::get(c"NSApplication");
    let Some(application_class) = application_class else {
        return std::ptr::null_mut();
    };
    let application: *mut AnyObject = msg_send![application_class, sharedApplication];
    if application.is_null() {
        return std::ptr::null_mut();
    }
    let window: *mut AnyObject = msg_send![application, keyWindow];
    if !window.is_null() {
        return window;
    }
    let windows: *mut AnyObject = msg_send![application, windows];
    if windows.is_null() {
        return std::ptr::null_mut();
    }
    msg_send![windows, firstObject]
}

fn status_of(code: isize) -> CoreWebView2WebErrorStatus {
    use CoreWebView2WebErrorStatus as Status;
    match code {
        -999 => Status::OperationCanceled,
        -1001 => Status::Timeout,
        -1003 => Status::HostNameNotResolved,
        -1004 => Status::ServerUnreachable,
        -1005 => Status::ConnectionAborted,
        -1007 => Status::RedirectFailed,
        -1009 => Status::Disconnected,
        -1206..=-1200 => Status::CertificateInvalid,
        _ => Status::Unknown,
    }
}

struct ObserverState {
    events: Rc<dyn IWebViewEngineEvents>,
    is_closed: Rc<Cell<bool>>,
    next_navigation: Cell<u64>,
    navigation: Cell<u64>,
    /// The main frame has a load that did not commit yet: a further decision is its redirect.
    is_provisional: Cell<bool>,
}

impl ObserverState {
    fn finish(&self, is_success: bool, status: CoreWebView2WebErrorStatus) {
        self.is_provisional.set(false);
        self.events
            .navigation_completed(self.navigation.get(), is_success, status);
    }

    /// # Safety
    /// `error` is null or an `NSError`.
    unsafe fn fail(&self, error: *mut AnyObject) {
        let code: isize = if error.is_null() {
            0
        } else {
            msg_send![error, code]
        };
        self.finish(false, status_of(code));
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FerroUIWebViewDelegate"]
    #[ivars = ObserverState]
    struct EngineObserver;

    impl EngineObserver {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_policy(&self, _web_view: *mut AnyObject, action: *mut AnyObject, handler: &DynBlock<dyn Fn(isize)>) {
            // SAFETY: WebKit passes a live WKNavigationAction.
            let allow = unsafe { self.decide(action) };
            handler.call((if allow { POLICY_ALLOW } else { POLICY_CANCEL },));
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn did_start(&self, _web_view: *mut AnyObject, _navigation: *mut AnyObject) {
            self.ivars().is_provisional.set(true);
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn did_commit(&self, _web_view: *mut AnyObject, _navigation: *mut AnyObject) {
            self.ivars().is_provisional.set(false);
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish(&self, _web_view: *mut AnyObject, _navigation: *mut AnyObject) {
            self.ivars().finish(true, CoreWebView2WebErrorStatus::Unknown);
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail(&self, _web_view: *mut AnyObject, _navigation: *mut AnyObject, error: *mut AnyObject) {
            // SAFETY: WebKit passes an NSError.
            unsafe { self.ivars().fail(error) };
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_provisional(&self, _web_view: *mut AnyObject, _navigation: *mut AnyObject, error: *mut AnyObject) {
            // SAFETY: WebKit passes an NSError.
            unsafe { self.ivars().fail(error) };
        }

        #[unsafe(method(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create_web_view(
            &self,
            _web_view: *mut AnyObject,
            _configuration: *mut AnyObject,
            action: *mut AnyObject,
            _features: *mut AnyObject,
        ) -> *mut AnyObject {
            // SAFETY: WebKit passes a live WKNavigationAction.
            let (uri, is_user_initiated) = unsafe {
                let request: *mut AnyObject = msg_send![action, request];
                let url: *mut AnyObject = msg_send![request, URL];
                let kind: isize = msg_send![action, navigationType];
                (
                    absolute_string(url).unwrap_or_default(),
                    kind == NAVIGATION_LINK || kind == NAVIGATION_FORM,
                )
            };
            // No window of WebKit's own: the control decides, after this call.
            let events = self.ivars().events.clone();
            let is_closed = self.ivars().is_closed.clone();
            Dispatcher::ui_thread().post_local(
                move || {
                    if !is_closed.get() {
                        events.new_window_requested(&uri, is_user_initiated);
                    }
                },
                DispatcherPriority::NORMAL,
            );
            std::ptr::null_mut()
        }

        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive_message(&self, _controller: *mut AnyObject, message: *mut AnyObject) {
            // SAFETY: WebKit passes a live WKScriptMessage; the bridge posts strings only, and
            // `isKindOfClass:` rejects a page calling the handler directly with something else.
            unsafe {
                let body: *mut AnyObject = msg_send![message, body];
                let Some(string_class) = AnyClass::get(c"NSString") else { return };
                if body.is_null() || !msg_send![body, isKindOfClass: string_class] {
                    return;
                }
                let Some(json) = string_of(body) else { return };
                let name: *mut AnyObject = msg_send![message, name];
                if string_of(name).as_deref() == Some(STATUS_HANDLER) {
                    self.ivars().events.status_text_changed(&json);
                    return;
                }
                let frame: *mut AnyObject = msg_send![message, frameInfo];
                let request: *mut AnyObject = msg_send![frame, request];
                let url: *mut AnyObject = msg_send![request, URL];
                let source = absolute_string(url).unwrap_or_default();
                self.ivars().events.web_message_received(&source, &json);
            }
        }

        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe_value(
            &self,
            key_path: *mut AnyObject,
            object: *mut AnyObject,
            _change: *mut AnyObject,
            _context: *mut c_void,
        ) {
            // SAFETY: the observer observes the keys of its WKWebView only.
            unsafe { self.observed(key_path, object) };
        }
    }
);

impl EngineObserver {
    fn new(
        mtm: MainThreadMarker,
        events: Rc<dyn IWebViewEngineEvents>,
        is_closed: Rc<Cell<bool>>,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ObserverState {
            events,
            is_closed,
            next_navigation: Cell::new(1),
            navigation: Cell::new(0),
            is_provisional: Cell::new(false),
        });
        // SAFETY: `NSObject` is initialized with `init`.
        unsafe { msg_send![super(this), init] }
    }

    /// # Safety
    /// `action` is a live WKNavigationAction.
    unsafe fn decide(&self, action: *mut AnyObject) -> bool {
        let frame: *mut AnyObject = msg_send![action, targetFrame];
        // A request for a new window has no frame: it is allowed here and reported by
        // `webView:createWebViewWithConfiguration:...`, which opens nothing.
        if frame.is_null() {
            return true;
        }
        let is_main: bool = msg_send![frame, isMainFrame];
        if !is_main {
            return true;
        }
        let request: *mut AnyObject = msg_send![action, request];
        let url: *mut AnyObject = msg_send![request, URL];
        let uri = absolute_string(url).unwrap_or_default();
        let kind: isize = msg_send![action, navigationType];
        let state = self.ivars();
        let is_redirected = state.is_provisional.get();
        if !is_redirected {
            let id = state.next_navigation.get();
            state.next_navigation.set(id + 1);
            state.navigation.set(id);
        }
        state.events.navigation_starting(&WebViewNavigation {
            id: state.navigation.get(),
            uri,
            is_user_initiated: kind == NAVIGATION_LINK || kind == NAVIGATION_FORM,
            is_redirected,
        })
    }

    /// # Safety
    /// `key_path` is an `NSString` and `web_view` the observed WKWebView.
    unsafe fn observed(&self, key_path: *mut AnyObject, web_view: *mut AnyObject) {
        let events = &self.ivars().events;
        match string_of(key_path).as_deref() {
            Some("URL") => {
                let url: *mut AnyObject = msg_send![web_view, URL];
                if let Some(uri) = absolute_string(url) {
                    events.source_changed(&uri);
                }
            }
            Some("title") => {
                let title: *mut AnyObject = msg_send![web_view, title];
                events.document_title_changed(&string_of(title).unwrap_or_default());
            }
            Some("canGoBack" | "canGoForward") => {
                let can_go_back: bool = msg_send![web_view, canGoBack];
                let can_go_forward: bool = msg_send![web_view, canGoForward];
                events.history_changed(can_go_back, can_go_forward);
            }
            _ => {}
        }
    }
}

/// The view handed to the native control host.
struct ViewHandle {
    view: Retained<AnyObject>,
}

impl IPlatformHandle for ViewHandle {
    fn handle(&self) -> isize {
        Retained::as_ptr(&self.view) as isize
    }

    fn handle_descriptor(&self) -> Option<&str> {
        Some(VIEW_DESCRIPTOR)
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

impl INativeControlHostDestroyableControlHandle for ViewHandle {
    fn destroy(&self) {
        // SAFETY: a view can be removed from its parent at any time, also when it has none.
        unsafe {
            let _: () = msg_send![&*self.view, removeFromSuperview];
        }
    }
}

struct AppleEngine {
    web_view: Retained<AnyObject>,
    controller: Retained<AnyObject>,
    observer: Retained<EngineObserver>,
    is_closed: Rc<Cell<bool>>,
    has_own_proxy: bool,
}

impl AppleEngine {
    fn evaluate(&self, script: &str, completion: Option<ScriptCompletion>) {
        let source = ns_string(script);
        match completion {
            Some(completion) => {
                let completion = RefCell::new(Some(completion));
                let block = RcBlock::new(move |result: *mut AnyObject, error: *mut AnyObject| {
                    let Some(completion) = completion.borrow_mut().take() else {
                        return;
                    };
                    // SAFETY: WebKit passes the value of the script, a string from the result
                    // script, or an NSError.
                    let outcome = unsafe {
                        if error.is_null() {
                            bridge::parse_result(&string_of(result).unwrap_or_default())
                        } else {
                            let text: *mut AnyObject = msg_send![error, localizedDescription];
                            Err(WebViewError::Engine(string_of(text).unwrap_or_default()))
                        }
                    };
                    completion(outcome);
                });
                // SAFETY: WebKit copies the block and calls it on the main thread.
                unsafe {
                    let _: () = msg_send![&*self.web_view, evaluateJavaScript: &*source, completionHandler: &*block];
                }
            }
            None => {
                let none: Option<&DynBlock<dyn Fn(*mut AnyObject, *mut AnyObject)>> = None;
                // SAFETY: the completion handler of this method is nullable.
                unsafe {
                    let _: () = msg_send![&*self.web_view, evaluateJavaScript: &*source, completionHandler: none];
                }
            }
        }
    }
}

impl IWebViewEngine for AppleEngine {
    fn native_control(&self) -> Rc<dyn IPlatformHandle> {
        Rc::new(ViewHandle {
            view: self.web_view.clone(),
        })
    }

    fn close(&self) {
        if self.is_closed.replace(true) {
            return;
        }
        // SAFETY: each observer and handler was added once, in `create`; the observer outlives
        // these calls.
        unsafe {
            for key in OBSERVED_KEYS {
                let key = ns_string(key);
                let _: () =
                    msg_send![&*self.web_view, removeObserver: &*self.observer, forKeyPath: &*key];
            }
            for handler in [MESSAGE_HANDLER, STATUS_HANDLER] {
                let name = ns_string(handler);
                let _: () = msg_send![&*self.controller, removeScriptMessageHandlerForName: &*name];
            }
            let no_observer: Option<&AnyObject> = None;
            let _: () = msg_send![&*self.web_view, setNavigationDelegate: no_observer];
            let _: () = msg_send![&*self.web_view, setUIDelegate: no_observer];
            let _: () = msg_send![&*self.web_view, stopLoading];
            let _: () = msg_send![&*self.web_view, removeFromSuperview];
        }
    }

    fn navigate(&self, uri: &str) {
        let text = ns_string(uri);
        // SAFETY: the classes are loaded by `create` and the arguments are live objects.
        unsafe {
            let Some(url_class) = AnyClass::get(c"NSURL") else {
                return;
            };
            let url: Option<Retained<AnyObject>> = msg_send![url_class, URLWithString: &*text];
            let Some(url) = url else {
                self.observer.ivars().events.navigation_completed(
                    0,
                    false,
                    CoreWebView2WebErrorStatus::Unknown,
                );
                return;
            };
            let Some(request_class) = AnyClass::get(c"NSURLRequest") else {
                return;
            };
            let request: Retained<AnyObject> = msg_send![request_class, requestWithURL: &*url];
            self.observer.ivars().is_provisional.set(false);
            let _: Option<Retained<AnyObject>> = msg_send![&*self.web_view, loadRequest: &*request];
        }
    }

    fn navigate_to_string(&self, html: &str) {
        let text = ns_string(html);
        let base: Option<&AnyObject> = None;
        self.observer.ivars().is_provisional.set(false);
        // SAFETY: the base address of this method is nullable.
        unsafe {
            let _: Option<Retained<AnyObject>> =
                msg_send![&*self.web_view, loadHTMLString: &*text, baseURL: base];
        }
    }

    fn reload(&self) {
        self.observer.ivars().is_provisional.set(false);
        // SAFETY: a message without arguments to a live web view.
        unsafe {
            let _: Option<Retained<AnyObject>> = msg_send![&*self.web_view, reload];
        }
    }

    fn stop(&self) {
        // SAFETY: a message without arguments to a live web view.
        unsafe {
            let _: () = msg_send![&*self.web_view, stopLoading];
        }
    }

    fn go_back(&self) {
        self.observer.ivars().is_provisional.set(false);
        // SAFETY: a message without arguments to a live web view.
        unsafe {
            let _: Option<Retained<AnyObject>> = msg_send![&*self.web_view, goBack];
        }
    }

    fn go_forward(&self) {
        self.observer.ivars().is_provisional.set(false);
        // SAFETY: a message without arguments to a live web view.
        unsafe {
            let _: Option<Retained<AnyObject>> = msg_send![&*self.web_view, goForward];
        }
    }

    fn execute_script(&self, script: &str, completion: ScriptCompletion) {
        self.evaluate(&bridge::result_script(script), Some(completion));
    }

    fn post_web_message_as_json(&self, json: &str) {
        self.evaluate(&bridge::deliver_script(json), None);
    }

    fn capabilities(&self) -> WebViewCapabilities {
        WebViewCapabilities {
            proxy: self.has_own_proxy,
            ..factory_capabilities()
        }
    }

    fn capture_preview(&self, completion: SnapshotCompletion) {
        if self.is_closed.get() {
            completion(Err(WebViewError::Closed));
            return;
        }
        let completion = RefCell::new(Some(completion));
        let block = RcBlock::new(move |image: *mut AnyObject, error: *mut AnyObject| {
            let Some(completion) = completion.borrow_mut().take() else {
                return;
            };
            // SAFETY: WebKit passes an image of the platform or an NSError.
            let outcome = unsafe {
                if image.is_null() {
                    let text: *mut AnyObject = if error.is_null() {
                        std::ptr::null_mut()
                    } else {
                        msg_send![error, localizedDescription]
                    };
                    Err(WebViewError::Engine(
                        string_of(text).unwrap_or_else(|| "the snapshot failed".to_owned()),
                    ))
                } else {
                    png_of(image).ok_or_else(|| {
                        WebViewError::Engine("the snapshot could not be encoded".to_owned())
                    })
                }
            };
            completion(outcome);
        });
        let configuration: Option<&AnyObject> = None;
        // SAFETY: a nil configuration takes the visible part of the page; WebKit copies the block
        // and calls it on the main thread.
        unsafe {
            let _: () = msg_send![
                &*self.web_view,
                takeSnapshotWithConfiguration: configuration,
                completionHandler: &*block
            ];
        }
    }
}

/// What every WKWebView engine can do; a proxy of its own needs macOS 14 or iOS 17.
fn factory_capabilities() -> WebViewCapabilities {
    WebViewCapabilities {
        snapshot: true,
        status_text: true,
        proxy: has_data_store_per_identifier(),
        new_window_requests: true,
        ..WebViewCapabilities::default()
    }
}

/// Whether WebKit has data stores per identifier with proxy configurations (macOS 14, iOS 17).
fn has_data_store_per_identifier() -> bool {
    let Some(class) = AnyClass::get(c"WKWebsiteDataStore") else {
        return false;
    };
    // SAFETY: `respondsToSelector:` of a class object asks for its class methods.
    unsafe { msg_send![class, respondsToSelector: sel!(dataStoreForIdentifier:)] }
}

/// A UUID string from a text, so that the same profile or proxy gets the same data store again.
fn uuid_of(text: &str) -> String {
    let high = super::stable_hash(text);
    let low = super::stable_hash(&format!("{text}\u{1}"));
    // Version 8 (custom) with the RFC 4122 variant.
    let high = (high & !0xf000) | 0x8000;
    let low = (low & !(0xc000_u64 << 48)) | (0x8000_u64 << 48);
    format!(
        "{:08X}-{:04X}-{:04X}-{:04X}-{:012X}",
        high >> 32,
        (high >> 16) & 0xffff,
        high & 0xffff,
        low >> 48,
        low & 0xffff_ffff_ffff
    )
}

type CreateHost = unsafe extern "C" fn(*const c_char, *const c_char) -> *mut AnyObject;
type CreateHttpConnect = unsafe extern "C" fn(*mut AnyObject, *mut AnyObject) -> *mut AnyObject;
type CreateSocks = unsafe extern "C" fn(*mut AnyObject) -> *mut AnyObject;
type AddExcludedDomain = unsafe extern "C" fn(*mut AnyObject, *const c_char);
type CreateTlsOptions = unsafe extern "C" fn() -> *mut AnyObject;

/// A `nw_proxy_config_t` of Network for a proxy, from the functions of macOS 14 and iOS 17.
fn proxy_configuration(proxy: &WebViewProxy) -> Option<Retained<AnyObject>> {
    let (scheme, host, port) = super::proxy_parts(&proxy.server)?;
    let host = CString::new(host).ok()?;
    let port = CString::new(port.to_string()).ok()?;
    // SAFETY: the framework stays loaded; each symbol has the signature of its header, and each
    // function that creates an object gives the caller its reference.
    unsafe {
        let network = libc::dlopen(NETWORK_PATH.as_ptr(), libc::RTLD_LAZY);
        if network.is_null() {
            return None;
        }
        let symbol = |name: &CStr| {
            let function = libc::dlsym(network, name.as_ptr());
            (!function.is_null()).then_some(function)
        };
        let create_host =
            std::mem::transmute::<*mut c_void, CreateHost>(symbol(c"nw_endpoint_create_host")?);
        let endpoint = Retained::from_raw(create_host(host.as_ptr(), port.as_ptr()))?;
        let configuration = match scheme.as_str() {
            "socks" | "socks5" => {
                let create = std::mem::transmute::<*mut c_void, CreateSocks>(symbol(
                    c"nw_proxy_config_create_socksv5",
                )?);
                create(Retained::as_ptr(&endpoint) as *mut AnyObject)
            }
            _ => {
                let create = std::mem::transmute::<*mut c_void, CreateHttpConnect>(symbol(
                    c"nw_proxy_config_create_http_connect",
                )?);
                let tls = if scheme == "https" {
                    let create_tls = std::mem::transmute::<*mut c_void, CreateTlsOptions>(symbol(
                        c"nw_tls_create_options",
                    )?);
                    Retained::from_raw(create_tls())
                } else {
                    None
                };
                let tls_pointer = tls.as_ref().map_or(std::ptr::null_mut(), |tls| {
                    Retained::as_ptr(tls) as *mut AnyObject
                });
                create(Retained::as_ptr(&endpoint) as *mut AnyObject, tls_pointer)
            }
        };
        let configuration = Retained::from_raw(configuration)?;
        let exclude = std::mem::transmute::<*mut c_void, AddExcludedDomain>(symbol(
            c"nw_proxy_config_add_excluded_domain",
        )?);
        for domain in &proxy.bypass_list {
            if let Ok(domain) = CString::new(domain.trim()) {
                if !domain.as_bytes().is_empty() {
                    exclude(
                        Retained::as_ptr(&configuration) as *mut AnyObject,
                        domain.as_ptr(),
                    );
                }
            }
        }
        Some(configuration)
    }
}

/// The data store of a web view with a profile or a proxy of its own: the store of an identifier
/// made from the profile folder (else from the proxy), with the proxy configured. `None` keeps the
/// default store, also where the platform has no stores per identifier.
fn data_store_for(options: &CoreWebView2EnvironmentOptions) -> Option<Retained<AnyObject>> {
    let name = match (&options.user_data_folder, &options.proxy) {
        (Some(folder), _) => format!("folder:{}", folder.display()),
        (None, Some(proxy)) => format!("proxy:{}|{}", proxy.server, proxy.bypass_list.join(";")),
        (None, None) => return None,
    };
    if !has_data_store_per_identifier() {
        return None;
    }
    let uuid_text = ns_string(&uuid_of(&name));
    // SAFETY: the classes exist on these versions (checked above) and every message matches its
    // declaration in WebKit and Foundation.
    unsafe {
        let allocated: objc2::rc::Allocated<AnyObject> =
            msg_send![AnyClass::get(c"NSUUID")?, alloc];
        let uuid: Option<Retained<AnyObject>> =
            msg_send![allocated, initWithUUIDString: &*uuid_text];
        let uuid = uuid?;
        let store: Option<Retained<AnyObject>> = msg_send![
            AnyClass::get(c"WKWebsiteDataStore")?,
            dataStoreForIdentifier: &*uuid
        ];
        let store = store?;
        if let Some(proxy) = &options.proxy {
            let can_proxy: bool =
                msg_send![&*store, respondsToSelector: sel!(setProxyConfigurations:)];
            if let (true, Some(configuration)) = (can_proxy, proxy_configuration(proxy)) {
                let configurations: Retained<AnyObject> = msg_send![
                    AnyClass::get(c"NSArray")?,
                    arrayWithObject: &*configuration
                ];
                let _: () = msg_send![&*store, setProxyConfigurations: &*configurations];
            }
        }
        Some(store)
    }
}

impl Drop for AppleEngine {
    fn drop(&mut self) {
        self.close();
    }
}

/// Creates WKWebView engines.
pub(super) struct AppleEngineFactory;

impl IWebViewEngineFactory for AppleEngineFactory {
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
        _parent: Rc<dyn IPlatformHandle>,
        events: Rc<dyn IWebViewEngineEvents>,
        options: &CoreWebView2EnvironmentOptions,
    ) -> Result<Rc<dyn IWebViewEngine>, WebViewError> {
        let mtm = MainThreadMarker::new().ok_or_else(|| {
            WebViewError::Unavailable("a web view is created on the main thread".to_owned())
        })?;
        // SAFETY: the path is a C string; the framework stays loaded, as with a linked one.
        if unsafe { libc::dlopen(WEBKIT_PATH.as_ptr(), libc::RTLD_LAZY) }.is_null() {
            return Err(WebViewError::Unavailable(
                "WebKit could not be loaded".to_owned(),
            ));
        }
        let web_view_class = class(c"WKWebView")?;
        let script_class = class(c"WKUserScript")?;
        let configuration_class = class(c"WKWebViewConfiguration")?;
        let store = data_store_for(options);
        let has_own_proxy = options.proxy.is_some() && store.is_some();

        let is_closed = Rc::new(Cell::new(false));
        let observer = EngineObserver::new(mtm, events.clone(), is_closed.clone());
        // SAFETY: the classes come from WebKit and every message matches its declaration there.
        let (web_view, controller) = unsafe {
            // The data store is part of the configuration the view is made with.
            let configuration: Retained<AnyObject> = msg_send![configuration_class, new];
            if let Some(store) = &store {
                let _: () = msg_send![&*configuration, setWebsiteDataStore: &**store];
            }
            let allocated: objc2::rc::Allocated<AnyObject> = msg_send![web_view_class, alloc];
            let frame = CGRect {
                origin: CGPoint { x: 0.0, y: 0.0 },
                size: CGSize {
                    width: 0.0,
                    height: 0.0,
                },
            };
            let web_view: Retained<AnyObject> =
                msg_send![allocated, initWithFrame: frame, configuration: &*configuration];
            // The view copies its configuration: the controller is read from the view.
            let configuration: Retained<AnyObject> = msg_send![&*web_view, configuration];
            let controller: Retained<AnyObject> = msg_send![&*configuration, userContentController];

            let post = format!("function(text){{window.webkit.messageHandlers.{MESSAGE_HANDLER}.postMessage(text);}}");
            let source = ns_string(&bridge::document_script_with(&post, options.document_script.as_deref()));
            let allocated: objc2::rc::Allocated<AnyObject> = msg_send![script_class, alloc];
            let script: Retained<AnyObject> = msg_send![
                allocated,
                initWithSource: &*source,
                injectionTime: USER_SCRIPT_AT_START,
                forMainFrameOnly: false
            ];
            let _: () = msg_send![&*controller, addUserScript: &*script];
            let post_status = format!("function(text){{window.webkit.messageHandlers.{STATUS_HANDLER}.postMessage(text);}}");
            let status_source = ns_string(&bridge::status_script(&post_status));
            let allocated: objc2::rc::Allocated<AnyObject> = msg_send![script_class, alloc];
            let status_script: Retained<AnyObject> = msg_send![
                allocated,
                initWithSource: &*status_source,
                injectionTime: USER_SCRIPT_AT_START,
                forMainFrameOnly: true
            ];
            let _: () = msg_send![&*controller, addUserScript: &*status_script];
            let handler: &AnyObject = observer.as_ref();
            for name in [MESSAGE_HANDLER, STATUS_HANDLER] {
                let name = ns_string(name);
                let _: () = msg_send![&*controller, addScriptMessageHandler: handler, name: &*name];
            }
            let _: () = msg_send![&*web_view, setNavigationDelegate: handler];
            let _: () = msg_send![&*web_view, setUIDelegate: handler];
            for key in OBSERVED_KEYS {
                let key = ns_string(key);
                let _: () = msg_send![
                    &*web_view,
                    addObserver: handler,
                    forKeyPath: &*key,
                    options: KVO_NEW,
                    context: std::ptr::null_mut::<c_void>()
                ];
            }
            (web_view, controller)
        };

        let engine = Rc::new(AppleEngine {
            web_view,
            controller,
            observer,
            is_closed: is_closed.clone(),
            has_own_proxy,
        });
        Dispatcher::ui_thread().post_local(
            move || {
                if !is_closed.get() {
                    events.initialized(Ok(()));
                }
            },
            DispatcherPriority::NORMAL,
        );
        Ok(engine)
    }
}

define_class!(
    /// Gives an `ASWebAuthenticationSession` the window it is shown over.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FerroUIWebAuthenticationPresenter"]
    struct AuthenticationPresenter;

    impl AuthenticationPresenter {
        #[unsafe(method(presentationAnchorForWebAuthenticationSession:))]
        fn presentation_anchor(&self, _session: *mut AnyObject) -> *mut AnyObject {
            // SAFETY: the session asks on the main thread.
            unsafe { key_window() }
        }
    }
);

impl AuthenticationPresenter {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: `NSObject` is initialized with `init`.
        unsafe { msg_send![super(this), init] }
    }
}

/// A sign-in session in progress: what ends it, and the objects kept alive until then.
struct AuthenticationSession {
    completion: SystemAuthenticationCompletion,
    _session: Retained<AnyObject>,
    _presenter: Retained<AuthenticationPresenter>,
}

ferroui_base::ferro_thread_local! {
    static SESSIONS: RefCell<HashMap<u64, AuthenticationSession>> = RefCell::new(HashMap::new());
    static NEXT_SESSION: Cell<u64> = const { Cell::new(1) };
}

fn authentication_session_class() -> Option<&'static AnyClass> {
    // SAFETY: the path is a C string; the framework stays loaded, as with a linked one.
    if unsafe { libc::dlopen(AUTHENTICATION_SERVICES_PATH.as_ptr(), libc::RTLD_LAZY) }.is_null() {
        return None;
    }
    AnyClass::get(c"ASWebAuthenticationSession")
}

pub(super) fn has_system_authentication() -> bool {
    authentication_session_class().is_some()
}

fn finish_session(id: u64, outcome: SystemAuthenticationOutcome) {
    let session = SESSIONS.with(|sessions| sessions.borrow_mut().remove(&id));
    if let Some(session) = session {
        (session.completion)(outcome);
    }
}

/// Starts an `ASWebAuthenticationSession`. A callback with a scheme of its own is caught by its
/// scheme; an `http` or `https` callback by its host and path (macOS 14.4, iOS 17.4).
pub(super) fn authenticate(
    request_uri: &str,
    callback_uri: &str,
    completion: SystemAuthenticationCompletion,
) -> Result<(), WebViewError> {
    let mtm = MainThreadMarker::new().ok_or_else(|| {
        WebViewError::Unavailable("a sign-in session starts on the main thread".to_owned())
    })?;
    let session_class = authentication_session_class().ok_or_else(|| {
        WebViewError::Unavailable("AuthenticationServices is not available".to_owned())
    })?;
    let (scheme, rest) = callback_uri
        .split_once("://")
        .or_else(|| callback_uri.split_once(':'))
        .ok_or_else(|| WebViewError::Engine("the callback address has no scheme".to_owned()))?;
    let scheme = scheme.to_ascii_lowercase();
    let id = NEXT_SESSION.with(|next| next.replace(next.get() + 1));
    let block = RcBlock::new(move |callback: *mut AnyObject, error: *mut AnyObject| {
        // SAFETY: the session passes the callback address or an NSError.
        let outcome = unsafe {
            if let Some(uri) = absolute_string(callback) {
                SystemAuthenticationOutcome::Callback(uri)
            } else {
                let code: isize = if error.is_null() {
                    0
                } else {
                    msg_send![error, code]
                };
                if code == AUTHENTICATION_CANCELED {
                    SystemAuthenticationOutcome::Canceled
                } else {
                    let text: *mut AnyObject = if error.is_null() {
                        std::ptr::null_mut()
                    } else {
                        msg_send![error, localizedDescription]
                    };
                    SystemAuthenticationOutcome::Failed(
                        string_of(text).unwrap_or_else(|| "the sign-in failed".to_owned()),
                    )
                }
            }
        };
        // The handler may run off the main thread; the flow ends on the UI thread.
        Dispatcher::ui_thread().post(
            move || finish_session(id, outcome),
            DispatcherPriority::NORMAL,
        );
    });
    let request_text = ns_string(request_uri);
    // SAFETY: the classes come from Foundation and AuthenticationServices and every message
    // matches its declaration there; the session copies the block.
    let session = unsafe {
        let url_class = class(c"NSURL")?;
        let url: Option<Retained<AnyObject>> = msg_send![url_class, URLWithString: &*request_text];
        let url =
            url.ok_or_else(|| WebViewError::Engine("the request address is not valid".to_owned()))?;
        let allocated: objc2::rc::Allocated<AnyObject> = msg_send![session_class, alloc];
        let session: Option<Retained<AnyObject>> = if scheme == "http" || scheme == "https" {
            let callback_class =
                AnyClass::get(c"ASWebAuthenticationSessionCallback").ok_or_else(|| {
                    WebViewError::Unavailable(
                        "an https callback needs macOS 14.4 or iOS 17.4".to_owned(),
                    )
                })?;
            let rest = rest.trim_start_matches('/');
            let (host, path) =
                rest.split_once('/')
                    .map_or((rest, "/".to_owned()), |(host, path)| {
                        let path = path.split(['?', '#']).next().unwrap_or_default();
                        (host, format!("/{path}"))
                    });
            let host = ns_string(host);
            let path = ns_string(&path);
            let callback: Retained<AnyObject> =
                msg_send![callback_class, callbackWithHTTPSHost: &*host, path: &*path];
            msg_send![allocated, initWithURL: &*url, callback: &*callback, completionHandler: &*block]
        } else {
            let scheme = ns_string(&scheme);
            msg_send![allocated, initWithURL: &*url, callbackURLScheme: &*scheme, completionHandler: &*block]
        };
        session
            .ok_or_else(|| WebViewError::Engine("the sign-in session was not made".to_owned()))?
    };
    let presenter = AuthenticationPresenter::new(mtm);
    SESSIONS.with(|sessions| {
        sessions.borrow_mut().insert(
            id,
            AuthenticationSession {
                completion,
                _session: session.clone(),
                _presenter: presenter.clone(),
            },
        )
    });
    // SAFETY: the presenter answers the session's question; `start` shows the session.
    let started: bool = unsafe {
        let provider: &AnyObject = presenter.as_ref();
        let _: () = msg_send![&*session, setPresentationContextProvider: provider];
        msg_send![&*session, start]
    };
    if !started {
        SESSIONS.with(|sessions| sessions.borrow_mut().remove(&id));
        return Err(WebViewError::Engine(
            "the sign-in session did not start".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::uuid_of;

    #[test]
    fn a_profile_name_gives_the_same_uuid_again() {
        let uuid = uuid_of("folder:/tmp/profile");
        assert_eq!(uuid, uuid_of("folder:/tmp/profile"));
        assert_ne!(uuid, uuid_of("folder:/tmp/other"));
        let parts: Vec<&str> = uuid.split('-').collect();
        assert_eq!(
            parts.iter().map(|part| part.len()).collect::<Vec<_>>(),
            [8, 4, 4, 4, 12]
        );
        assert!(parts[2].starts_with('8'), "version 8: {uuid}");
        assert!(
            matches!(&parts[3][..1], "8" | "9" | "A" | "B"),
            "variant: {uuid}"
        );
    }
}
