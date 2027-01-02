//! `android.webkit.WebView`, through the Java class of this crate (`packaging.gradle`).
//!
//! A page gets `window.chrome.webview` from a script run when its load starts. For a document
//! given as text the script is its first element; for a page from an address the system
//! offers no earlier point, so an inline script of that page can run before it.
//!
//! Beyond the commands every engine has: snapshots (PixelCopy of the window's surface, Android 8),
//! the link under the pointer as the status text (a script, the system reports none), requests
//! for new windows (`onCreateWindow`), a proxy (`ProxyController` of `androidx.webkit` when the
//! application has it; it applies to every web view of the process), and sign-in in a Custom Tab.
//!
//! In the `GpuSurface` and `Offscreen` modes the page is drawn into a surface and shown in
//! FerroUI's scene (`android_frames.rs`, #1754), where the renderer of the window imports GLES
//! textures; elsewhere the engine reports `Embedded` only.

use super::android_frames::{frames_supported, AndroidFrames};
use super::android_input::{caret_rect, CARET_SCRIPT};
use super::{bridge, SystemAuthenticationCompletion, SystemAuthenticationOutcome};
use crate::engine::{
    CoreWebView2EnvironmentOptions, CoreWebView2WebErrorStatus, IWebViewEngine,
    IWebViewEngineEvents, IWebViewEngineFactory, ScriptCompletion, SnapshotCompletion,
    WebViewAirspaceMode, WebViewCapabilities, WebViewError, WebViewNavigation,
};
use crate::frames::IWebViewFrameProducer;
use crate::json;
use ferroui_android::interop::java::{
    bounded_byte_array_of, call_object, call_static_boolean, call_void, new_object,
    new_string_array, JavaClass, JavaObject, JavaValue,
};
use ferroui_android::interop::java_callback::{JavaCallback, JavaCallbackArgs};
use ferroui_android::{AndroidViewControlHandle, FerroActivity, FerroAndroidApplication};
use ferroui_base::reactive::IDisposable;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_controls::application_lifetimes::{
    ActivatedEventArgs, ActivationKind, IActivatableLifetime,
};
use ferroui_controls::platform::IPlatformHandle;
use ferroui_controls::Application;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

const CLASS: &str = "org/ferroui/webview/WebViewEngine";
const POST_MESSAGE: &str = "function(text){ferrouiWebViewHost.postMessage(text);}";
const POST_STATUS: &str = "function(text){ferrouiWebViewHost.status(text);}";
/// The largest snapshot taken from Java (a 8K screen, four bytes a pixel, before compression).
const SNAPSHOT_LIMIT: usize = 7680 * 4320 * 4;

// The kinds of call from the Java class, with the same numbers there.
const NAVIGATION_STARTING: i32 = 0;
const NAVIGATION_COMPLETED: i32 = 1;
const SOURCE_CHANGED: i32 = 2;
const HISTORY_CHANGED: i32 = 3;
const TITLE_CHANGED: i32 = 4;
const WEB_MESSAGE: i32 = 5;
const SCRIPT_COMPLETED: i32 = 6;
const STATUS_TEXT: i32 = 7;
const NEW_WINDOW: i32 = 8;
const SNAPSHOT_COMPLETED: i32 = 9;
// The frame modes (#1754).
const FRAME_DRAWN: i32 = 20;
const EDITING: i32 = 21;
const EDITING_ENDED: i32 = 22;

/// The script of every document: the page interface and the status text.
fn document_script(application: Option<&str>) -> String {
    format!(
        "{}{}",
        bridge::document_script_with(POST_MESSAGE, application),
        bridge::status_script(POST_STATUS)
    )
}

/// The script of every document in the frame modes: also the caret of the focused editable
/// element.
fn frame_document_script(application: Option<&str>) -> String {
    format!("{}{}", document_script(application), CARET_SCRIPT)
}

/// What the Java class calls back into.
struct Owner {
    events: Rc<dyn IWebViewEngineEvents>,
    /// The frames of the page in the frame modes.
    frames: RefCell<Option<Weak<AndroidFrames>>>,
    scripts: RefCell<HashMap<i64, ScriptCompletion>>,
    next_script: Cell<i64>,
    snapshots: RefCell<HashMap<i64, SnapshotCompletion>>,
    /// The Java engine, which holds the images of finished snapshots.
    java: RefCell<Option<JavaObject>>,
}

impl Owner {
    fn called(&self, args: JavaCallbackArgs) -> bool {
        let first_text = args.first_text.unwrap_or_default();
        match args.kind {
            NAVIGATION_STARTING => {
                return self.events.navigation_starting(&WebViewNavigation {
                    id: args.number as u64,
                    uri: first_text,
                    is_user_initiated: args.first,
                    is_redirected: args.second,
                });
            }
            NAVIGATION_COMPLETED => {
                self.events.navigation_completed(
                    args.number as u64,
                    args.first,
                    status_of(args.value),
                );
            }
            SOURCE_CHANGED => self.events.source_changed(&first_text),
            HISTORY_CHANGED => self.events.history_changed(args.first, args.second),
            TITLE_CHANGED => self.events.document_title_changed(&first_text),
            WEB_MESSAGE => {
                self.events
                    .web_message_received(&first_text, &args.second_text.unwrap_or_default());
            }
            SCRIPT_COMPLETED => {
                let completion = self.scripts.borrow_mut().remove(&args.number);
                if let Some(completion) = completion {
                    // The value of the result script is a string, which the system returns as JSON.
                    completion(match json::parse_string(&first_text) {
                        Some(value) => bridge::parse_result(&value),
                        None => Err(WebViewError::Engine("the script gave no result".to_owned())),
                    });
                }
            }
            STATUS_TEXT => self.events.status_text_changed(&first_text),
            NEW_WINDOW => {
                self.events.new_window_requested(&first_text, args.first);
            }
            SNAPSHOT_COMPLETED => {
                let completion = self.snapshots.borrow_mut().remove(&args.number);
                if let Some(completion) = completion {
                    completion(self.take_snapshot(args.number, args.first, first_text));
                }
            }
            FRAME_DRAWN => {
                let frames = self.frames.borrow().as_ref().and_then(Weak::upgrade);
                if let Some(frames) = frames {
                    frames.drawn();
                }
            }
            EDITING => self.events.text_input_rect_changed(caret_rect(&first_text)),
            EDITING_ENDED => self.events.text_input_rect_changed(None),
            _ => {}
        }
        false
    }

    fn take_snapshot(
        &self,
        id: i64,
        is_success: bool,
        error: String,
    ) -> Result<Vec<u8>, WebViewError> {
        if !is_success {
            return Err(WebViewError::Engine(error));
        }
        let java = self.java.borrow().clone().ok_or(WebViewError::Closed)?;
        call_object(&java, "takeSnapshot", "(J)[B", &[JavaValue::Long(id)])
            .and_then(|bytes| bounded_byte_array_of(&bytes, SNAPSHOT_LIMIT))
            .ok_or_else(|| WebViewError::Engine("the snapshot has no image".to_owned()))
    }
}

fn status_of(error: i32) -> CoreWebView2WebErrorStatus {
    use CoreWebView2WebErrorStatus as Status;
    // The `ERROR_` constants of `WebViewClient`.
    match error {
        -2 => Status::HostNameNotResolved,
        -6 => Status::ServerUnreachable,
        -8 => Status::Timeout,
        -9 => Status::RedirectFailed,
        -11 => Status::CertificateInvalid,
        _ => Status::Unknown,
    }
}

struct AndroidEngine {
    java: JavaObject,
    owner: Rc<Owner>,
    /// Ends the calls from Java when it is dropped.
    callback: RefCell<Option<JavaCallback>>,
    control: Rc<AndroidViewControlHandle>,
    is_closed: Rc<Cell<bool>>,
    has_own_proxy: bool,
    /// The frames of the page in the frame modes; `None` in the embedded mode.
    frames: Option<Rc<AndroidFrames>>,
    /// Activity pause/resume subscriptions for clean background suspension and recovery.
    lifecycle_subs: RefCell<Vec<Rc<dyn IDisposable>>>,
    /// The script of every document.
    script: String,
}

impl IWebViewEngine for AndroidEngine {
    fn native_control(&self) -> Rc<dyn IPlatformHandle> {
        self.control.clone()
    }

    fn close(&self) {
        if self.is_closed.replace(true) {
            return;
        }
        for sub in self.lifecycle_subs.borrow_mut().drain(..) {
            sub.dispose();
        }
        if let Some(frames) = &self.frames {
            frames.set_active(false);
            frames.close();
        }
        call_void(&self.java, "close", "()V", &[]);
        let callback = self.callback.borrow_mut().take();
        drop(callback);
        self.owner.java.borrow_mut().take();
        let scripts = std::mem::take(&mut *self.owner.scripts.borrow_mut());
        for (_, completion) in scripts {
            completion(Err(WebViewError::Closed));
        }
        let snapshots = std::mem::take(&mut *self.owner.snapshots.borrow_mut());
        for (_, completion) in snapshots {
            completion(Err(WebViewError::Closed));
        }
    }

    fn navigate(&self, uri: &str) {
        call_void(
            &self.java,
            "navigate",
            "(Ljava/lang/String;)V",
            &[JavaValue::String(uri)],
        );
    }

    fn navigate_to_string(&self, html: &str) {
        let document = bridge::with_document_script(html, &self.script);
        call_void(
            &self.java,
            "navigateToString",
            "(Ljava/lang/String;)V",
            &[JavaValue::String(&document)],
        );
    }

    fn reload(&self) {
        call_void(&self.java, "reload", "()V", &[]);
    }

    fn stop(&self) {
        call_void(&self.java, "stop", "()V", &[]);
    }

    fn go_back(&self) {
        call_void(&self.java, "goBack", "()V", &[]);
    }

    fn go_forward(&self) {
        call_void(&self.java, "goForward", "()V", &[]);
    }

    fn execute_script(&self, script: &str, completion: ScriptCompletion) {
        if self.is_closed.get() {
            completion(Err(WebViewError::Closed));
            return;
        }
        let id = self.owner.next_script.get();
        self.owner.next_script.set(id + 1);
        self.owner.scripts.borrow_mut().insert(id, completion);
        let source = bridge::result_script(script);
        call_void(
            &self.java,
            "executeScript",
            "(JLjava/lang/String;)V",
            &[JavaValue::Long(id), JavaValue::String(&source)],
        );
    }

    fn post_web_message_as_json(&self, json: &str) {
        let script = bridge::deliver_script(json);
        call_void(
            &self.java,
            "evaluate",
            "(Ljava/lang/String;)V",
            &[JavaValue::String(&script)],
        );
    }

    fn capabilities(&self) -> WebViewCapabilities {
        WebViewCapabilities {
            proxy: self.has_own_proxy,
            airspace_modes: airspace_modes(self.frames.is_some()),
            ..factory_capabilities()
        }
    }

    fn frame_producer(&self) -> Option<Rc<dyn IWebViewFrameProducer>> {
        self.frames.clone().map(|frames| frames as Rc<dyn IWebViewFrameProducer>)
    }

    fn capture_preview(&self, completion: SnapshotCompletion) {
        if self.is_closed.get() {
            completion(Err(WebViewError::Closed));
            return;
        }
        let id = self.owner.next_script.get();
        self.owner.next_script.set(id + 1);
        self.owner.snapshots.borrow_mut().insert(id, completion);
        call_void(&self.java, "snapshot", "(J)V", &[JavaValue::Long(id)]);
    }
}

/// Whether the proxy can be set: `androidx.webkit` is in the application and the system web view
/// supports it.
fn has_proxy_override() -> bool {
    JavaClass::try_find(CLASS)
        .is_some_and(|class| call_static_boolean(&class, "hasProxyOverride", "()Z", &[]))
}

/// The airspace modes of an engine: the frame modes where the page can be drawn into frames.
fn airspace_modes(has_frames: bool) -> Vec<WebViewAirspaceMode> {
    if has_frames {
        vec![
            WebViewAirspaceMode::Embedded,
            WebViewAirspaceMode::GpuSurface,
            WebViewAirspaceMode::Offscreen,
        ]
    } else {
        vec![WebViewAirspaceMode::Embedded]
    }
}

fn factory_capabilities() -> WebViewCapabilities {
    WebViewCapabilities {
        airspace_modes: airspace_modes(frames_supported()),
        snapshot: true,
        status_text: true,
        proxy: has_proxy_override(),
        new_window_requests: true,
        ..WebViewCapabilities::default()
    }
}

/// Sets the proxy of the web views of the process; `false` where it cannot be set.
fn set_proxy(class: &JavaClass, proxy: &crate::engine::WebViewProxy) -> bool {
    let Some((scheme, host, port)) = super::proxy_parts(&proxy.server) else {
        return false;
    };
    let scheme = if scheme == "socks" {
        "socks5"
    } else {
        scheme.as_str()
    };
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    let rule = format!("{scheme}://{host}:{port}");
    let bypass: Vec<String> = proxy
        .bypass_list
        .iter()
        .map(|host| host.trim().to_owned())
        .filter(|host| !host.is_empty())
        .collect();
    let bypass = new_string_array(&bypass);
    call_static_boolean(
        class,
        "setProxy",
        "(Ljava/lang/String;[Ljava/lang/String;)Z",
        &[JavaValue::String(&rule), JavaValue::Object(Some(&bypass))],
    )
}

impl Drop for AndroidEngine {
    fn drop(&mut self) {
        self.close();
    }
}

/// Creates engines on the system web view.
pub(super) struct AndroidEngineFactory;

impl IWebViewEngineFactory for AndroidEngineFactory {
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
        let class = JavaClass::try_find(CLASS).ok_or_else(|| {
            WebViewError::Unavailable(
                "the application does not apply the packaging.gradle of this crate".to_owned(),
            )
        })?;
        let parent_view = parent
            .as_any()
            .downcast_ref::<AndroidViewControlHandle>()
            .and_then(AndroidViewControlHandle::view)
            .ok_or_else(|| WebViewError::Unavailable("the parent is not a view".to_owned()))?;
        let context = call_object(
            &parent_view,
            "getContext",
            "()Landroid/content/Context;",
            &[],
        )
        .ok_or_else(|| WebViewError::Unavailable("the parent view has no context".to_owned()))?;

        let has_own_proxy = options
            .proxy
            .as_ref()
            .is_some_and(|proxy| set_proxy(&class, proxy));
        let use_frames =
            options.airspace_mode != WebViewAirspaceMode::Embedded && frames_supported();
        let owner = Rc::new(Owner {
            events: events.clone(),
            frames: RefCell::new(None),
            scripts: RefCell::new(HashMap::new()),
            next_script: Cell::new(1),
            snapshots: RefCell::new(HashMap::new()),
            java: RefCell::new(None),
        });
        let called: Weak<Owner> = Rc::downgrade(&owner);
        let callback =
            JavaCallback::new(move |args| called.upgrade().is_some_and(|owner| owner.called(args)));
        let application = options.document_script.as_deref();
        let script = if use_frames {
            frame_document_script(application)
        } else {
            document_script(application)
        };
        let java = new_object(
            &class,
            "(Landroid/content/Context;JLjava/lang/String;Z)V",
            &[
                JavaValue::Object(Some(&context)),
                JavaValue::Long(callback.handle()),
                JavaValue::String(&script),
                JavaValue::Boolean(use_frames),
            ],
        )
        .to_global();
        let frames = use_frames.then(|| AndroidFrames::new(java.clone()));
        *owner.frames.borrow_mut() = frames.as_ref().map(Rc::downgrade);
        let view = call_object(&java, "view", "()Landroid/view/View;", &[])
            .ok_or_else(|| WebViewError::Engine("the web view has no view".to_owned()))?
            .to_global();

        *owner.java.borrow_mut() = Some(java.clone());
        let is_closed = Rc::new(Cell::new(false));
        let mut lifecycle_subs = Vec::new();
        if let Some(lifetime) = Application::current()
            .and_then(|application| application.try_get::<dyn IActivatableLifetime>())
        {
            let pause_java = java.clone();
            let pause_closed = is_closed.clone();
            lifecycle_subs.push(lifetime.deactivated(Rc::new(move |args: &ActivatedEventArgs| {
                if !pause_closed.get() && args.kind() == ActivationKind::Background {
                    call_void(&pause_java, "onPause", "()V", &[]);
                }
            })));
            let resume_java = java.clone();
            let resume_closed = is_closed.clone();
            let resume_frames = frames.as_ref().map(Rc::downgrade);
            lifecycle_subs.push(lifetime.activated(Rc::new(move |args: &ActivatedEventArgs| {
                if !resume_closed.get() && args.kind() == ActivationKind::Background {
                    call_void(&resume_java, "onResume", "()V", &[]);
                    if let Some(frames) = resume_frames.as_ref().and_then(Weak::upgrade) {
                        frames.resume();
                    }
                }
            })));
        }
        let engine = Rc::new(AndroidEngine {
            java,
            owner,
            callback: RefCell::new(Some(callback)),
            control: Rc::new(AndroidViewControlHandle::new(view)),
            is_closed: is_closed.clone(),
            has_own_proxy,
            frames,
            lifecycle_subs: RefCell::new(lifecycle_subs),
            script,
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

/// A sign-in in a Custom Tab: it ends at an activation of the application at the callback
/// address, or as canceled when the application comes back without one.
struct AuthenticationFlow {
    callback: String,
    completion: RefCell<Option<SystemAuthenticationCompletion>>,
    subscription: RefCell<Option<Rc<dyn IDisposable>>>,
}

impl AuthenticationFlow {
    fn finish(self: &Rc<Self>, outcome: SystemAuthenticationOutcome) {
        FLOW.with(|current| {
            let mut current = current.borrow_mut();
            if current.as_ref().is_some_and(|flow| Rc::ptr_eq(flow, self)) {
                current.take();
            }
        });
        let completion = self.completion.borrow_mut().take();
        let subscription = self.subscription.borrow_mut().take();
        if let Some(subscription) = subscription {
            subscription.dispose();
        }
        if let Some(completion) = completion {
            completion(outcome);
        }
    }

    fn activated(self: &Rc<Self>, args: &ActivatedEventArgs) {
        if let Some(protocol) = args.as_protocol_activated() {
            let uri = protocol.uri().as_str();
            if crate::dialog::is_callback(uri, &self.callback) {
                self.finish(SystemAuthenticationOutcome::Callback(uri.to_owned()));
            }
            return;
        }
        if args.kind() == ActivationKind::Background {
            // Back in the application: a callback comes with the intent before the activity
            // resumes, so one that has not come by the end of this turn of the loop is a cancel.
            let flow = Rc::downgrade(self);
            Dispatcher::ui_thread().post_local(
                move || {
                    if let Some(flow) = flow.upgrade() {
                        flow.finish(SystemAuthenticationOutcome::Canceled);
                    }
                },
                DispatcherPriority::BACKGROUND,
            );
        }
    }
}

ferroui_base::ferro_thread_local! {
    /// The sign-in in progress; a new one cancels it.
    static FLOW: RefCell<Option<Rc<AuthenticationFlow>>> = const { RefCell::new(None) };
}

pub(super) fn has_system_authentication() -> bool {
    JavaClass::try_find(CLASS).is_some()
}

pub(super) fn authenticate(
    request_uri: &str,
    callback_uri: &str,
    completion: SystemAuthenticationCompletion,
) -> Result<(), WebViewError> {
    let class = JavaClass::try_find(CLASS).ok_or_else(|| {
        WebViewError::Unavailable(
            "the application does not apply the packaging.gradle of this crate".to_owned(),
        )
    })?;
    let lifetime = Application::current()
        .and_then(|application| application.try_get::<dyn IActivatableLifetime>())
        .ok_or_else(|| {
            WebViewError::Unavailable("the application reports no activations".to_owned())
        })?;
    let context = FerroActivity::current_main_activity()
        .map(|activity| activity.java_object().clone())
        .or_else(FerroAndroidApplication::try_context)
        .ok_or_else(|| WebViewError::Unavailable("the application has no context".to_owned()))?;
    let flow = Rc::new(AuthenticationFlow {
        callback: callback_uri.to_owned(),
        completion: RefCell::new(Some(completion)),
        subscription: RefCell::new(None),
    });
    let weak = Rc::downgrade(&flow);
    let subscription = lifetime.activated(Rc::new(move |args: &ActivatedEventArgs| {
        if let Some(flow) = weak.upgrade() {
            flow.activated(args);
        }
    }));
    *flow.subscription.borrow_mut() = Some(subscription);
    let opened = call_static_boolean(
        &class,
        "openCustomTab",
        "(Landroid/content/Context;Ljava/lang/String;)Z",
        &[
            JavaValue::Object(Some(&context)),
            JavaValue::String(request_uri),
        ],
    );
    if !opened {
        if let Some(subscription) = flow.subscription.borrow_mut().take() {
            subscription.dispose();
        }
        return Err(WebViewError::Unavailable(
            "no browser opened the sign-in".to_owned(),
        ));
    }
    let previous = FLOW.with(|current| current.borrow_mut().replace(flow.clone()));
    if let Some(previous) = previous {
        previous.finish(SystemAuthenticationOutcome::Canceled);
    }
    Ok(())
}
