//! Zero-dependency W3C WebDriver + Appium 2/3 HTTP/1.1 REST Server (`AppiumServer`) and
//! transport-independent protocol dispatcher (`AppiumDispatcher`).
//!
//! Speaks 100% compliant W3C WebDriver + Appium 2/3 JSON over HTTP so ANY standard client
//! (Python `appium-python-client`, WebdriverIO, Selenium, Java, C#, Appium Inspector, or Rust
//! [`crate::appium::AppiumDriver::connect`]) can drive any FerroUI application with zero hacks.

use crate::annotation::ImageBuffer;
use crate::appium::actions::{
    execute_w3c_actions, release_w3c_actions, shift_char, ActionSequence, ActionsHost, ActionsState,
};
use crate::appium::bidi::ferroui_role_to_aria;
use crate::appium::source_xml::to_appium_xml;
use crate::appium::{
    By, Capabilities, Cookie, Keys, Orientation, ScreenRecordingOptions, Timeouts,
    WebDriverErrorCode, LEGACY_ELEMENT_KEY, W3C_ELEMENT_KEY,
};
use crate::driver::{
    AndroidAdbDriver, AutomationDriver, BrowserCdpDriver, BrowserLaunchConfig, IosSimDriver,
    LaunchConfig, TcpDriver,
};
use crate::error::{AutomationError, Result};
use crate::protocol::{
    AutomationPattern, Command, ElementInfo, GamepadButton, InputCommand, KeyDeviceKind, Modifiers,
    MouseButton, NodeId, PenPhase, PenSample, PointF, TouchContact, TouchPhase, TreeKind, TreeNode,
    WindowInfo, WindowStateDto,
};
use crate::selector::{by, Selector};
use crate::video::VideoRecorder;
use crate::xpath::{
    eval_android_uiautomator, eval_ios_class_chain, eval_ios_predicate, eval_xpath_scoped,
};
use base64::Engine;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Maximum HTTP request body accepted by [`AppiumServer`] (32 MiB).
pub const MAX_HTTP_BODY_BYTES: usize = 32 * 1024 * 1024;

/// Canonical W3C WebDriver §6.2 route classification (`Valid`, `405 UnknownMethod`, `404 UnknownCommand`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RouteClass {
    Valid,
    UnknownMethod,
    UnknownCommand,
}

/// Classifies any normalized W3C WebDriver / Appium 2/3 HTTP `(method, path_segments)` pair.
pub(crate) fn classify_http_route(method: &str, segs: &[&str]) -> RouteClass {
    let allowed: Option<&[&str]> = match segs {
        ["status"] => Some(&["GET"]),
        ["sessions"] => Some(&["GET"]),
        ["session"] => Some(&["POST"]),
        ["session", _] => Some(&["GET", "DELETE"]),
        ["session", _, rest @ ..] => match rest {
            ["timeouts"] => Some(&["GET", "POST"]),
            ["title"] | ["source"] | ["screenshot"] | ["contexts"] => Some(&["GET"]),
            ["url"] | ["window"] | ["window", "rect"] | ["context"] | ["orientation"]
            | ["appium", "settings"] | ["alert", "text"] => Some(&["GET", "POST"]),
            ["back"] | ["forward"] | ["refresh"] | ["window", "new"] | ["frame"]
            | ["frame", "parent"] | ["window", "maximize"] | ["window", "minimize"]
            | ["window", "fullscreen"] | ["element"] | ["elements"]
            | ["element", _, "element"] | ["element", _, "elements"]
            | ["element", _, "click"] | ["element", _, "submit"] | ["element", _, "clear"]
            | ["element", _, "value"] | ["shadow", _, "element"] | ["shadow", _, "elements"]
            | ["appium", "start_recording_screen"] | ["appium", "stop_recording_screen"]
            | ["appium", "device", "set_clipboard"] | ["appium", "device", "get_clipboard"]
            | ["appium", "device", "press_keycode"] | ["appium", "device", "long_press_keycode"]
            | ["appium", "device", "hide_keyboard"] | ["appium", "device", "app_state"]
            | ["appium", "device", "activate_app"] | ["appium", "device", "background"]
            | ["appium", "device", "terminate_app"] | ["appium", "device", "lock"]
            | ["appium", "device", "unlock"] | ["appium", "device", "is_locked"]
            | ["alert", "accept"] | ["alert", "dismiss"]
            | ["execute", "sync"] | ["execute", "async"]
            | ["se", "log"] | ["log"] => Some(&["POST"]),
            ["window", "handles"] | ["element", "active"] | ["element", _, "selected"]
            | ["element", _, "enabled"] | ["element", _, "displayed"] | ["element", _, "text"]
            | ["element", _, "name"] | ["element", _, "rect"] | ["element", _, "location"]
            | ["element", _, "location_in_view"] | ["element", _, "size"]
            | ["element", _, "shadow"] | ["element", _, "computedrole"]
            | ["element", _, "computedlabel"] | ["element", _, "attribute", _]
            | ["element", _, "property", _] | ["element", _, "css", _]
            | ["element", _, "screenshot"] | ["appium", "device", "is_keyboard_shown"]
            | ["appium", "device", "system_time"] | ["appium", "device", "display_density"]
            | ["appium", "device", "system_bars"] | ["appium", "device", "current_activity"]
            | ["appium", "device", "current_package"]
            | ["se", "log", "types"] | ["log", "types"] => Some(&["GET"]),
            ["actions"] => Some(&["POST", "DELETE"]),
            ["cookie"] => Some(&["GET", "POST", "DELETE"]),
            ["cookie", _] => Some(&["GET", "DELETE"]),
            _ => None,
        },
        _ => None,
    };
    let Some(methods) = allowed else {
        return RouteClass::UnknownCommand;
    };
    if matches!(segs, ["session", _, "window"]) && method == "DELETE" {
        return RouteClass::Valid;
    }
    if methods.contains(&method) {
        RouteClass::Valid
    } else {
        RouteClass::UnknownMethod
    }
}

/// Result of handling one W3C WebDriver / Appium HTTP request.
#[derive(Clone, Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Value,
}

impl HttpResponse {
    pub fn ok(value: Value) -> Self {
        Self {
            status: 200,
            body: json!({ "value": value }),
        }
    }

    pub fn err(code: WebDriverErrorCode, message: impl Into<String>) -> Self {
        Self {
            status: code.http_status(),
            body: json!({
                "value": {
                    "error": code.as_str(),
                    "message": message.into(),
                    "stacktrace": ""
                }
            }),
        }
    }
}

pub(crate) struct ActiveSession<D: ?Sized = dyn AutomationDriver + Send> {
    pub(crate) driver: Box<D>,
    capabilities: Map<String, Value>,
    timeouts: Timeouts,
    current_context: String,
    pub(crate) current_url: String,
    pub(crate) active_window: Option<NodeId>,
    orientation: Orientation,
    settings: Map<String, Value>,
    clipboard: String,
    pub(crate) cookies: Vec<Cookie>,
    locked: bool,
    known_elements: HashSet<NodeId>,
    actions_state: ActionsState,
    recorder: Option<VideoRecorder>,
    recording_opts: ScreenRecordingOptions,
    last_frame_capture: Instant,
    log_cursor: u64,
}

impl<D: AutomationDriver + ?Sized> ActiveSession<D> {
    pub(crate) fn new(driver: Box<D>, capabilities: Map<String, Value>) -> Self {
        let mut timeouts = Timeouts::default();
        if let Some(t) = capabilities.get("timeouts").and_then(Value::as_object) {
            if let Some(v) = t.get("implicit").and_then(Value::as_u64) {
                timeouts.implicit = v;
            }
            if let Some(v) = t.get("pageLoad").and_then(Value::as_u64) {
                timeouts.page_load = v;
            }
            if let Some(v) = t.get("script") {
                if v.is_null() {
                    timeouts.script = None;
                } else if let Some(ms) = v.as_u64() {
                    timeouts.script = Some(ms);
                }
            }
        }
        let mut settings = Map::new();
        for (k, v) in &capabilities {
            if let Some(rest) = k.strip_prefix("appium:settings[") {
                if let Some(name) = rest.strip_suffix(']') {
                    settings.insert(name.to_owned(), v.clone());
                }
            }
        }
        Self {
            driver,
            capabilities,
            timeouts,
            current_context: "NATIVE_APP".to_owned(),
            current_url: "ferroui://app/".to_owned(),
            active_window: None,
            orientation: Orientation::Landscape,
            settings,
            clipboard: String::new(),
            cookies: Vec::new(),
            locked: false,
            known_elements: HashSet::new(),
            actions_state: ActionsState::default(),
            recorder: None,
            recording_opts: ScreenRecordingOptions::default(),
            last_frame_capture: Instant::now(),
            log_cursor: 0,
        }
    }

    fn snapshot_max_depth(&self) -> usize {
        self.settings
            .get("snapshotMaxDepth")
            .and_then(Value::as_u64)
            .map(|v| (v as usize).clamp(4, 256))
            .unwrap_or(128)
    }

    pub(crate) fn remember_element(&mut self, id: NodeId) -> Value {
        self.known_elements.insert(id);
        element_ref_json(id)
    }

    fn resolve_element_strict(&mut self, node_id: NodeId) -> std::result::Result<ElementInfo, HttpResponse> {
        match self.get_element(node_id) {
            Ok(el) => Ok(el),
            Err(err) => {
                if self.known_elements.contains(&node_id) {
                    Err(HttpResponse::err(
                        WebDriverErrorCode::StaleElementReference,
                        format!("element '{node_id}' is no longer attached to the active UI tree"),
                    ))
                } else {
                    Err(automation_err_to_w3c(err))
                }
            }
        }
    }

    fn maybe_record_frame(&mut self, label: Option<&str>) {
        if self.recorder.is_none() {
            return;
        }
        let min_interval = Duration::from_millis(
            (1000 / u64::from(self.recording_opts.frame_rate.unwrap_or(5).clamp(1, 30))).max(33),
        );
        if self.last_frame_capture.elapsed() < min_interval && label.is_none() {
            return;
        }
        if let Ok(img) = self.driver.capture_screenshot(1.0) {
            if let Some(rec) = self.recorder.as_mut() {
                let delay = (1000 / self.recording_opts.frame_rate.unwrap_or(5).clamp(1, 30)) as u16;
                rec.push_frame(img, delay.max(60), label.map(ToOwned::to_owned), &[], 1.0);
                self.last_frame_capture = Instant::now();
            }
        }
    }

    pub(crate) fn pump(&mut self) {
        let ok = self
            .driver
            .send(Command::PumpFrame {
                window_id: self.active_window,
            })
            .is_ok();
        if !ok || self.driver.driver_name() == "headless" {
            self.driver.pump();
        }
    }

    pub(crate) fn windows(&mut self) -> Result<Vec<WindowInfo>> {
        let val = self.driver.send(Command::ListWindows)?;
        Ok(serde_json::from_value(val)?)
    }

    pub(crate) fn active_window_info(&mut self) -> Result<WindowInfo> {
        let wins = self.windows()?;
        if let Some(id) = self.active_window {
            if let Some(w) = wins.iter().find(|w| w.node_id == id) {
                return Ok(w.clone());
            }
        }
        wins.into_iter().next().ok_or_else(|| {
            AutomationError::not_found("no open FerroUI window in active session")
        })
    }

    fn fetch_flat_one(
        &mut self,
        window_id: Option<NodeId>,
        root_id: Option<NodeId>,
        max_depth: usize,
    ) -> Result<Option<TreeNode>> {
        let val = self.driver.send(Command::GetFlatTree {
            window_id,
            root_id,
            tree: TreeKind::Visual,
            max_depth,
        })?;
        let flat: Vec<crate::protocol::FlatTreeNode> = serde_json::from_value(val)?;
        Ok(TreeNode::from_flat(flat))
    }

    fn fetch_tree(&mut self, root_id: Option<NodeId>) -> Result<Vec<TreeNode>> {
        let max_depth = self.snapshot_max_depth();
        if root_id.is_some() {
            return Ok(self
                .fetch_flat_one(self.active_window, root_id, max_depth)?
                .into_iter()
                .collect());
        }
        let mut roots = Vec::new();
        if let Some(primary) = self.fetch_flat_one(self.active_window, None, max_depth)? {
            let primary_id = Some(primary.info.window_id);
            roots.push(primary);
            // Also include any open PopupRoots (flyouts, context menus, tooltips, dropdowns) so
            // Appium `GET /source`, XPath, UiAutomator, and iOS Predicate inspect popup trees cleanly.
            if let Ok(wins) = self.windows() {
                for w in wins {
                    if w.is_popup && Some(w.node_id) != primary_id {
                        if let Ok(Some(node)) =
                            self.fetch_flat_one(Some(w.node_id), None, max_depth.min(64))
                        {
                            roots.push(node);
                        }
                    }
                }
            }
        }
        Ok(roots)
    }

    pub(crate) fn find_by_once(&mut self, strategy: &By, root_id: Option<NodeId>) -> Result<Vec<ElementInfo>> {
        match strategy {
            By::XPath(expr) => {
                let roots = self.fetch_tree(root_id)?;
                eval_xpath_scoped(&roots, expr, root_id.is_some())
            }
            By::AndroidUiAutomator(expr) => {
                let roots = self.fetch_tree(root_id)?;
                eval_android_uiautomator(&roots, expr)
            }
            By::IosPredicateString(expr) => {
                let roots = self.fetch_tree(root_id)?;
                eval_ios_predicate(&roots, expr)
            }
            By::IosClassChain(expr) => {
                let roots = self.fetch_tree(root_id)?;
                eval_ios_class_chain(&roots, expr)
            }
            _ => {
                let sel = by_to_selector(strategy)?;
                let val = self.driver.send(Command::Find {
                    selector: sel,
                    window_id: self.active_window,
                    root_id,
                    tree: TreeKind::Visual,
                    limit: 256,
                })?;
                Ok(serde_json::from_value(val)?)
            }
        }
    }

    fn find_by_with_implicit_wait(
        &mut self,
        strategy: &By,
        root_id: Option<NodeId>,
    ) -> Result<Vec<ElementInfo>> {
        let deadline = Instant::now() + Duration::from_millis(self.timeouts.implicit);
        loop {
            let found = self.find_by_once(strategy, root_id)?;
            if !found.is_empty() || Instant::now() >= deadline {
                return Ok(found);
            }
            self.pump();
            thread::sleep(Duration::from_millis(25));
        }
    }

    pub(crate) fn get_element(&mut self, node_id: NodeId) -> Result<ElementInfo> {
        let val = self.driver.send(Command::GetElement { node_id })?;
        Ok(serde_json::from_value(val)?)
    }

    pub(crate) fn run_actions(&mut self, sequences: &[ActionSequence]) -> Result<()> {
        let active_win = self.active_window;
        let mut state = std::mem::take(&mut self.actions_state);
        struct SessionActionsHost<'a, D: AutomationDriver + ?Sized> {
            driver: &'a mut Box<D>,
            active_window: Option<NodeId>,
        }
        impl<D: AutomationDriver + ?Sized> ActionsHost for SessionActionsHost<'_, D> {
            fn resolve_element_center(&mut self, element_id: &str) -> Result<PointF> {
                let nid = parse_node_id(element_id)?;
                let val = self.driver.send(Command::GetElement { node_id: nid })?;
                let el: ElementInfo = serde_json::from_value(val)?;
                Ok(el.bounds.center())
            }
            fn dispatch_input(&mut self, node_id: Option<NodeId>, input: InputCommand) -> Result<()> {
                self.driver.send(Command::DispatchInput {
                    window_id: self.active_window,
                    node_id,
                    input,
                })?;
                Ok(())
            }
        }
        let mut host = SessionActionsHost {
            driver: &mut self.driver,
            active_window: active_win,
        };
        let res = execute_w3c_actions(sequences, &mut state, &mut host);
        self.actions_state = state;
        res
    }

    pub(crate) fn release_actions(&mut self) -> Result<()> {
        let active_win = self.active_window;
        let mut state = std::mem::take(&mut self.actions_state);
        struct ReleaseHost<'a, D: AutomationDriver + ?Sized> {
            driver: &'a mut Box<D>,
            active_window: Option<NodeId>,
        }
        impl<D: AutomationDriver + ?Sized> ActionsHost for ReleaseHost<'_, D> {
            fn resolve_element_center(&mut self, element_id: &str) -> Result<PointF> {
                let nid = parse_node_id(element_id)?;
                let val = self.driver.send(Command::GetElement { node_id: nid })?;
                let el: ElementInfo = serde_json::from_value(val)?;
                Ok(el.bounds.center())
            }
            fn dispatch_input(&mut self, node_id: Option<NodeId>, input: InputCommand) -> Result<()> {
                self.driver.send(Command::DispatchInput {
                    window_id: self.active_window,
                    node_id,
                    input,
                })?;
                Ok(())
            }
        }
        let mut host = ReleaseHost {
            driver: &mut self.driver,
            active_window: active_win,
        };
        let res = release_w3c_actions(&mut state, &mut host);
        self.actions_state = state;
        res
    }
}

/// Single-threaded W3C WebDriver + Appium dispatcher for direct in-process sessions (including
/// `!Send` UI-thread [`crate::headless::HeadlessDriver`]), sharing 100% identical protocol logic
/// with [`AppiumServer`].
pub struct LocalAppiumDispatcher {
    sessions: std::cell::RefCell<HashMap<String, ActiveSession<dyn AutomationDriver>>>,
    next_id: AtomicU64,
}

impl Default for LocalAppiumDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalAppiumDispatcher {
    pub fn new() -> Self {
        Self {
            sessions: std::cell::RefCell::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        }
    }

    pub fn attach_driver(
        &self,
        driver: Box<dyn AutomationDriver>,
        capabilities: Capabilities,
    ) -> String {
        let seq = self.next_id.fetch_add(1, Ordering::Relaxed);
        let id = format!("ferroui-local-{seq:04x}");
        let mut caps = capabilities.always_match;
        caps.entry("platformName".to_owned())
            .or_insert_with(|| Value::String(std::env::consts::OS.to_owned()));
        caps.entry("appium:automationName".to_owned())
            .or_insert_with(|| Value::String("FerroUI".to_owned()));
        caps.insert(
            "ferroui:driver".to_owned(),
            Value::String(driver.driver_name().to_owned()),
        );
        self.sessions
            .borrow_mut()
            .insert(id.clone(), ActiveSession::new(driver, caps));
        id
    }

    pub fn dispatch(&self, method: &str, raw_path: &str, body: Value) -> HttpResponse {
        let path_no_q = raw_path.split('?').next().unwrap_or(raw_path);
        let path = path_no_q.strip_prefix("/wd/hub").unwrap_or(path_no_q);
        let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

        match classify_http_route(method, &segs) {
            RouteClass::UnknownCommand => {
                return HttpResponse::err(
                    WebDriverErrorCode::UnknownCommand,
                    format!("unknown WebDriver command: {method} {raw_path}"),
                );
            }
            RouteClass::UnknownMethod => {
                return HttpResponse::err(
                    WebDriverErrorCode::UnknownMethod,
                    format!("HTTP method {method} not allowed for {raw_path}"),
                );
            }
            RouteClass::Valid => {}
        }

        match (method, segs.as_slice()) {
            ("GET", ["status"]) => HttpResponse::ok(json!({
                "ready": true,
                "message": "FerroUI W3C WebDriver / Appium local session ready",
                "build": {
                    "version": env!("CARGO_PKG_VERSION"),
                    "automationName": "FerroUI"
                }
            })),
            ("DELETE", ["session", sid]) => {
                if self.sessions.borrow_mut().remove(*sid).is_some() {
                    HttpResponse::ok(Value::Null)
                } else {
                    HttpResponse::err(
                        WebDriverErrorCode::InvalidSessionId,
                        format!("no session with id '{sid}'"),
                    )
                }
            }
            (_, ["session", sid, rest @ ..]) => {
                let mut map = self.sessions.borrow_mut();
                let Some(sess) = map.get_mut(*sid) else {
                    return HttpResponse::err(
                        WebDriverErrorCode::InvalidSessionId,
                        format!("no session with id '{sid}'"),
                    );
                };
                match handle_session_command(sess, method, rest, body) {
                    Ok(resp) => resp,
                    Err(err) => automation_err_to_w3c(err),
                }
            }
            _ => HttpResponse::err(
                WebDriverErrorCode::UnknownCommand,
                format!("unknown WebDriver command: {method} {raw_path}"),
            ),
        }
    }
}

/// Pluggable factory invoked by [`AppiumDispatcher`] when creating a new WebDriver/BiDi session.
pub type DriverFactory =
    Arc<dyn Fn(&Map<String, Value>) -> Result<Box<dyn AutomationDriver + Send>> + Send + Sync>;

type SharedSession = Arc<Mutex<ActiveSession<dyn AutomationDriver + Send>>>;

/// Thread-safe W3C WebDriver (Classic + BiDi) + Appium 2/3 state machine backing [`AppiumServer`].
pub struct AppiumDispatcher {
    sessions: Mutex<HashMap<String, SharedSession>>,
    next_id: AtomicU64,
    default_caps: Mutex<Option<Map<String, Value>>>,
    driver_factory: Mutex<Option<DriverFactory>>,
    server_addr: Mutex<Option<SocketAddr>>,
    allow_arbitrary_launch: AtomicBool,
    allowed_origins: Mutex<Vec<String>>,
}

impl Default for AppiumDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl AppiumDispatcher {
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            default_caps: Mutex::new(None),
            driver_factory: Mutex::new(None),
            server_addr: Mutex::new(None),
            allow_arbitrary_launch: AtomicBool::new(false),
            allowed_origins: Mutex::new(Vec::new()),
        }
    }

    /// Configures default capabilities merged into incoming sessions when clients omit target keys
    /// (e.g., standard Selenium / WebdriverIO / Puppeteer BiDi clients connecting to `ferroui-auto serve`).
    /// Target launch/connection keys present in `caps` are locked against request overrides.
    pub fn with_default_capabilities(self, caps: Capabilities) -> Self {
        if let Ok(mut guard) = self.default_caps.lock() {
            *guard = Some(caps.always_match);
        }
        self
    }

    /// Explicitly enables or disables spawning caller-specified executables (`appium:app` /
    /// `ferroui:options.app`) when the server was not pinned to a default target. Disabled by
    /// default to prevent arbitrary command execution via local HTTP/WebSocket requests.
    pub fn with_allow_arbitrary_launch(self, allow: bool) -> Self {
        self.allow_arbitrary_launch.store(allow, Ordering::Release);
        self
    }

    /// Sets whether caller capabilities may spawn arbitrary executables when no target is pinned.
    pub fn set_allow_arbitrary_launch(&self, allow: bool) {
        self.allow_arbitrary_launch.store(allow, Ordering::Release);
    }

    /// Configures additional exact HTTP/WebSocket `Origin` values allowed to connect to this server.
    pub fn with_allowed_origins(self, origins: Vec<String>) -> Self {
        if let Ok(mut guard) = self.allowed_origins.lock() {
            *guard = origins;
        }
        self
    }

    pub(crate) fn is_origin_allowed(&self, origin: &str, bound_port: u16) -> bool {
        if is_same_origin_loopback(origin, bound_port)
            || origin == "devtools://devtools"
            || origin == "chrome-devtools://devtools"
        {
            return true;
        }
        self.allowed_origins
            .lock()
            .ok()
            .is_some_and(|list| list.iter().any(|allowed| allowed == origin))
    }

    /// Configures a custom [`DriverFactory`] used whenever `POST /session` or BiDi `session.new` runs.
    pub fn with_driver_factory(self, factory: DriverFactory) -> Self {
        if let Ok(mut guard) = self.driver_factory.lock() {
            *guard = Some(factory);
        }
        self
    }

    /// Records the bound server address used to construct `webSocketUrl` in session capabilities.
    pub fn set_server_addr(&self, addr: SocketAddr) {
        if let Ok(mut guard) = self.server_addr.lock() {
            *guard = Some(addr);
        }
    }

    /// Attaches an already-constructed thread-safe FerroUI [`AutomationDriver`] as an
    /// Appium/WebDriver session and returns its newly allocated `sessionId`.
    pub fn attach_driver(
        &self,
        driver: Box<dyn AutomationDriver + Send>,
        capabilities: Capabilities,
    ) -> String {
        let id = self.alloc_session_id();
        let mut caps = capabilities.always_match;
        caps.entry("platformName".to_owned())
            .or_insert_with(|| Value::String(std::env::consts::OS.to_owned()));
        caps.entry("browserName".to_owned())
            .or_insert_with(|| Value::String("ferroui".to_owned()));
        caps.entry("browserVersion".to_owned())
            .or_insert_with(|| Value::String(env!("CARGO_PKG_VERSION").to_owned()));
        caps.entry("appium:automationName".to_owned())
            .or_insert_with(|| Value::String("FerroUI".to_owned()));
        caps.insert(
            "ferroui:driver".to_owned(),
            Value::String(driver.driver_name().to_owned()),
        );
        let session = Arc::new(Mutex::new(ActiveSession::new(driver, caps)));
        if let Ok(mut map) = self.sessions.lock() {
            map.insert(id.clone(), session);
        }
        id
    }

    pub(crate) fn with_session_mut<T, F>(&self, sid: &str, f: F) -> std::result::Result<T, String>
    where
        F: FnOnce(&mut ActiveSession<dyn AutomationDriver + Send>) -> T,
    {
        let sess_arc = {
            let map = self
                .sessions
                .lock()
                .map_err(|_| "session lock poisoned".to_owned())?;
            map.get(sid)
                .cloned()
                .ok_or_else(|| format!("no session with id '{sid}'"))?
        };
        let mut sess = sess_arc
            .lock()
            .map_err(|_| "session lock poisoned".to_owned())?;
        Ok(f(&mut sess))
    }

    pub(crate) fn remove_session(&self, sid: &str) -> bool {
        let removed = self
            .sessions
            .lock()
            .ok()
            .and_then(|mut map| map.remove(sid));
        removed.is_some()
    }

    /// Removes and drops all active sessions (closing any launched child applications).
    pub fn clear_sessions(&self) {
        let drained: Vec<SharedSession> = self
            .sessions
            .lock()
            .ok()
            .map(|mut map| map.drain().map(|(_, s)| s).collect())
            .unwrap_or_default();
        drop(drained);
    }

    pub(crate) fn has_session(&self, sid: &str) -> bool {
        self.sessions
            .lock()
            .map(|map| map.contains_key(sid))
            .unwrap_or(false)
    }

    pub(crate) fn create_session_from_merged_caps_with_host(
        &self,
        mut caps: Map<String, Value>,
        force_bidi: bool,
        host_header: Option<&str>,
    ) -> std::result::Result<(String, Map<String, Value>), (WebDriverErrorCode, String)> {
        let mut server_pinned_target = false;
        if let Ok(guard) = self.default_caps.lock() {
            if let Some(defaults) = guard.as_ref() {
                server_pinned_target = caps_specify_target(defaults);
                if server_pinned_target {
                    validate_request_against_locked_defaults(&caps, defaults)?;
                }
                for (k, v) in defaults {
                    if k == "ferroui:options" {
                        match (caps.get_mut("ferroui:options"), v.as_object()) {
                            (Some(Value::Object(existing)), Some(def_obj)) => {
                                for (dk, dv) in def_obj {
                                    if server_pinned_target && is_locked_target_option_key(dk) {
                                        existing.insert(dk.clone(), dv.clone());
                                    } else {
                                        existing.entry(dk.clone()).or_insert_with(|| dv.clone());
                                    }
                                }
                            }
                            (_, _) => {
                                caps.insert(k.clone(), v.clone());
                            }
                        }
                    } else if server_pinned_target && is_locked_top_level_target_key(k) {
                        caps.insert(k.clone(), v.clone());
                    } else {
                        caps.entry(k.clone()).or_insert_with(|| v.clone());
                    }
                }
            }
        }

        let cap_bidi = match caps.get("webSocketUrl") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => {
                return Err((
                    WebDriverErrorCode::InvalidArgument,
                    "capability `webSocketUrl` must be a boolean".to_owned(),
                ));
            }
        };
        let want_bidi = force_bidi || cap_bidi;

        let factory = self
            .driver_factory
            .lock()
            .ok()
            .and_then(|g| g.clone());
        let driver_res = match factory {
            Some(f) => f(&caps),
            None => {
                if !server_pinned_target
                    && caps_request_process_launch(&caps)
                    && !self.allow_arbitrary_launch.load(Ordering::Acquire)
                {
                    return Err((
                        WebDriverErrorCode::SessionNotCreated,
                        "arbitrary binary launch is disabled; start `ferroui-auto serve` with `--app <exe>` (pinned target) or `--allow-arbitrary-launch`".to_owned(),
                    ));
                }
                create_driver_from_capabilities(&caps)
            }
        };
        let driver = driver_res.map_err(|err| {
            (
                WebDriverErrorCode::SessionNotCreated,
                format!("failed to start FerroUI session: {err}"),
            )
        })?;

        let sid = self.alloc_session_id();

        let mut final_caps = caps;
        final_caps
            .entry("platformName".to_owned())
            .or_insert_with(|| Value::String(std::env::consts::OS.to_owned()));
        final_caps
            .entry("browserName".to_owned())
            .or_insert_with(|| Value::String("ferroui".to_owned()));
        final_caps
            .entry("browserVersion".to_owned())
            .or_insert_with(|| Value::String(env!("CARGO_PKG_VERSION").to_owned()));
        final_caps
            .entry("appium:automationName".to_owned())
            .or_insert_with(|| Value::String("FerroUI".to_owned()));
        final_caps.insert(
            "ferroui:driver".to_owned(),
            Value::String(driver.driver_name().to_owned()),
        );
        if want_bidi {
            let bound = self.server_addr.lock().ok().and_then(|g| *g);
            let addr_str = host_header
                .map(str::trim)
                .filter(|h| match bound {
                    Some(addr) => is_allowed_loopback_host_port(h, addr.port()),
                    None => is_loopback_host_with_any_port(h),
                })
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| {
                    bound
                        .map(|a| a.to_string())
                        .unwrap_or_else(|| "127.0.0.1:4723".to_owned())
                });
            final_caps.insert(
                "webSocketUrl".to_owned(),
                Value::String(format!("ws://{addr_str}/session/{sid}")),
            );
        } else {
            final_caps.remove("webSocketUrl");
        }
        let cdp_url = final_caps
            .get("ferroui:cdpEndpoint")
            .and_then(Value::as_str)
            .or_else(|| {
                final_caps
                    .get("ferroui:options")
                    .and_then(|o| o.get("cdpEndpoint"))
                    .and_then(Value::as_str)
            })
            .map(ToOwned::to_owned);
        if let Some(cdp) = cdp_url {
            final_caps.insert("se:cdp".to_owned(), Value::String(cdp));
            final_caps.insert("se:cdpVersion".to_owned(), Value::String("1.3".to_owned()));
        }

        let ret_caps = final_caps.clone();
        let mut map = self
            .sessions
            .lock()
            .map_err(|_| (WebDriverErrorCode::UnknownError, "session lock poisoned".to_owned()))?;
        map.insert(
            sid.clone(),
            Arc::new(Mutex::new(ActiveSession::new(driver, final_caps))),
        );
        Ok((sid, ret_caps))
    }

    fn alloc_session_id(&self) -> String {
        let seq = self.next_id.fetch_add(1, Ordering::Relaxed);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        format!("ferroui-{ts:x}-{seq:04x}")
    }

    /// Dispatches one W3C WebDriver / Appium REST request (`method`, `path`, `body`).
    pub fn dispatch(&self, method: &str, raw_path: &str, body: Value) -> HttpResponse {
        self.dispatch_with_host(method, raw_path, body, None)
    }

    pub(crate) fn dispatch_with_host(
        &self,
        method: &str,
        raw_path: &str,
        body: Value,
        host_header: Option<&str>,
    ) -> HttpResponse {
        // Strip optional query string & Appium v1 `/wd/hub` legacy prefix cleanly.
        let path_no_q = raw_path.split('?').next().unwrap_or(raw_path);
        let path = path_no_q.strip_prefix("/wd/hub").unwrap_or(path_no_q);
        let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

        match classify_http_route(method, &segs) {
            RouteClass::UnknownCommand => {
                return HttpResponse::err(
                    WebDriverErrorCode::UnknownCommand,
                    format!("unknown WebDriver command: {method} {raw_path}"),
                );
            }
            RouteClass::UnknownMethod => {
                return HttpResponse::err(
                    WebDriverErrorCode::UnknownMethod,
                    format!("HTTP method {method} not allowed for {raw_path}"),
                );
            }
            RouteClass::Valid => {}
        }

        match (method, segs.as_slice()) {
            ("GET", ["status"]) => HttpResponse::ok(json!({
                "ready": true,
                "message": "FerroUI W3C WebDriver (Classic + BiDi) / Appium server ready",
                "build": {
                    "version": env!("CARGO_PKG_VERSION"),
                    "automationName": "FerroUI"
                }
            })),

            ("GET", ["sessions"]) => {
                let entries: Vec<(String, SharedSession)> = {
                    let Ok(map) = self.sessions.lock() else {
                        return HttpResponse::err(
                            WebDriverErrorCode::UnknownError,
                            "session lock poisoned",
                        );
                    };
                    map.iter().map(|(id, s)| (id.clone(), s.clone())).collect()
                };
                let mut list = Vec::with_capacity(entries.len());
                for (id, s_arc) in entries {
                    if let Ok(s) = s_arc.lock() {
                        list.push(json!({ "id": id, "capabilities": s.capabilities }));
                    }
                }
                HttpResponse::ok(Value::Array(list))
            }

            ("POST", ["session"]) => self.handle_new_session(body, host_header),

            (_, ["session", sid, rest @ ..]) => self.handle_session_route(method, sid, rest, body),

            _ => HttpResponse::err(
                WebDriverErrorCode::UnknownCommand,
                format!("unknown WebDriver command: {method} {raw_path}"),
            ),
        }
    }

    fn handle_new_session(&self, body: Value, host_header: Option<&str>) -> HttpResponse {
        let caps = match merge_w3c_capabilities(&body) {
            Ok(c) => c,
            Err(msg) => {
                return HttpResponse::err(WebDriverErrorCode::InvalidArgument, msg);
            }
        };
        match self.create_session_from_merged_caps_with_host(caps, false, host_header) {
            Ok((sid, ret_caps)) => HttpResponse::ok(json!({
                "sessionId": sid,
                "capabilities": Value::Object(ret_caps)
            })),
            Err((code, msg)) => HttpResponse::err(code, msg),
        }
    }

    fn handle_session_route(
        &self,
        method: &str,
        sid: &str,
        rest: &[&str],
        body: Value,
    ) -> HttpResponse {
        if method == "DELETE" && rest.is_empty() {
            let removed = {
                let Ok(mut map) = self.sessions.lock() else {
                    return HttpResponse::err(
                        WebDriverErrorCode::UnknownError,
                        "session lock poisoned",
                    );
                };
                map.remove(sid)
            };
            if removed.is_some() {
                return HttpResponse::ok(Value::Null);
            }
            return HttpResponse::err(
                WebDriverErrorCode::InvalidSessionId,
                format!("no session with id '{sid}'"),
            );
        }

        let sess_arc = {
            let Ok(map) = self.sessions.lock() else {
                return HttpResponse::err(WebDriverErrorCode::UnknownError, "session lock poisoned");
            };
            let Some(s) = map.get(sid) else {
                return HttpResponse::err(
                    WebDriverErrorCode::InvalidSessionId,
                    format!("no session with id '{sid}'"),
                );
            };
            s.clone()
        };

        let Ok(mut sess) = sess_arc.lock() else {
            return HttpResponse::err(WebDriverErrorCode::UnknownError, "session lock poisoned");
        };

        match handle_session_command(&mut *sess, method, rest, body) {
            Ok(resp) => resp,
            Err(err) => automation_err_to_w3c(err),
        }
    }
}

fn handle_session_command<D: AutomationDriver + ?Sized>(
    sess: &mut ActiveSession<D>,
    method: &str,
    rest: &[&str],
    body: Value,
) -> Result<HttpResponse> {
    match (method, rest) {
        ("GET", []) => Ok(HttpResponse::ok(Value::Object(sess.capabilities.clone()))),

        // ---------------------------------------------------------------------
        // Timeouts
        // ---------------------------------------------------------------------
        ("GET", ["timeouts"]) => Ok(HttpResponse::ok(serde_json::to_value(sess.timeouts)?)),
        ("POST", ["timeouts"]) => {
            const MAX_JS_SAFE_INT: u64 = 9_007_199_254_740_991;
            let Some(obj) = body.as_object() else {
                return Ok(HttpResponse::err(
                    WebDriverErrorCode::InvalidArgument,
                    "POST /timeouts requires a JSON object",
                ));
            };
            let mut next = sess.timeouts;
            for (k, v) in obj {
                match k.as_str() {
                    "implicit" => {
                        let Some(ms) = v.as_u64().filter(|&n| n <= MAX_JS_SAFE_INT) else {
                            return Ok(HttpResponse::err(
                                WebDriverErrorCode::InvalidArgument,
                                "timeouts.implicit must be a non-negative integer",
                            ));
                        };
                        next.implicit = ms;
                    }
                    "pageLoad" => {
                        let Some(ms) = v.as_u64().filter(|&n| n <= MAX_JS_SAFE_INT) else {
                            return Ok(HttpResponse::err(
                                WebDriverErrorCode::InvalidArgument,
                                "timeouts.pageLoad must be a non-negative integer",
                            ));
                        };
                        next.page_load = ms;
                    }
                    "script" => {
                        if v.is_null() {
                            next.script = None;
                        } else if let Some(ms) = v.as_u64().filter(|&n| n <= MAX_JS_SAFE_INT) {
                            next.script = Some(ms);
                        } else {
                            return Ok(HttpResponse::err(
                                WebDriverErrorCode::InvalidArgument,
                                "timeouts.script must be null or a non-negative integer",
                            ));
                        }
                    }
                    _ => {}
                }
            }
            sess.timeouts = next;
            Ok(HttpResponse::ok(Value::Null))
        }

        // ---------------------------------------------------------------------
        // Navigation, Title, Page Source
        // ---------------------------------------------------------------------
        ("GET", ["title"]) => {
            let win = sess.active_window_info()?;
            Ok(HttpResponse::ok(Value::String(
                win.title.unwrap_or_default(),
            )))
        }
        ("GET", ["url"]) => Ok(HttpResponse::ok(Value::String(sess.current_url.clone()))),
        ("POST", ["url"]) => {
            let url = body
                .get("url")
                .and_then(Value::as_str)
                .ok_or_else(|| AutomationError::invalid_input("POST /url requires string `url`"))?;
            sess.current_url = url.to_owned();
            // Support FerroUI app routes (`ferroui://tab/...`, `ferroui://page/...`, or bare header)
            // consistently with W3C WebDriver BiDi `browsingContext.navigate`.
            let target = url
                .strip_prefix("ferroui://page/")
                .or_else(|| url.strip_prefix("ferroui://tab/"))
                .or_else(|| url.strip_prefix("ferroui://"))
                .unwrap_or(url);
            if sess
                .driver
                .send(Command::InvokeAction {
                    name: "ferroui.navigate".to_owned(),
                    args: json!({ "url": url, "header": target }),
                })
                .is_err()
            {
                let _ = sess.driver.send(Command::InvokeAction {
                    name: "catalog.navigate".to_owned(),
                    args: json!({ "header": target, "url": url }),
                });
            }
            sess.pump();
            sess.maybe_record_frame(Some(&format!("Navigate: {target}")));
            Ok(HttpResponse::ok(Value::Null))
        }
        ("POST", ["back"]) => {
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::KeyPress {
                    key: "BrowserBack".to_owned(),
                    physical_key: None,
                    modifiers: Modifiers::NONE,
                    device: KeyDeviceKind::Keyboard,
                },
            })?;
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        ("POST", ["forward"]) => {
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::KeyPress {
                    key: "BrowserForward".to_owned(),
                    physical_key: None,
                    modifiers: Modifiers::NONE,
                    device: KeyDeviceKind::Keyboard,
                },
            })?;
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        ("POST", ["refresh"]) => {
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        ("GET", ["source"]) => {
            let roots = sess.fetch_tree(None)?;
            Ok(HttpResponse::ok(Value::String(to_appium_xml(&roots))))
        }

        // ---------------------------------------------------------------------
        // Window Management
        // ---------------------------------------------------------------------
        ("GET", ["window"]) => {
            let win = sess.active_window_info()?;
            Ok(HttpResponse::ok(Value::String(win.node_id.to_string())))
        }
        ("GET", ["window", "handles"]) => {
            let wins = sess.windows()?;
            let handles: Vec<Value> = wins
                .into_iter()
                .map(|w| Value::String(w.node_id.to_string()))
                .collect();
            Ok(HttpResponse::ok(Value::Array(handles)))
        }
        ("POST", ["window"]) => {
            let handle = body
                .get("handle")
                .and_then(Value::as_str)
                .ok_or_else(|| AutomationError::invalid_input("missing `handle`"))?;
            let id: NodeId = handle
                .parse()
                .map_err(|_| AutomationError::invalid_input(format!("invalid handle '{handle}'")))?;
            let wins = sess.windows()?;
            if wins.iter().any(|w| w.node_id == id) {
                let _ = sess.driver.send(Command::ActivateWindow {
                    window_id: Some(id),
                });
                sess.active_window = Some(id);
                sess.pump();
                Ok(HttpResponse::ok(Value::Null))
            } else {
                Ok(HttpResponse::err(
                    WebDriverErrorCode::NoSuchWindow,
                    format!("window '{handle}' does not exist"),
                ))
            }
        }
        ("DELETE", ["window"]) => {
            let target = sess
                .active_window
                .or_else(|| sess.windows().ok().and_then(|w| w.first().map(|x| x.node_id)));
            if let Some(id) = target {
                let _ = sess.driver.send(Command::CloseWindow {
                    window_id: Some(id),
                });
                sess.pump();
            }
            sess.active_window = None;
            let remaining: Vec<Value> = sess
                .windows()
                .unwrap_or_default()
                .into_iter()
                .map(|w| Value::String(w.node_id.to_string()))
                .collect();
            Ok(HttpResponse::ok(Value::Array(remaining)))
        }
        ("POST", ["window", "new"]) => {
            let kind = body
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("window");
            let win = sess.active_window_info()?;
            Ok(HttpResponse::ok(json!({
                "handle": win.node_id.to_string(),
                "type": kind
            })))
        }
        ("POST", ["frame"]) => {
            let id = body.get("id");
            if id.is_none() || id == Some(&Value::Null) {
                Ok(HttpResponse::ok(Value::Null))
            } else {
                Ok(HttpResponse::err(
                    WebDriverErrorCode::NoSuchFrame,
                    format!("no frame matching {id:?}"),
                ))
            }
        }
        ("POST", ["frame", "parent"]) => Ok(HttpResponse::ok(Value::Null)),
        ("GET", ["window", "rect"]) => {
            let win = sess.active_window_info()?;
            let origin = win.screen_origin.unwrap_or_default();
            Ok(HttpResponse::ok(json!({
                "x": origin.x,
                "y": origin.y,
                "width": win.bounds.width,
                "height": win.bounds.height
            })))
        }
        ("POST", ["window", "rect"]) => {
            let Some(obj) = body.as_object() else {
                return Ok(HttpResponse::err(
                    WebDriverErrorCode::InvalidArgument,
                    "POST /window/rect requires a JSON object",
                ));
            };
            let parse_opt_num = |key: &str| -> std::result::Result<Option<f64>, HttpResponse> {
                match obj.get(key) {
                    None | Some(Value::Null) => Ok(None),
                    Some(v) => v.as_f64().filter(|n| n.is_finite()).map(Some).ok_or_else(|| {
                        HttpResponse::err(
                            WebDriverErrorCode::InvalidArgument,
                            format!("window rect `{key}` must be a finite number or null"),
                        )
                    }),
                }
            };
            let x = match parse_opt_num("x") {
                Ok(v) => v,
                Err(r) => return Ok(r),
            };
            let y = match parse_opt_num("y") {
                Ok(v) => v,
                Err(r) => return Ok(r),
            };
            let w_opt = match parse_opt_num("width") {
                Ok(v) => v,
                Err(r) => return Ok(r),
            };
            let h_opt = match parse_opt_num("height") {
                Ok(v) => v,
                Err(r) => return Ok(r),
            };
            if w_opt.is_some_and(|w| w < 1.0) || h_opt.is_some_and(|h| h < 1.0) {
                return Ok(HttpResponse::err(
                    WebDriverErrorCode::InvalidArgument,
                    "window rect `width` and `height` must be >= 1",
                ));
            }
            let cur = sess.active_window_info()?;
            let w = w_opt.unwrap_or(cur.bounds.width);
            let h = h_opt.unwrap_or(cur.bounds.height);
            sess.driver.send(Command::SetWindowBounds {
                window_id: Some(cur.node_id),
                x,
                y,
                width: w,
                height: h,
            })?;
            sess.pump();
            let updated = sess.active_window_info()?;
            let origin = updated.screen_origin.unwrap_or_default();
            Ok(HttpResponse::ok(json!({
                "x": origin.x,
                "y": origin.y,
                "width": updated.bounds.width,
                "height": updated.bounds.height
            })))
        }
        ("POST", ["window", "maximize"]) => {
            let _ = sess.driver.send(Command::SetWindowState {
                window_id: sess.active_window,
                state: WindowStateDto::Maximized,
            });
            sess.pump();
            let win = sess.active_window_info()?;
            Ok(HttpResponse::ok(json!({
                "x": win.screen_origin.map_or(0.0, |p| p.x),
                "y": win.screen_origin.map_or(0.0, |p| p.y),
                "width": win.bounds.width,
                "height": win.bounds.height
            })))
        }
        ("POST", ["window", "minimize"]) => {
            let _ = sess.driver.send(Command::SetWindowState {
                window_id: sess.active_window,
                state: WindowStateDto::Minimized,
            });
            sess.pump();
            let win = sess.active_window_info()?;
            Ok(HttpResponse::ok(json!({
                "x": 0.0,
                "y": 0.0,
                "width": win.bounds.width,
                "height": win.bounds.height
            })))
        }
        ("POST", ["window", "fullscreen"]) => {
            let _ = sess.driver.send(Command::SetWindowState {
                window_id: sess.active_window,
                state: WindowStateDto::FullScreen,
            });
            sess.pump();
            let win = sess.active_window_info()?;
            Ok(HttpResponse::ok(json!({
                "x": 0.0,
                "y": 0.0,
                "width": win.bounds.width,
                "height": win.bounds.height
            })))
        }

        // ---------------------------------------------------------------------
        // Appium Contexts, Orientation, Settings
        // ---------------------------------------------------------------------
        ("GET", ["context"]) => Ok(HttpResponse::ok(Value::String(
            sess.current_context.clone(),
        ))),
        ("GET", ["contexts"]) => Ok(HttpResponse::ok(json!(["NATIVE_APP", "FERROUI"]))),
        ("POST", ["context"]) => {
            let name = body
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| AutomationError::invalid_input("missing context `name`"))?;
            sess.current_context = name.to_owned();
            Ok(HttpResponse::ok(Value::Null))
        }
        ("GET", ["orientation"]) => {
            let win = sess.active_window_info()?;
            let orient = if win.bounds.height > win.bounds.width {
                Orientation::Portrait
            } else {
                Orientation::Landscape
            };
            sess.orientation = orient;
            Ok(HttpResponse::ok(serde_json::to_value(orient)?))
        }
        ("POST", ["orientation"]) => {
            if let Some(raw) = body.get("orientation").and_then(Value::as_str) {
                sess.orientation = if raw.eq_ignore_ascii_case("PORTRAIT") {
                    Orientation::Portrait
                } else {
                    Orientation::Landscape
                };
            }
            Ok(HttpResponse::ok(Value::Null))
        }
        ("GET", ["appium", "settings"]) => Ok(HttpResponse::ok(Value::Object(
            sess.settings.clone(),
        ))),
        ("POST", ["appium", "settings"]) => {
            if let Some(obj) = body.get("settings").and_then(Value::as_object) {
                for (k, v) in obj {
                    sess.settings.insert(k.clone(), v.clone());
                }
            }
            Ok(HttpResponse::ok(Value::Null))
        }

        // ---------------------------------------------------------------------
        // Element Finding (Global & Element-Scoped)
        // ---------------------------------------------------------------------
        ("POST", ["element"]) => {
            let strategy = parse_by_body(&body)?;
            let matches = sess.find_by_with_implicit_wait(&strategy, None)?;
            match matches.into_iter().next() {
                Some(el) => Ok(HttpResponse::ok(sess.remember_element(el.node_id))),
                None => Ok(HttpResponse::err(
                    WebDriverErrorCode::NoSuchElement,
                    format!("no element matching {strategy:?}"),
                )),
            }
        }
        ("POST", ["elements"]) => {
            let strategy = parse_by_body(&body)?;
            let matches = sess.find_by_with_implicit_wait(&strategy, None)?;
            let refs: Vec<Value> = matches
                .into_iter()
                .map(|el| sess.remember_element(el.node_id))
                .collect();
            Ok(HttpResponse::ok(Value::Array(refs)))
        }
        ("GET", ["element", "active"]) => {
            let val = sess.driver.send(Command::GetFocused {
                window_id: sess.active_window,
            })?;
            if val.is_null() {
                return Ok(HttpResponse::err(
                    WebDriverErrorCode::NoSuchElement,
                    "no element currently has keyboard focus",
                ));
            }
            let el: ElementInfo = serde_json::from_value(val)?;
            Ok(HttpResponse::ok(sess.remember_element(el.node_id)))
        }
        ("POST", ["element", eid, "element"]) => {
            let root = parse_node_id(eid)?;
            if let Err(resp) = sess.resolve_element_strict(root) {
                return Ok(resp);
            }
            let strategy = parse_by_body(&body)?;
            let matches = sess.find_by_with_implicit_wait(&strategy, Some(root))?;
            match matches.into_iter().next() {
                Some(el) => Ok(HttpResponse::ok(sess.remember_element(el.node_id))),
                None => Ok(HttpResponse::err(
                    WebDriverErrorCode::NoSuchElement,
                    format!("no child element under {eid} matching {strategy:?}"),
                )),
            }
        }
        ("POST", ["element", eid, "elements"]) => {
            let root = parse_node_id(eid)?;
            if let Err(resp) = sess.resolve_element_strict(root) {
                return Ok(resp);
            }
            let strategy = parse_by_body(&body)?;
            let matches = sess.find_by_with_implicit_wait(&strategy, Some(root))?;
            let refs: Vec<Value> = matches
                .into_iter()
                .map(|el| sess.remember_element(el.node_id))
                .collect();
            Ok(HttpResponse::ok(Value::Array(refs)))
        }

        // ---------------------------------------------------------------------
        // Element State, Attributes, Properties & Actions
        // ---------------------------------------------------------------------
        ("GET", ["element", eid, "selected"]) => {
            let el = match sess.resolve_element_strict(parse_node_id(eid)?) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            Ok(HttpResponse::ok(Value::Bool(
                el.selected.or(el.checked).unwrap_or(false),
            )))
        }
        ("GET", ["element", eid, "enabled"]) => {
            let el = match sess.resolve_element_strict(parse_node_id(eid)?) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            Ok(HttpResponse::ok(Value::Bool(el.enabled)))
        }
        ("GET", ["element", eid, "displayed"]) => {
            let el = match sess.resolve_element_strict(parse_node_id(eid)?) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            Ok(HttpResponse::ok(Value::Bool(
                el.visible && !el.bounds.is_empty(),
            )))
        }
        ("GET", ["element", eid, "text"]) => {
            let el = match sess.resolve_element_strict(parse_node_id(eid)?) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            let txt = el
                .text
                .or(el.automation_name)
                .or(el.value)
                .unwrap_or_default();
            Ok(HttpResponse::ok(Value::String(txt)))
        }
        ("GET", ["element", eid, "name"]) => {
            let el = match sess.resolve_element_strict(parse_node_id(eid)?) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            Ok(HttpResponse::ok(Value::String(el.type_name)))
        }
        ("GET", ["element", eid, "rect"]) => {
            let el = match sess.resolve_element_strict(parse_node_id(eid)?) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            Ok(HttpResponse::ok(json!({
                "x": el.bounds.x,
                "y": el.bounds.y,
                "width": el.bounds.width,
                "height": el.bounds.height
            })))
        }
        ("GET", ["element", eid, "location"]) | ("GET", ["element", eid, "location_in_view"]) => {
            let el = match sess.resolve_element_strict(parse_node_id(eid)?) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            Ok(HttpResponse::ok(json!({
                "x": el.bounds.x,
                "y": el.bounds.y
            })))
        }
        ("GET", ["element", eid, "size"]) => {
            let el = match sess.resolve_element_strict(parse_node_id(eid)?) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            Ok(HttpResponse::ok(json!({
                "width": el.bounds.width,
                "height": el.bounds.height
            })))
        }
        ("GET", ["element", eid, "shadow"]) => {
            if let Err(r) = sess.resolve_element_strict(parse_node_id(eid)?) {
                return Ok(r);
            }
            Ok(HttpResponse::err(
                WebDriverErrorCode::NoSuchShadowRoot,
                format!("element '{eid}' has no shadow root"),
            ))
        }
        ("POST", ["shadow", sid, "element"]) | ("POST", ["shadow", sid, "elements"]) => {
            Ok(HttpResponse::err(
                WebDriverErrorCode::NoSuchShadowRoot,
                format!("shadow root '{sid}' does not exist"),
            ))
        }

        // ---------------------------------------------------------------------
        // W3C WebDriver §14 Cookies
        // ---------------------------------------------------------------------
        ("GET", ["cookie"]) => Ok(HttpResponse::ok(serde_json::to_value(&sess.cookies)?)),
        ("GET", ["cookie", name]) => {
            let decoded = url_decode(name);
            match sess.cookies.iter().find(|c| c.name == decoded) {
                Some(c) => Ok(HttpResponse::ok(serde_json::to_value(c)?)),
                None => Ok(HttpResponse::err(
                    WebDriverErrorCode::NoSuchCookie,
                    format!("no cookie named '{decoded}'"),
                )),
            }
        }
        ("POST", ["cookie"]) => {
            let Some(raw) = body.get("cookie") else {
                return Ok(HttpResponse::err(
                    WebDriverErrorCode::InvalidArgument,
                    "POST /cookie requires `cookie` object",
                ));
            };
            let cookie: Cookie = match serde_json::from_value(raw.clone()) {
                Ok(c) => c,
                Err(e) => {
                    return Ok(HttpResponse::err(
                        WebDriverErrorCode::InvalidArgument,
                        format!("invalid cookie object: {e}"),
                    ));
                }
            };
            if cookie.name.is_empty() {
                return Ok(HttpResponse::err(
                    WebDriverErrorCode::InvalidArgument,
                    "cookie `name` must be non-empty",
                ));
            }
            sess.cookies.retain(|c| c.name != cookie.name);
            sess.cookies.push(cookie);
            Ok(HttpResponse::ok(Value::Null))
        }
        ("DELETE", ["cookie", name]) => {
            let decoded = url_decode(name);
            sess.cookies.retain(|c| c.name != decoded);
            Ok(HttpResponse::ok(Value::Null))
        }
        ("DELETE", ["cookie"]) => {
            sess.cookies.clear();
            Ok(HttpResponse::ok(Value::Null))
        }
        ("GET", ["element", eid, "computedrole"]) => {
            let el = match sess.resolve_element_strict(parse_node_id(eid)?) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            let aria = ferroui_role_to_aria(
                el.role.as_deref().unwrap_or(&el.type_name),
                &el.type_name,
            );
            Ok(HttpResponse::ok(Value::String(aria.to_owned())))
        }
        ("GET", ["element", eid, "computedlabel"]) => {
            let el = match sess.resolve_element_strict(parse_node_id(eid)?) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            Ok(HttpResponse::ok(Value::String(
                el.automation_name
                    .or(el.text)
                    .or(el.name)
                    .unwrap_or_default(),
            )))
        }
        ("GET", ["element", eid, "attribute", attr]) => {
            let node_id = parse_node_id(eid)?;
            let el = match sess.resolve_element_strict(node_id) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            let attr = url_decode(attr);
            let val = resolve_element_attribute(sess, node_id, &el, &attr);
            Ok(HttpResponse::ok(
                val.map(Value::String).unwrap_or(Value::Null),
            ))
        }
        ("GET", ["element", eid, "property", prop]) => {
            let node_id = parse_node_id(eid)?;
            let el = match sess.resolve_element_strict(node_id) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            let prop = url_decode(prop);
            let dom_val: Option<Value> = match prop.as_str() {
                "value" => Some(Value::String(
                    el.value
                        .or(el.text)
                        .or(el.range_value.map(|v| format!("{v}")))
                        .unwrap_or_default(),
                )),
                "checked" => Some(Value::Bool(el.checked.unwrap_or(false))),
                "selected" => Some(Value::Bool(el.selected.or(el.checked).unwrap_or(false))),
                "disabled" => Some(Value::Bool(!el.enabled)),
                "hidden" => Some(Value::Bool(!el.visible)),
                "textContent" | "innerText" => Some(Value::String(
                    el.text
                        .or(el.automation_name)
                        .or(el.value)
                        .unwrap_or_default(),
                )),
                "tagName" | "nodeName" => Some(Value::String(el.type_name.to_ascii_uppercase())),
                "localName" => Some(Value::String(el.type_name)),
                "id" => Some(Value::String(
                    el.automation_id.or(el.name).unwrap_or_default(),
                )),
                "className" => Some(Value::String(el.classes.join(" "))),
                "readOnly" => sess
                    .driver
                    .send(Command::GetProperty {
                        node_id,
                        name: "IsReadOnly".to_owned(),
                    })
                    .ok()
                    .and_then(|v| {
                        v.get("value")
                            .and_then(Value::as_str)
                            .map(|s| Value::Bool(s.eq_ignore_ascii_case("true")))
                    }),
                _ => None,
            };
            if let Some(v) = dom_val {
                return Ok(HttpResponse::ok(v));
            }
            let res = sess.driver.send(Command::GetProperty {
                node_id,
                name: prop,
            });
            match res {
                Ok(v) => Ok(HttpResponse::ok(v.get("value").cloned().unwrap_or(Value::Null))),
                Err(_) => Ok(HttpResponse::ok(Value::Null)),
            }
        }
        ("GET", ["element", eid, "css", prop]) => {
            let node_id = parse_node_id(eid)?;
            let el = match sess.resolve_element_strict(node_id) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            let prop = url_decode(prop);
            let low = prop.to_ascii_lowercase();
            let computed = match low.as_str() {
                "display" => Some(if el.visible { "block" } else { "none" }.to_owned()),
                "visibility" => Some(if el.visible { "visible" } else { "hidden" }.to_owned()),
                "pointer-events" => Some(if el.hittable { "auto" } else { "none" }.to_owned()),
                _ => None,
            };
            if let Some(val) = computed {
                return Ok(HttpResponse::ok(Value::String(val)));
            }
            let ferro_prop = css_to_ferroui_property(&prop);
            let val = sess
                .driver
                .send(Command::GetProperty {
                    node_id,
                    name: ferro_prop.to_owned(),
                })
                .ok()
                .and_then(|v| v.get("value").and_then(Value::as_str).map(ToOwned::to_owned))
                .unwrap_or_default();
            Ok(HttpResponse::ok(Value::String(val)))
        }
        ("POST", ["element", eid, "click"]) => {
            let node_id = parse_node_id(eid)?;
            let mut el = match sess.resolve_element_strict(node_id) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            if !el.visible || !el.enabled {
                return Ok(HttpResponse::err(
                    WebDriverErrorCode::ElementNotInteractable,
                    format!(
                        "element '{eid}' ({}) is not interactable (visible={}, enabled={})",
                        el.type_name, el.visible, el.enabled
                    ),
                ));
            }
            if !el.hittable {
                let _ = sess.driver.send(Command::InvokePattern {
                    node_id,
                    pattern: AutomationPattern::ScrollIntoView,
                });
                sess.pump();
                if let Ok(refreshed) = sess.get_element(node_id) {
                    el = refreshed;
                }
            }
            if el.bounds.is_empty() {
                return Ok(HttpResponse::err(
                    WebDriverErrorCode::ElementNotInteractable,
                    format!("element '{eid}' has zero-area bounds"),
                ));
            }
            sess.driver.send(Command::DispatchInput {
                window_id: Some(el.window_id),
                node_id: Some(node_id),
                input: InputCommand::MouseClick {
                    position: el.click_point(),
                    button: MouseButton::Left,
                    count: 1,
                    modifiers: Modifiers::NONE,
                },
            })?;
            sess.pump();
            sess.maybe_record_frame(Some(&format!("Click {}", el.name.as_deref().unwrap_or(&el.type_name))));
            Ok(HttpResponse::ok(Value::Null))
        }
        ("POST", ["element", eid, "submit"]) => {
            let node_id = parse_node_id(eid)?;
            let el = match sess.resolve_element_strict(node_id) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            let _ = sess.driver.send(Command::Focus { node_id });
            sess.driver.send(Command::DispatchInput {
                window_id: Some(el.window_id),
                node_id: Some(node_id),
                input: InputCommand::KeyPress {
                    key: "Enter".to_owned(),
                    physical_key: None,
                    modifiers: Modifiers::NONE,
                    device: KeyDeviceKind::Keyboard,
                },
            })?;
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        ("POST", ["element", eid, "clear"]) => {
            let node_id = parse_node_id(eid)?;
            let el = match sess.resolve_element_strict(node_id) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            if !el.visible || !el.enabled {
                return Ok(HttpResponse::err(
                    WebDriverErrorCode::ElementNotInteractable,
                    format!("element '{eid}' is not interactable"),
                ));
            }
            let pattern_ok = sess
                .driver
                .send(Command::InvokePattern {
                    node_id,
                    pattern: AutomationPattern::SetValue {
                        value: String::new(),
                    },
                })
                .is_ok();
            if !pattern_ok {
                let _ = sess.driver.send(Command::Focus { node_id });
                let select_all = if cfg!(target_os = "macos") {
                    "Meta+A"
                } else {
                    "Ctrl+A"
                };
                let _ = sess.driver.send(Command::DispatchInput {
                    window_id: sess.active_window,
                    node_id: Some(node_id),
                    input: InputCommand::KeyChord {
                        gesture: select_all.to_owned(),
                        device: KeyDeviceKind::Keyboard,
                    },
                });
                let _ = sess.driver.send(Command::DispatchInput {
                    window_id: sess.active_window,
                    node_id: Some(node_id),
                    input: InputCommand::KeyPress {
                        key: "Back".to_owned(),
                        physical_key: None,
                        modifiers: Modifiers::NONE,
                        device: KeyDeviceKind::Keyboard,
                    },
                });
            }
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        ("POST", ["element", eid, "value"]) => {
            let node_id = parse_node_id(eid)?;
            let el = match sess.resolve_element_strict(node_id) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            if !el.visible || !el.enabled {
                return Ok(HttpResponse::err(
                    WebDriverErrorCode::ElementNotInteractable,
                    format!("element '{eid}' is not interactable"),
                ));
            }
            let text = if let Some(s) = body.get("text").and_then(Value::as_str) {
                s.to_owned()
            } else if let Some(arr) = body.get("value").and_then(Value::as_array) {
                arr.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("")
            } else {
                return Ok(HttpResponse::err(
                    WebDriverErrorCode::InvalidArgument,
                    "send_keys requires `text` string or `value` string array",
                ));
            };
            sess.driver.send(Command::Focus { node_id })?;
            dispatch_webdriver_keys(sess, Some(node_id), &text)?;
            sess.pump();
            sess.maybe_record_frame(Some("SendKeys"));
            Ok(HttpResponse::ok(Value::Null))
        }
        ("GET", ["element", eid, "screenshot"]) => {
            let node_id = parse_node_id(eid)?;
            let el = match sess.resolve_element_strict(node_id) {
                Ok(e) => e,
                Err(r) => return Ok(r),
            };
            let full_png = sess
                .driver
                .capture_screenshot_png(Some(el.window_id), 1.0)?;
            let full = ImageBuffer::from_png(&full_png)?;
            let win = sess
                .windows()
                .ok()
                .and_then(|wins| wins.into_iter().find(|w| w.node_id == el.window_id))
                .or_else(|| sess.active_window_info().ok());
            let scale = win
                .filter(|w| w.bounds.width > 1.0)
                .map(|w| (full.width as f64 / w.bounds.width).clamp(0.5, 4.0))
                .unwrap_or(1.0);
            let Some(cropped) = crop_image(&full, el.bounds, scale) else {
                return Ok(HttpResponse::err(
                    WebDriverErrorCode::UnableToCaptureScreen,
                    format!(
                        "element '{eid}' bounds ({:?}) are outside the captured window frame ({}x{})",
                        el.bounds, full.width, full.height
                    ),
                ));
            };
            let png = cropped.to_png()?;
            Ok(HttpResponse::ok(Value::String(
                base64::engine::general_purpose::STANDARD.encode(png),
            )))
        }

        // ---------------------------------------------------------------------
        // W3C WebDriver Actions API (Mouse, Multi-Touch, Pen, Wheel, Keyboard)
        // ---------------------------------------------------------------------
        ("POST", ["actions"]) => {
            let raw = body
                .get("actions")
                .cloned()
                .ok_or_else(|| AutomationError::invalid_input("POST /actions requires `actions` array"))?;
            let sequences: Vec<ActionSequence> = serde_json::from_value(raw).map_err(|e| {
                AutomationError::invalid_input(format!("invalid W3C actions payload: {e}"))
            })?;
            sess.run_actions(&sequences)?;
            sess.pump();
            sess.maybe_record_frame(Some("W3C Actions"));
            Ok(HttpResponse::ok(Value::Null))
        }
        ("DELETE", ["actions"]) => {
            let _ = sess.release_actions();
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }

        // ---------------------------------------------------------------------
        // Screenshot & Appium Screen Recording
        // ---------------------------------------------------------------------
        ("GET", ["screenshot"]) => {
            let png = sess
                .driver
                .capture_screenshot_png(sess.active_window, 1.0)?;
            Ok(HttpResponse::ok(Value::String(
                base64::engine::general_purpose::STANDARD.encode(png),
            )))
        }
        ("POST", ["appium", "start_recording_screen"]) => {
            let opts: ScreenRecordingOptions = body
                .get("options")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default();
            sess.recording_opts = opts;
            sess.recorder = Some(VideoRecorder::new("Appium Screen Recording"));
            sess.maybe_record_frame(Some("Start Recording"));
            Ok(HttpResponse::ok(Value::String(String::new())))
        }
        ("POST", ["appium", "stop_recording_screen"]) => {
            sess.maybe_record_frame(Some("Stop Recording"));
            let Some(rec) = sess.recorder.take() else {
                return Ok(HttpResponse::ok(Value::String(String::new())));
            };
            let bytes = rec.encode_apng()?;
            Ok(HttpResponse::ok(Value::String(
                base64::engine::general_purpose::STANDARD.encode(bytes),
            )))
        }

        // ---------------------------------------------------------------------
        // Appium Clipboard & Device Endpoints
        // ---------------------------------------------------------------------
        ("POST", ["appium", "device", "set_clipboard"]) => {
            let b64 = body
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .unwrap_or_else(|_| b64.as_bytes().to_vec());
            sess.clipboard = String::from_utf8_lossy(&decoded).to_string();
            Ok(HttpResponse::ok(Value::Null))
        }
        ("POST", ["appium", "device", "get_clipboard"]) => {
            let b64 = base64::engine::general_purpose::STANDARD.encode(sess.clipboard.as_bytes());
            Ok(HttpResponse::ok(Value::String(b64)))
        }
        ("POST", ["appium", "device", "press_keycode"])
        | ("POST", ["appium", "device", "long_press_keycode"]) => {
            let code = body.get("keycode").and_then(Value::as_u64).unwrap_or(0);
            let key = android_keycode_to_ferroui(code);
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::KeyPress {
                    key: key.to_owned(),
                    physical_key: None,
                    modifiers: Modifiers::NONE,
                    device: KeyDeviceKind::Keyboard,
                },
            })?;
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        ("POST", ["appium", "device", "hide_keyboard"]) => {
            let _ = sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::KeyPress {
                    key: "Escape".to_owned(),
                    physical_key: None,
                    modifiers: Modifiers::NONE,
                    device: KeyDeviceKind::Keyboard,
                },
            });
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        ("GET", ["appium", "device", "is_keyboard_shown"]) => {
            let focused = sess
                .driver
                .send(Command::GetFocused {
                    window_id: sess.active_window,
                })
                .ok()
                .and_then(|v| serde_json::from_value::<ElementInfo>(v).ok());
            let shown = focused.is_some_and(|el| {
                matches!(
                    el.type_name.as_str(),
                    "TextBox" | "AutoCompleteBox" | "NumberBox" | "FerroEdit"
                )
            });
            Ok(HttpResponse::ok(Value::Bool(shown)))
        }
        ("GET", ["appium", "device", "system_time"]) => {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            Ok(HttpResponse::ok(Value::String(secs.to_string())))
        }
        ("GET", ["appium", "device", "display_density"]) => {
            let win = sess.active_window_info()?;
            Ok(HttpResponse::ok(json!((win.scale * 160.0).round() as u32)))
        }
        ("GET", ["appium", "device", "system_bars"]) => Ok(HttpResponse::ok(json!({
            "statusBar": { "visible": true, "x": 0, "y": 0, "width": 0, "height": 0 },
            "navigationBar": { "visible": true, "x": 0, "y": 0, "width": 0, "height": 0 }
        }))),
        ("POST", ["appium", "device", "app_state"]) => {
            // 4 = RUNNING_IN_FOREGROUND per Appium ApplicationState enum.
            Ok(HttpResponse::ok(json!(4)))
        }
        ("POST", ["appium", "device", "activate_app"])
        | ("POST", ["appium", "device", "background"]) => Ok(HttpResponse::ok(Value::Null)),
        ("POST", ["appium", "device", "terminate_app"]) => Ok(HttpResponse::ok(Value::Bool(true))),
        ("GET", ["appium", "device", "current_activity"]) => {
            let win = sess.active_window_info()?;
            Ok(HttpResponse::ok(Value::String(
                win.title.unwrap_or_else(|| "FerroMainActivity".to_owned()),
            )))
        }
        ("GET", ["appium", "device", "current_package"]) => Ok(HttpResponse::ok(Value::String(
            sess.capabilities
                .get("appium:appPackage")
                .or_else(|| sess.capabilities.get("appium:bundleId"))
                .and_then(Value::as_str)
                .unwrap_or("org.ferroui.app")
                .to_owned(),
        ))),
        ("POST", ["appium", "device", "lock"]) => {
            sess.locked = true;
            Ok(HttpResponse::ok(Value::Null))
        }
        ("POST", ["appium", "device", "unlock"]) => {
            sess.locked = false;
            Ok(HttpResponse::ok(Value::Null))
        }
        ("POST", ["appium", "device", "is_locked"]) => {
            Ok(HttpResponse::ok(Value::Bool(sess.locked)))
        }

        // ---------------------------------------------------------------------
        // W3C Alerts / FerroUI ContentDialog Interop (§18.1–18.4)
        // ---------------------------------------------------------------------
        ("GET", ["alert", "text"]) => {
            let dialogs = sess.find_by_once(&By::class_name("ContentDialog"), None)?;
            match dialogs.first() {
                Some(d) => Ok(HttpResponse::ok(Value::String(
                    d.text.clone().or(d.automation_name.clone()).unwrap_or_default(),
                ))),
                None => Ok(HttpResponse::err(
                    WebDriverErrorCode::NoSuchAlert,
                    "no open dialog or alert",
                )),
            }
        }
        ("POST", ["alert", "text"]) => {
            let text = body
                .get("text")
                .and_then(Value::as_str)
                .ok_or_else(|| AutomationError::invalid_input("POST /alert/text requires `text`"))?;
            let dialogs = sess.find_by_once(&By::class_name("ContentDialog"), None)?;
            let Some(dialog) = dialogs.first() else {
                return Ok(HttpResponse::err(
                    WebDriverErrorCode::NoSuchAlert,
                    "no open dialog or alert",
                ));
            };
            let boxes = sess.find_by_once(&By::class_name("TextBox"), Some(dialog.node_id))?;
            if let Some(tb) = boxes.first() {
                sess.driver.send(Command::Focus {
                    node_id: tb.node_id,
                })?;
                dispatch_webdriver_keys(sess, Some(tb.node_id), text)?;
                sess.pump();
                Ok(HttpResponse::ok(Value::Null))
            } else {
                Ok(HttpResponse::err(
                    WebDriverErrorCode::ElementNotInteractable,
                    "open dialog has no editable text prompt input",
                ))
            }
        }
        ("POST", ["alert", "accept"]) => {
            let dialogs = sess.find_by_once(&By::class_name("ContentDialog"), None)?;
            if let Some(dialog) = dialogs.first() {
                let primary = sess
                    .find_by_once(&By::id("PrimaryButton"), Some(dialog.node_id))?
                    .into_iter()
                    .next()
                    .or_else(|| {
                        sess.find_by_once(&By::class_name("Button"), Some(dialog.node_id))
                            .ok()
                            .and_then(|v| v.into_iter().next())
                    });
                if let Some(btn) = primary {
                    let _ = sess.driver.send(Command::DispatchInput {
                        window_id: Some(btn.window_id),
                        node_id: Some(btn.node_id),
                        input: InputCommand::MouseClick {
                            position: btn.click_point(),
                            button: MouseButton::Left,
                            count: 1,
                            modifiers: Modifiers::NONE,
                        },
                    });
                } else {
                    sess.driver.send(Command::DispatchInput {
                        window_id: sess.active_window,
                        node_id: None,
                        input: InputCommand::KeyPress {
                            key: "Enter".to_owned(),
                            physical_key: None,
                            modifiers: Modifiers::NONE,
                            device: KeyDeviceKind::Keyboard,
                        },
                    })?;
                }
                sess.pump();
                return Ok(HttpResponse::ok(Value::Null));
            }
            #[cfg(feature = "os")]
            if let Some(os) = crate::os::native_os() {
                let pid = sess.active_window_info().ok().and_then(|w| w.pid).unwrap_or(0);
                if pid > 0 {
                    for lbl in ["OK", "Accept", "Allow", "Save", "Yes"] {
                        if os.click_native_dialog_button(pid, lbl).unwrap_or(false) {
                            sess.pump();
                            return Ok(HttpResponse::ok(Value::Null));
                        }
                    }
                }
            }
            Ok(HttpResponse::err(
                WebDriverErrorCode::NoSuchAlert,
                "no open dialog or alert",
            ))
        }
        ("POST", ["alert", "dismiss"]) => {
            let dialogs = sess.find_by_once(&By::class_name("ContentDialog"), None)?;
            if let Some(dialog) = dialogs.first() {
                let close = sess
                    .find_by_once(&By::id("CloseButton"), Some(dialog.node_id))?
                    .into_iter()
                    .next();
                if let Some(btn) = close {
                    let _ = sess.driver.send(Command::DispatchInput {
                        window_id: Some(btn.window_id),
                        node_id: Some(btn.node_id),
                        input: InputCommand::MouseClick {
                            position: btn.click_point(),
                            button: MouseButton::Left,
                            count: 1,
                            modifiers: Modifiers::NONE,
                        },
                    });
                } else {
                    sess.driver.send(Command::DispatchInput {
                        window_id: sess.active_window,
                        node_id: None,
                        input: InputCommand::KeyPress {
                            key: "Escape".to_owned(),
                            physical_key: None,
                            modifiers: Modifiers::NONE,
                            device: KeyDeviceKind::Keyboard,
                        },
                    })?;
                }
                sess.pump();
                return Ok(HttpResponse::ok(Value::Null));
            }
            #[cfg(feature = "os")]
            if let Some(os) = crate::os::native_os() {
                let pid = sess.active_window_info().ok().and_then(|w| w.pid).unwrap_or(0);
                if pid > 0 {
                    for lbl in ["Cancel", "Close", "Dismiss", "No", "Don't Allow"] {
                        if os.click_native_dialog_button(pid, lbl).unwrap_or(false) {
                            sess.pump();
                            return Ok(HttpResponse::ok(Value::Null));
                        }
                    }
                }
            }
            Ok(HttpResponse::err(
                WebDriverErrorCode::NoSuchAlert,
                "no open dialog or alert",
            ))
        }

        // ---------------------------------------------------------------------
        // Execute Script: Appium `mobile:*` & `ferroui:*` Extensions
        // ---------------------------------------------------------------------
        ("POST", ["execute", "sync"]) | ("POST", ["execute", "async"]) => {
            let script = body
                .get("script")
                .and_then(Value::as_str)
                .ok_or_else(|| AutomationError::invalid_input("execute requires `script` string"))?;
            let args = body
                .get("args")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            handle_execute_script(sess, script, &args)
        }

        // ---------------------------------------------------------------------
        // Selenium / Appium Logs
        // ---------------------------------------------------------------------
        ("GET", ["se", "log", "types"]) | ("GET", ["log", "types"]) => {
            Ok(HttpResponse::ok(json!(["ferroui", "client", "driver"])))
        }
        ("POST", ["se", "log"]) | ("POST", ["log"]) => {
            let val = sess.driver.send(Command::GetLogs {
                after_seq: sess.log_cursor,
            })?;
            let mut entries = Vec::new();
            if let Some(arr) = val.as_array() {
                for item in arr {
                    let seq = item.get("seq").and_then(Value::as_u64).unwrap_or(0);
                    sess.log_cursor = sess.log_cursor.max(seq);
                    entries.push(json!({
                        "timestamp": item.get("timestamp_ms").and_then(Value::as_u64).unwrap_or(0),
                        "level": item.get("level").and_then(Value::as_str).unwrap_or("INFO").to_uppercase(),
                        "message": item.get("message").and_then(Value::as_str).unwrap_or("")
                    }));
                }
            }
            Ok(HttpResponse::ok(Value::Array(entries)))
        }

        _ => Ok(HttpResponse::err(
            WebDriverErrorCode::UnknownCommand,
            format!("unsupported session route: {method} /session/<id>/{}", rest.join("/")),
        )),
    }
}

fn handle_execute_script<D: AutomationDriver + ?Sized>(
    sess: &mut ActiveSession<D>,
    script: &str,
    args: &[Value],
) -> Result<HttpResponse> {
    let params = args.first().cloned().unwrap_or_else(|| json!({}));
    let pt_from_params = |p: &Value, sess: &mut ActiveSession<D>| -> Result<PointF> {
        if let Some(eid) = p.get("elementId").and_then(Value::as_str) {
            let el = sess.get_element(parse_node_id(eid)?)?;
            return Ok(el.bounds.center());
        }
        let x = p.get("x").and_then(Value::as_f64).unwrap_or(0.0);
        let y = p.get("y").and_then(Value::as_f64).unwrap_or(0.0);
        Ok(PointF::new(x, y))
    };

    match script.trim() {
        "mobile: tap" | "mobile: clickGesture" => {
            let pt = pt_from_params(&params, sess)?;
            let count = params.get("count").and_then(Value::as_u64).unwrap_or(1) as u32;
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::MouseClick {
                    position: pt,
                    button: MouseButton::Left,
                    count,
                    modifiers: Modifiers::NONE,
                },
            })?;
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: doubleClickGesture" => {
            let pt = pt_from_params(&params, sess)?;
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::MouseClick {
                    position: pt,
                    button: MouseButton::Left,
                    count: 2,
                    modifiers: Modifiers::NONE,
                },
            })?;
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: longClickGesture" => {
            let pt = pt_from_params(&params, sess)?;
            let dur = params.get("duration").and_then(Value::as_u64).unwrap_or(500);
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::MouseDown {
                    position: pt,
                    button: MouseButton::Left,
                    modifiers: Modifiers::NONE,
                },
            })?;
            thread::sleep(Duration::from_millis(dur.clamp(50, 3000)));
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::MouseUp {
                    position: pt,
                    button: MouseButton::Left,
                    modifiers: Modifiers::NONE,
                },
            })?;
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: dragGesture" | "mobile: swipeGesture" | "mobile: flingGesture" => {
            let (from, to) = if let Some(dir) = params.get("direction").and_then(Value::as_str) {
                let (bx, by, bw, bh) = if let Some(eid) = params.get("elementId").and_then(Value::as_str) {
                    let el = sess.get_element(parse_node_id(eid)?)?;
                    (el.bounds.x, el.bounds.y, el.bounds.width, el.bounds.height)
                } else {
                    let win = sess.active_window_info()?;
                    (
                        params.get("left").and_then(Value::as_f64).unwrap_or(0.0),
                        params.get("top").and_then(Value::as_f64).unwrap_or(0.0),
                        params.get("width").and_then(Value::as_f64).unwrap_or(win.bounds.width),
                        params.get("height").and_then(Value::as_f64).unwrap_or(win.bounds.height),
                    )
                };
                let pct = params
                    .get("percent")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.6)
                    .clamp(0.1, 1.0);
                let cx = bx + bw * 0.5;
                let cy = by + bh * 0.5;
                let dx = bw * 0.4 * pct;
                let dy = bh * 0.4 * pct;
                match dir.to_ascii_lowercase().as_str() {
                    "left" => (PointF::new(cx + dx, cy), PointF::new(cx - dx, cy)),
                    "right" => (PointF::new(cx - dx, cy), PointF::new(cx + dx, cy)),
                    "up" => (PointF::new(cx, cy + dy), PointF::new(cx, cy - dy)),
                    _ => (PointF::new(cx, cy - dy), PointF::new(cx, cy + dy)),
                }
            } else {
                let sx = params.get("startX").or_else(|| params.get("left")).and_then(Value::as_f64).unwrap_or(200.0);
                let sy = params.get("startY").or_else(|| params.get("top")).and_then(Value::as_f64).unwrap_or(200.0);
                let ex = params.get("endX").and_then(Value::as_f64).unwrap_or(sx + 120.0);
                let ey = params.get("endY").and_then(Value::as_f64).unwrap_or(sy);
                (PointF::new(sx, sy), PointF::new(ex, ey))
            };
            let steps = params.get("steps").and_then(Value::as_u64).unwrap_or(8) as u32;
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::MouseDrag {
                    from,
                    to,
                    button: MouseButton::Left,
                    steps,
                    modifiers: Modifiers::NONE,
                },
            })?;
            sess.pump();
            Ok(HttpResponse::ok(Value::Bool(true)))
        }
        "mobile: scroll" | "mobile: scrollGesture" => {
            let pt = pt_from_params(&params, sess)?;
            let (dx, dy) = if let Some(dir) = params.get("direction").and_then(Value::as_str) {
                let amt = params.get("percent").and_then(Value::as_f64).unwrap_or(1.0) * 4.0;
                match dir.to_ascii_lowercase().as_str() {
                    "up" => (0.0, amt),
                    "down" => (0.0, -amt),
                    "left" => (-amt, 0.0),
                    "right" => (amt, 0.0),
                    _ => (0.0, -amt),
                }
            } else {
                (
                    params.get("deltaX").and_then(Value::as_f64).unwrap_or(0.0),
                    params.get("deltaY").and_then(Value::as_f64).unwrap_or(-3.0),
                )
            };
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::MouseWheel {
                    position: pt,
                    delta_x: dx,
                    delta_y: dy,
                    modifiers: Modifiers::NONE,
                },
            })?;
            sess.pump();
            Ok(HttpResponse::ok(Value::Bool(true)))
        }
        "mobile: type" => {
            let text = params.get("text").and_then(Value::as_str).unwrap_or_default();
            dispatch_webdriver_keys(sess, None, text)?;
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: pressKey" => {
            let key = if let Some(k) = params.get("key").and_then(Value::as_str) {
                k.to_owned()
            } else if let Some(code) = params.get("keycode").and_then(Value::as_u64) {
                android_keycode_to_ferroui(code).to_owned()
            } else {
                "Return".to_owned()
            };
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::KeyPress {
                    key,
                    physical_key: None,
                    modifiers: Modifiers::NONE,
                    device: KeyDeviceKind::Keyboard,
                },
            })?;
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: hideKeyboard" => {
            let _ = sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::KeyPress {
                    key: "Escape".to_owned(),
                    physical_key: None,
                    modifiers: Modifiers::NONE,
                    device: KeyDeviceKind::Keyboard,
                },
            });
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: isKeyboardShown" => {
            let focused = sess
                .driver
                .send(Command::GetFocused {
                    window_id: sess.active_window,
                })
                .ok()
                .and_then(|v| serde_json::from_value::<ElementInfo>(v).ok());
            let shown = focused.is_some_and(|el| {
                matches!(
                    el.type_name.as_str(),
                    "TextBox" | "AutoCompleteBox" | "NumberBox" | "FerroEdit"
                )
            });
            Ok(HttpResponse::ok(Value::Bool(shown)))
        }
        "mobile: deviceScreenInfo" => {
            let win = sess.active_window_info()?;
            Ok(HttpResponse::ok(json!({
                "width": win.bounds.width.round() as u32,
                "height": win.bounds.height.round() as u32,
                "scale": win.scale,
                "statusBarSize": { "width": win.bounds.width.round() as u32, "height": 0 }
            })))
        }
        "mobile: activeAppInfo" => {
            let win = sess.active_window_info()?;
            Ok(HttpResponse::ok(json!({
                "pid": win.pid.unwrap_or(0),
                "bundleId": sess.capabilities.get("appium:bundleId").or_else(|| sess.capabilities.get("appium:appPackage")).and_then(Value::as_str).unwrap_or("org.ferroui.app"),
                "name": win.title.unwrap_or_default()
            })))
        }
        "mobile: listWindows" => {
            let wins = sess.windows()?;
            Ok(HttpResponse::ok(serde_json::to_value(wins)?))
        }
        "mobile: switchWindow" => {
            let id = params
                .get("handle")
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<NodeId>().ok())
                .or_else(|| params.get("node_id").and_then(Value::as_u64))
                .ok_or_else(|| AutomationError::invalid_input("mobile: switchWindow requires `handle` or `node_id`"))?;
            let _ = sess.driver.send(Command::ActivateWindow { window_id: Some(id) });
            sess.active_window = Some(id);
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: closeWindow" => {
            let id = params
                .get("handle")
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<NodeId>().ok())
                .or_else(|| params.get("node_id").and_then(Value::as_u64))
                .or(sess.active_window);
            if let Some(wid) = id {
                let _ = sess.driver.send(Command::CloseWindow { window_id: Some(wid) });
                if sess.active_window == Some(wid) {
                    sess.active_window = None;
                }
                sess.pump();
            }
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: clickNativeDialogButton" => {
            let label = params.get("label").and_then(Value::as_str).unwrap_or("OK");
            #[cfg(feature = "os")]
            {
                if let Some(os) = crate::os::native_os() {
                    let pid = sess.active_window_info().ok().and_then(|w| w.pid).unwrap_or(0);
                    let clicked = pid > 0 && os.click_native_dialog_button(pid, label).unwrap_or(false);
                    return Ok(HttpResponse::ok(Value::Bool(clicked)));
                }
            }
            let _ = label;
            Ok(HttpResponse::ok(Value::Bool(false)))
        }
        "mobile: queryAppState" => Ok(HttpResponse::ok(json!(4))),
        "mobile: activateApp" => Ok(HttpResponse::ok(Value::Null)),
        "mobile: terminateApp" => Ok(HttpResponse::ok(Value::Bool(true))),
        "mobile: lock" => {
            sess.locked = true;
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: unlock" => {
            sess.locked = false;
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: isLocked" => Ok(HttpResponse::ok(Value::Bool(sess.locked))),
        "mobile: pinchOpenGesture" | "mobile: pinchCloseGesture" => {
            let center = pt_from_params(&params, sess)?;
            let open = script.trim() == "mobile: pinchOpenGesture";
            let (r0, r1) = if open { (20.0, 80.0) } else { (80.0, 20.0) };
            let steps = 6u32;
            let mut contacts = Vec::new();
            for s in 0..=steps {
                let t = f64::from(s) / f64::from(steps);
                let r = r0 + (r1 - r0) * t;
                let phase = if s == 0 {
                    TouchPhase::Begin
                } else if s == steps {
                    TouchPhase::End
                } else {
                    TouchPhase::Update
                };
                contacts.push(TouchContact {
                    id: 501,
                    phase,
                    position: PointF::new(center.x - r, center.y),
                    pressure: 0.9,
                    contact_width: 18.0,
                    contact_height: 18.0,
                });
                contacts.push(TouchContact {
                    id: 502,
                    phase,
                    position: PointF::new(center.x + r, center.y),
                    pressure: 0.9,
                    contact_width: 18.0,
                    contact_height: 18.0,
                });
            }
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::TouchSequence { contacts },
            })?;
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: penStroke" => {
            let sx = params.get("startX").and_then(Value::as_f64).unwrap_or(100.0);
            let sy = params.get("startY").and_then(Value::as_f64).unwrap_or(100.0);
            let ex = params.get("endX").and_then(Value::as_f64).unwrap_or(200.0);
            let ey = params.get("endY").and_then(Value::as_f64).unwrap_or(150.0);
            let pressure = params.get("pressure").and_then(Value::as_f64).unwrap_or(0.75) as f32;
            let tilt_x = params.get("tiltX").and_then(Value::as_f64).unwrap_or(12.0) as f32;
            let tilt_y = params.get("tiltY").and_then(Value::as_f64).unwrap_or(-8.0) as f32;
            let twist = params.get("twist").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let steps = params.get("steps").and_then(Value::as_u64).unwrap_or(8).max(2) as u32;
            let mut samples = Vec::new();
            for s in 0..=steps {
                let t = f64::from(s) / f64::from(steps);
                let phase = if s == 0 {
                    PenPhase::Down
                } else if s == steps {
                    PenPhase::Up
                } else {
                    PenPhase::Move
                };
                samples.push(PenSample {
                    phase,
                    position: PointF::new(sx + (ex - sx) * t, sy + (ey - sy) * t),
                    pressure: if phase == PenPhase::Up { 0.0 } else { pressure },
                    x_tilt: tilt_x,
                    y_tilt: tilt_y,
                    twist,
                    barrel_button: false,
                    eraser: false,
                    inverted: false,
                });
            }
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::PenSequence {
                    pointer_id: 9200,
                    samples,
                },
            })?;
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: gamepadPress" => {
            let btn: GamepadButton = params
                .get("button")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or(GamepadButton::DpadDown);
            let remote = params.get("remote").and_then(Value::as_bool).unwrap_or(false);
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id: None,
                input: InputCommand::GamepadPress { button: btn, remote },
            })?;
            sess.pump();
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: deviceInfo" => {
            let info = sess.driver.send(Command::PlatformInfo)?;
            Ok(HttpResponse::ok(info))
        }
        "mobile: getClipboard" => {
            let b64 = base64::engine::general_purpose::STANDARD.encode(sess.clipboard.as_bytes());
            Ok(HttpResponse::ok(Value::String(b64)))
        }
        "mobile: setClipboard" => {
            let raw = params.get("content").and_then(Value::as_str).unwrap_or_default();
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(raw)
                .unwrap_or_else(|_| raw.as_bytes().to_vec());
            sess.clipboard = String::from_utf8_lossy(&decoded).to_string();
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: viewportScreenshot" => {
            let png = sess
                .driver
                .capture_screenshot_png(sess.active_window, 1.0)?;
            Ok(HttpResponse::ok(Value::String(
                base64::engine::general_purpose::STANDARD.encode(png),
            )))
        }
        "mobile: batteryInfo" => Ok(HttpResponse::ok(json!({
            "level": 1.0,
            "state": 3
        }))),
        "mobile: backgroundApp" => Ok(HttpResponse::ok(Value::Null)),
        "mobile: getOrientation" => {
            let win = sess.active_window_info()?;
            let orient = if win.bounds.height > win.bounds.width {
                Orientation::Portrait
            } else {
                Orientation::Landscape
            };
            sess.orientation = orient;
            Ok(HttpResponse::ok(serde_json::to_value(orient)?))
        }
        "mobile: setOrientation" => {
            if let Some(raw) = params.get("orientation").and_then(Value::as_str) {
                sess.orientation = if raw.eq_ignore_ascii_case("PORTRAIT") {
                    Orientation::Portrait
                } else {
                    Orientation::Landscape
                };
            }
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: getSettings" => Ok(HttpResponse::ok(Value::Object(sess.settings.clone()))),
        "mobile: updateSettings" => {
            let source = params
                .get("settings")
                .and_then(Value::as_object)
                .or_else(|| params.as_object());
            if let Some(obj) = source {
                for (k, v) in obj {
                    sess.settings.insert(k.clone(), v.clone());
                }
            }
            Ok(HttpResponse::ok(Value::Null))
        }
        "mobile: startMediaProjectionRecording" => {
            let opts: ScreenRecordingOptions = serde_json::from_value(params.clone()).unwrap_or_default();
            sess.recording_opts = opts;
            sess.recorder = Some(VideoRecorder::new("Appium Media Recording"));
            sess.maybe_record_frame(Some("Start Recording"));
            Ok(HttpResponse::ok(Value::Bool(true)))
        }
        "mobile: stopMediaProjectionRecording" => {
            sess.maybe_record_frame(Some("Stop Recording"));
            let Some(rec) = sess.recorder.take() else {
                return Ok(HttpResponse::ok(Value::String(String::new())));
            };
            let bytes = rec.encode_apng()?;
            Ok(HttpResponse::ok(Value::String(
                base64::engine::general_purpose::STANDARD.encode(bytes),
            )))
        }
        "ferroui: invokeAction" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| AutomationError::invalid_input("ferroui: invokeAction requires `name`"))?;
            let action_args = params.get("args").cloned().unwrap_or(Value::Null);
            let res = sess.driver.send(Command::InvokeAction {
                name: name.to_owned(),
                args: action_args,
            })?;
            sess.pump();
            Ok(HttpResponse::ok(res))
        }
        "ferroui: invokePattern" => {
            let eid = params
                .get("elementId")
                .and_then(Value::as_str)
                .ok_or_else(|| AutomationError::invalid_input("ferroui: invokePattern requires `elementId`"))?;
            let pattern: AutomationPattern = serde_json::from_value(
                params
                    .get("pattern")
                    .cloned()
                    .ok_or_else(|| AutomationError::invalid_input("ferroui: invokePattern requires `pattern`"))?,
            )?;
            let res = sess.driver.send(Command::InvokePattern {
                node_id: parse_node_id(eid)?,
                pattern,
            })?;
            sess.pump();
            Ok(HttpResponse::ok(res))
        }
        "ferroui: visualAudit" => {
            let res = sess.driver.send(Command::VisualAudit {
                window_id: sess.active_window,
                root_id: None,
            })?;
            Ok(HttpResponse::ok(res))
        }
        "ferroui: frameStats" => {
            let res = sess.driver.send(Command::GetFrameStats {
                window_id: sess.active_window,
            })?;
            Ok(HttpResponse::ok(res))
        }
        other => eval_classic_js_snippet(sess, other, args),
    }
}

fn resolve_element_attribute<D: AutomationDriver + ?Sized>(
    sess: &mut ActiveSession<D>,
    node_id: NodeId,
    el: &ElementInfo,
    attr: &str,
) -> Option<String> {
    match attr {
        "id" | "resource-id" | "accessibility-id" | "data-testid" => {
            el.automation_id.clone().or_else(|| el.name.clone())
        }
        "name" => el.name.clone().or_else(|| el.automation_name.clone()),
        "label" | "content-desc" | "aria-label" => {
            el.automation_name.clone().or_else(|| el.text.clone())
        }
        "text" => el.text.clone().or_else(|| el.automation_name.clone()),
        "value" | "aria-valuenow" => el
            .value
            .clone()
            .or_else(|| el.text.clone())
            .or_else(|| el.range_value.map(|v| format!("{v}"))),
        "class" | "type" | "data-ferroui-type" => Some(el.type_name.clone()),
        "classes" => Some(el.classes.join(" ")),
        "role" => Some(
            ferroui_role_to_aria(el.role.as_deref().unwrap_or(&el.type_name), &el.type_name)
                .to_owned(),
        ),
        "enabled" => Some(el.enabled.to_string()),
        // HTML boolean attribute: present ("true") when disabled, absent (null) when enabled.
        "disabled" => (!el.enabled).then(|| "true".to_owned()),
        "aria-disabled" => Some((!el.enabled).to_string()),
        "visible" | "displayed" | "accessible" => Some(el.visible.to_string()),
        "hidden" => (!el.visible).then(|| "true".to_owned()),
        "focused" => Some(el.focused.to_string()),
        "focusable" => Some(el.enabled.to_string()),
        "hittable" | "clickable" | "long-clickable" => Some(el.hittable.to_string()),
        "checkable" => Some((el.checked.is_some()).to_string()),
        "scrollable" => Some(
            matches!(
                el.type_name.as_str(),
                "ScrollViewer"
                    | "ScrollView"
                    | "ListBox"
                    | "ListView"
                    | "GridView"
                    | "TreeView"
                    | "TreeDataGrid"
                    | "TableView"
            )
            .to_string(),
        ),
        "password" => Some((el.is_password || el.type_name.contains("Password")).to_string()),
        "checked" => el.checked.filter(|&b| b).map(|_| "true".to_owned()),
        "aria-checked" => el.checked.map(|b| b.to_string()),
        "selected" => el
            .selected
            .or(el.checked)
            .filter(|&b| b)
            .map(|_| "true".to_owned()),
        "aria-selected" => el.selected.or(el.checked).map(|b| b.to_string()),
        "expanded" | "aria-expanded" => el.expanded.map(|b| b.to_string()),
        "bounds" => Some(format!(
            "[{},{}][{},{}]",
            el.bounds.x.round() as i64,
            el.bounds.y.round() as i64,
            el.bounds.right().round() as i64,
            el.bounds.bottom().round() as i64
        )),
        other => sess
            .driver
            .send(Command::GetProperty {
                node_id,
                name: other.to_owned(),
            })
            .ok()
            .and_then(|v| v.get("value").and_then(Value::as_str).map(ToOwned::to_owned)),
    }
}

/// Unwraps WebdriverIO/Selenium Classic IIFE wrappers such as
/// `return (function(el) { return el.value; }).apply(null, arguments);`
/// or `return ((el) => el.getBoundingClientRect()).apply(null, arguments)`
/// into `(normalized_body, first_param_name)`.
fn unwrap_classic_iife(script: &str) -> (String, Option<String>) {
    let mut s = script.trim();
    if let Some(rest) = s.strip_prefix("return") {
        if rest.starts_with(char::is_whitespace) || rest.starts_with('(') {
            s = rest.trim_start();
        }
    }
    s = s.trim_end_matches(';').trim();

    for suffix in [".apply(null, arguments)", ".apply(this, arguments)"] {
        if let Some(before) = s.strip_suffix(suffix) {
            s = before.trim();
            if let Some(inner) = s.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
                s = inner.trim();
            }
            break;
        }
    }
    if let Some(rest) = s.strip_prefix("async") {
        if rest.starts_with(char::is_whitespace) || rest.starts_with('(') {
            s = rest.trim_start();
        }
    }

    let mut first_param: Option<String> = None;
    let mut body = s;

    if let Some(rest) = s.strip_prefix("function") {
        let rest = rest.trim_start();
        if let Some(open) = rest.find('(') {
            let name_part = rest[..open].trim();
            if name_part.is_empty()
                || name_part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
            {
                if let Some(close) = rest[open + 1..].find(')') {
                    let params = rest[open + 1..open + 1 + close].trim();
                    first_param = params
                        .split(',')
                        .next()
                        .map(str::trim)
                        .filter(|p| {
                            !p.is_empty()
                                && p.chars()
                                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
                        })
                        .map(ToOwned::to_owned);
                    body = rest[open + 1 + close + 1..].trim();
                }
            }
        }
    } else if let Some(arrow) = s.find("=>") {
        let lhs = s[..arrow].trim();
        let rhs = s[arrow + 2..].trim();
        let params = lhs
            .strip_prefix('(')
            .and_then(|r| r.strip_suffix(')'))
            .unwrap_or(lhs)
            .trim();
        if params.is_empty()
            || params.split(',').all(|p| {
                let pt = p.trim();
                !pt.is_empty()
                    && pt
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
            })
        {
            first_param = params
                .split(',')
                .next()
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(ToOwned::to_owned);
            body = rhs;
        }
    }

    if let Some(block) = body.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
        body = block.trim();
    }
    if let Some(rest) = body.strip_prefix("return") {
        if rest.starts_with(char::is_whitespace) || rest.starts_with('(') {
            body = rest.trim_start();
        }
    }
    body = body.trim().trim_end_matches(';').trim();
    if let Some(inner) = body.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        if !inner.contains('{') && !inner.contains(';') {
            body = inner.trim();
        }
    }

    let mut normalized = body.to_owned();
    if let Some(ref p) = first_param {
        normalized = replace_js_ident_member(&normalized, p, "arguments[0]");
    }
    (normalized, first_param)
}

/// Replaces standalone `<ident>.` property accesses with `<replacement>.` while respecting
/// JavaScript identifier boundaries and skipping string literals, so e.g. parameter `t` never
/// corrupts `document.title` into `documenarguments[0].title`.
fn replace_js_ident_member(src: &str, ident: &str, replacement: &str) -> String {
    if ident.is_empty() {
        return src.to_owned();
    }
    let is_ident_char = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    let bytes = src.as_bytes();
    let needle = format!("{ident}.");
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut prev_char: Option<char> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                if let Some(ch) = src[i..].chars().next() {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                if let Some(ch) = src[i..].chars().next() {
                    out.push(ch);
                    i += ch.len_utf8();
                    prev_char = Some(ch);
                }
                continue;
            }
            if b == q {
                quote = None;
            }
            let ch = src[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            prev_char = Some(ch);
            continue;
        }
        if b == b'"' || b == b'\'' || b == b'`' {
            quote = Some(b);
            let ch = b as char;
            out.push(ch);
            i += 1;
            prev_char = Some(ch);
            continue;
        }
        let boundary_ok = prev_char.is_none_or(|c| !is_ident_char(c) && c != '.');
        if boundary_ok && src[i..].starts_with(&needle) {
            out.push_str(replacement);
            out.push('.');
            i += needle.len();
            prev_char = Some('.');
            continue;
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
        prev_char = Some(ch);
    }
    out
}

fn eval_classic_js_snippet<D: AutomationDriver + ?Sized>(
    sess: &mut ActiveSession<D>,
    script: &str,
    args: &[Value],
) -> Result<HttpResponse> {
    let trimmed_script = script.trim_start();
    // Unwrap W3C WebElement argument reference (`arguments[0].*`) for Selenium/WDIO/Robot interop.
    let arg0_node = args.first().and_then(|v| {
        v.get(W3C_ELEMENT_KEY)
            .or_else(|| v.get(LEGACY_ELEMENT_KEY))
            .and_then(Value::as_str)
            .and_then(|s| parse_node_id(s).ok())
    });

    // Selenium 4 / Robot Framework SeleniumLibrary standard WebDriver JS atoms.
    if trimmed_script.starts_with("/* isDisplayed */") || script.contains("/* isDisplayed */") {
        let Some(node_id) = arg0_node else {
            return Ok(HttpResponse::err(
                WebDriverErrorCode::InvalidArgument,
                "isDisplayed atom requires a WebElement in arguments[0]",
            ));
        };
        let el = match sess.resolve_element_strict(node_id) {
            Ok(e) => e,
            Err(r) => return Ok(r),
        };
        return Ok(HttpResponse::ok(Value::Bool(
            el.visible && !el.bounds.is_empty(),
        )));
    }
    if trimmed_script.starts_with("/* getAttribute */") || script.contains("/* getAttribute */") {
        let Some(node_id) = arg0_node else {
            return Ok(HttpResponse::err(
                WebDriverErrorCode::InvalidArgument,
                "getAttribute atom requires a WebElement in arguments[0]",
            ));
        };
        let Some(attr) = args.get(1).and_then(Value::as_str) else {
            return Ok(HttpResponse::err(
                WebDriverErrorCode::InvalidArgument,
                "getAttribute atom requires attribute name string in arguments[1]",
            ));
        };
        let el = match sess.resolve_element_strict(node_id) {
            Ok(e) => e,
            Err(r) => return Ok(r),
        };
        let val = resolve_element_attribute(sess, node_id, &el, attr);
        return Ok(HttpResponse::ok(
            val.map(Value::String).unwrap_or(Value::Null),
        ));
    }

    let (unwrapped, _) = unwrap_classic_iife(script);
    let norm = unwrapped.as_str();

    match norm {
        "document.title" => {
            let win = sess.active_window_info()?;
            return Ok(HttpResponse::ok(Value::String(
                win.title.unwrap_or_default(),
            )));
        }
        "document.readyState" => return Ok(HttpResponse::ok(Value::String("complete".to_owned()))),
        "location.href" | "window.location.href" | "document.URL" => {
            return Ok(HttpResponse::ok(Value::String(sess.current_url.clone())));
        }
        "window.innerWidth" => {
            let win = sess.active_window_info()?;
            return Ok(HttpResponse::ok(json!(win.bounds.width)));
        }
        "window.innerHeight" => {
            let win = sess.active_window_info()?;
            return Ok(HttpResponse::ok(json!(win.bounds.height)));
        }
        "window.devicePixelRatio" => {
            let win = sess.active_window_info()?;
            return Ok(HttpResponse::ok(json!(win.scale)));
        }
        _ => {}
    }

    if let Some(node_id) = arg0_node {
        let el = match sess.resolve_element_strict(node_id) {
            Ok(e) => e,
            Err(r) => return Ok(r),
        };
        if norm.contains("arguments[0].scrollIntoView") {
            let _ = sess.driver.send(Command::InvokePattern {
                node_id,
                pattern: AutomationPattern::ScrollIntoView,
            });
            sess.pump();
            return Ok(HttpResponse::ok(Value::Null));
        }
        if norm.contains("arguments[0].focus()") {
            let _ = sess.driver.send(Command::Focus { node_id });
            sess.pump();
            return Ok(HttpResponse::ok(Value::Null));
        }
        if norm.contains("arguments[0].click()") {
            sess.driver.send(Command::DispatchInput {
                window_id: Some(el.window_id),
                node_id: Some(node_id),
                input: InputCommand::MouseClick {
                    position: el.click_point(),
                    button: MouseButton::Left,
                    count: 1,
                    modifiers: Modifiers::NONE,
                },
            })?;
            sess.pump();
            return Ok(HttpResponse::ok(Value::Null));
        }
        if norm.contains("arguments[0].getBoundingClientRect()") {
            return Ok(HttpResponse::ok(json!({
                "x": el.bounds.x,
                "y": el.bounds.y,
                "width": el.bounds.width,
                "height": el.bounds.height,
                "top": el.bounds.y,
                "left": el.bounds.x,
                "right": el.bounds.right(),
                "bottom": el.bounds.bottom(),
            })));
        }
        if let Some(start) = norm.find("arguments[0].getAttribute(") {
            let rest = &norm[start + "arguments[0].getAttribute(".len()..];
            if let Some(end) = rest.find(')') {
                let inner = rest[..end].trim();
                let attr_name = if inner.len() >= 2
                    && ((inner.starts_with('"') && inner.ends_with('"'))
                        || (inner.starts_with('\'') && inner.ends_with('\'')))
                {
                    Some(&inner[1..inner.len() - 1])
                } else {
                    args.get(1).and_then(Value::as_str)
                };
                if let Some(attr) = attr_name {
                    let val = resolve_element_attribute(sess, node_id, &el, attr);
                    return Ok(HttpResponse::ok(
                        val.map(Value::String).unwrap_or(Value::Null),
                    ));
                }
            }
        }
        if norm == "arguments[0].textContent" || norm == "arguments[0].innerText" {
            let txt = el
                .text
                .or(el.automation_name)
                .or(el.value)
                .unwrap_or_default();
            return Ok(HttpResponse::ok(Value::String(txt)));
        }
        if norm == "arguments[0].value" {
            let val = el
                .value
                .or(el.text)
                .or(el.range_value.map(|v| format!("{v}")))
                .unwrap_or_default();
            return Ok(HttpResponse::ok(Value::String(val)));
        }
        if norm == "arguments[0].checked" {
            return Ok(HttpResponse::ok(Value::Bool(el.checked.unwrap_or(false))));
        }
        if norm == "!arguments[0].disabled" {
            return Ok(HttpResponse::ok(Value::Bool(el.enabled)));
        }
        if norm == "arguments[0].disabled" {
            return Ok(HttpResponse::ok(Value::Bool(!el.enabled)));
        }
        if norm == "arguments[0].isConnected" {
            return Ok(HttpResponse::ok(Value::Bool(true)));
        }
        if norm == "arguments[0].tagName" {
            return Ok(HttpResponse::ok(Value::String(
                el.type_name.to_ascii_uppercase(),
            )));
        }
        if norm == "arguments[0].id" {
            return Ok(HttpResponse::ok(Value::String(
                el.automation_id.or(el.name).unwrap_or_default(),
            )));
        }
        if norm == "arguments[0].className" {
            return Ok(HttpResponse::ok(Value::String(el.classes.join(" "))));
        }
    }

    Ok(HttpResponse::err(
        WebDriverErrorCode::UnsupportedOperation,
        format!("unsupported execute script '{script}'"),
    ))
}

// =============================================================================
// HTTP/1.1 Server (`AppiumServer`)
// =============================================================================

const MAX_APPIUM_CLIENTS: usize = 32;

/// Standalone HTTP/1.1 + WebSocket W3C WebDriver (Classic + BiDi) + Appium 2/3 server.
pub struct AppiumServer {
    addr: SocketAddr,
    dispatcher: Arc<AppiumDispatcher>,
    stop: Arc<AtomicBool>,
    accept_handle: Mutex<Option<thread::JoinHandle<()>>>,
    conn_handles: Arc<Mutex<Vec<thread::JoinHandle<()>>>>,
    active_sockets: Arc<Mutex<HashMap<u64, TcpStream>>>,
}

impl AppiumServer {
    /// Starts an Appium/W3C WebDriver (Classic + BiDi) server bound to `127.0.0.1:<port>` (`0` picks a free port).
    pub fn start(port: u16) -> io::Result<Self> {
        Self::start_with_dispatcher(port, Arc::new(AppiumDispatcher::new()))
    }

    /// Starts a server with default capabilities merged into incoming sessions when clients omit target keys.
    pub fn start_with_default_capabilities(port: u16, caps: Capabilities) -> io::Result<Self> {
        Self::start_with_dispatcher(
            port,
            Arc::new(AppiumDispatcher::new().with_default_capabilities(caps)),
        )
    }

    /// Starts a server backed by a custom [`DriverFactory`] (for example, in-process or mock test drivers).
    pub fn start_with_factory(port: u16, factory: DriverFactory) -> io::Result<Self> {
        Self::start_with_dispatcher(
            port,
            Arc::new(AppiumDispatcher::new().with_driver_factory(factory)),
        )
    }

    /// Starts an Appium/W3C WebDriver (Classic + BiDi) server backed by an existing [`AppiumDispatcher`]
    /// (for example, with pre-attached in-process or desktop/browser/mobile sessions).
    pub fn start_with_dispatcher(
        port: u16,
        dispatcher: Arc<AppiumDispatcher>,
    ) -> io::Result<Self> {
        let bind = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
        let listener = TcpListener::bind(bind)?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        dispatcher.set_server_addr(addr);
        let stop = Arc::new(AtomicBool::new(false));
        let conn_handles: Arc<Mutex<Vec<thread::JoinHandle<()>>>> =
            Arc::new(Mutex::new(Vec::new()));
        let active_sockets: Arc<Mutex<HashMap<u64, TcpStream>>> =
            Arc::new(Mutex::new(HashMap::new()));

        let stop_bg = stop.clone();
        let disp_bg = dispatcher.clone();
        let conns_bg = conn_handles.clone();
        let sockets_bg = active_sockets.clone();
        let accept_handle = thread::Builder::new()
            .name("FerroUI Appium HTTP".to_owned())
            .spawn(move || {
                let mut next_conn_id: u64 = 1;
                while !stop_bg.load(Ordering::Acquire) {
                    if let Ok(mut guard) = conns_bg.lock() {
                        guard.retain(|h| !h.is_finished());
                    }
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let active_count = conns_bg
                                .lock()
                                .map(|g| g.len())
                                .unwrap_or(0);
                            if active_count >= MAX_APPIUM_CLIENTS {
                                let _ = stream.shutdown(std::net::Shutdown::Both);
                                continue;
                            }
                            let conn_id = next_conn_id;
                            next_conn_id = next_conn_id.saturating_add(1);
                            if let Ok(clone) = stream.try_clone() {
                                if let Ok(mut map) = sockets_bg.lock() {
                                    map.insert(conn_id, clone);
                                }
                            }
                            if stop_bg.load(Ordering::Acquire) {
                                if let Ok(mut map) = sockets_bg.lock() {
                                    map.remove(&conn_id);
                                }
                                let _ = stream.shutdown(std::net::Shutdown::Both);
                                break;
                            }
                            let disp = disp_bg.clone();
                            let conn_stop = stop_bg.clone();
                            let sockets_rm = sockets_bg.clone();
                            match thread::Builder::new()
                                .name("FerroUI Appium Conn".to_owned())
                                .spawn(move || {
                                    serve_http_conn(stream, addr.port(), disp, conn_stop);
                                    if let Ok(mut map) = sockets_rm.lock() {
                                        map.remove(&conn_id);
                                    }
                                })
                            {
                                Ok(handle) => {
                                    if let Ok(mut guard) = conns_bg.lock() {
                                        guard.retain(|h| !h.is_finished());
                                        guard.push(handle);
                                    }
                                }
                                Err(_) => {
                                    if let Ok(mut map) = sockets_bg.lock() {
                                        map.remove(&conn_id);
                                    }
                                }
                            }
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(8));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(20));
                        }
                    }
                }
            })?;

        Ok(Self {
            addr,
            dispatcher,
            stop,
            accept_handle: Mutex::new(Some(accept_handle)),
            conn_handles,
            active_sockets,
        })
    }

    /// Bound loopback socket address (`127.0.0.1:<port>`).
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Full HTTP base URL (`http://127.0.0.1:<port>`).
    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Full standalone W3C WebDriver BiDi WebSocket URL (`ws://127.0.0.1:<port>/session`).
    pub fn bidi_ws_url(&self) -> String {
        format!("ws://{}/session", self.addr)
    }

    /// Access to the underlying [`AppiumDispatcher`] (e.g. to pre-attach a live driver).
    pub fn dispatcher(&self) -> &Arc<AppiumDispatcher> {
        &self.dispatcher
    }

    /// Stops accepting new HTTP requests, shuts down active sockets, joins worker threads,
    /// and tears down all active sessions.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        if let Ok(mut guard) = self.accept_handle.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
        if let Ok(map) = self.active_sockets.lock() {
            for sock in map.values() {
                let _ = sock.shutdown(std::net::Shutdown::Both);
            }
        }
        let handles: Vec<thread::JoinHandle<()>> = self
            .conn_handles
            .lock()
            .ok()
            .map(|mut guard| guard.drain(..).collect())
            .unwrap_or_default();
        for handle in handles {
            let _ = handle.join();
        }
        self.dispatcher.clear_sessions();
    }
}

impl Drop for AppiumServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Stream wrapper replaying already-buffered HTTP upgrade header bytes into `tungstenite::accept`.
pub(crate) struct PrefixedStream {
    pub(crate) prefix: Vec<u8>,
    pub(crate) offset: usize,
    pub(crate) stream: TcpStream,
}

impl Read for PrefixedStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.offset < self.prefix.len() {
            let n = (self.prefix.len() - self.offset).min(buf.len());
            buf[..n].copy_from_slice(&self.prefix[self.offset..self.offset + n]);
            self.offset += n;
            return Ok(n);
        }
        self.stream.read(buf)
    }
}

impl Write for PrefixedStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

const MAX_HTTP_HEADER_BYTES: usize = 64 * 1024;

fn read_bounded_http_line<R: BufRead>(
    reader: &mut R,
    out: &mut String,
    budget: usize,
) -> io::Result<Option<usize>> {
    out.clear();
    let n = reader.take((budget + 1) as u64).read_line(out)?;
    if n == 0 {
        return Ok(Some(0));
    }
    if n > budget || (!out.ends_with('\n') && n == budget) {
        return Ok(None);
    }
    Ok(Some(n))
}

fn is_loopback_host_with_any_port(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('@')
        || trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
    {
        return false;
    }
    let host = if let Some(rest) = trimmed.strip_prefix('[') {
        let Some((inner, tail)) = rest.split_once(']') else {
            return false;
        };
        if !tail.is_empty() {
            let Some(port) = tail.strip_prefix(':') else {
                return false;
            };
            if port.is_empty()
                || !port.bytes().all(|b| b.is_ascii_digit())
                || port.parse::<u16>().is_err_and(|_| true)
                || port.parse::<u16>().ok() == Some(0)
            {
                return false;
            }
        }
        inner
    } else if let Some((h, port)) = trimmed.split_once(':') {
        if port.contains(':')
            || port.is_empty()
            || !port.bytes().all(|b| b.is_ascii_digit())
            || port.parse::<u16>().ok().is_none_or(|p| p == 0)
        {
            return false;
        }
        h
    } else {
        trimmed
    };
    host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1"
}

pub(crate) fn is_allowed_loopback_host_port(raw: &str, bound_port: u16) -> bool {
    let trimmed = raw.trim();
    let expected = [
        format!("127.0.0.1:{bound_port}"),
        format!("localhost:{bound_port}"),
        format!("[::1]:{bound_port}"),
    ];
    if expected.iter().any(|e| trimmed.eq_ignore_ascii_case(e)) {
        return true;
    }
    if bound_port == 80 {
        return trimmed.eq_ignore_ascii_case("127.0.0.1")
            || trimmed.eq_ignore_ascii_case("localhost")
            || trimmed.eq_ignore_ascii_case("[::1]");
    }
    false
}

pub(crate) fn is_same_origin_loopback(raw: &str, bound_port: u16) -> bool {
    let trimmed = raw.trim();
    let Some(rest) = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
    else {
        return false;
    };
    is_allowed_loopback_host_port(rest, bound_port)
}

fn is_locked_target_option_key(k: &str) -> bool {
    matches!(
        k,
        "app" | "args" | "appArgs" | "env" | "workingDir" | "addr" | "token" | "siteDir" | "cdpEndpoint" | "udid" | "headless"
    )
}

fn is_locked_top_level_target_key(k: &str) -> bool {
    matches!(
        k,
        "app"
            | "appium:app"
            | "ferroui:addr"
            | "ferroui:token"
            | "ferroui:siteDir"
            | "ferroui:cdpEndpoint"
            | "ferroui:args"
            | "ferroui:appArgs"
            | "ferroui:env"
            | "ferroui:headless"
            | "appium:udid"
            | "udid"
    )
}

fn caps_specify_target(caps: &Map<String, Value>) -> bool {
    if caps
        .get("ferroui:options")
        .and_then(Value::as_object)
        .is_some_and(|o| o.keys().any(|k| is_locked_target_option_key(k)))
    {
        return true;
    }
    caps.keys().any(|k| is_locked_top_level_target_key(k))
}

fn caps_request_process_launch(caps: &Map<String, Value>) -> bool {
    let opts = caps.get("ferroui:options").and_then(Value::as_object);
    let has_app = opts.and_then(|o| o.get("app").and_then(Value::as_str)).is_some()
        || caps.get("appium:app").and_then(Value::as_str).is_some()
        || caps.get("app").and_then(Value::as_str).is_some();
    let has_site = opts
        .and_then(|o| o.get("siteDir").and_then(Value::as_str))
        .is_some()
        || caps.get("ferroui:siteDir").and_then(Value::as_str).is_some();
    has_app || has_site
}

fn validate_request_against_locked_defaults(
    req: &Map<String, Value>,
    defaults: &Map<String, Value>,
) -> std::result::Result<(), (WebDriverErrorCode, String)> {
    let def_opts = defaults.get("ferroui:options").and_then(Value::as_object);
    let def_app = def_opts
        .and_then(|o| o.get("app").and_then(Value::as_str))
        .or_else(|| defaults.get("appium:app").and_then(Value::as_str))
        .or_else(|| defaults.get("app").and_then(Value::as_str));
    let def_addr = def_opts
        .and_then(|o| o.get("addr").and_then(Value::as_str))
        .or_else(|| defaults.get("ferroui:addr").and_then(Value::as_str));
    let def_site = def_opts
        .and_then(|o| o.get("siteDir").and_then(Value::as_str))
        .or_else(|| defaults.get("ferroui:siteDir").and_then(Value::as_str));

    let req_opts = req.get("ferroui:options").and_then(Value::as_object);
    let check_str = |provided: Option<&str>, pinned: Option<&str>, label: &str| {
        if let Some(p) = provided {
            if pinned != Some(p) {
                return Err((
                    WebDriverErrorCode::SessionNotCreated,
                    format!(
                        "server target is locked; request capability `{label}` cannot override server configuration"
                    ),
                ));
            }
        }
        Ok(())
    };

    check_str(req.get("app").and_then(Value::as_str), def_app, "app")?;
    check_str(
        req.get("appium:app").and_then(Value::as_str),
        def_app,
        "appium:app",
    )?;
    check_str(
        req_opts.and_then(|o| o.get("app").and_then(Value::as_str)),
        def_app,
        "ferroui:options.app",
    )?;
    check_str(
        req.get("ferroui:addr").and_then(Value::as_str),
        def_addr,
        "ferroui:addr",
    )?;
    check_str(
        req_opts.and_then(|o| o.get("addr").and_then(Value::as_str)),
        def_addr,
        "ferroui:options.addr",
    )?;
    check_str(
        req.get("ferroui:siteDir").and_then(Value::as_str),
        def_site,
        "ferroui:siteDir",
    )?;
    check_str(
        req_opts.and_then(|o| o.get("siteDir").and_then(Value::as_str)),
        def_site,
        "ferroui:options.siteDir",
    )?;

    let check_exact_opt = |req_val: Option<&Value>, def_val: Option<&Value>, label: &str| {
        if let Some(rv) = req_val {
            if !rv.is_null() && def_val != Some(rv) {
                return Err((
                    WebDriverErrorCode::SessionNotCreated,
                    format!(
                        "server target is locked; request capability `{label}` cannot override server configuration"
                    ),
                ));
            }
        }
        Ok(())
    };

    let def_args = def_opts
        .and_then(|o| o.get("args").or_else(|| o.get("appArgs")))
        .or_else(|| {
            defaults
                .get("ferroui:args")
                .or_else(|| defaults.get("ferroui:appArgs"))
        });
    check_exact_opt(req.get("ferroui:args"), def_args, "ferroui:args")?;
    check_exact_opt(req.get("ferroui:appArgs"), def_args, "ferroui:appArgs")?;
    check_exact_opt(
        req_opts.and_then(|o| o.get("args")),
        def_args,
        "ferroui:options.args",
    )?;
    check_exact_opt(
        req_opts.and_then(|o| o.get("appArgs")),
        def_args,
        "ferroui:options.appArgs",
    )?;

    let def_env = def_opts
        .and_then(|o| o.get("env"))
        .or_else(|| defaults.get("ferroui:env"));
    check_exact_opt(req.get("ferroui:env"), def_env, "ferroui:env")?;
    check_exact_opt(
        req_opts.and_then(|o| o.get("env")),
        def_env,
        "ferroui:options.env",
    )?;

    let def_cwd = def_opts.and_then(|o| o.get("workingDir"));
    check_exact_opt(
        req_opts.and_then(|o| o.get("workingDir")),
        def_cwd,
        "ferroui:options.workingDir",
    )?;

    Ok(())
}

fn write_simple_http_error(writer: &mut TcpStream, status: u16, reason: &str, msg: &str) {
    let resp = HttpResponse::err(WebDriverErrorCode::InvalidArgument, msg);
    let json_bytes = serde_json::to_vec(&resp.body).unwrap_or_else(|_| b"{}".to_vec());
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        json_bytes.len()
    );
    let _ = writer.write_all(header.as_bytes());
    let _ = writer.write_all(&json_bytes);
    let _ = writer.flush();
}

fn serve_http_conn(
    stream: TcpStream,
    bound_port: u16,
    dispatcher: Arc<AppiumDispatcher>,
    stop: Arc<AtomicBool>,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);

    loop {
        if stop.load(Ordering::Acquire) {
            break;
        }
        // Poll keep-alive idle connections with a short read timeout so server shutdown exits promptly.
        let _ = reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_millis(250)));
        let mut raw_head = Vec::with_capacity(512);
        let mut req_line = String::new();
        let idle_since = Instant::now();
        let mut header_too_large = false;
        let got_line = loop {
            if stop.load(Ordering::Acquire) {
                return;
            }
            let remaining = MAX_HTTP_HEADER_BYTES.saturating_sub(req_line.len());
            match (&mut reader).take((remaining + 1) as u64).read_line(&mut req_line) {
                Ok(0) => {
                    if req_line.is_empty() {
                        return;
                    }
                    break true;
                }
                Ok(_) if req_line.len() > MAX_HTTP_HEADER_BYTES => {
                    header_too_large = true;
                    break true;
                }
                Ok(_) if !req_line.ends_with('\n') => {
                    continue;
                }
                Ok(_) => break true,
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    if idle_since.elapsed() >= Duration::from_secs(30) {
                        return;
                    }
                    continue;
                }
                Err(_) => return,
            }
        };
        if !got_line {
            break;
        }
        if header_too_large {
            write_simple_http_error(
                &mut writer,
                400,
                "Bad Request",
                "HTTP request line exceeds header size limit",
            );
            break;
        }
        let _ = reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(30)));

        let trimmed = req_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        raw_head.extend_from_slice(req_line.as_bytes());
        let mut parts = trimmed.split_whitespace();
        let method = parts.next().unwrap_or("GET").to_owned();
        let path = parts.next().unwrap_or("/").to_owned();

        let mut content_length: Option<usize> = None;
        let mut bad_framing: Option<&'static str> = None;
        let mut is_chunked = false;
        let mut close_conn = false;
        let mut is_ws_upgrade = false;
        let mut host_header: Option<String> = None;
        let mut host_count: usize = 0;
        let mut origin_header: Option<String> = None;
        let mut origin_count: usize = 0;
        loop {
            let mut hline = String::new();
            let remaining = MAX_HTTP_HEADER_BYTES.saturating_sub(raw_head.len());
            if remaining == 0 {
                header_too_large = true;
                close_conn = true;
                break;
            }
            match read_bounded_http_line(&mut reader, &mut hline, remaining) {
                Ok(Some(0)) | Err(_) => return,
                Ok(None) => {
                    header_too_large = true;
                    close_conn = true;
                    break;
                }
                Ok(Some(_)) => {}
            }
            raw_head.extend_from_slice(hline.as_bytes());
            let h = hline.trim();
            if h.is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                let val = v.trim();
                if k.eq_ignore_ascii_case("content-length") {
                    if content_length.is_some() {
                        bad_framing = Some("duplicate Content-Length header");
                    } else if let Ok(parsed) = val.parse::<usize>() {
                        content_length = Some(parsed);
                    } else {
                        bad_framing = Some("invalid Content-Length header");
                    }
                } else if k.eq_ignore_ascii_case("transfer-encoding") {
                    if val.to_ascii_lowercase().contains("chunked") {
                        is_chunked = true;
                    } else {
                        bad_framing = Some("unsupported Transfer-Encoding");
                    }
                } else if k.eq_ignore_ascii_case("connection")
                    && val.split(',').any(|t| t.trim().eq_ignore_ascii_case("close"))
                {
                    close_conn = true;
                } else if k.eq_ignore_ascii_case("upgrade")
                    && val.to_ascii_lowercase().contains("websocket")
                {
                    is_ws_upgrade = true;
                } else if k.eq_ignore_ascii_case("host") {
                    host_count += 1;
                    host_header = Some(val.to_owned());
                } else if k.eq_ignore_ascii_case("origin") {
                    origin_count += 1;
                    origin_header = Some(val.to_owned());
                }
            }
        }

        if header_too_large {
            write_simple_http_error(
                &mut writer,
                400,
                "Bad Request",
                "HTTP request headers exceed 64 KiB limit",
            );
            break;
        }
        if is_chunked && content_length.is_some() {
            bad_framing = Some("conflicting Transfer-Encoding and Content-Length headers");
        }
        if let Some(msg) = bad_framing {
            write_simple_http_error(&mut writer, 400, "Bad Request", msg);
            break;
        }
        if host_count != 1 {
            write_simple_http_error(
                &mut writer,
                400,
                "Bad Request",
                "HTTP request requires a single Host header",
            );
            break;
        }
        if origin_count > 1 {
            write_simple_http_error(
                &mut writer,
                400,
                "Bad Request",
                "duplicate Origin header is forbidden",
            );
            break;
        }
        let validated_host = host_header.as_deref().unwrap_or("");
        if !is_allowed_loopback_host_port(validated_host, bound_port) {
            write_simple_http_error(
                &mut writer,
                403,
                "Forbidden",
                "forbidden Host header (must match bound loopback address and port)",
            );
            break;
        }
        let validated_origin: Option<&str> = match origin_header.as_deref() {
            None => None,
            Some(origin) if dispatcher.is_origin_allowed(origin, bound_port) => Some(origin),
            Some(_) => {
                write_simple_http_error(
                    &mut writer,
                    403,
                    "Forbidden",
                    "forbidden cross-origin Origin header",
                );
                break;
            }
        };

        // W3C WebDriver BiDi WebSocket upgrade on `/session` or `/session/<id>` (also `/wd/hub/...`).
        if method.eq_ignore_ascii_case("GET") && is_ws_upgrade {
            let path_no_q = path.split('?').next().unwrap_or(&path);
            let norm = path_no_q.strip_prefix("/wd/hub").unwrap_or(path_no_q);
            let segs: Vec<&str> = norm.split('/').filter(|s| !s.is_empty()).collect();
            let target_session = match segs.as_slice() {
                ["session"] => Ok(None),
                ["session", sid] => {
                    if dispatcher.has_session(sid) {
                        Ok(Some((*sid).to_owned()))
                    } else {
                        Err(HttpResponse::err(
                            WebDriverErrorCode::InvalidSessionId,
                            format!("no session with id '{sid}'"),
                        ))
                    }
                }
                _ => Err(HttpResponse::err(
                    WebDriverErrorCode::UnknownCommand,
                    format!("unknown WebDriver BiDi WebSocket endpoint: {path}"),
                )),
            };
            match target_session {
                Ok(initial_session) => {
                    let leftover = reader.buffer().to_vec();
                    let raw_stream = reader.into_inner();
                    drop(writer);
                    raw_head.extend_from_slice(&leftover);
                    let prefixed = PrefixedStream {
                        prefix: raw_head,
                        offset: 0,
                        stream: raw_stream,
                    };
                    let _ = crate::appium::bidi::serve_bidi_websocket(
                        prefixed,
                        dispatcher,
                        initial_session,
                        host_header,
                        stop,
                    );
                    return;
                }
                Err(resp) => {
                    let json_bytes = serde_json::to_vec(&resp.body).unwrap_or_else(|_| b"{}".to_vec());
                    let header = format!(
                        "HTTP/1.1 {} Not Found\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        resp.status,
                        json_bytes.len()
                    );
                    let _ = writer.write_all(header.as_bytes());
                    let _ = writer.write_all(&json_bytes);
                    let _ = writer.flush();
                    return;
                }
            }
        }

        let cors_headers = match validated_origin {
            Some(origin) => format!(
                "Access-Control-Allow-Origin: {origin}\r\nVary: Origin\r\nAccess-Control-Allow-Methods: GET, POST, DELETE, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type, Authorization, X-Requested-With\r\n"
            ),
            None => String::new(),
        };

        // Same-origin / explicitly allowed CORS preflight.
        if method.eq_ignore_ascii_case("OPTIONS") {
            let header = format!(
                "HTTP/1.1 204 No Content\r\n{cors_headers}Content-Length: 0\r\nConnection: {}\r\n\r\n",
                if close_conn { "close" } else { "keep-alive" }
            );
            if writer.write_all(header.as_bytes()).is_err() || writer.flush().is_err() {
                break;
            }
            if close_conn {
                break;
            }
            continue;
        }

        let mut body_too_large = false;
        let mut chunked_err: Option<&'static str> = None;
        let mut json_parse_err: Option<String> = None;
        let content_len = content_length.unwrap_or(0);
        let body_val = if is_chunked {
            let mut buf = Vec::new();
            loop {
                let mut sz_line = String::new();
                match read_bounded_http_line(&mut reader, &mut sz_line, 1024) {
                    Ok(Some(0)) | Err(_) => {
                        chunked_err = Some("unexpected EOF in chunked request body");
                        close_conn = true;
                        break;
                    }
                    Ok(None) => {
                        chunked_err = Some("chunk size line too large");
                        close_conn = true;
                        break;
                    }
                    Ok(Some(_)) => {}
                }
                let hex = sz_line.trim().split(';').next().unwrap_or("").trim();
                let Ok(chunk_sz) = usize::from_str_radix(hex, 16) else {
                    chunked_err = Some("invalid chunk size hex");
                    close_conn = true;
                    break;
                };
                if chunk_sz == 0 {
                    let mut trailer_bytes = 0usize;
                    loop {
                        let mut trailing = String::new();
                        let rem = MAX_HTTP_HEADER_BYTES.saturating_sub(trailer_bytes);
                        if rem == 0 {
                            chunked_err = Some("chunked trailers exceed limit");
                            close_conn = true;
                            break;
                        }
                        match read_bounded_http_line(&mut reader, &mut trailing, rem) {
                            Ok(Some(0)) | Err(_) => {
                                chunked_err = Some("unexpected EOF in chunked trailers");
                                close_conn = true;
                                break;
                            }
                            Ok(None) => {
                                chunked_err = Some("chunked trailer line too large");
                                close_conn = true;
                                break;
                            }
                            Ok(Some(n)) => {
                                trailer_bytes += n;
                                if trailing.trim().is_empty() {
                                    break;
                                }
                            }
                        }
                    }
                    break;
                }
                if buf.len().saturating_add(chunk_sz) > MAX_HTTP_BODY_BYTES {
                    body_too_large = true;
                    close_conn = true;
                    break;
                }
                let start = buf.len();
                buf.resize(start + chunk_sz, 0);
                if reader.read_exact(&mut buf[start..]).is_err() {
                    chunked_err = Some("truncated chunk data");
                    close_conn = true;
                    break;
                }
                let mut crlf = [0u8; 2];
                if reader.read_exact(&mut crlf).is_err() || crlf != *b"\r\n" {
                    chunked_err = Some("missing CRLF after chunk payload");
                    close_conn = true;
                    break;
                }
            }
            if body_too_large || chunked_err.is_some() || buf.iter().all(|b| b.is_ascii_whitespace()) {
                Value::Null
            } else {
                match serde_json::from_slice::<Value>(&buf) {
                    Ok(v) => v,
                    Err(e) => {
                        json_parse_err = Some(format!("malformed JSON request body: {e}"));
                        Value::Null
                    }
                }
            }
        } else if content_len > MAX_HTTP_BODY_BYTES {
            body_too_large = true;
            close_conn = true;
            Value::Null
        } else if content_len > 0 {
            let mut buf = vec![0u8; content_len];
            if reader.read_exact(&mut buf).is_err() {
                break;
            }
            if buf.iter().all(|b| b.is_ascii_whitespace()) {
                Value::Null
            } else {
                match serde_json::from_slice::<Value>(&buf) {
                    Ok(v) => v,
                    Err(e) => {
                        json_parse_err = Some(format!("malformed JSON request body: {e}"));
                        Value::Null
                    }
                }
            }
        } else {
            Value::Null
        };

        let resp = if let Some(msg) = chunked_err {
            HttpResponse::err(WebDriverErrorCode::InvalidArgument, msg)
        } else if body_too_large {
            HttpResponse::err(
                WebDriverErrorCode::InvalidArgument,
                format!("HTTP request body exceeds {MAX_HTTP_BODY_BYTES} byte limit"),
            )
        } else if let Some(msg) = json_parse_err {
            HttpResponse::err(WebDriverErrorCode::InvalidArgument, msg)
        } else {
            dispatcher.dispatch_with_host(&method, &path, body_val, host_header.as_deref())
        };
        let json_bytes = serde_json::to_vec(&resp.body).unwrap_or_else(|_| b"{}".to_vec());
        let reason = match resp.status {
            200 => "OK",
            204 => "No Content",
            400 => "Bad Request",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            _ => "Internal Server Error",
        };
        let header = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-cache\r\n{cors_headers}Connection: {}\r\n\r\n",
            resp.status,
            reason,
            json_bytes.len(),
            if close_conn { "close" } else { "keep-alive" }
        );
        if writer.write_all(header.as_bytes()).is_err()
            || writer.write_all(&json_bytes).is_err()
            || writer.flush().is_err()
        {
            break;
        }
        if close_conn {
            break;
        }
    }
}

// =============================================================================
// Helpers
// =============================================================================

pub(crate) fn merge_w3c_capabilities(body: &Value) -> std::result::Result<Map<String, Value>, String> {
    let mut merged = Map::new();
    if let Some(desired) = body.get("desiredCapabilities").and_then(Value::as_object) {
        for (k, v) in desired {
            merged.insert(k.clone(), v.clone());
        }
    }
    if let Some(caps) = body.get("capabilities").and_then(Value::as_object) {
        let mut always_keys = HashSet::new();
        if let Some(always) = caps.get("alwaysMatch").and_then(Value::as_object) {
            for (k, v) in always {
                always_keys.insert(k.clone());
                merged.insert(k.clone(), v.clone());
            }
        }
        if let Some(first_arr) = caps.get("firstMatch").and_then(Value::as_array) {
            if first_arr.is_empty() {
                return Err("W3C capabilities.firstMatch must be non-empty when present".to_owned());
            }
            let mut matched = false;
            for item in first_arr {
                let Some(obj) = item.as_object() else {
                    return Err("W3C capabilities.firstMatch entries must be JSON objects".to_owned());
                };
                if obj.keys().any(|k| always_keys.contains(k)) {
                    continue;
                }
                for (k, v) in obj {
                    merged.insert(k.clone(), v.clone());
                }
                matched = true;
                break;
            }
            if !matched {
                return Err(
                    "W3C capabilities.firstMatch conflicts with keys already set in alwaysMatch"
                        .to_owned(),
                );
            }
        }
    }
    Ok(merged)
}

fn create_driver_from_capabilities(
    caps: &Map<String, Value>,
) -> Result<Box<dyn AutomationDriver + Send>> {
    let opts = caps.get("ferroui:options").and_then(Value::as_object);
    let str_cap = |k: &str| caps.get(k).and_then(Value::as_str);
    let opt_str = |opt_key: &str, top_key: &str| {
        opts.and_then(|o| o.get(opt_key).and_then(Value::as_str))
            .or_else(|| str_cap(top_key))
    };

    if let Some(addr) = opt_str("addr", "ferroui:addr") {
        let token = opt_str("token", "ferroui:token").map(ToOwned::to_owned);
        return Ok(Box::new(TcpDriver::connect(addr, token)?));
    }
    if let Some(site_dir) = opt_str("siteDir", "ferroui:siteDir") {
        let mut cfg = BrowserLaunchConfig::new(site_dir);
        let headless = opts
            .and_then(|o| o.get("headless").and_then(Value::as_bool))
            .or_else(|| caps.get("ferroui:headless").and_then(Value::as_bool));
        if let Some(h) = headless {
            cfg = cfg.headless(h);
        }
        return Ok(Box::new(BrowserCdpDriver::launch(cfg)?));
    }
    let platform = str_cap("platformName").unwrap_or_default();
    if platform.eq_ignore_ascii_case("android") {
        if let Some(udid) = str_cap("appium:udid").or_else(|| str_cap("udid")) {
            let port = caps
                .get("ferroui:port")
                .and_then(Value::as_u64)
                .unwrap_or(9335) as u16;
            let token = opt_str("token", "ferroui:token").map(ToOwned::to_owned);
            let adb = std::env::var("ADB").unwrap_or_else(|_| "adb".to_owned());
            return Ok(Box::new(AndroidAdbDriver::connect(
                adb,
                udid,
                port,
                token,
                Duration::from_secs(30),
            )?));
        }
    }
    if platform.eq_ignore_ascii_case("ios") {
        if let Some(udid) = str_cap("appium:udid").or_else(|| str_cap("udid")) {
            let port = caps
                .get("ferroui:port")
                .and_then(Value::as_u64)
                .unwrap_or(9335) as u16;
            let bundle = str_cap("appium:bundleId")
                .or_else(|| str_cap("bundleId"))
                .unwrap_or("org.ferroui.control-catalog");
            let token = opt_str("token", "ferroui:token").map(ToOwned::to_owned);
            return Ok(Box::new(IosSimDriver::connect(
                udid,
                bundle,
                port,
                token,
                Duration::from_secs(30),
            )?));
        }
    }
    if let Some(app) = opts
        .and_then(|o| o.get("app").and_then(Value::as_str))
        .or_else(|| str_cap("appium:app"))
        .or_else(|| str_cap("app"))
    {
        let mut cfg = LaunchConfig::new(app);
        let mut has_headless_arg = false;
        let args_val = opts
            .and_then(|o| o.get("args").or_else(|| o.get("appArgs")))
            .or_else(|| {
                caps.get("ferroui:args")
                    .or_else(|| caps.get("ferroui:appArgs"))
            });
        if let Some(arr) = args_val.and_then(Value::as_array) {
            for item in arr {
                if let Some(a) = item.as_str() {
                    if a == "--headless" {
                        has_headless_arg = true;
                    }
                    cfg = cfg.arg(a);
                }
            }
        }
        let want_headless = opts
            .and_then(|o| o.get("headless").and_then(Value::as_bool))
            .or_else(|| caps.get("ferroui:headless").and_then(Value::as_bool))
            .unwrap_or(false);
        if want_headless {
            if !has_headless_arg {
                cfg = cfg.arg("--headless");
            }
            cfg = cfg.env("FERROUI_HEADLESS", "1");
        }
        let env_val = opts
            .and_then(|o| o.get("env"))
            .or_else(|| caps.get("ferroui:env"));
        if let Some(env_map) = env_val.and_then(Value::as_object) {
            for (k, v) in env_map {
                if let Some(s) = v.as_str() {
                    cfg = cfg.env(k, s);
                }
            }
        }
        if let Some(dir) = opts.and_then(|o| o.get("workingDir").and_then(Value::as_str)) {
            cfg = cfg.working_dir(dir);
        }
        if let Some(ms) = opts.and_then(|o| o.get("startupTimeoutMs").and_then(Value::as_u64)) {
            cfg = cfg.startup_timeout(Duration::from_millis(ms.max(1000)));
        }
        return Ok(Box::new(TcpDriver::launch(cfg)?));
    }
    Err(AutomationError::invalid_input(
        "capabilities must specify one of `ferroui:options`, `ferroui:addr`, `ferroui:siteDir`, `appium:app`, or mobile `platformName` + `appium:udid`",
    ))
}

fn element_ref_json(node_id: NodeId) -> Value {
    let s = node_id.to_string();
    json!({
        W3C_ELEMENT_KEY: s,
        LEGACY_ELEMENT_KEY: s
    })
}

fn parse_node_id(eid: &str) -> Result<NodeId> {
    eid.parse::<NodeId>()
        .map_err(|_| AutomationError::not_found(format!("invalid element reference '{eid}'")))
}

fn parse_by_body(body: &Value) -> Result<By> {
    let using = body
        .get("using")
        .and_then(Value::as_str)
        .ok_or_else(|| AutomationError::invalid_input("locator request missing `using`"))?;
    let value = body
        .get("value")
        .and_then(Value::as_str)
        .ok_or_else(|| AutomationError::invalid_input("locator request missing `value`"))?;
    By::from_wire(using, value).ok_or_else(|| {
        AutomationError::invalid_input(format!("unsupported locator strategy '{using}'"))
    })
}

fn by_to_selector(strategy: &By) -> Result<Selector> {
    Ok(match strategy {
        By::Id(v) => by::id(v.clone()),
        By::AccessibilityId(v) => Selector::Or {
            terms: vec![
                by::id(v.clone()),
                by::name(v.clone()),
                by::text(v.clone()),
            ],
        },
        By::Name(v) => Selector::Or {
            terms: vec![by::name(v.clone()), by::text(v.clone())],
        },
        By::ClassName(v) | By::TagName(v) => by::type_name(v.clone()),
        By::CssSelector(v) | By::FerroUi(v) => Selector::parse(v)?,
        By::LinkText(v) => by::text(v.clone()),
        By::PartialLinkText(v) => by::contains(v.clone()),
        By::XPath(_)
        | By::AndroidUiAutomator(_)
        | By::IosPredicateString(_)
        | By::IosClassChain(_) => {
            return Err(AutomationError::invalid_input(
                "tree-evaluated locator strategy should not be converted to Selector",
            ));
        }
    })
}

fn dispatch_webdriver_keys<D: AutomationDriver + ?Sized>(
    sess: &mut ActiveSession<D>,
    node_id: Option<NodeId>,
    text: &str,
) -> Result<()> {
    let mut mods = Modifiers::NONE;
    let mut text_buf = String::new();
    let flush_text = |sess: &mut ActiveSession<D>, buf: &mut String| -> Result<()> {
        if !buf.is_empty() {
            let chunk = std::mem::take(buf);
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id,
                input: InputCommand::TextInput { text: chunk },
            })?;
        }
        Ok(())
    };

    for ch in text.chars() {
        if ch == '\u{E000}' {
            flush_text(sess, &mut text_buf)?;
            mods = Modifiers::NONE;
            continue;
        }
        if let Some(special) = Keys::decode_pua(ch) {
            flush_text(sess, &mut text_buf)?;
            match special {
                "Shift" => mods.shift = !mods.shift,
                "Control" => mods.ctrl = !mods.ctrl,
                "Alt" => mods.alt = !mods.alt,
                "Meta" => mods.meta = !mods.meta,
                "Space" if !mods.ctrl && !mods.alt && !mods.meta => {
                    sess.driver.send(Command::DispatchInput {
                        window_id: sess.active_window,
                        node_id,
                        input: InputCommand::KeyPress {
                            key: "Space".to_owned(),
                            physical_key: None,
                            modifiers: mods,
                            device: KeyDeviceKind::Keyboard,
                        },
                    })?;
                    text_buf.push(' ');
                }
                other => {
                    sess.driver.send(Command::DispatchInput {
                        window_id: sess.active_window,
                        node_id,
                        input: InputCommand::KeyPress {
                            key: other.to_owned(),
                            physical_key: None,
                            modifiers: mods,
                            device: KeyDeviceKind::Keyboard,
                        },
                    })?;
                }
            }
        } else if mods.ctrl || mods.alt || mods.meta {
            flush_text(sess, &mut text_buf)?;
            sess.driver.send(Command::DispatchInput {
                window_id: sess.active_window,
                node_id,
                input: InputCommand::KeyPress {
                    key: ch.to_uppercase().to_string(),
                    physical_key: None,
                    modifiers: mods,
                    device: KeyDeviceKind::Keyboard,
                },
            })?;
        } else if mods.shift {
            text_buf.push_str(&shift_char(ch));
        } else {
            text_buf.push(ch);
        }
    }
    flush_text(sess, &mut text_buf)
}

pub(crate) fn crop_image(
    full: &ImageBuffer,
    bounds: crate::protocol::RectF,
    scale: f64,
) -> Option<ImageBuffer> {
    if !bounds.x.is_finite()
        || !bounds.y.is_finite()
        || !bounds.width.is_finite()
        || !bounds.height.is_finite()
        || bounds.width <= 0.0
        || bounds.height <= 0.0
    {
        return None;
    }
    let rx0 = (bounds.x * scale).round();
    let ry0 = (bounds.y * scale).round();
    let rx1 = (bounds.right() * scale).round();
    let ry1 = (bounds.bottom() * scale).round();
    if rx1 <= 0.0 || ry1 <= 0.0 || rx0 >= full.width as f64 || ry0 >= full.height as f64 {
        return None;
    }
    let x0 = rx0.max(0.0) as u32;
    let y0 = ry0.max(0.0) as u32;
    let x1 = (rx1.max(0.0) as u32).min(full.width);
    let y1 = (ry1.max(0.0) as u32).min(full.height);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let w = x1 - x0;
    let h = y1 - y0;
    let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
    for row in 0..h {
        let src_off = (((y0 + row) as usize) * (full.width as usize) + (x0 as usize)) * 4;
        let dst_off = ((row as usize) * (w as usize)) * 4;
        let len = (w as usize) * 4;
        pixels[dst_off..dst_off + len].copy_from_slice(&full.pixels[src_off..src_off + len]);
    }
    Some(ImageBuffer {
        width: w,
        height: h,
        pixels,
    })
}

fn css_to_ferroui_property(css: &str) -> &str {
    match css.to_ascii_lowercase().as_str() {
        "background" | "background-color" => "Background",
        "color" => "Foreground",
        "font-family" => "FontFamily",
        "font-size" => "FontSize",
        "font-weight" => "FontWeight",
        "opacity" => "Opacity",
        "width" => "Width",
        "height" => "Height",
        "padding" => "Padding",
        "margin" => "Margin",
        _ => css,
    }
}

fn android_keycode_to_ferroui(code: u64) -> &'static str {
    match code {
        4 => "BrowserBack",
        19 => "Up",
        20 => "Down",
        21 => "Left",
        22 => "Right",
        23 | 66 => "Enter",
        24 => "VolumeUp",
        25 => "VolumeDown",
        61 => "Tab",
        62 => "Space",
        67 => "Back",
        111 => "Escape",
        112 => "Delete",
        _ => "Space",
    }
}

pub(crate) fn url_decode(raw: &str) -> String {
    let mut out = Vec::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn automation_err_to_w3c(err: AutomationError) -> HttpResponse {
    let msg = err.to_string();
    let low = msg.to_ascii_lowercase();
    let code = if low.contains("stale element reference") {
        WebDriverErrorCode::StaleElementReference
    } else if low.contains("not interactable") {
        WebDriverErrorCode::ElementNotInteractable
    } else if low.contains("invalid xpath")
        || low.contains("invalid selector")
        || low.contains("invalid css")
        || low.contains("invalid predicate")
        || low.contains("invalid uiautomator")
        || low.contains("invalid class chain")
        || low.contains("unknown selector key")
        || low.contains("empty selector")
        || low.contains("unsupported css")
        || low.contains("css attribute selector")
        || low.contains("unclosed '['")
        || low.contains("unclosed '('")
        || low.contains("unterminated")
        || low.contains("missing closing")
    {
        WebDriverErrorCode::InvalidSelector
    } else {
        match err {
            AutomationError::NotFound(_) => WebDriverErrorCode::NoSuchElement,
            AutomationError::InvalidInput(_) => WebDriverErrorCode::InvalidArgument,
            AutomationError::Timeout(_) => WebDriverErrorCode::Timeout,
            AutomationError::Unsupported(_) => WebDriverErrorCode::UnsupportedOperation,
            _ => WebDriverErrorCode::UnknownError,
        }
    };
    HttpResponse::err(code, msg)
}
