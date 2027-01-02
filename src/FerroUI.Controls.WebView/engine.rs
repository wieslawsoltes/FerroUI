//! What the control asks of a web engine, and what an engine tells the control.

use crate::frames::IWebViewFrameProducer;
use ferroui_base::input::StandardCursorType;
use ferroui_base::Rect;
use ferroui_controls::platform::IPlatformHandle;
use std::fmt;
use std::rc::Rc;

/// Why a web view could not do what it was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebViewError {
    /// This platform or machine has no usable web engine; the text says what is missing.
    Unavailable(String),
    /// The engine reported a failure.
    Engine(String),
    /// The engine was closed before it answered.
    Closed,
}

impl fmt::Display for WebViewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(reason) => write!(f, "no web engine is available: {reason}"),
            Self::Engine(reason) => write!(f, "the web engine failed: {reason}"),
            Self::Closed => f.write_str("the web engine was closed"),
        }
    }
}

impl std::error::Error for WebViewError {}

/// Why a navigation failed (the values of `CoreWebView2WebErrorStatus` that every engine can
/// report; anything else is [`Unknown`](Self::Unknown)).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CoreWebView2WebErrorStatus {
    /// No more specific status is known.
    #[default]
    Unknown,
    /// The certificate of the server is not valid.
    CertificateInvalid,
    /// The server could not be reached.
    ServerUnreachable,
    /// The request timed out.
    Timeout,
    /// The connection was aborted or reset.
    ConnectionAborted,
    /// The device is offline.
    Disconnected,
    /// The host name could not be resolved.
    HostNameNotResolved,
    /// The navigation was canceled.
    OperationCanceled,
    /// A redirect failed.
    RedirectFailed,
}

/// A navigation an engine is about to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebViewNavigation {
    /// Identifies the navigation in its completion.
    pub id: u64,
    /// Where it goes.
    pub uri: String,
    /// Whether the user started it in the page.
    pub is_user_initiated: bool,
    /// Whether it follows a redirect.
    pub is_redirected: bool,
}

/// Receives the answer of a script: its result as JSON.
pub type ScriptCompletion = Box<dyn FnOnce(Result<String, WebViewError>)>;

/// Receives a snapshot of the visible part of the page: a PNG image.
pub type SnapshotCompletion = Box<dyn FnOnce(Result<Vec<u8>, WebViewError>)>;

/// How the page is composed with the content of FerroUI (the airspace modes of NativeWebView).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WebViewAirspaceMode {
    /// The engine's native view is a child of the window, above the content of FerroUI in its
    /// rectangle (popups and flyouts of FerroUI draw under it).
    #[default]
    Embedded,
    /// The engine renders into a GPU surface that FerroUI composes with its own content: its
    /// frames are textures of the platform, shown in FerroUI's scene ([`IWebViewFrameProducer`]).
    GpuSurface,
    /// The engine renders off screen, and FerroUI shows its frames in its scene. Its frames reach
    /// FerroUI as they do in `GpuSurface`; the engine's view is never on screen.
    Offscreen,
}

ferroui_base::ferro_markup_enum!(WebViewAirspaceMode { Embedded, GpuSurface, Offscreen }, {
    namespace: "FerroUI.Controls.WebView"
});

/// A proxy for the requests of one web view (where the platform allows one per view).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebViewProxy {
    /// The proxy server, as `scheme://host:port` (`http`, `https` or `socks5`).
    pub server: String,
    /// Hosts that do not go through the proxy.
    pub bypass_list: Vec<String>,
}

/// The options an engine is made with (`CoreWebView2EnvironmentOptions` and what NativeWebView
/// adds to them).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoreWebView2EnvironmentOptions {
    /// The proxy of this web view; `None` uses the proxy of the system.
    pub proxy: Option<WebViewProxy>,
    /// Where the engine keeps its profile; `None` is the engine's default.
    pub user_data_folder: Option<std::path::PathBuf>,
    /// How the page is composed with FerroUI.
    pub airspace_mode: WebViewAirspaceMode,
    /// A script that runs at the start of every document, before the scripts of the page
    /// (`AddScriptToExecuteOnDocumentCreated`), after `window.chrome.webview` exists. In the
    /// browser it runs in documents given as text only: a page of another origin cannot be
    /// given a script.
    pub document_script: Option<String>,
    /// What a page may keep and use in the browser, where it is a frame of the application's own
    /// page. The engines of the other platforms separate the two by themselves.
    pub frame_access: WebViewFrameAccess,
}

/// What the page of a web view may keep and use in the browser.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WebViewFrameAccess {
    /// The page has no origin of its own: no cookies, no storage and no sign-in are left to it, and
    /// it never reaches the application, wherever it navigates.
    #[default]
    Isolated,
    /// The page keeps its own origin, and with it its cookies, its storage and the devices the
    /// user allows it, as in a tab of the browser. A page of the application's own origin stays
    /// [`Isolated`](Self::Isolated). For sites that are known and trusted to stay where they are.
    OwnOrigin,
    /// A document the application made itself (a `blob:` address of its own), shown by a viewer of
    /// the browser, which works in no sandbox: a PDF file. Nothing else is loaded in this mode.
    Document,
}

/// What an engine can do beyond the commands every engine has. The control reports what it
/// cannot do instead of pretending: an option an engine does not support is ignored, and the
/// diagnostics say so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebViewCapabilities {
    /// The airspace modes the engine supports.
    pub airspace_modes: Vec<WebViewAirspaceMode>,
    /// Whether the engine takes snapshots of the visible part of the page.
    pub snapshot: bool,
    /// Whether the engine reports the status text (the address under the pointer).
    pub status_text: bool,
    /// Whether the engine takes a proxy per web view.
    pub proxy: bool,
    /// Whether the engine reports requests for new windows.
    pub new_window_requests: bool,
}

impl Default for WebViewCapabilities {
    fn default() -> Self {
        Self {
            airspace_modes: vec![WebViewAirspaceMode::Embedded],
            snapshot: false,
            status_text: false,
            proxy: false,
            new_window_requests: false,
        }
    }
}

/// What an engine tells the control, on the UI thread.
pub trait IWebViewEngineEvents {
    /// The engine is ready for commands, or could not be started.
    fn initialized(&self, result: Result<(), WebViewError>);
    /// A navigation is about to start. Returns `false` when it is canceled.
    fn navigation_starting(&self, navigation: &WebViewNavigation) -> bool;
    /// A navigation ended.
    fn navigation_completed(&self, id: u64, is_success: bool, status: CoreWebView2WebErrorStatus);
    /// The address of the document changed.
    fn source_changed(&self, uri: &str);
    /// What the history can do changed.
    fn history_changed(&self, can_go_back: bool, can_go_forward: bool);
    /// The title of the document changed.
    fn document_title_changed(&self, title: &str);
    /// The page posted a message, as JSON, from the document at `source`.
    fn web_message_received(&self, source: &str, json: &str);
    /// The status text changed (the address of the link under the pointer, or a message of the
    /// page); empty when there is none.
    fn status_text_changed(&self, _text: &str) {}
    /// The page asked for a new window (a link with a target, `window.open`). Returns whether the
    /// control handled it; an engine that is not told it was handled opens nothing.
    fn new_window_requested(&self, _uri: &str, _is_user_initiated: bool) -> bool {
        false
    }
    /// The page asks for a cursor, in the frame modes (in `Embedded` the native view shows it).
    fn cursor_changed(&self, _cursor: StandardCursorType) {}
    /// Where the caret of the focused editable element of the page is, in device-independent
    /// pixels from the top-left corner of the page, in the frame modes; `None` when no editable
    /// element has the focus. The control offers the input method of the platform only while
    /// there is one, and places its candidates there.
    fn text_input_rect_changed(&self, _rect: Option<Rect>) {}
}

/// A web engine with one native view.
pub trait IWebViewEngine {
    /// The native view, a child of the parent the engine was made for.
    fn native_control(&self) -> Rc<dyn IPlatformHandle>;
    /// Ends the engine and destroys its view. No event is raised after it.
    fn close(&self);
    /// Goes to an address.
    fn navigate(&self, uri: &str);
    /// Shows a document given as text.
    fn navigate_to_string(&self, html: &str);
    /// Loads the document again.
    fn reload(&self);
    /// Stops what is loading.
    fn stop(&self);
    /// Goes back in the history.
    fn go_back(&self);
    /// Goes forward in the history.
    fn go_forward(&self);
    /// Runs a script in the document and answers with its result as JSON.
    fn execute_script(&self, script: &str, completion: ScriptCompletion);
    /// Sends the page a message given as JSON.
    fn post_web_message_as_json(&self, json: &str);
    /// What the engine can do beyond the commands every engine has.
    fn capabilities(&self) -> WebViewCapabilities {
        WebViewCapabilities::default()
    }
    /// Takes a PNG snapshot of the visible part of the page (`CapturePreviewAsync`).
    fn capture_preview(&self, completion: SnapshotCompletion) {
        completion(Err(WebViewError::Unavailable(
            "this web engine takes no snapshots".to_owned(),
        )));
    }
    /// The frames of the page, when the engine renders it into textures of the platform (the
    /// `GpuSurface` and `Offscreen` modes). An engine made in one of those modes returns its
    /// producer from then on; `None` keeps the native view on screen (`Embedded`). A snapshot
    /// ([`capture_preview`](Self::capture_preview)) is never a frame.
    fn frame_producer(&self) -> Option<Rc<dyn IWebViewFrameProducer>> {
        None
    }
}

/// Makes the engine of a control.
pub trait IWebViewEngineFactory {
    /// Makes an engine whose view is a child of `parent`. It reports
    /// [`initialized`](IWebViewEngineEvents::initialized) once, after this call has returned.
    fn create(
        &self,
        parent: Rc<dyn IPlatformHandle>,
        events: Rc<dyn IWebViewEngineEvents>,
    ) -> Result<Rc<dyn IWebViewEngine>, WebViewError>;

    /// [`create`](Self::create) with the options of the control. A factory that does not
    /// override it makes its engine without them (see
    /// [`capabilities`](Self::capabilities)).
    fn create_with_options(
        &self,
        parent: Rc<dyn IPlatformHandle>,
        events: Rc<dyn IWebViewEngineEvents>,
        _options: &CoreWebView2EnvironmentOptions,
    ) -> Result<Rc<dyn IWebViewEngine>, WebViewError> {
        self.create(parent, events)
    }

    /// What the engines of this factory can do, before one is made.
    fn capabilities(&self) -> WebViewCapabilities {
        WebViewCapabilities::default()
    }
}
