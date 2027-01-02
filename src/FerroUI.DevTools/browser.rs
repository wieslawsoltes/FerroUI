use crate::input::Input;
use crate::protocol::{
    invoke_optional_page_action, response, string, CdpSession, Error, PreparedCommand, Result,
};
use ferroui_base::logging::LogEventLevel;
use ferroui_base::reactive::Subscription;
use ferroui_base::{PixelPoint, Rect, Ref, Size, WeakRef};
use ferroui_controls::{Application, TopLevel, Window, WindowState};
use ferroui_inspect::target::Target as InspectTarget;
use ferroui_inspect::{LogCapture, LogEntry, LogGuard};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

struct Target {
    root: WeakRef<TopLevel>,
    closed: Rc<Cell<bool>>,
    /// The closed handler of the root, removed when the target is dropped.
    _subscription: Subscription,
}
struct Connection {
    direct: Option<u64>,
    browser_sessions: HashSet<String>,
    parents: BTreeMap<String, String>,
    sessions: BTreeMap<String, (u64, CdpSession)>,
    discover: bool,
    discover_parent: String,
    auto_attach: bool,
    auto_attach_parent: String,
    detached_targets: HashSet<u64>,
    known: HashSet<u64>,
    events: Vec<Value>,
}

struct BrowserState {
    targets: BTreeMap<u64, Target>,
    next_target: u64,
    next_session: u64,
}

fn parse_target_id(id: &str) -> Option<u64> {
    if id.is_empty() || id.starts_with('0') {
        return None;
    }
    id.parse::<u64>().ok().filter(|n| *n > 0)
}

impl BrowserState {
    fn register(&mut self, root: &Ref<TopLevel>) -> String {
        if let Some((id, _)) = self
            .targets
            .iter()
            .find(|(_, t)| t.root.upgrade().as_ref() == Some(root) && !t.closed.get())
        {
            return id.to_string();
        }
        let id = self.next_target;
        self.next_target += 1;
        let closed = Rc::new(Cell::new(false));
        let flag = closed.clone();
        let subscription = root.closed(move || flag.set(true));
        self.targets.insert(
            id,
            Target {
                root: root.downgrade(),
                closed,
                _subscription: subscription,
            },
        );
        id.to_string()
    }

    fn refresh(&mut self) {
        self.targets.retain(|_, t| {
            !t.closed.get()
                && t.root
                    .upgrade()
                    .is_some_and(|r| r.platform_impl().is_some())
        });
        if let Some(lifetime) = Application::current().and_then(|a| a.application_lifetime()) {
            if let Some(desktop) = lifetime.as_classic_desktop_style_application_lifetime() {
                for window in desktop.windows() {
                    let top = window.upcast::<TopLevel>();
                    if top.platform_impl().is_some() {
                        self.register(&top);
                    }
                }
            } else if let Some(single_tl) = lifetime.as_single_top_level_application_lifetime() {
                if let Some(top) = single_tl
                    .top_level()
                    .filter(|t| t.platform_impl().is_some())
                {
                    self.register(&top);
                }
            } else if let Some(single_view) = lifetime.as_single_view_application_lifetime() {
                if let Some(top) = single_view
                    .main_view()
                    .and_then(|v| TopLevel::get_top_level(Some(&v)))
                    .filter(|t| t.platform_impl().is_some())
                {
                    self.register(&top);
                }
            }
        }
        let mut pending: Vec<_> = self
            .targets
            .values()
            .filter(|t| !t.closed.get())
            .filter_map(|t| t.root.upgrade())
            .filter(|r| r.platform_impl().is_some())
            .collect();
        let mut seen = Vec::new();
        while let Some(root) = pending.pop() {
            if seen.contains(&root) {
                continue;
            }
            seen.push(root.clone());
            for popup in root.opened_popups() {
                if let Some(top) = popup
                    .host()
                    .and_then(|h| h.as_popup_root())
                    .map(|r| r.upcast::<TopLevel>())
                    .filter(|t| t.platform_impl().is_some())
                {
                    self.register(&top);
                    pending.push(top);
                }
            }
        }
        self.targets.retain(|_, t| {
            !t.closed.get()
                && t.root
                    .upgrade()
                    .is_some_and(|r| r.platform_impl().is_some())
        });
    }

    fn live_root(&self, id: u64) -> Result<Ref<TopLevel>> {
        self.targets
            .get(&id)
            .filter(|t| !t.closed.get())
            .and_then(|t| t.root.upgrade())
            .filter(|r| r.platform_impl().is_some())
            .ok_or_else(|| Error::server("Unknown target"))
    }

    fn info(&self, id: u64, attached: bool) -> Result<Value> {
        let root = self.live_root(id)?;
        let is_popup = root.is::<ferroui_controls::primitives::PopupRoot>();
        let target_type = if is_popup { "other" } else { "page" };
        let title = root
            .cast::<Window>()
            .and_then(|w| w.title())
            .unwrap_or_else(|| root.get_type().name().into());
        let id_str = id.to_string();
        Ok(
            json!({"targetId":id_str,"type":target_type,"title":title,"url":format!("ferroui://{id_str}"),"attached":attached,"canAccessOpener":false,"browserContextId":"default"}),
        )
    }

    fn attach(&mut self, c: &mut Connection, target: u64, parent: &str) -> Result<String> {
        if c.sessions.len() + c.browser_sessions.len() >= 64 {
            return Err(Error::server("Session limit reached"));
        }
        let root = self.live_root(target)?;
        let session = format!("session-{}", self.next_session);
        self.next_session += 1;
        let target_str = target.to_string();
        c.sessions.insert(
            session.clone(),
            (target, CdpSession::new(&root, target_str)),
        );
        c.parents.insert(session.clone(), parent.into());
        c.detached_targets.remove(&target);
        c.events.push(with_session(
            json!({"method":"Target.attachedToTarget","params":{"sessionId":session,"targetInfo":self.info(target, true)?,"waitingForDebugger":false}}),
            parent,
        ));
        Ok(session)
    }

    fn is_attached_in_connection(c: &Connection, id: u64) -> bool {
        c.direct == Some(id) || c.sessions.values().any(|(t, _)| *t == id)
    }

    fn browser_command(
        &mut self,
        c: &mut Connection,
        method: &str,
        p: &Value,
        parent: &str,
    ) -> Result<Value> {
        match method {
            "Browser.getVersion" => Ok(
                json!({"protocolVersion":"1.3","product":concat!("FerroUI/",env!("CARGO_PKG_VERSION")),"revision":"0","userAgent":"FerroUI","jsVersion":"0"}),
            ),
            "Target.getBrowserContexts" => Ok(json!({"browserContextIds":[]})),
            "Target.getTargets" => Ok(json!({
                "targetInfos": self
                    .targets
                    .keys()
                    .filter_map(|&id| self.info(id, Self::is_attached_in_connection(c, id)).ok())
                    .collect::<Vec<_>>()
            })),
            "Target.getTargetInfo" => {
                let session_target = c.sessions.get(parent).map(|(t, _)| *t);
                let requested = match p.get("targetId") {
                    None | Some(Value::Null) => None,
                    Some(v) => {
                        let s = v
                            .as_str()
                            .ok_or_else(|| Error::params("targetId must be a string"))?;
                        Some(parse_target_id(s).ok_or_else(|| Error::server("Unknown target"))?)
                    }
                };
                if let Some(id) = requested.or(session_target).or(c.direct) {
                    let attached = Self::is_attached_in_connection(c, id);
                    Ok(json!({"targetInfo": self.info(id, attached)?}))
                } else {
                    Ok(
                        json!({"targetInfo":{"targetId":"browser","type":"browser","title":"FerroUI","url":"","attached":true,"canAccessOpener":false}}),
                    )
                }
            }
            "Target.setDiscoverTargets" => {
                c.discover = p["discover"]
                    .as_bool()
                    .ok_or_else(|| Error::params("discover must be boolean"))?;
                c.discover_parent = if c.browser_sessions.contains(parent) {
                    parent.to_owned()
                } else {
                    String::new()
                };
                c.known.clear();
                self.update_connection(c);
                Ok(json!({}))
            }
            "Target.setAutoAttach" => {
                let auto_attach = p["autoAttach"]
                    .as_bool()
                    .ok_or_else(|| Error::params("autoAttach must be boolean"))?;
                if auto_attach && p["flatten"] != true {
                    return Err(Error::params("Only flattened sessions are supported"));
                }
                // On the socket of one page, auto-attach is about that page's own sub-targets,
                // which a window does not have; only the browser socket attaches the windows.
                c.auto_attach = auto_attach && c.direct.is_none();
                if c.auto_attach {
                    c.detached_targets.clear();
                    c.auto_attach_parent = if c.browser_sessions.contains(parent) {
                        parent.to_owned()
                    } else {
                        String::new()
                    };
                }
                self.update_connection(c);
                Ok(json!({}))
            }
            "Target.attachToBrowserTarget" => {
                if c.sessions.len() + c.browser_sessions.len() >= 64 {
                    return Err(Error::server("Session limit reached"));
                }
                let session = format!("browser-session-{}", self.next_session);
                self.next_session += 1;
                c.browser_sessions.insert(session.clone());
                Ok(json!({"sessionId":session}))
            }
            "Target.attachToTarget" => {
                if p["flatten"] != true {
                    return Err(Error::params("Only flattened sessions are supported"));
                }
                let target_str = string(p, "targetId")?;
                let target_id =
                    parse_target_id(target_str).ok_or_else(|| Error::server("Unknown target"))?;
                let attach_parent = if c.browser_sessions.contains(parent) {
                    parent
                } else {
                    ""
                };
                Ok(json!({"sessionId": self.attach(c, target_id, attach_parent)?}))
            }
            "Target.detachFromTarget" => {
                let id = match p.get("sessionId") {
                    None | Some(Value::Null) if !parent.is_empty() => parent,
                    None | Some(Value::Null) => {
                        return Err(Error::params("sessionId must be a string"))
                    }
                    Some(v) => v
                        .as_str()
                        .ok_or_else(|| Error::params("sessionId must be a string"))?,
                };
                if id.is_empty() {
                    return Err(Error::params("sessionId must not be empty"));
                }
                if c.browser_sessions.remove(id) {
                    if c.auto_attach_parent == id {
                        c.auto_attach_parent.clear();
                    }
                    if c.discover_parent == id {
                        c.discover_parent.clear();
                    }
                    let children: Vec<_> = c
                        .parents
                        .iter()
                        .filter(|(_, p)| p.as_str() == id)
                        .map(|(s, _)| s.clone())
                        .collect();
                    for child in children {
                        if let Some((t, _)) = c.sessions.remove(&child) {
                            c.detached_targets.insert(t);
                        }
                        c.parents.remove(&child);
                    }
                    return Ok(json!({}));
                }
                let (target, _) = c
                    .sessions
                    .remove(id)
                    .ok_or_else(|| Error::server("Unknown session"))?;
                c.detached_targets.insert(target);
                let owner_parent = c.parents.remove(id).unwrap_or_default();
                c.events.push(with_session(
                    json!({"method":"Target.detachedFromTarget","params":{"sessionId":id,"targetId":target.to_string()}}),
                    &owner_parent,
                ));
                Ok(json!({}))
            }
            "Browser.getWindowForTarget" => {
                let session_target = c.sessions.get(parent).map(|(t, _)| *t);
                let requested = match p.get("targetId") {
                    None | Some(Value::Null) => None,
                    Some(v) => {
                        let s = v
                            .as_str()
                            .ok_or_else(|| Error::params("targetId must be a string"))?;
                        Some(parse_target_id(s).ok_or_else(|| Error::server("Unknown target"))?)
                    }
                };
                let target_id = requested
                    .or(session_target)
                    .or(c.direct)
                    .or_else(|| self.targets.keys().next().copied())
                    .ok_or_else(|| Error::server("No target available"))?;
                let root = self.live_root(target_id)?;
                Ok(json!({
                    "windowId": target_id,
                    "bounds": window_bounds_json(&root)
                }))
            }
            "Browser.getWindowBounds" => {
                let window_id = p["windowId"]
                    .as_u64()
                    .ok_or_else(|| Error::params("windowId must be an integer"))?;
                let root = self
                    .live_root(window_id)
                    .map_err(|_| Error::server("Unknown windowId"))?;
                Ok(json!({ "bounds": window_bounds_json(&root) }))
            }
            "Browser.setWindowBounds" => {
                let window_id = p["windowId"]
                    .as_u64()
                    .ok_or_else(|| Error::params("windowId must be an integer"))?;
                let bounds = p["bounds"]
                    .as_object()
                    .ok_or_else(|| Error::params("bounds must be an object"))?;
                let root = self
                    .live_root(window_id)
                    .map_err(|_| Error::server("Unknown windowId"))?;
                if let Some(state_val) = bounds.get("windowState").filter(|v| !v.is_null()) {
                    let state_str = state_val
                        .as_str()
                        .ok_or_else(|| Error::params("windowState must be a string"))?;
                    if let Some(win) = root.cast::<Window>() {
                        let state = match state_str {
                            "normal" => WindowState::Normal,
                            "minimized" => WindowState::Minimized,
                            "maximized" => WindowState::Maximized,
                            "fullscreen" => WindowState::FullScreen,
                            _ => {
                                return Err(Error::params(
                                    "windowState must be normal, minimized, maximized, or fullscreen",
                                ))
                            }
                        };
                        win.set_window_state(state);
                    }
                }
                let left = bounds
                    .get("left")
                    .and_then(Value::as_f64)
                    .filter(|v| v.is_finite());
                let top = bounds
                    .get("top")
                    .and_then(Value::as_f64)
                    .filter(|v| v.is_finite());
                if left.is_some() || top.is_some() {
                    if let Some(win) = root.cast::<Window>() {
                        let cur = win.position();
                        let x = left.map_or(cur.x, |v| v.round() as i32);
                        let y = top.map_or(cur.y, |v| v.round() as i32);
                        win.set_position(PixelPoint::new(x, y));
                    }
                }
                let width = bounds.get("width").and_then(Value::as_f64);
                let height = bounds.get("height").and_then(Value::as_f64);
                if width.is_some() || height.is_some() {
                    let cur = root.bounds().size();
                    let w = width.unwrap_or(cur.width);
                    let h = height.unwrap_or(cur.height);
                    if !w.is_finite()
                        || !h.is_finite()
                        || w < 1.0
                        || h < 1.0
                        || w > 16384.0
                        || h > 16384.0
                    {
                        return Err(Error::params(
                            "Window width and height must be in 1..=16384",
                        ));
                    }
                    root.set_width(w);
                    root.set_height(h);
                    root.measure(Size::new(w, h));
                    root.arrange(Rect::new(0.0, 0.0, w, h));
                }
                Ok(json!({}))
            }
            "Browser.setDownloadBehavior" | "Browser.close" => Ok(json!({})),
            "Target.activateTarget" => {
                let id = parse_target_id(string(p, "targetId")?)
                    .ok_or_else(|| Error::server("Unknown target"))?;
                let root = self.live_root(id)?;
                if let Some(win) = root.cast::<Window>() {
                    win.activate();
                }
                Ok(json!({}))
            }
            "Target.closeTarget" => {
                let id = parse_target_id(string(p, "targetId")?)
                    .ok_or_else(|| Error::server("Unknown target"))?;
                let root = self.live_root(id)?;
                if let Some(win) = root.cast::<Window>() {
                    win.close();
                    Ok(json!({"success": true}))
                } else {
                    Ok(json!({"success": false}))
                }
            }
            _ => Err(Error::method(method)),
        }
    }

    fn update_connection(&mut self, c: &mut Connection) {
        let current: HashSet<u64> = self.targets.keys().copied().collect();
        c.detached_targets.retain(|id| current.contains(id));
        if c.discover {
            let discover_parent = if c.discover_parent.is_empty()
                || c.browser_sessions.contains(&c.discover_parent)
            {
                c.discover_parent.clone()
            } else {
                String::new()
            };
            let mut created: Vec<u64> = current.difference(&c.known).copied().collect();
            created.sort_unstable();
            for id in created {
                let attached = Self::is_attached_in_connection(c, id);
                if let Ok(info) = self.info(id, attached) {
                    c.events.push(with_session(
                        json!({"method":"Target.targetCreated","params":{"targetInfo":info}}),
                        &discover_parent,
                    ));
                }
            }
            let mut destroyed: Vec<u64> = c.known.difference(&current).copied().collect();
            destroyed.sort_unstable();
            for id in destroyed {
                c.events.push(with_session(
                    json!({"method":"Target.targetDestroyed","params":{"targetId":id.to_string()}}),
                    &discover_parent,
                ));
            }
        }
        c.known = current;
        let removed: Vec<_> = c
            .sessions
            .iter()
            .filter(|(_, (id, _))| !self.targets.contains_key(id))
            .map(|(s, (t, _))| (s.clone(), *t))
            .collect();
        for (s, t) in removed {
            c.sessions.remove(&s);
            let parent = c.parents.remove(&s).unwrap_or_default();
            c.events.push(with_session(
                json!({"method":"Target.detachedFromTarget","params":{"sessionId":s,"targetId":t.to_string()}}),
                &parent,
            ));
        }
        if c.auto_attach {
            let attach_parent = if c.auto_attach_parent.is_empty()
                || c.browser_sessions.contains(&c.auto_attach_parent)
            {
                c.auto_attach_parent.clone()
            } else {
                String::new()
            };
            let ids: Vec<u64> = self
                .targets
                .iter()
                .filter(|(id, target)| {
                    !c.detached_targets.contains(*id)
                        && !c.sessions.values().any(|(t, _)| t == *id)
                        && target
                            .root
                            .upgrade()
                            .is_some_and(|r| !r.is::<ferroui_controls::primitives::PopupRoot>())
                })
                .map(|(&id, _)| id)
                .collect();
            for id in ids {
                let _ = self.attach(c, id, &attach_parent);
            }
        }
    }
}

/// UI-thread target registry and flattened CDP session router, shared by the native server and
/// browser bridge. Window and popup discovery follows the desktop application lifetime.
pub struct Browser {
    state: BrowserState,
    connections: BTreeMap<u64, Connection>,
    next_connection: u64,
    /// The log capture shared with the other servers of the process.
    _logs: LogGuard,
}
impl Default for Browser {
    fn default() -> Self {
        Self::new()
    }
}
impl Browser {
    pub fn new() -> Self {
        Self {
            state: BrowserState {
                targets: BTreeMap::new(),
                next_target: 1,
                next_session: 1,
            },
            connections: BTreeMap::new(),
            next_connection: 1,
            _logs: LogCapture::install(),
        }
    }
    /// Explicit registration also supports custom lifetimes. The registry retains only a weak root.
    pub fn register(&mut self, root: &Ref<TopLevel>) -> String {
        self.state.register(root)
    }
    pub fn refresh(&mut self) {
        self.state.refresh();
    }
    fn is_attached_anywhere(&self, id: u64) -> bool {
        self.connections
            .values()
            .any(|c| BrowserState::is_attached_in_connection(c, id))
    }
    pub fn discovery(&mut self, port: u16) -> Value {
        self.state.refresh();
        self.state
            .targets
            .keys()
            .filter_map(|&id| self.state.info(id, self.is_attached_anywhere(id)).ok())
            .map(|info| {
                let id = info["targetId"].as_str().unwrap();
                json!({"id":id,"type":info["type"],"title":info["title"],"description":"FerroUI native visual tree","url":info["url"],"webSocketDebuggerUrl":format!("ws://127.0.0.1:{port}/devtools/page/{id}"),"devtoolsFrontendUrl":format!("devtools://devtools/bundled/devtools_app.html?ws=127.0.0.1:{port}/devtools/page/{id}")})
            })
            .collect()
    }
    pub fn version(port: u16) -> Value {
        json!({"Browser":concat!("FerroUI/",env!("CARGO_PKG_VERSION")),"Protocol-Version":"1.3","User-Agent":"FerroUI","V8-Version":"0","WebKit-Version":"0","webSocketDebuggerUrl":format!("ws://127.0.0.1:{port}/devtools/browser")})
    }
    pub fn connect(&mut self, target: Option<&str>) -> std::result::Result<u64, String> {
        self.state.refresh();
        let target_num = match target {
            None => None,
            Some(s) => Some(parse_target_id(s).ok_or("Unknown target")?),
        };
        let mut connection = Connection {
            direct: target_num,
            browser_sessions: HashSet::new(),
            parents: BTreeMap::new(),
            sessions: BTreeMap::new(),
            discover: false,
            discover_parent: String::new(),
            auto_attach: false,
            auto_attach_parent: String::new(),
            detached_targets: HashSet::new(),
            known: HashSet::new(),
            events: Vec::new(),
        };
        if let Some(target_id) = target_num {
            let root = self
                .state
                .live_root(target_id)
                .map_err(|_| "Unknown target".to_owned())?;
            connection.sessions.insert(
                String::new(),
                (target_id, CdpSession::new(&root, target_id.to_string())),
            );
        }
        let id = self.next_connection;
        self.next_connection += 1;
        self.connections.insert(id, connection);
        Ok(id)
    }
    pub fn disconnect(&mut self, connection: u64) {
        self.connections.remove(&connection);
    }
    /// Executes a CDP message while releasing the `RefCell<Browser>` borrow across reentrant
    /// UI dispatches (`Input.*`, `FerroUI.invokePattern`, `FerroUI.invokeAction`, `Page.navigate`,
    /// `Page.navigateToHistoryEntry`, `Page.reload`) so modal dialogs or nested dispatcher frames
    /// opened by a command can be inspected and driven over CDP without deadlocking.
    #[cfg(any(
        all(feature = "server", not(target_arch = "wasm32")),
        all(feature = "browser", target_arch = "wasm32"),
        test
    ))]
    pub(crate) fn handle_reentrant(
        browser: &Rc<RefCell<Browser>>,
        connection: u64,
        message: &str,
    ) -> Vec<Value> {
        let prepared = {
            let mut b = browser.borrow_mut();
            b.prepare_handle(connection, message)
        };
        match prepared {
            PreparedHandle::Ready(messages) => messages,
            PreparedHandle::Deferred {
                req_id,
                session_str,
                events_first,
                command,
            } => {
                let (result, emit_page_events) = match command {
                    PreparedCommand::Done(v) => (Ok(v), false),
                    PreparedCommand::Input(input) => (Input::dispatch_prepared(input), false),
                    PreparedCommand::InvokePattern {
                        element,
                        pattern,
                        value,
                        range_value,
                    } => (
                        InspectTarget::invoke_pattern_on_element(
                            &element,
                            &pattern,
                            value.as_deref(),
                            range_value,
                        )
                        .map(|_| json!({}))
                        .map_err(Error::from),
                        false,
                    ),
                    PreparedCommand::InvokeAction { name, args } => (
                        ferroui_inspect::invoke_action(&name, &args)
                            .map(|r| json!({"result": r}))
                            .map_err(Error::from),
                        false,
                    ),
                    PreparedCommand::SimulateInput { target, args } => (
                        InspectTarget::run_simulate_input(&target, &args).map_err(Error::from),
                        false,
                    ),
                    PreparedCommand::CaptureFramebuffer(prepared) => (
                        InspectTarget::run_capture_framebuffer(prepared).map_err(Error::from),
                        false,
                    ),
                    PreparedCommand::StudioTool { kind, args } => (
                        crate::protocol::execute_studio_command(kind, &args),
                        false,
                    ),
                    PreparedCommand::PageAction {
                        action,
                        args,
                        reply,
                    } => match invoke_optional_page_action(action, &args) {
                        Ok(()) => (Ok(reply), true),
                        Err(e) => (Err(e), false),
                    },
                };
                let mut b = browser.borrow_mut();
                let mut messages = vec![with_session(response(req_id, result), &session_str)];
                if let Some(c) = b.connections.get_mut(&connection) {
                    if emit_page_events {
                        if let Some((_, s)) = c.sessions.get_mut(&session_str) {
                            s.emit_page_navigation_events();
                            for event in s.take_events() {
                                c.events.push(with_session(event, &session_str));
                            }
                        }
                    }
                    if events_first {
                        c.events.append(&mut messages);
                        messages = std::mem::take(&mut c.events);
                    } else {
                        messages.append(&mut c.events);
                    }
                }
                messages
            }
        }
    }

    fn prepare_handle(&mut self, connection: u64, message: &str) -> PreparedHandle {
        self.state.refresh();
        let Some(c) = self.connections.get_mut(&connection) else {
            return PreparedHandle::Ready(vec![response(
                Value::Null,
                Err(Error::server("Connection closed")),
            )]);
        };
        let request: std::result::Result<Value, _> = serde_json::from_str(message);
        let events_first = request.as_ref().is_ok_and(|r| {
            r["method"] == "DOM.requestChildNodes"
                || r["method"] == "DOM.pushNodesByBackendIdsToFrontend"
                || r["method"] == "DOM.pushNodeByPathToFrontend"
        });
        let r = match request {
            Err(e) => {
                let mut messages = vec![response(
                    Value::Null,
                    Err(Error {
                        code: -32700,
                        message: e.to_string(),
                    }),
                )];
                messages.append(&mut c.events);
                return PreparedHandle::Ready(messages);
            }
            Ok(r) => r,
        };
        let (session_str, session_err) = match r.get("sessionId") {
            None | Some(Value::Null) => ("", None),
            Some(v) => match v.as_str() {
                Some(s) => (s, None),
                None => ("", Some(Error::params("sessionId must be a string"))),
            },
        };
        let req_id = r["id"].clone();
        let immediate_result: Option<Result<Value>> = if !req_id.is_u64() {
            Some(Err(Error {
                code: -32600,
                message: "Request requires a nonnegative integer id".into(),
            }))
        } else if let Some(err) = session_err {
            Some(Err(err))
        } else if let Some(method) = r["method"].as_str() {
            let params = match r.get("params") {
                None | Some(Value::Null) => json!({}),
                Some(v) => v.clone(),
            };
            let valid_session = session_str.is_empty()
                || c.browser_sessions.contains(session_str)
                || c.sessions
                    .get(session_str)
                    .is_some_and(|(t, _)| self.state.targets.contains_key(t));
            let is_browser_level = method.starts_with("Browser.")
                || (method.starts_with("Target.") && method != "Target.setAutoAttach");
            if !params.is_object() {
                Some(Err(Error::params("params must be an object")))
            } else if !valid_session {
                Some(Err(Error::server("Unknown or closed session")))
            } else if !is_browser_level
                && ((!session_str.is_empty() && !c.browser_sessions.contains(session_str))
                    || (session_str.is_empty()
                        && c.direct.is_some()
                        && !method.starts_with("Target.")))
            {
                match c.sessions.get_mut(session_str) {
                    Some((target, s)) if self.state.targets.contains_key(target) => {
                        let prepared = s.prepare_command(method, &params);
                        for event in s.take_events() {
                            c.events.push(with_session(event, session_str));
                        }
                        match prepared {
                            Ok(PreparedCommand::Done(v)) => Some(Ok(v)),
                            Ok(deferred) => {
                                return PreparedHandle::Deferred {
                                    req_id,
                                    session_str: session_str.to_owned(),
                                    events_first,
                                    command: deferred,
                                };
                            }
                            Err(e) => Some(Err(e)),
                        }
                    }
                    _ => Some(Err(Error::server("Unknown or closed session"))),
                }
            } else {
                Some(self.state.browser_command(c, method, &params, session_str))
            }
        } else {
            Some(Err(Error::params("method must be a string")))
        };
        let mut messages = vec![with_session(
            response(req_id, immediate_result.unwrap()),
            session_str,
        )];
        if events_first {
            // DOM clients resolve getChildNodes when the response arrives, so populate their
            // model with setChildNodes first (as Chromium does).
            c.events.append(&mut messages);
            messages = std::mem::take(&mut c.events);
        } else {
            messages.append(&mut c.events);
        }
        PreparedHandle::Ready(messages)
    }

    pub fn handle(&mut self, connection: u64, message: &str) -> Vec<Value> {
        self.state.refresh();
        let Some(c) = self.connections.get_mut(&connection) else {
            return vec![response(
                Value::Null,
                Err(Error::server("Connection closed")),
            )];
        };
        let request: std::result::Result<Value, _> = serde_json::from_str(message);
        let events_first = request.as_ref().is_ok_and(|r| {
            r["method"] == "DOM.requestChildNodes"
                || r["method"] == "DOM.pushNodesByBackendIdsToFrontend"
                || r["method"] == "DOM.pushNodeByPathToFrontend"
        });
        let mut messages = match request {
            Err(e) => vec![response(
                Value::Null,
                Err(Error {
                    code: -32700,
                    message: e.to_string(),
                }),
            )],
            Ok(r) => {
                let (session_str, session_err) = match r.get("sessionId") {
                    None | Some(Value::Null) => ("", None),
                    Some(v) => match v.as_str() {
                        Some(s) => (s, None),
                        None => ("", Some(Error::params("sessionId must be a string"))),
                    },
                };
                let result = if !r["id"].is_u64() {
                    Err(Error {
                        code: -32600,
                        message: "Request requires a nonnegative integer id".into(),
                    })
                } else if let Some(err) = session_err {
                    Err(err)
                } else if let Some(method) = r["method"].as_str() {
                    let params = match r.get("params") {
                        None | Some(Value::Null) => json!({}),
                        Some(v) => v.clone(),
                    };
                    let valid_session = session_str.is_empty()
                        || c.browser_sessions.contains(session_str)
                        || c.sessions
                            .get(session_str)
                            .is_some_and(|(t, _)| self.state.targets.contains_key(t));
                    let is_browser_level = method.starts_with("Browser.")
                        || (method.starts_with("Target.") && method != "Target.setAutoAttach");
                    if !params.is_object() {
                        Err(Error::params("params must be an object"))
                    } else if !valid_session {
                        Err(Error::server("Unknown or closed session"))
                    } else if !is_browser_level
                        && ((!session_str.is_empty() && !c.browser_sessions.contains(session_str))
                            || (session_str.is_empty()
                                && c.direct.is_some()
                                && !method.starts_with("Target.")))
                    {
                        match c.sessions.get_mut(session_str) {
                            Some((target, s)) if self.state.targets.contains_key(target) => {
                                let result = s.command(method, &params);
                                for event in s.take_events() {
                                    c.events.push(with_session(event, session_str));
                                }
                                result
                            }
                            _ => Err(Error::server("Unknown or closed session")),
                        }
                    } else {
                        self.state.browser_command(c, method, &params, session_str)
                    }
                } else {
                    Err(Error::params("method must be a string"))
                };
                vec![with_session(response(r["id"].clone(), result), session_str)]
            }
        };
        if events_first {
            // DOM clients resolve getChildNodes when the response arrives, so populate their
            // model with setChildNodes first (as Chromium does).
            c.events.append(&mut messages);
            messages = std::mem::take(&mut c.events);
        } else {
            messages.append(&mut c.events);
        }
        messages
    }
    pub fn poll(&mut self, connection: u64) -> Vec<Value> {
        self.state.refresh();
        let Some(c) = self.connections.get_mut(&connection) else {
            return vec![];
        };
        self.state.update_connection(c);
        for (session, (_, s)) in &mut c.sessions {
            for event in s.poll() {
                c.events.push(with_session(event, session));
            }
            let want_log = s.enabled.contains("Log");
            let want_runtime = s.enabled.contains("Runtime");
            if want_log || want_runtime {
                for entry in LogCapture::since(&mut s.log_cursor)
                    .iter()
                    .filter(|e| e.level >= LogEventLevel::Information)
                    .map(log_entry)
                {
                    if want_log {
                        c.events.push(with_session(
                            json!({"method":"Log.entryAdded","params":{"entry":entry}}),
                            session,
                        ));
                    }
                    if want_runtime {
                        c.events.push(with_session(json!({"method":"Runtime.consoleAPICalled","params":{"type":if entry["level"]=="warning" {"warning"} else if entry["level"]=="error" {"error"} else {"log"},"args":[{"type":"string","value":entry["text"]}],"executionContextId":1,"timestamp":entry["timestamp"]}}),session));
                    }
                }
            }
        }
        std::mem::take(&mut c.events)
    }
}
/// A `Log.LogEntry` of CDP.
enum PreparedHandle {
    Ready(Vec<Value>),
    Deferred {
        req_id: Value,
        session_str: String,
        events_first: bool,
        command: PreparedCommand,
    },
}

fn log_entry(entry: &LogEntry) -> Value {
    let level = match entry.level {
        LogEventLevel::Warning => "warning",
        LogEventLevel::Error | LogEventLevel::Fatal => "error",
        _ => "info",
    };
    json!({"source":"other","level":level,"text":format!("[{}] {}",entry.area,entry.message()),"timestamp":entry.timestamp})
}
fn with_session(mut value: Value, session: &str) -> Value {
    if !session.is_empty() {
        value["sessionId"] = json!(session);
    }
    value
}
fn window_bounds_json(root: &Ref<TopLevel>) -> Value {
    let size = root.bounds().size();
    let (left, top, state) = if let Some(win) = root.cast::<Window>() {
        let pos = win.position();
        let st = match win.window_state() {
            WindowState::Normal => "normal",
            WindowState::Minimized => "minimized",
            WindowState::Maximized => "maximized",
            WindowState::FullScreen => "fullscreen",
        };
        (pos.x, pos.y, st)
    } else {
        (0, 0, "normal")
    };
    json!({
        "left": left,
        "top": top,
        "width": size.width.round() as i64,
        "height": size.height.round() as i64,
        "windowState": state
    })
}
