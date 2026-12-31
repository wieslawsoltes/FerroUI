//! W3C WebDriver BiDi (Bidirectional WebSocket Protocol) server and dispatcher for FerroUI.
//!
//! Integrates directly with [`crate::appium::AppiumServer`] and [`crate::appium::AppiumDispatcher`]
//! so standard **Selenium 4 (Classic + BiDi)**, **WebdriverIO v9**, **Puppeteer
//! (`protocol: "webDriverBiDi"`)**, **Nightwatch**, and **Robot Framework** clients can drive any
//! FerroUI application over standard WebSocket JSON-RPC with zero hacks.
//!
//! Supported WebSocket upgrade paths:
//! - `ws://127.0.0.1:<port>/session` — standalone BiDi session creation via `session.new`.
//! - `ws://127.0.0.1:<port>/session/<sessionId>` — Classic+BiDi hybrid session advertised via
//!   `webSocketUrl` in `POST /session` capabilities.

use crate::appium::actions::ActionSequence;
use crate::appium::server::{
    crop_image, merge_w3c_capabilities, ActiveSession, AppiumDispatcher, PrefixedStream,
    MAX_HTTP_BODY_BYTES,
};
use crate::appium::{By, Cookie, W3C_ELEMENT_KEY};
use crate::driver::AutomationDriver;
use crate::protocol::{
    AutomationPattern, Command, ElementInfo, FlatTreeNode, InputCommand, KeyDeviceKind,
    LogEntryDto, Modifiers, MouseButton, NodeId, RectF, TreeKind, TreeNode, WindowInfo,
    WindowStateDto,
};
use crate::selector::{by, Selector};
use base64::Engine;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Message, WebSocket};

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Canonical W3C WebDriver BiDi module namespaces implemented by FerroUI.
pub const BIDI_MODULES: [&str; 8] = [
    "session",
    "browser",
    "browsingContext",
    "input",
    "log",
    "storage",
    "script",
    "ferroui",
];

/// Canonical W3C WebDriver BiDi error codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BidiErrorCode {
    InvalidArgument,
    InvalidSessionId,
    NoSuchAlert,
    NoSuchElement,
    NoSuchFrame,
    NoSuchHandle,
    NoSuchNode,
    NoSuchScript,
    SessionNotCreated,
    UnableToCaptureScreen,
    UnknownCommand,
    UnknownError,
    UnsupportedOperation,
}

impl BidiErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidArgument => "invalid argument",
            Self::InvalidSessionId => "invalid session id",
            Self::NoSuchAlert => "no such alert",
            Self::NoSuchElement => "no such element",
            Self::NoSuchFrame => "no such frame",
            Self::NoSuchHandle => "no such handle",
            Self::NoSuchNode => "no such node",
            Self::NoSuchScript => "no such script",
            Self::SessionNotCreated => "session not created",
            Self::UnableToCaptureScreen => "unable to capture screen",
            Self::UnknownCommand => "unknown command",
            Self::UnknownError => "unknown error",
            Self::UnsupportedOperation => "unsupported operation",
        }
    }
}

/// Builds a W3C WebDriver BiDi success envelope (`type: "success"`).
pub fn bidi_success(id: u64, result: Value) -> Value {
    json!({
        "type": "success",
        "id": id,
        "result": result,
    })
}

/// Builds a W3C WebDriver BiDi error envelope (`type: "error"`).
/// Per W3C WebDriver BiDi, `id` is always present (`null` when the request ID could not be parsed).
pub fn bidi_error(id: Option<u64>, code: BidiErrorCode, message: impl Into<String>) -> Value {
    json!({
        "type": "error",
        "id": id.map_or(Value::Null, |v| json!(v)),
        "error": code.as_str(),
        "message": message.into(),
        "stacktrace": "",
    })
}

/// Builds a W3C WebDriver BiDi event envelope (`type: "event"`).
pub fn bidi_event(method: &str, params: Value) -> Value {
    json!({
        "type": "event",
        "method": method,
        "params": params,
    })
}

const MAX_BIDI_SUBSCRIPTIONS: usize = 256;

struct BidiSubscription {
    events: HashSet<String>,
    contexts: Option<HashSet<String>>,
}

/// Transport-independent W3C WebDriver BiDi connection state.
pub struct BidiConnection {
    session_id: Option<String>,
    owns_session: bool,
    host_header: Option<String>,
    subscriptions: HashMap<String, BidiSubscription>,
    next_sub: u64,
    next_nav: u64,
    next_preload: u64,
    next_intercept: u64,
    log_cursor: u64,
    known_contexts: HashSet<NodeId>,
    pending_events: Vec<Value>,
}

impl BidiConnection {
    /// Creates a new BiDi connection, optionally pre-bound to a Classic `session_id`.
    pub fn new(session_id: Option<String>) -> Self {
        Self {
            session_id,
            owns_session: false,
            host_header: None,
            subscriptions: HashMap::new(),
            next_sub: 1,
            next_nav: 1,
            next_preload: 1,
            next_intercept: 1,
            log_cursor: 0,
            known_contexts: HashSet::new(),
            pending_events: Vec::new(),
        }
    }

    pub(crate) fn with_host(mut self, host_header: Option<String>) -> Self {
        self.host_header = host_header;
        self
    }

    /// Returns the currently bound WebDriver session ID, if any.
    pub fn session_id(&self) -> Option<&str> {
        self.session_id.as_deref()
    }

    /// Whether any active subscription matches `event_name` (exact or module prefix).
    pub fn is_subscribed(&self, event_name: &str) -> bool {
        self.is_subscribed_for(event_name, None)
    }

    /// Whether any active subscription matches `event_name` for optional `context`.
    pub fn is_subscribed_for(&self, event_name: &str, context: Option<&str>) -> bool {
        let module = event_name.split('.').next().unwrap_or("");
        self.subscriptions.values().any(|sub| {
            let name_ok = sub.events.contains(event_name) || sub.events.contains(module);
            if !name_ok {
                return false;
            }
            match (&sub.contexts, context) {
                (Some(allowed), Some(ctx)) => allowed.contains(ctx),
                _ => true,
            }
        })
    }

    /// Seeds `known_contexts` from the live session windows so hybrid Classic+BiDi connections
    /// do not emit spurious `contextCreated` events for pre-existing windows.
    pub(crate) fn sync_known_contexts(&mut self, dispatcher: &AppiumDispatcher) {
        if let Some(sid) = self.session_id.clone() {
            if let Ok(Ok(wins)) = dispatcher.with_session_mut(&sid, |s| s.windows()) {
                self.known_contexts = wins.iter().map(|w| w.node_id).collect();
            }
        }
    }

    /// Processes a single incoming BiDi JSON command text frame and returns the response followed
    /// by any immediately emitted BiDi events.
    pub fn handle_message(&mut self, dispatcher: &AppiumDispatcher, raw: &str) -> Vec<Value> {
        let req: Value = match serde_json::from_str(raw) {
            Ok(v) => v,
            Err(e) => {
                return vec![bidi_error(
                    None,
                    BidiErrorCode::InvalidArgument,
                    format!("invalid BiDi JSON payload: {e}"),
                )];
            }
        };
        let Some(id) = req.get("id").and_then(Value::as_u64) else {
            return vec![bidi_error(
                None,
                BidiErrorCode::InvalidArgument,
                "BiDi command requires an unsigned integer `id`",
            )];
        };
        let Some(method) = req.get("method").and_then(Value::as_str) else {
            return vec![bidi_error(
                Some(id),
                BidiErrorCode::InvalidArgument,
                "BiDi command requires a string `method`",
            )];
        };
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
        if !params.is_object() {
            return vec![bidi_error(
                Some(id),
                BidiErrorCode::InvalidArgument,
                "BiDi `params` must be a JSON object",
            )];
        }

        let mut out = Vec::new();
        match self.dispatch(dispatcher, method, &params) {
            Ok(result) => {
                out.append(&mut self.pending_events);
                out.push(bidi_success(id, result));
            }
            Err((code, msg)) => {
                out.push(bidi_error(Some(id), code, msg));
            }
        }
        out
    }

    /// Polls asynchronous subscribed events (`log.entryAdded`, `browsingContext.contextCreated`,
    /// `browsingContext.contextDestroyed`).
    pub fn poll_events(&mut self, dispatcher: &AppiumDispatcher) -> Vec<Value> {
        let Some(sid) = self.session_id.clone() else {
            return Vec::new();
        };
        let want_logs = self.is_subscribed("log.entryAdded");
        let want_created = self.is_subscribed("browsingContext.contextCreated");
        let want_destroyed = self.is_subscribed("browsingContext.contextDestroyed");
        if !want_logs && !want_created && !want_destroyed {
            return Vec::new();
        }

        let mut events = Vec::new();
        let _ = dispatcher.with_session_mut(&sid, |sess| {
            if want_created || want_destroyed {
                if let Ok(wins) = sess.windows() {
                    let current: HashSet<NodeId> = wins.iter().map(|w| w.node_id).collect();
                    if want_created {
                        for w in &wins {
                            if !self.known_contexts.contains(&w.node_id) {
                                let ctx_str = w.node_id.to_string();
                                if self.is_subscribed_for(
                                    "browsingContext.contextCreated",
                                    Some(&ctx_str),
                                ) {
                                    events.push(bidi_event(
                                        "browsingContext.contextCreated",
                                        browsing_context_info(w, &sess.current_url),
                                    ));
                                }
                            }
                        }
                    }
                    if want_destroyed {
                        for old in self.known_contexts.difference(&current) {
                            let ctx_str = old.to_string();
                            if self.is_subscribed_for(
                                "browsingContext.contextDestroyed",
                                Some(&ctx_str),
                            ) {
                                events.push(bidi_event(
                                    "browsingContext.contextDestroyed",
                                    json!({
                                        "context": ctx_str,
                                        "clientWindow": ctx_str,
                                        "url": sess.current_url,
                                        "children": [],
                                        "parent": Value::Null,
                                        "userContext": "default",
                                        "originalOpener": Value::Null,
                                    }),
                                ));
                            }
                        }
                    }
                    self.known_contexts = current;
                }
            }
            if want_logs {
                if let Ok(val) = sess.driver.send(Command::GetLogs {
                    after_seq: self.log_cursor,
                }) {
                    if let Ok(entries) = serde_json::from_value::<Vec<LogEntryDto>>(val) {
                        if !entries.is_empty() {
                            let ctx = sess
                                .active_window_info()
                                .map(|w| w.node_id.to_string())
                                .unwrap_or_else(|_| "1".to_owned());
                            let sub_ok = self.is_subscribed_for("log.entryAdded", Some(&ctx));
                            for entry in entries {
                                self.log_cursor = self.log_cursor.max(entry.seq);
                                if !sub_ok {
                                    continue;
                                }
                                let (level, method) = match entry.level.to_ascii_lowercase().as_str() {
                                    "error" | "fatal" => ("error", "error"),
                                    "warning" | "warn" => ("warn", "warn"),
                                    "debug" | "verbose" => ("debug", "debug"),
                                    _ => ("info", "info"),
                                };
                                let text = if entry.area.is_empty() {
                                    entry.message
                                } else {
                                    format!("[{}] {}", entry.area, entry.message)
                                };
                                let ts = if entry.timestamp_ms > 0 {
                                    entry.timestamp_ms
                                } else {
                                    now_epoch_ms()
                                };
                                events.push(bidi_event(
                                    "log.entryAdded",
                                    json!({
                                        "type": "console",
                                        "level": level,
                                        "method": method,
                                        "source": {
                                            "realm": format!("ferroui-realm-{ctx}"),
                                            "context": ctx,
                                        },
                                        "text": text,
                                        "timestamp": ts,
                                        "args": [{ "type": "string", "value": text }],
                                    }),
                                ));
                            }
                        }
                    }
                }
            }
        });
        events
    }

    fn dispatch(
        &mut self,
        dispatcher: &AppiumDispatcher,
        method: &str,
        params: &Value,
    ) -> std::result::Result<Value, (BidiErrorCode, String)> {
        match method {
            // -----------------------------------------------------------------
            // session.*
            // -----------------------------------------------------------------
            "session.status" => Ok(json!({
                "ready": true,
                "message": "FerroUI W3C WebDriver BiDi server ready"
            })),
            "session.new" => {
                if self.session_id.is_some() {
                    return Err((
                        BidiErrorCode::SessionNotCreated,
                        "BiDi connection already has an active session".to_owned(),
                    ));
                }
                let caps_body = if params.get("capabilities").is_some() {
                    params.clone()
                } else {
                    json!({ "capabilities": params })
                };
                let merged = merge_w3c_capabilities(&caps_body)
                    .map_err(|e| (BidiErrorCode::InvalidArgument, e))?;
                let (sid, final_caps) = dispatcher
                    .create_session_from_merged_caps_with_host(
                        merged,
                        true,
                        self.host_header.as_deref(),
                    )
                    .map_err(|(code, msg)| (w3c_to_bidi_error(code), msg))?;
                self.session_id = Some(sid.clone());
                self.owns_session = true;
                self.sync_known_contexts(dispatcher);
                Ok(json!({
                    "sessionId": sid,
                    "capabilities": Value::Object(final_caps),
                }))
            }
            "session.end" => {
                if let Some(sid) = self.session_id.take() {
                    dispatcher.remove_session(&sid);
                }
                self.owns_session = false;
                self.subscriptions.clear();
                Ok(json!({}))
            }
            "session.subscribe" => {
                let events = params
                    .get("events")
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        (
                            BidiErrorCode::InvalidArgument,
                            "session.subscribe requires `events` array".to_owned(),
                        )
                    })?;
                let mut names = HashSet::new();
                for ev in events {
                    let name = ev.as_str().ok_or_else(|| {
                        (
                            BidiErrorCode::InvalidArgument,
                            "session.subscribe event entries must be strings".to_owned(),
                        )
                    })?;
                    if !is_known_bidi_event(name) {
                        return Err((
                            BidiErrorCode::InvalidArgument,
                            format!("unsupported BiDi event '{name}'"),
                        ));
                    }
                    names.insert(name.to_owned());
                }
                let contexts = if let Some(ctx_val) = params.get("contexts") {
                    let arr = ctx_val.as_array().ok_or_else(|| {
                        (
                            BidiErrorCode::InvalidArgument,
                            "session.subscribe `contexts` must be an array of strings".to_owned(),
                        )
                    })?;
                    let mut set = HashSet::with_capacity(arr.len());
                    for c in arr {
                        let s = c.as_str().ok_or_else(|| {
                            (
                                BidiErrorCode::InvalidArgument,
                                "session.subscribe `contexts` entries must be strings".to_owned(),
                            )
                        })?;
                        set.insert(s.to_owned());
                    }
                    Some(set)
                } else {
                    None
                };
                if self.subscriptions.len() >= MAX_BIDI_SUBSCRIPTIONS {
                    return Err((
                        BidiErrorCode::InvalidArgument,
                        format!("subscription limit ({MAX_BIDI_SUBSCRIPTIONS}) reached"),
                    ));
                }
                let sub_id = format!("sub-{}", self.next_sub);
                self.next_sub += 1;
                self.subscriptions.insert(
                    sub_id.clone(),
                    BidiSubscription {
                        events: names,
                        contexts,
                    },
                );
                Ok(json!({ "subscription": sub_id }))
            }
            "session.unsubscribe" => {
                if let Some(subs) = params.get("subscriptions").and_then(Value::as_array) {
                    for s in subs {
                        if let Some(id) = s.as_str() {
                            self.subscriptions.remove(id);
                        }
                    }
                } else if let Some(events) = params.get("events").and_then(Value::as_array) {
                    let remove_set: HashSet<&str> =
                        events.iter().filter_map(Value::as_str).collect();
                    for sub in self.subscriptions.values_mut() {
                        sub.events.retain(|e| !remove_set.contains(e.as_str()));
                    }
                    self.subscriptions.retain(|_, sub| !sub.events.is_empty());
                }
                Ok(json!({}))
            }

            // -----------------------------------------------------------------
            // browser.*
            // -----------------------------------------------------------------
            "browser.getUserContexts" => Ok(json!({
                "userContexts": [{ "userContext": "default" }]
            })),
            "browser.createUserContext" => Ok(json!({ "userContext": "default" })),
            "browser.removeUserContext" => Ok(json!({})),
            "browser.close" => {
                if let Some(sid) = self.session_id.take() {
                    dispatcher.remove_session(&sid);
                }
                self.owns_session = false;
                Ok(json!({}))
            }
            "browser.getClientWindows" => {
                let sid = self.require_session()?;
                self.run_in_session(dispatcher, &sid, |sess| {
                    let wins = sess.windows().map_err(err_unknown)?;
                    let active_id = sess.active_window.or_else(|| {
                        wins.iter()
                            .find(|w| w.is_active)
                            .or_else(|| wins.first())
                            .map(|w| w.node_id)
                    });
                    let client_windows: Vec<Value> = wins
                        .iter()
                        .map(|w| {
                            let origin = w.screen_origin.unwrap_or_default();
                            json!({
                                "clientWindow": w.node_id.to_string(),
                                "active": active_id == Some(w.node_id),
                                "state": window_state_to_bidi(w.state),
                                "x": origin.x.round() as i64,
                                "y": origin.y.round() as i64,
                                "width": w.bounds.width.round() as i64,
                                "height": w.bounds.height.round() as i64,
                            })
                        })
                        .collect();
                    Ok(json!({ "clientWindows": client_windows }))
                })
            }
            "browser.setClientWindowState" => {
                let sid = self.require_session()?;
                let win_id = match params.get("clientWindow") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(s)) => Some(s.parse::<NodeId>().map_err(|_| {
                        (
                            BidiErrorCode::NoSuchHandle,
                            format!("unknown clientWindow '{s}'"),
                        )
                    })?),
                    Some(_) => {
                        return Err((
                            BidiErrorCode::InvalidArgument,
                            "clientWindow must be a string".to_owned(),
                        ));
                    }
                };
                let parse_opt_finite = |key: &str| -> std::result::Result<Option<f64>, (BidiErrorCode, String)> {
                    match params.get(key) {
                        None | Some(Value::Null) => Ok(None),
                        Some(v) => v
                            .as_f64()
                            .filter(|n| n.is_finite())
                            .map(Some)
                            .ok_or_else(|| {
                                (
                                    BidiErrorCode::InvalidArgument,
                                    format!("`{key}` must be a finite number"),
                                )
                            }),
                    }
                };
                let x = parse_opt_finite("x")?;
                let y = parse_opt_finite("y")?;
                let w_opt = parse_opt_finite("width")?;
                let h_opt = parse_opt_finite("height")?;
                self.run_in_session(dispatcher, &sid, |sess| {
                    let cur = if let Some(id) = win_id {
                        let wins = sess.windows().map_err(err_unknown)?;
                        wins.into_iter().find(|w| w.node_id == id).ok_or_else(|| {
                            (
                                BidiErrorCode::NoSuchHandle,
                                format!("no clientWindow '{id}'"),
                            )
                        })?
                    } else {
                        sess.active_window_info().map_err(err_unknown)?
                    };
                    let target_id = cur.node_id;
                    if let Some(state_val) = params.get("state") {
                        if !state_val.is_null() {
                            let state_str = state_val.as_str().ok_or_else(|| {
                                (
                                    BidiErrorCode::InvalidArgument,
                                    "clientWindow `state` must be a string".to_owned(),
                                )
                            })?;
                            let st = match state_str {
                                "maximized" => WindowStateDto::Maximized,
                                "minimized" => WindowStateDto::Minimized,
                                "fullscreen" => WindowStateDto::FullScreen,
                                "normal" => WindowStateDto::Normal,
                                other => {
                                    return Err((
                                        BidiErrorCode::InvalidArgument,
                                        format!("unsupported clientWindow state '{other}'"),
                                    ));
                                }
                            };
                            sess.driver
                                .send(Command::SetWindowState {
                                    window_id: Some(target_id),
                                    state: st,
                                })
                                .map_err(err_invalid_or_unknown)?;
                        }
                    }
                    if x.is_some() || y.is_some() || w_opt.is_some() || h_opt.is_some() {
                        let w = w_opt.unwrap_or(cur.bounds.width);
                        let h = h_opt.unwrap_or(cur.bounds.height);
                        sess.driver
                            .send(Command::SetWindowBounds {
                                window_id: Some(target_id),
                                x,
                                y,
                                width: w,
                                height: h,
                            })
                            .map_err(err_invalid_or_unknown)?;
                    }
                    sess.pump();
                    let info = sess
                        .windows()
                        .ok()
                        .and_then(|wins| wins.into_iter().find(|w| w.node_id == target_id))
                        .unwrap_or(cur);
                    let origin = info.screen_origin.unwrap_or_default();
                    Ok(json!({
                        "clientWindow": info.node_id.to_string(),
                        "active": info.is_active,
                        "state": window_state_to_bidi(info.state),
                        "x": origin.x.round() as i64,
                        "y": origin.y.round() as i64,
                        "width": info.bounds.width.round() as i64,
                        "height": info.bounds.height.round() as i64,
                    }))
                })
            }

            // -----------------------------------------------------------------
            // browsingContext.*
            // -----------------------------------------------------------------
            "browsingContext.getTree" => {
                let sid = self.require_session()?;
                let root_ctx = match params.get("root") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(s)) => Some(s.parse::<NodeId>().map_err(|_| {
                        (BidiErrorCode::NoSuchFrame, format!("unknown context '{s}'"))
                    })?),
                    Some(_) => {
                        return Err((
                            BidiErrorCode::InvalidArgument,
                            "root must be a string".to_owned(),
                        ));
                    }
                };
                self.run_in_session(dispatcher, &sid, |sess| {
                    let wins = sess.windows().map_err(err_unknown)?;
                    let filtered: Vec<&WindowInfo> = match root_ctx {
                        Some(id) => wins.iter().filter(|w| w.node_id == id).collect(),
                        None => wins.iter().collect(),
                    };
                    if root_ctx.is_some() && filtered.is_empty() {
                        return Err((
                            BidiErrorCode::NoSuchFrame,
                            format!("no browsing context matching {root_ctx:?}"),
                        ));
                    }
                    let contexts: Vec<Value> = filtered
                        .into_iter()
                        .map(|w| browsing_context_info(w, &sess.current_url))
                        .collect();
                    Ok(json!({ "contexts": contexts }))
                })
            }
            "browsingContext.create" => {
                let sid = self.require_session()?;
                self.run_in_session(dispatcher, &sid, |sess| {
                    let win = sess.active_window_info().map_err(err_unknown)?;
                    Ok(json!({ "context": win.node_id.to_string() }))
                })
            }
            "browsingContext.activate" => {
                let sid = self.require_session()?;
                let ctx_id = parse_context_id(params)?;
                self.run_in_session(dispatcher, &sid, |sess| {
                    let _ = ensure_context_exists(sess, ctx_id)?;
                    sess.driver
                        .send(Command::ActivateWindow {
                            window_id: Some(ctx_id),
                        })
                        .map_err(err_unknown)?;
                    sess.active_window = Some(ctx_id);
                    sess.pump();
                    Ok(json!({}))
                })
            }
            "browsingContext.close" => {
                let sid = self.require_session()?;
                let ctx_id = parse_context_id(params)?;
                let url = self.run_in_session(dispatcher, &sid, |sess| {
                    let _ = ensure_context_exists(sess, ctx_id)?;
                    let cur_url = sess.current_url.clone();
                    sess.driver
                        .send(Command::CloseWindow {
                            window_id: Some(ctx_id),
                        })
                        .map_err(err_unknown)?;
                    if sess.active_window == Some(ctx_id) {
                        sess.active_window = None;
                    }
                    sess.pump();
                    Ok(Value::String(cur_url))
                })?;
                self.known_contexts.remove(&ctx_id);
                let ctx_str = ctx_id.to_string();
                if self.is_subscribed_for("browsingContext.contextDestroyed", Some(&ctx_str)) {
                    self.pending_events.push(bidi_event(
                        "browsingContext.contextDestroyed",
                        json!({
                            "context": ctx_str,
                            "clientWindow": ctx_str,
                            "url": url,
                            "children": [],
                            "parent": Value::Null,
                            "userContext": "default",
                            "originalOpener": Value::Null,
                        }),
                    ));
                }
                Ok(json!({}))
            }
            "browsingContext.navigate" => {
                let sid = self.require_session()?;
                let ctx_id = parse_context_id(params)?;
                let url = params
                    .get("url")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        (
                            BidiErrorCode::InvalidArgument,
                            "browsingContext.navigate requires string `url`".to_owned(),
                        )
                    })?
                    .to_owned();
                let nav_id = format!("nav-{}", self.next_nav);
                self.next_nav += 1;
                let res = self.run_in_session(dispatcher, &sid, |sess| {
                    let _ = ensure_context_exists(sess, ctx_id)?;
                    sess.active_window = Some(ctx_id);
                    sess.current_url = url.clone();
                    let target = url
                        .strip_prefix("ferroui://page/")
                        .or_else(|| url.strip_prefix("ferroui://tab/"))
                        .or_else(|| url.strip_prefix("ferroui://"))
                        .unwrap_or(&url);
                    let primary = sess.driver.send(Command::InvokeAction {
                        name: "ferroui.navigate".to_owned(),
                        args: json!({ "url": url, "target": target }),
                    });
                    if primary.is_err() {
                        let _ = sess.driver.send(Command::InvokeAction {
                            name: "catalog.navigate".to_owned(),
                            args: json!({ "header": target }),
                        });
                    }
                    sess.pump();
                    Ok(json!({ "navigation": nav_id, "url": url }))
                })?;
                let ctx_str = ctx_id.to_string();
                let nav_payload = json!({
                    "context": ctx_str,
                    "navigation": res["navigation"],
                    "timestamp": now_epoch_ms(),
                    "url": res["url"],
                });
                for ev in [
                    "browsingContext.navigationStarted",
                    "browsingContext.navigationCommitted",
                    "browsingContext.domContentLoaded",
                    "browsingContext.load",
                ] {
                    if self.is_subscribed_for(ev, Some(&ctx_str)) {
                        self.pending_events
                            .push(bidi_event(ev, nav_payload.clone()));
                    }
                }
                Ok(res)
            }
            "browsingContext.reload" => {
                let sid = self.require_session()?;
                let ctx_id = parse_context_id(params)?;
                let nav_id = format!("nav-{}", self.next_nav);
                self.next_nav += 1;
                let res = self.run_in_session(dispatcher, &sid, |sess| {
                    let _ = ensure_context_exists(sess, ctx_id)?;
                    sess.active_window = Some(ctx_id);
                    let _ = sess.driver.send(Command::InvokeAction {
                        name: "ferroui.reload".to_owned(),
                        args: json!({ "url": sess.current_url }),
                    });
                    sess.pump();
                    Ok(json!({ "navigation": nav_id, "url": sess.current_url }))
                })?;
                let ctx_str = ctx_id.to_string();
                let nav_payload = json!({
                    "context": ctx_str,
                    "navigation": res["navigation"],
                    "timestamp": now_epoch_ms(),
                    "url": res["url"],
                });
                for ev in [
                    "browsingContext.navigationStarted",
                    "browsingContext.navigationCommitted",
                    "browsingContext.domContentLoaded",
                    "browsingContext.load",
                ] {
                    if self.is_subscribed_for(ev, Some(&ctx_str)) {
                        self.pending_events
                            .push(bidi_event(ev, nav_payload.clone()));
                    }
                }
                Ok(res)
            }
            "browsingContext.traverseHistory" => {
                let sid = self.require_session()?;
                let ctx_id = parse_context_id(params)?;
                let delta = params
                    .get("delta")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| {
                        (
                            BidiErrorCode::InvalidArgument,
                            "browsingContext.traverseHistory requires integer `delta`".to_owned(),
                        )
                    })?;
                self.run_in_session(dispatcher, &sid, |sess| {
                    let _ = ensure_context_exists(sess, ctx_id)?;
                    let key = if delta < 0 {
                        "BrowserBack"
                    } else if delta > 0 {
                        "BrowserForward"
                    } else {
                        return Ok(json!({}));
                    };
                    for _ in 0..delta.unsigned_abs().min(16) {
                        let _ = sess.driver.send(Command::DispatchInput {
                            window_id: Some(ctx_id),
                            node_id: None,
                            input: InputCommand::KeyPress {
                                key: key.to_owned(),
                                physical_key: None,
                                modifiers: Modifiers::NONE,
                                device: KeyDeviceKind::Keyboard,
                            },
                        });
                    }
                    sess.pump();
                    Ok(json!({}))
                })
            }
            "browsingContext.setViewport" => {
                let sid = self.require_session()?;
                let ctx_id = match params.get("context") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(s)) => Some(s.parse::<NodeId>().map_err(|_| {
                        (BidiErrorCode::NoSuchFrame, format!("unknown context '{s}'"))
                    })?),
                    Some(_) => {
                        return Err((
                            BidiErrorCode::InvalidArgument,
                            "context must be a string".to_owned(),
                        ));
                    }
                };
                let viewport = params.get("viewport");
                self.run_in_session(dispatcher, &sid, |sess| {
                    if let Some(id) = ctx_id {
                        let _ = ensure_context_exists(sess, id)?;
                    }
                    if let Some(vp) = viewport.and_then(Value::as_object) {
                        let width = vp
                            .get("width")
                            .and_then(Value::as_f64)
                            .filter(|n| n.is_finite() && *n >= 1.0)
                            .ok_or_else(|| {
                                (
                                    BidiErrorCode::InvalidArgument,
                                    "viewport.width must be a finite number >= 1".to_owned(),
                                )
                            })?;
                        let height = vp
                            .get("height")
                            .and_then(Value::as_f64)
                            .filter(|n| n.is_finite() && *n >= 1.0)
                            .ok_or_else(|| {
                                (
                                    BidiErrorCode::InvalidArgument,
                                    "viewport.height must be a finite number >= 1".to_owned(),
                                )
                            })?;
                        sess.driver
                            .send(Command::SetWindowBounds {
                                window_id: ctx_id.or(sess.active_window),
                                x: None,
                                y: None,
                                width,
                                height,
                            })
                            .map_err(err_invalid_or_unknown)?;
                        sess.pump();
                    }
                    Ok(json!({}))
                })
            }
            "browsingContext.locateNodes" => {
                let sid = self.require_session()?;
                let ctx_id = parse_context_id(params)?;
                let locator = params.get("locator").and_then(Value::as_object).ok_or_else(|| {
                    (
                        BidiErrorCode::InvalidArgument,
                        "browsingContext.locateNodes requires `locator` object".to_owned(),
                    )
                })?;
                let loc_type = locator
                    .get("type")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        (
                            BidiErrorCode::InvalidArgument,
                            "locator.type must be a string".to_owned(),
                        )
                    })?;
                let max_count = match params.get("maxNodeCount") {
                    None | Some(Value::Null) => None,
                    Some(v) => match v.as_u64() {
                        Some(n) if n >= 1 => Some(n as usize),
                        _ => {
                            return Err((
                                BidiErrorCode::InvalidArgument,
                                "maxNodeCount must be a positive integer >= 1".to_owned(),
                            ));
                        }
                    },
                };
                let max_depth: Option<usize> = match params.get("maxDepth") {
                    None | Some(Value::Null) => None,
                    Some(depth_v) => match depth_v.as_u64().and_then(|n| usize::try_from(n).ok()) {
                        Some(d) => Some(d),
                        None => {
                            return Err((
                                BidiErrorCode::InvalidArgument,
                                "maxDepth must be a non-negative integer".to_owned(),
                            ));
                        }
                    },
                };
                let start_nodes: Vec<Option<NodeId>> = match params.get("startNodes") {
                    None | Some(Value::Null) => vec![None],
                    Some(Value::Array(arr)) if arr.is_empty() => vec![None],
                    Some(Value::Array(arr)) => {
                        let mut out = Vec::with_capacity(arr.len());
                        for item in arr {
                            let id = item
                                .get("sharedId")
                                .and_then(Value::as_str)
                                .and_then(|s| s.parse::<NodeId>().ok())
                                .ok_or_else(|| {
                                    (
                                        BidiErrorCode::NoSuchNode,
                                        "startNodes entries must contain a valid `sharedId`"
                                            .to_owned(),
                                    )
                                })?;
                            out.push(Some(id));
                        }
                        out
                    }
                    Some(_) => {
                        return Err((
                            BidiErrorCode::InvalidArgument,
                            "startNodes must be an array".to_owned(),
                        ));
                    }
                };

                self.run_in_session(dispatcher, &sid, |sess| {
                    let _ = ensure_context_exists(sess, ctx_id)?;
                    for start_id in start_nodes.iter().flatten() {
                        if sess.get_element(*start_id).is_err() {
                            return Err((
                                BidiErrorCode::NoSuchNode,
                                format!("startNode sharedId '{start_id}' does not exist"),
                            ));
                        }
                    }
                    sess.active_window = Some(ctx_id);
                    let mut matches: Vec<ElementInfo> = Vec::new();
                    let mut seen_ids: HashSet<NodeId> = HashSet::new();
                    let target_limit = max_count.unwrap_or(256).min(512);

                    let depth_map: Option<HashMap<NodeId, usize>> = if max_depth.is_some() {
                        sess.driver
                            .send(Command::GetFlatTree {
                                window_id: Some(ctx_id),
                                root_id: None,
                                tree: TreeKind::Visual,
                                max_depth: 256,
                            })
                            .ok()
                            .and_then(|raw| serde_json::from_value::<Vec<FlatTreeNode>>(raw).ok())
                            .map(|flat| {
                                let mut depths: Vec<usize> = Vec::with_capacity(flat.len());
                                let mut map: HashMap<NodeId, usize> =
                                    HashMap::with_capacity(flat.len());
                                for item in &flat {
                                    let d = item
                                        .parent
                                        .and_then(|p| depths.get(p).copied())
                                        .map(|pd| pd + 1)
                                        .unwrap_or(0);
                                    depths.push(d);
                                    map.insert(item.info.node_id, d);
                                }
                                map
                            })
                            .or_else(|| {
                                sess.driver
                                    .send(Command::GetTree {
                                        window_id: Some(ctx_id),
                                        root_id: None,
                                        tree: TreeKind::Visual,
                                        max_depth: 50,
                                    })
                                    .ok()
                                    .and_then(|raw| serde_json::from_value::<TreeNode>(raw).ok())
                                    .map(|root| {
                                        let mut map: HashMap<NodeId, usize> = HashMap::new();
                                        fn walk(
                                            node: &TreeNode,
                                            d: usize,
                                            map: &mut HashMap<NodeId, usize>,
                                        ) {
                                            map.insert(node.info.node_id, d);
                                            for child in &node.children {
                                                walk(child, d + 1, map);
                                            }
                                        }
                                        walk(&root, 0, &mut map);
                                        map
                                    })
                            })
                    } else {
                        None
                    };

                    for start_node_id in start_nodes {
                        let batch: Vec<ElementInfo> = match loc_type {
                            "css" => {
                                let val = locator
                                    .get("value")
                                    .and_then(Value::as_str)
                                    .ok_or_else(|| {
                                        (
                                            BidiErrorCode::InvalidArgument,
                                            "css locator requires string `value`".to_owned(),
                                        )
                                    })?;
                                sess.find_by_once(&By::css(val), start_node_id)
                                    .map_err(err_invalid_or_unknown)?
                            }
                            "xpath" => {
                                let val = locator
                                    .get("value")
                                    .and_then(Value::as_str)
                                    .ok_or_else(|| {
                                        (
                                            BidiErrorCode::InvalidArgument,
                                            "xpath locator requires string `value`".to_owned(),
                                        )
                                    })?;
                                sess.find_by_once(&By::xpath(val), start_node_id)
                                    .map_err(err_invalid_or_unknown)?
                            }
                            "innerText" => {
                                let val = locator
                                    .get("value")
                                    .and_then(Value::as_str)
                                    .ok_or_else(|| {
                                        (
                                            BidiErrorCode::InvalidArgument,
                                            "innerText locator requires string `value`".to_owned(),
                                        )
                                    })?;
                                let full = match locator.get("matchType") {
                                    None | Some(Value::Null) => true,
                                    Some(Value::String(s)) if s == "full" => true,
                                    Some(Value::String(s)) if s == "partial" => false,
                                    Some(_) => {
                                        return Err((
                                            BidiErrorCode::InvalidArgument,
                                            "innerText locator `matchType` must be \"full\" or \"partial\""
                                                .to_owned(),
                                        ));
                                    }
                                };
                                let ignore_case = match locator.get("ignoreCase") {
                                    None | Some(Value::Null) => false,
                                    Some(Value::Bool(b)) => *b,
                                    Some(_) => {
                                        return Err((
                                            BidiErrorCode::InvalidArgument,
                                            "innerText locator `ignoreCase` must be a boolean"
                                                .to_owned(),
                                        ));
                                    }
                                };
                                if ignore_case {
                                    let found = sess
                                        .find_by_once(&By::partial_link_text(val), start_node_id)
                                        .map_err(err_invalid_or_unknown)?;
                                    if full {
                                        found
                                            .into_iter()
                                            .filter(|el| {
                                                el.text
                                                    .as_deref()
                                                    .is_some_and(|t| t.eq_ignore_ascii_case(val))
                                                    || el
                                                        .automation_name
                                                        .as_deref()
                                                        .is_some_and(|t| {
                                                            t.eq_ignore_ascii_case(val)
                                                        })
                                            })
                                            .collect()
                                    } else {
                                        found
                                    }
                                } else if full {
                                    sess.find_by_once(&By::link_text(val), start_node_id)
                                        .map_err(err_invalid_or_unknown)?
                                } else {
                                    // `By::partial_link_text` uses case-insensitive `TextContains` on the host;
                                    // enforce exact case-sensitive substring matching when `ignoreCase` is false.
                                    let found = sess
                                        .find_by_once(&By::partial_link_text(val), start_node_id)
                                        .map_err(err_invalid_or_unknown)?;
                                    found
                                        .into_iter()
                                        .filter(|el| {
                                            el.text.as_deref().is_some_and(|t| t.contains(val))
                                                || el
                                                    .automation_name
                                                    .as_deref()
                                                    .is_some_and(|t| t.contains(val))
                                                || el.value.as_deref().is_some_and(|t| t.contains(val))
                                        })
                                        .collect()
                                }
                            }
                            "accessibility" => {
                                let val_obj = locator
                                    .get("value")
                                    .and_then(Value::as_object)
                                    .ok_or_else(|| {
                                        (
                                            BidiErrorCode::InvalidArgument,
                                            "accessibility locator requires object `value`"
                                                .to_owned(),
                                        )
                                    })?;
                                let wanted_name = match val_obj.get("name") {
                                    None | Some(Value::Null) => None,
                                    Some(Value::String(s)) => Some(s.as_str()),
                                    Some(_) => {
                                        return Err((
                                            BidiErrorCode::InvalidArgument,
                                            "accessibility locator `value.name` must be a string"
                                                .to_owned(),
                                        ));
                                    }
                                };
                                let wanted_role = match val_obj.get("role") {
                                    None | Some(Value::Null) => None,
                                    Some(Value::String(s)) => Some(s.as_str()),
                                    Some(_) => {
                                        return Err((
                                            BidiErrorCode::InvalidArgument,
                                            "accessibility locator `value.role` must be a string"
                                                .to_owned(),
                                        ));
                                    }
                                };
                                let mut terms = Vec::new();
                                if let Some(role) = wanted_role {
                                    if role.eq_ignore_ascii_case("switch") {
                                        terms.push(Selector::Or {
                                            terms: vec![
                                                by::role(role),
                                                by::type_name("ToggleSwitch"),
                                            ],
                                        });
                                    } else {
                                        terms.push(by::role(role));
                                    }
                                }
                                if let Some(name) = wanted_name {
                                    terms.push(Selector::Or {
                                        terms: vec![by::text(name), by::name(name)],
                                    });
                                }
                                let selector = match terms.len() {
                                    0 => Selector::Any,
                                    1 => terms.pop().unwrap(),
                                    _ => Selector::And { terms },
                                };
                                let raw = sess
                                    .driver
                                    .send(Command::Find {
                                        selector,
                                        window_id: Some(ctx_id),
                                        root_id: start_node_id,
                                        tree: TreeKind::Visual,
                                        limit: target_limit.max(64),
                                    })
                                    .map_err(err_unknown)?;
                                let candidates: Vec<ElementInfo> =
                                    serde_json::from_value(raw).map_err(|e| {
                                        (BidiErrorCode::UnknownError, e.to_string())
                                    })?;
                                candidates
                                    .into_iter()
                                    .filter(|el| {
                                        let name_ok = wanted_name.is_none_or(|n| {
                                            el.automation_name.as_deref() == Some(n)
                                                || el.text.as_deref() == Some(n)
                                                || el.name.as_deref() == Some(n)
                                        });
                                        let role_ok = wanted_role.is_none_or(|r| {
                                            role_matches_aria(
                                                el.role.as_deref().unwrap_or(&el.type_name),
                                                &el.type_name,
                                                r,
                                            )
                                        });
                                        name_ok && role_ok
                                    })
                                    .collect()
                            }
                            "context" => {
                                let target_ctx = locator
                                    .get("value")
                                    .and_then(|v| v.get("context"))
                                    .and_then(Value::as_str)
                                    .and_then(|s| s.parse::<NodeId>().ok())
                                    .ok_or_else(|| {
                                        (
                                            BidiErrorCode::InvalidArgument,
                                            "context locator requires value.context".to_owned(),
                                        )
                                    })?;
                                match sess.get_element(target_ctx) {
                                    Ok(el) => vec![el],
                                    Err(_) => Vec::new(),
                                }
                            }
                            other => {
                                return Err((
                                    BidiErrorCode::InvalidArgument,
                                    format!("unsupported BiDi locator type '{other}'"),
                                ));
                            }
                        };
                        let base_depth = start_node_id
                            .and_then(|sid| depth_map.as_ref().and_then(|m| m.get(&sid).copied()))
                            .unwrap_or(0);
                        for el in batch {
                            if let (Some(limit_depth), Some(ref dm)) = (max_depth, &depth_map) {
                                if let Some(&node_depth) = dm.get(&el.node_id) {
                                    if node_depth.saturating_sub(base_depth) > limit_depth {
                                        continue;
                                    }
                                }
                            }
                            if seen_ids.insert(el.node_id) {
                                matches.push(el);
                                if max_count.is_some_and(|m| matches.len() >= m) {
                                    break;
                                }
                            }
                        }
                        if max_count.is_some_and(|m| matches.len() >= m) {
                            break;
                        }
                    }

                    if let Some(limit) = max_count {
                        matches.truncate(limit);
                    }
                    let nodes: Vec<Value> = matches
                        .into_iter()
                        .map(|el| {
                            sess.remember_element(el.node_id);
                            element_to_bidi_node(&el)
                        })
                        .collect();
                    Ok(json!({ "nodes": nodes }))
                })
            }
            "browsingContext.captureScreenshot" => {
                let sid = self.require_session()?;
                let ctx_id = parse_context_id(params)?;
                if let Some(fmt) = params.get("format") {
                    if let Some(ty) = fmt.get("type").and_then(Value::as_str) {
                        if !ty.eq_ignore_ascii_case("image/png") {
                            return Err((
                                BidiErrorCode::UnsupportedOperation,
                                format!("unsupported screenshot format '{ty}' (only 'image/png' is supported)"),
                            ));
                        }
                    }
                }
                let clip = params.get("clip").and_then(Value::as_object);
                self.run_in_session(dispatcher, &sid, |sess| {
                    let ctx_win = ensure_context_exists(sess, ctx_id)?;
                    sess.active_window = Some(ctx_id);
                    if clip.is_none() {
                        let png = sess
                            .driver
                            .capture_screenshot_png(Some(ctx_id), 1.0)
                            .map_err(|e| (BidiErrorCode::UnableToCaptureScreen, e.to_string()))?;
                        return Ok(json!({
                            "data": base64::engine::general_purpose::STANDARD.encode(png)
                        }));
                    }
                    let full_png = sess
                        .driver
                        .capture_screenshot_png(Some(ctx_id), 1.0)
                        .map_err(|e| (BidiErrorCode::UnableToCaptureScreen, e.to_string()))?;
                    let full = crate::annotation::ImageBuffer::from_png(&full_png)
                        .map_err(|e| (BidiErrorCode::UnableToCaptureScreen, e.to_string()))?;
                    let scale = if ctx_win.bounds.width > 1.0
                        && (full.width as f64) > ctx_win.bounds.width * 1.05
                    {
                        (full.width as f64 / ctx_win.bounds.width).clamp(1.0, 4.0)
                    } else {
                        1.0
                    };
                    let clip_obj = clip.unwrap();
                    let img_opt = match clip_obj.get("type").and_then(Value::as_str) {
                        Some("box") => {
                            let x = clip_obj.get("x").and_then(Value::as_f64).unwrap_or(0.0);
                            let y = clip_obj.get("y").and_then(Value::as_f64).unwrap_or(0.0);
                            let w = clip_obj
                                .get("width")
                                .and_then(Value::as_f64)
                                .unwrap_or(full.width as f64 / scale);
                            let h = clip_obj
                                .get("height")
                                .and_then(Value::as_f64)
                                .unwrap_or(full.height as f64 / scale);
                            crop_image(&full, RectF::new(x, y, w, h), scale)
                        }
                        Some("element") => {
                            let shared_id = clip_obj
                                .get("element")
                                .and_then(|e| e.get("sharedId"))
                                .and_then(Value::as_str)
                                .and_then(|s| s.parse::<NodeId>().ok())
                                .ok_or_else(|| {
                                    (
                                        BidiErrorCode::NoSuchNode,
                                        "clip.element.sharedId is required".to_owned(),
                                    )
                                })?;
                            let el = sess
                                .get_element(shared_id)
                                .map_err(|e| (BidiErrorCode::NoSuchNode, e.to_string()))?;
                            crop_image(&full, el.bounds, scale)
                        }
                        other => {
                            return Err((
                                BidiErrorCode::InvalidArgument,
                                format!("unsupported screenshot clip type {other:?}"),
                            ));
                        }
                    };
                    let Some(img) = img_opt else {
                        return Err((
                            BidiErrorCode::InvalidArgument,
                            "screenshot clip region is outside the captured viewport".to_owned(),
                        ));
                    };
                    let png = img
                        .to_png()
                        .map_err(|e| (BidiErrorCode::UnableToCaptureScreen, e.to_string()))?;
                    Ok(json!({
                        "data": base64::engine::general_purpose::STANDARD.encode(png)
                    }))
                })
            }
            "browsingContext.handleUserPrompt" => {
                let sid = self.require_session()?;
                let accept = params
                    .get("accept")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let user_text = params.get("userText").and_then(Value::as_str).map(ToOwned::to_owned);
                self.run_in_session(dispatcher, &sid, |sess| {
                    let dialogs = sess
                        .find_by_once(&By::class_name("ContentDialog"), None)
                        .map_err(err_unknown)?;
                    let Some(dialog) = dialogs.first() else {
                        return Err((
                            BidiErrorCode::NoSuchAlert,
                            "no open dialog or alert found".to_owned(),
                        ));
                    };
                    if let Some(txt) = user_text.as_deref() {
                        if let Ok(boxes) =
                            sess.find_by_once(&By::class_name("TextBox"), Some(dialog.node_id))
                        {
                            if let Some(tb) = boxes.first() {
                                let _ = sess.driver.send(Command::InvokePattern {
                                    node_id: tb.node_id,
                                    pattern: AutomationPattern::SetValue {
                                        value: txt.to_owned(),
                                    },
                                });
                            }
                        }
                    }
                    let primary_id = if accept { "PrimaryButton" } else { "CloseButton" };
                    if let Ok(found) = sess.find_by_once(&By::id(primary_id), Some(dialog.node_id))
                    {
                        if let Some(el) = found.first() {
                            let _ = sess.driver.send(Command::InvokePattern {
                                node_id: el.node_id,
                                pattern: AutomationPattern::Invoke,
                            });
                            sess.pump();
                            return Ok(json!({}));
                        }
                    }
                    let labels: &[&str] = if accept {
                        &["OK", "Ok", "Yes", "Accept", "Continue"]
                    } else {
                        &["Cancel", "No", "Dismiss", "Close"]
                    };
                    for label in labels {
                        if let Ok(found) =
                            sess.find_by_once(&By::link_text(*label), Some(dialog.node_id))
                        {
                            if let Some(el) = found.first() {
                                let _ = sess.driver.send(Command::InvokePattern {
                                    node_id: el.node_id,
                                    pattern: AutomationPattern::Invoke,
                                });
                                sess.pump();
                                return Ok(json!({}));
                            }
                        }
                    }
                    let fallback_key = if accept { "Enter" } else { "Escape" };
                    sess.driver
                        .send(Command::DispatchInput {
                            window_id: sess.active_window,
                            node_id: None,
                            input: InputCommand::KeyPress {
                                key: fallback_key.to_owned(),
                                physical_key: None,
                                modifiers: Modifiers::NONE,
                                device: KeyDeviceKind::Keyboard,
                            },
                        })
                        .map_err(err_unknown)?;
                    sess.pump();
                    Ok(json!({}))
                })
            }

            // -----------------------------------------------------------------
            // input.*
            // -----------------------------------------------------------------
            "input.performActions" => {
                let sid = self.require_session()?;
                let ctx_id = parse_context_id(params)?;
                let raw_actions = params
                    .get("actions")
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        (
                            BidiErrorCode::InvalidArgument,
                            "input.performActions requires `actions` array".to_owned(),
                        )
                    })?;
                let normalized = normalize_bidi_actions(raw_actions);
                let seqs: Vec<ActionSequence> = serde_json::from_value(Value::Array(normalized))
                    .map_err(|e| {
                        (
                            BidiErrorCode::InvalidArgument,
                            format!("invalid BiDi action sequence: {e}"),
                        )
                    })?;
                self.run_in_session(dispatcher, &sid, |sess| {
                    let _ = ensure_context_exists(sess, ctx_id)?;
                    sess.active_window = Some(ctx_id);
                    sess.run_actions(&seqs).map_err(err_invalid_or_unknown)?;
                    sess.pump();
                    Ok(json!({}))
                })
            }
            "input.releaseActions" => {
                let sid = self.require_session()?;
                let ctx_id = parse_context_id(params)?;
                self.run_in_session(dispatcher, &sid, |sess| {
                    let _ = ensure_context_exists(sess, ctx_id)?;
                    sess.active_window = Some(ctx_id);
                    sess.release_actions().map_err(err_unknown)?;
                    sess.pump();
                    Ok(json!({}))
                })
            }
            "input.setFiles" => Err((
                BidiErrorCode::UnsupportedOperation,
                "input.setFiles is not supported on native FerroUI controls".to_owned(),
            )),

            // -----------------------------------------------------------------
            // storage.*
            // -----------------------------------------------------------------
            "storage.getCookies" => {
                let sid = self.require_session()?;
                let filter = match params.get("filter") {
                    None | Some(Value::Null) => None,
                    Some(Value::Object(obj)) => Some(obj),
                    Some(_) => {
                        return Err((
                            BidiErrorCode::InvalidArgument,
                            "storage.getCookies `filter` must be an object".to_owned(),
                        ));
                    }
                };
                self.run_in_session(dispatcher, &sid, |sess| {
                    let cookies: Vec<Value> = sess
                        .cookies
                        .iter()
                        .filter(|c| filter.is_none_or(|f| cookie_matches_filter(c, f)))
                        .map(cookie_to_bidi)
                        .collect();
                    Ok(json!({ "cookies": cookies, "partitionKey": {} }))
                })
            }
            "storage.setCookie" => {
                let sid = self.require_session()?;
                let cookie_obj = params
                    .get("cookie")
                    .and_then(Value::as_object)
                    .ok_or_else(|| {
                        (
                            BidiErrorCode::InvalidArgument,
                            "storage.setCookie requires `cookie` object".to_owned(),
                        )
                    })?;
                let name = cookie_obj
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        (
                            BidiErrorCode::InvalidArgument,
                            "cookie.name must be a non-empty string".to_owned(),
                        )
                    })?
                    .to_owned();
                let value = decode_bidi_bytes_value(cookie_obj.get("value"))?;
                let domain = cookie_obj
                    .get("domain")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let path = cookie_obj
                    .get("path")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let secure = cookie_obj
                    .get("secure")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let http_only = cookie_obj
                    .get("httpOnly")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let expiry = cookie_obj.get("expiry").and_then(Value::as_u64);
                let same_site = cookie_obj
                    .get("sameSite")
                    .and_then(Value::as_str)
                    .map(|s| match s.to_ascii_lowercase().as_str() {
                        "strict" => "strict".to_owned(),
                        "lax" => "lax".to_owned(),
                        _ => "none".to_owned(),
                    });
                let key_domain = domain.as_deref().unwrap_or("localhost").to_owned();
                let key_path = path.as_deref().unwrap_or("/").to_owned();
                let cookie = Cookie {
                    name: name.clone(),
                    value,
                    path,
                    domain,
                    secure,
                    http_only,
                    expiry,
                    same_site,
                };
                self.run_in_session(dispatcher, &sid, |sess| {
                    sess.cookies.retain(|c| {
                        !(c.name == name
                            && c.domain.as_deref().unwrap_or("localhost") == key_domain
                            && c.path.as_deref().unwrap_or("/") == key_path)
                    });
                    sess.cookies.push(cookie);
                    Ok(json!({ "partitionKey": {} }))
                })
            }
            "storage.deleteCookies" => {
                let sid = self.require_session()?;
                let filter = match params.get("filter") {
                    None | Some(Value::Null) => None,
                    Some(Value::Object(obj)) => Some(obj),
                    Some(_) => {
                        return Err((
                            BidiErrorCode::InvalidArgument,
                            "storage.deleteCookies `filter` must be an object".to_owned(),
                        ));
                    }
                };
                self.run_in_session(dispatcher, &sid, |sess| {
                    if let Some(f) = filter {
                        sess.cookies.retain(|c| !cookie_matches_filter(c, f));
                    } else {
                        sess.cookies.clear();
                    }
                    Ok(json!({ "partitionKey": {} }))
                })
            }

            // -----------------------------------------------------------------
            // script.*
            // -----------------------------------------------------------------
            "script.getRealms" => {
                let sid = self.require_session()?;
                let filter_ctx = match params.get("context") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(s)) => Some(s.as_str()),
                    Some(_) => {
                        return Err((
                            BidiErrorCode::InvalidArgument,
                            "script.getRealms `context` must be a string".to_owned(),
                        ));
                    }
                };
                let filter_type = match params.get("type") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(s)) => Some(s.as_str()),
                    Some(_) => {
                        return Err((
                            BidiErrorCode::InvalidArgument,
                            "script.getRealms `type` must be a string".to_owned(),
                        ));
                    }
                };
                self.run_in_session(dispatcher, &sid, |sess| {
                    if let Some(ty) = filter_type {
                        if ty != "window" {
                            return Ok(json!({ "realms": [] }));
                        }
                    }
                    let wins = sess.windows().map_err(err_unknown)?;
                    let realms: Vec<Value> = wins
                        .into_iter()
                        .filter(|w| {
                            filter_ctx.is_none_or(|c| w.node_id.to_string() == c)
                        })
                        .map(|w| {
                            let ctx = w.node_id.to_string();
                            json!({
                                "realm": format!("ferroui-realm-{ctx}"),
                                "origin": "ferroui://app",
                                "type": "window",
                                "context": ctx,
                            })
                        })
                        .collect();
                    Ok(json!({ "realms": realms }))
                })
            }
            "script.disown" => Ok(json!({})),
            "script.addPreloadScript" => {
                let id = format!("preload-{}", self.next_preload);
                self.next_preload += 1;
                Ok(json!({ "script": id }))
            }
            "script.removePreloadScript" => Ok(json!({})),
            "script.evaluate" => {
                let sid = self.require_session()?;
                let expr = params
                    .get("expression")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        (
                            BidiErrorCode::InvalidArgument,
                            "script.evaluate requires string `expression`".to_owned(),
                        )
                    })?
                    .trim();
                let target_param = params.get("target");
                self.run_in_session(dispatcher, &sid, |sess| {
                    let (win, realm) = resolve_script_target(sess, target_param)?;
                    Ok(eval_ferroui_bidi_expression(sess, &win, &realm, expr))
                })
            }
            "script.callFunction" => {
                let sid = self.require_session()?;
                let func = params
                    .get("functionDeclaration")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        (
                            BidiErrorCode::InvalidArgument,
                            "script.callFunction requires string `functionDeclaration`".to_owned(),
                        )
                    })?;
                let target_param = params.get("target");
                let target_this = params.get("this");
                let args = params
                    .get("arguments")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                self.run_in_session(dispatcher, &sid, |sess| {
                    let (win, realm) = resolve_script_target(sess, target_param)?;
                    eval_ferroui_bidi_call_function(
                        sess,
                        &win,
                        &realm,
                        func,
                        target_this,
                        &args,
                    )
                })
            }

            // -----------------------------------------------------------------
            // network.* (safe no-op interop for Selenium/WDIO/Puppeteer init)
            // -----------------------------------------------------------------
            "network.addIntercept" => {
                let id = format!("intercept-{}", self.next_intercept);
                self.next_intercept += 1;
                Ok(json!({ "intercept": id }))
            }
            "network.removeIntercept" | "network.setCacheBehavior" => Ok(json!({})),

            // -----------------------------------------------------------------
            // ferroui.* (native FerroUI BiDi extensions)
            // -----------------------------------------------------------------
            "ferroui.listWindows" => {
                let sid = self.require_session()?;
                self.run_in_session(dispatcher, &sid, |sess| {
                    let wins = sess.windows().map_err(err_unknown)?;
                    Ok(json!({ "windows": wins }))
                })
            }
            "ferroui.getTree" => {
                let sid = self.require_session()?;
                let depth = params
                    .get("maxDepth")
                    .and_then(Value::as_u64)
                    .unwrap_or(16) as usize;
                let tree = match params.get("tree").and_then(Value::as_str) {
                    Some("logical") => TreeKind::Logical,
                    Some("automation") => TreeKind::Automation,
                    _ => TreeKind::Visual,
                };
                self.run_in_session(dispatcher, &sid, |sess| {
                    let val = sess
                        .driver
                        .send(Command::GetTree {
                            window_id: sess.active_window,
                            root_id: None,
                            tree,
                            max_depth: depth,
                        })
                        .map_err(err_unknown)?;
                    Ok(json!({ "tree": val }))
                })
            }
            "ferroui.getProperties" => {
                let sid = self.require_session()?;
                let node_id = parse_node_id_param(params)?;
                self.run_in_session(dispatcher, &sid, |sess| {
                    let val = sess
                        .driver
                        .send(Command::GetProperties { node_id })
                        .map_err(err_unknown)?;
                    Ok(json!({ "properties": val }))
                })
            }
            "ferroui.setProperty" => {
                let sid = self.require_session()?;
                let node_id = parse_node_id_param(params)?;
                let name = params
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        (
                            BidiErrorCode::InvalidArgument,
                            "ferroui.setProperty requires `name`".to_owned(),
                        )
                    })?
                    .to_owned();
                let value = match params.get("value") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(s)) => Some(s.clone()),
                    Some(other) => Some(other.to_string()),
                };
                self.run_in_session(dispatcher, &sid, |sess| {
                    let val = sess
                        .driver
                        .send(Command::SetProperty {
                            node_id,
                            name,
                            value,
                        })
                        .map_err(err_unknown)?;
                    sess.pump();
                    Ok(json!({ "result": val }))
                })
            }
            "ferroui.invokePattern" => {
                let sid = self.require_session()?;
                let node_id = parse_node_id_param(params)?;
                let pattern: AutomationPattern = serde_json::from_value(
                    params.get("pattern").cloned().unwrap_or(Value::Null),
                )
                .map_err(|e| {
                    (
                        BidiErrorCode::InvalidArgument,
                        format!("invalid `pattern`: {e}"),
                    )
                })?;
                self.run_in_session(dispatcher, &sid, |sess| {
                    let val = sess
                        .driver
                        .send(Command::InvokePattern { node_id, pattern })
                        .map_err(err_unknown)?;
                    sess.pump();
                    Ok(json!({ "result": val }))
                })
            }
            "ferroui.invokeAction" => {
                let sid = self.require_session()?;
                let name = params
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        (
                            BidiErrorCode::InvalidArgument,
                            "ferroui.invokeAction requires `name`".to_owned(),
                        )
                    })?
                    .to_owned();
                let args = params.get("args").cloned().unwrap_or(Value::Null);
                self.run_in_session(dispatcher, &sid, |sess| {
                    let val = sess
                        .driver
                        .send(Command::InvokeAction { name, args })
                        .map_err(err_unknown)?;
                    sess.pump();
                    Ok(json!({ "result": val }))
                })
            }
            "ferroui.visualAudit" => {
                let sid = self.require_session()?;
                self.run_in_session(dispatcher, &sid, |sess| {
                    let val = sess
                        .driver
                        .send(Command::VisualAudit {
                            window_id: sess.active_window,
                            root_id: None,
                        })
                        .map_err(err_unknown)?;
                    Ok(val)
                })
            }
            "ferroui.frameStats" => {
                let sid = self.require_session()?;
                self.run_in_session(dispatcher, &sid, |sess| {
                    let val = sess
                        .driver
                        .send(Command::GetFrameStats {
                            window_id: sess.active_window,
                        })
                        .map_err(err_unknown)?;
                    Ok(val)
                })
            }

            _ => Err((
                BidiErrorCode::UnknownCommand,
                format!("unknown WebDriver BiDi method '{method}'"),
            )),
        }
    }

    fn require_session(&self) -> std::result::Result<String, (BidiErrorCode, String)> {
        self.session_id.clone().ok_or_else(|| {
            (
                BidiErrorCode::InvalidSessionId,
                "no active BiDi session; call session.new first".to_owned(),
            )
        })
    }

    fn run_in_session<F>(
        &self,
        dispatcher: &AppiumDispatcher,
        sid: &str,
        f: F,
    ) -> std::result::Result<Value, (BidiErrorCode, String)>
    where
        F: FnOnce(
            &mut ActiveSession<dyn AutomationDriver + Send>,
        ) -> std::result::Result<Value, (BidiErrorCode, String)>,
    {
        match dispatcher.with_session_mut(sid, f) {
            Ok(inner) => inner,
            Err(msg) => Err((BidiErrorCode::InvalidSessionId, msg)),
        }
    }
}

/// Runs a live W3C WebDriver BiDi WebSocket session over an already-read HTTP upgrade stream.
pub(crate) fn serve_bidi_websocket(
    stream: PrefixedStream,
    dispatcher: Arc<AppiumDispatcher>,
    initial_session: Option<String>,
    host_header: Option<String>,
    stop: Arc<AtomicBool>,
) -> io::Result<()> {
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_HTTP_BODY_BYTES))
        .max_frame_size(Some(MAX_HTTP_BODY_BYTES));
    let mut socket: WebSocket<PrefixedStream> =
        tungstenite::accept_with_config(stream, Some(config))
            .map_err(|e| io::Error::other(e.to_string()))?;
    socket
        .get_mut()
        .stream
        .set_read_timeout(Some(Duration::from_millis(100)))?;

    let mut conn = BidiConnection::new(initial_session).with_host(host_header);
    if conn.session_id.is_some() {
        conn.sync_known_contexts(&dispatcher);
    }
    let mut last_poll = Instant::now();

    let loop_res: io::Result<()> = (|| {
        while !stop.load(Ordering::Acquire) {
            match socket.read() {
                Ok(Message::Text(text)) => {
                    let replies = conn.handle_message(&dispatcher, text.as_str());
                    for msg in replies {
                        socket
                            .send(Message::Text(msg.to_string().into()))
                            .map_err(|e| io::Error::other(e.to_string()))?;
                    }
                }
                Ok(Message::Close(_)) => {
                    let _ = socket.flush();
                    break;
                }
                Ok(Message::Ping(_)) => {
                    socket
                        .flush()
                        .map_err(|e| io::Error::other(e.to_string()))?;
                }
                Ok(Message::Binary(_)) => {
                    let err = bidi_error(
                        None,
                        BidiErrorCode::InvalidArgument,
                        "W3C WebDriver BiDi expects UTF-8 text frames",
                    );
                    let _ = socket.send(Message::Text(err.to_string().into()));
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) => {}
                Err(_) => break,
            }

            if last_poll.elapsed() >= Duration::from_millis(150) {
                for ev in conn.poll_events(&dispatcher) {
                    if socket.send(Message::Text(ev.to_string().into())).is_err() {
                        return Ok(());
                    }
                }
                last_poll = Instant::now();
            }
        }
        if stop.load(Ordering::Acquire) {
            let _ = socket.close(None);
            let _ = socket.flush();
        }
        Ok(())
    })();

    // Clean up standalone BiDi sessions created via `session.new` if the client disconnects
    // abruptly without calling `session.end` (hybrid Classic+BiDi sessions remain owned by Classic).
    if conn.owns_session {
        if let Some(sid) = conn.session_id.take() {
            dispatcher.remove_session(&sid);
        }
    }
    loop_res
}

// =============================================================================
// Helpers
// =============================================================================

fn window_state_to_bidi(state: Option<WindowStateDto>) -> &'static str {
    match state {
        Some(WindowStateDto::Maximized) => "maximized",
        Some(WindowStateDto::Minimized) => "minimized",
        Some(WindowStateDto::FullScreen) => "fullscreen",
        Some(WindowStateDto::Normal) | None => "normal",
    }
}

fn is_known_bidi_event(name: &str) -> bool {
    matches!(
        name,
        "log"
            | "log.entryAdded"
            | "browsingContext"
            | "browsingContext.contextCreated"
            | "browsingContext.contextDestroyed"
            | "browsingContext.navigationStarted"
            | "browsingContext.navigationCommitted"
            | "browsingContext.domContentLoaded"
            | "browsingContext.load"
            | "browsingContext.fragmentNavigated"
            | "browsingContext.historyUpdated"
            | "browsingContext.userPromptOpened"
            | "browsingContext.userPromptClosed"
            | "browsingContext.navigationFailed"
            | "browsingContext.navigationAborted"
            | "browsingContext.downloadWillBegin"
            | "browsingContext.downloadEnd"
            | "script"
            | "script.realmCreated"
            | "script.realmDestroyed"
            | "script.message"
            | "network"
            | "network.authRequired"
            | "network.beforeRequestSent"
            | "network.responseStarted"
            | "network.responseCompleted"
            | "network.fetchError"
            | "input"
            | "input.fileDialogOpened"
    )
}

fn ensure_context_exists<D: AutomationDriver + ?Sized>(
    sess: &mut ActiveSession<D>,
    ctx_id: NodeId,
) -> std::result::Result<WindowInfo, (BidiErrorCode, String)> {
    let wins = sess.windows().map_err(err_unknown)?;
    wins.into_iter().find(|w| w.node_id == ctx_id).ok_or_else(|| {
        (
            BidiErrorCode::NoSuchFrame,
            format!("no browsing context '{ctx_id}'"),
        )
    })
}

fn resolve_script_target<D: AutomationDriver + ?Sized>(
    sess: &mut ActiveSession<D>,
    target: Option<&Value>,
) -> std::result::Result<(WindowInfo, String), (BidiErrorCode, String)> {
    let Some(t) = target else {
        let win = sess.active_window_info().map_err(err_unknown)?;
        let realm = format!("ferroui-realm-{}", win.node_id);
        return Ok((win, realm));
    };
    if t.is_null() {
        let win = sess.active_window_info().map_err(err_unknown)?;
        let realm = format!("ferroui-realm-{}", win.node_id);
        return Ok((win, realm));
    }
    let obj = t.as_object().ok_or_else(|| {
        (
            BidiErrorCode::InvalidArgument,
            "script `target` must be an object".to_owned(),
        )
    })?;
    if let Some(ctx_val) = obj.get("context") {
        let ctx_str = ctx_val.as_str().ok_or_else(|| {
            (
                BidiErrorCode::InvalidArgument,
                "target.context must be a string".to_owned(),
            )
        })?;
        let ctx_id = ctx_str.parse::<NodeId>().map_err(|_| {
            (
                BidiErrorCode::NoSuchFrame,
                format!("unknown target context '{ctx_str}'"),
            )
        })?;
        let win = ensure_context_exists(sess, ctx_id)?;
        let realm = format!("ferroui-realm-{}", win.node_id);
        return Ok((win, realm));
    }
    if let Some(realm_val) = obj.get("realm") {
        let realm_str = realm_val.as_str().ok_or_else(|| {
            (
                BidiErrorCode::InvalidArgument,
                "target.realm must be a string".to_owned(),
            )
        })?;
        let id_str = realm_str.strip_prefix("ferroui-realm-").unwrap_or(realm_str);
        let ctx_id = id_str.parse::<NodeId>().map_err(|_| {
            (
                BidiErrorCode::NoSuchFrame,
                format!("unknown target realm '{realm_str}'"),
            )
        })?;
        let win = ensure_context_exists(sess, ctx_id)?;
        let realm = format!("ferroui-realm-{}", win.node_id);
        return Ok((win, realm));
    }
    let win = sess.active_window_info().map_err(err_unknown)?;
    let realm = format!("ferroui-realm-{}", win.node_id);
    Ok((win, realm))
}

fn decode_bidi_bytes_value(val: Option<&Value>) -> std::result::Result<String, (BidiErrorCode, String)> {
    let Some(v) = val else {
        return Ok(String::new());
    };
    if let Some(s) = v.as_str() {
        return Ok(s.to_owned());
    }
    let Some(obj) = v.as_object() else {
        return Err((
            BidiErrorCode::InvalidArgument,
            "cookie `value` must be a BytesValue object or string".to_owned(),
        ));
    };
    let raw = obj.get("value").and_then(Value::as_str).ok_or_else(|| {
        (
            BidiErrorCode::InvalidArgument,
            "cookie `value.value` must be a string".to_owned(),
        )
    })?;
    match obj.get("type").and_then(Value::as_str).unwrap_or("string") {
        "string" => Ok(raw.to_owned()),
        "base64" => {
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(raw)
                .map_err(|e| {
                    (
                        BidiErrorCode::InvalidArgument,
                        format!("invalid base64 cookie value: {e}"),
                    )
                })?;
            Ok(String::from_utf8_lossy(&decoded).into_owned())
        }
        other => Err((
            BidiErrorCode::InvalidArgument,
            format!("unsupported BytesValue type '{other}'"),
        )),
    }
}

fn cookie_matches_filter(c: &Cookie, f: &Map<String, Value>) -> bool {
    if let Some(name) = f.get("name").and_then(Value::as_str) {
        if c.name != name {
            return false;
        }
    }
    if let Some(val_v) = f.get("value") {
        if !val_v.is_null() {
            match decode_bidi_bytes_value(Some(val_v)) {
                Ok(expected) if c.value == expected => {}
                _ => return false,
            }
        }
    }
    if let Some(domain) = f.get("domain").and_then(Value::as_str) {
        if c.domain.as_deref().unwrap_or("localhost") != domain {
            return false;
        }
    }
    if let Some(path) = f.get("path").and_then(Value::as_str) {
        if c.path.as_deref().unwrap_or("/") != path {
            return false;
        }
    }
    if let Some(size) = f.get("size").and_then(Value::as_u64) {
        if (c.name.len() + c.value.len()) as u64 != size {
            return false;
        }
    }
    if let Some(http_only) = f.get("httpOnly").and_then(Value::as_bool) {
        if c.http_only != http_only {
            return false;
        }
    }
    if let Some(secure) = f.get("secure").and_then(Value::as_bool) {
        if c.secure != secure {
            return false;
        }
    }
    if let Some(same_site) = f.get("sameSite").and_then(Value::as_str) {
        let cur = c.same_site.as_deref().unwrap_or("none");
        if !cur.eq_ignore_ascii_case(same_site) {
            return false;
        }
    }
    if let Some(exp) = f.get("expiry").and_then(Value::as_u64) {
        if c.expiry != Some(exp) {
            return false;
        }
    }
    true
}

fn w3c_to_bidi_error(code: crate::appium::WebDriverErrorCode) -> BidiErrorCode {
    use crate::appium::WebDriverErrorCode as W;
    match code {
        W::InvalidArgument | W::InvalidSelector => BidiErrorCode::InvalidArgument,
        W::InvalidSessionId => BidiErrorCode::InvalidSessionId,
        W::NoSuchElement => BidiErrorCode::NoSuchElement,
        W::NoSuchFrame | W::NoSuchWindow => BidiErrorCode::NoSuchFrame,
        W::NoSuchAlert => BidiErrorCode::NoSuchAlert,
        W::SessionNotCreated => BidiErrorCode::SessionNotCreated,
        W::UnableToCaptureScreen => BidiErrorCode::UnableToCaptureScreen,
        W::UnknownCommand | W::UnknownMethod => BidiErrorCode::UnknownCommand,
        W::UnsupportedOperation => BidiErrorCode::UnsupportedOperation,
        _ => BidiErrorCode::UnknownError,
    }
}

fn err_unknown(e: crate::error::AutomationError) -> (BidiErrorCode, String) {
    (BidiErrorCode::UnknownError, e.to_string())
}

fn err_invalid_or_unknown(e: crate::error::AutomationError) -> (BidiErrorCode, String) {
    let msg = e.to_string();
    let low = msg.to_ascii_lowercase();
    if low.contains("invalid") || low.contains("unknown selector") || low.contains("empty selector") {
        (BidiErrorCode::InvalidArgument, msg)
    } else {
        (BidiErrorCode::UnknownError, msg)
    }
}

fn parse_context_id(params: &Value) -> std::result::Result<NodeId, (BidiErrorCode, String)> {
    let raw = params
        .get("context")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            (
                BidiErrorCode::InvalidArgument,
                "missing string `context`".to_owned(),
            )
        })?;
    raw.parse::<NodeId>()
        .map_err(|_| (BidiErrorCode::NoSuchFrame, format!("unknown context '{raw}'")))
}

fn parse_node_id_param(params: &Value) -> std::result::Result<NodeId, (BidiErrorCode, String)> {
    params
        .get("nodeId")
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
        })
        .ok_or_else(|| {
            (
                BidiErrorCode::InvalidArgument,
                "missing integer `nodeId`".to_owned(),
            )
        })
}

fn browsing_context_info(w: &WindowInfo, url: &str) -> Value {
    json!({
        "context": w.node_id.to_string(),
        "url": url,
        "children": [],
        "parent": Value::Null,
        "userContext": "default",
        "clientWindow": w.node_id.to_string(),
        "originalOpener": Value::Null,
    })
}

fn element_to_bidi_node(el: &ElementInfo) -> Value {
    let mut attrs = Map::new();
    if let Some(id) = el.automation_id.as_ref().or(el.name.as_ref()) {
        attrs.insert("id".to_owned(), Value::String(id.clone()));
        attrs.insert("data-testid".to_owned(), Value::String(id.clone()));
    }
    attrs.insert(
        "data-ferroui-type".to_owned(),
        Value::String(el.type_name.clone()),
    );
    let aria_role = ferroui_role_to_aria(
        el.role.as_deref().unwrap_or(&el.type_name),
        &el.type_name,
    );
    attrs.insert("role".to_owned(), Value::String(aria_role.to_owned()));
    if let Some(name) = el.automation_name.as_ref().or(el.text.as_ref()) {
        attrs.insert("aria-label".to_owned(), Value::String(name.clone()));
    }
    if let Some(text) = &el.text {
        attrs.insert("text".to_owned(), Value::String(text.clone()));
    }
    if let Some(val) = &el.value {
        attrs.insert("value".to_owned(), Value::String(val.clone()));
    }
    json!({
        "type": "node",
        "sharedId": el.node_id.to_string(),
        "value": {
            "nodeType": 1,
            "localName": el.type_name,
            "namespaceURI": "http://www.w3.org/1999/xhtml",
            "childNodeCount": el.child_count,
            "attributes": Value::Object(attrs),
        }
    })
}

fn cookie_to_bidi(c: &Cookie) -> Value {
    let mut obj = Map::new();
    obj.insert("name".to_owned(), Value::String(c.name.clone()));
    obj.insert(
        "value".to_owned(),
        json!({ "type": "string", "value": c.value }),
    );
    obj.insert(
        "domain".to_owned(),
        Value::String(c.domain.clone().unwrap_or_else(|| "localhost".to_owned())),
    );
    obj.insert(
        "path".to_owned(),
        Value::String(c.path.clone().unwrap_or_else(|| "/".to_owned())),
    );
    obj.insert("size".to_owned(), json!(c.name.len() + c.value.len()));
    obj.insert("httpOnly".to_owned(), json!(c.http_only));
    obj.insert("secure".to_owned(), json!(c.secure));
    let same_site = match c
        .same_site
        .as_deref()
        .unwrap_or("none")
        .to_ascii_lowercase()
        .as_str()
    {
        "strict" => "strict",
        "lax" => "lax",
        _ => "none",
    };
    obj.insert("sameSite".to_owned(), Value::String(same_site.to_owned()));
    if let Some(exp) = c.expiry {
        obj.insert("expiry".to_owned(), json!(exp));
    }
    Value::Object(obj)
}

/// Converts W3C WebDriver BiDi `input.performActions` origin syntax
/// (`{ "type": "element", "element": { "sharedId": "42" } }`) into W3C Classic `Origin`
/// (`{ "element-6066-11e4-a52e-4f735466cecf": "42" }`) so both protocols share one actions engine.
fn normalize_bidi_actions(actions: &[Value]) -> Vec<Value> {
    actions
        .iter()
        .map(|seq| {
            let mut seq_obj = seq.clone();
            if let Some(items) = seq_obj.get_mut("actions").and_then(Value::as_array_mut) {
                for item in items {
                    if let Some(origin) = item.get("origin").and_then(Value::as_object) {
                        if origin.get("type").and_then(Value::as_str) == Some("element") {
                            if let Some(sid) = origin
                                .get("element")
                                .and_then(|e| e.get("sharedId"))
                                .and_then(Value::as_str)
                            {
                                item["origin"] = json!({ W3C_ELEMENT_KEY: sid });
                            }
                        }
                    }
                }
            }
            seq_obj
        })
        .collect()
}

/// Maps a FerroUI automation role / control type name to its canonical lowercase WAI-ARIA role.
pub(crate) fn ferroui_role_to_aria<'a>(role: &'a str, type_name: &str) -> &'a str {
    if type_name.eq_ignore_ascii_case("ToggleSwitch") {
        return "switch";
    }
    match role.to_ascii_lowercase().as_str() {
        "button" | "splitbutton" => "button",
        "checkbox" => "checkbox",
        "radiobutton" => "radio",
        "combobox" => "combobox",
        "comboboxitem" | "listitem" => "option",
        "list" => "listbox",
        "edit" => "textbox",
        "hyperlink" => "link",
        "image" => "img",
        "menu" => "menu",
        "menubar" => "menubar",
        "menuitem" => "menuitem",
        "progressbar" => "progressbar",
        "scrollbar" => "scrollbar",
        "slider" => "slider",
        "spinner" => "spinbutton",
        "statusbar" => "status",
        "tab"
            if role == "tab"
                && !type_name.eq_ignore_ascii_case("TabControl")
                && !type_name.eq_ignore_ascii_case("TabStrip") =>
        {
            "tab"
        }
        "tab" => "tablist",
        "tabitem" => "tab",
        "text" => "text",
        "toolbar" => "toolbar",
        "tooltip" => "tooltip",
        "tree" => "tree",
        "treeitem" => "treeitem",
        "datagrid" | "table" | "calendar" => "grid",
        "dataitem" => "row",
        "header" => "rowgroup",
        "headeritem" => "columnheader",
        "document" => "document",
        "separator" => "separator",
        "group" | "expander" => "group",
        "window" | "pane" | "scrollviewer" => "region",
        "titlebar" => "banner",
        "switch" => "switch",
        _ => role,
    }
}

/// Matches a FerroUI automation role / control type name against either a WAI-ARIA role name
/// (e.g. `"button"`, `"textbox"`, `"checkbox"`, `"switch"`, `"option"`) or a FerroUI `AutomationControlType`.
pub(crate) fn role_matches_aria(role: &str, type_name: &str, expected: &str) -> bool {
    if role.eq_ignore_ascii_case(expected) || type_name.eq_ignore_ascii_case(expected) {
        return true;
    }
    ferroui_role_to_aria(role, type_name).eq_ignore_ascii_case(expected)
}

fn extract_single_string_arg<'a>(expr: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = expr.strip_prefix(prefix)?.trim();
    let inner = rest.strip_suffix(')')?.trim();
    if inner.len() >= 2
        && ((inner.starts_with('"') && inner.ends_with('"'))
            || (inner.starts_with('\'') && inner.ends_with('\'')))
    {
        Some(&inner[1..inner.len() - 1])
    } else {
        None
    }
}

fn strip_source_url_comments(raw: &str) -> &str {
    let mut s = raw.trim();
    loop {
        if let Some(pos) = s.rfind('\n') {
            let tail = s[pos + 1..].trim();
            if tail.starts_with("//#") || tail.starts_with("//@") || tail.is_empty() {
                s = s[..pos].trim_end();
                continue;
            }
        }
        break;
    }
    s
}

fn unwrap_simple_bidi_fn(raw: &str) -> &str {
    let mut s = strip_source_url_comments(raw).trim();
    if let Some(rest) = s.strip_prefix("async") {
        if rest.starts_with(char::is_whitespace) || rest.starts_with('(') {
            s = rest.trim_start();
        }
    }
    // Strip zero-arg arrow `() => ...`, `function() { ... }`, or named `function foo() { ... }` wrappers.
    let body = if let Some(rest) = s.strip_prefix('(') {
        let rest = rest.trim_start();
        if let Some(after_close) = rest.strip_prefix(')') {
            after_close.trim_start().strip_prefix("=>").map(str::trim)
        } else {
            None
        }
    } else if let Some(rest) = s.strip_prefix("function") {
        let rest = rest.trim_start();
        if let Some(open) = rest.find('(') {
            let fn_name = rest[..open].trim();
            if fn_name.is_empty()
                || fn_name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
            {
                let after_open = rest[open + 1..].trim_start();
                after_open.strip_prefix(')').map(str::trim)
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };
    let mut inner = body.unwrap_or(s);
    if let Some(block) = inner.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
        inner = block.trim();
    }
    if let Some(ret) = inner.strip_prefix("return") {
        if ret.starts_with(char::is_whitespace) || ret.starts_with('(') {
            inner = ret.trim_start();
        }
    }
    inner = inner.trim().trim_end_matches(';').trim();
    if let Some(parens) = inner.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        if !parens.contains('{') && !parens.contains(';') {
            inner = parens.trim();
        }
    }
    inner
}

fn eval_ferroui_bidi_expression<D: AutomationDriver + ?Sized>(
    sess: &mut ActiveSession<D>,
    win: &WindowInfo,
    realm: &str,
    expr: &str,
) -> Value {
    let expr = strip_source_url_comments(expr).trim().trim_end_matches(';').trim();
    let remote = match expr {
        "document.title" => Some(json!({ "type": "string", "value": win.title.clone().unwrap_or_default() })),
        "location.href" | "window.location.href" | "document.URL" => {
            Some(json!({ "type": "string", "value": sess.current_url }))
        }
        "document.readyState" => Some(json!({ "type": "string", "value": "complete" })),
        "document.activeElement" => {
            let focused = sess
                .driver
                .send(Command::GetFocused {
                    window_id: sess.active_window,
                })
                .ok()
                .and_then(|v| serde_json::from_value::<ElementInfo>(v).ok());
            Some(match focused {
                Some(el) => {
                    sess.remember_element(el.node_id);
                    element_to_bidi_node(&el)
                }
                None => json!({ "type": "null" }),
            })
        }
        "window.innerWidth" => Some(json!({ "type": "number", "value": win.bounds.width })),
        "window.innerHeight" => Some(json!({ "type": "number", "value": win.bounds.height })),
        "window.devicePixelRatio" => Some(json!({ "type": "number", "value": win.scale })),
        "navigator.userAgent" => Some(json!({
            "type": "string",
            "value": format!("FerroUI/{}", env!("CARGO_PKG_VERSION"))
        })),
        "true" => Some(json!({ "type": "boolean", "value": true })),
        "false" => Some(json!({ "type": "boolean", "value": false })),
        "null" => Some(json!({ "type": "null" })),
        "undefined" => Some(json!({ "type": "undefined" })),
        _ => {
            if let Some(sel) = extract_single_string_arg(expr, "document.querySelector(") {
                match sess.find_by_once(&By::css(sel), None) {
                    Ok(mut found) if !found.is_empty() => {
                        let el = found.remove(0);
                        sess.remember_element(el.node_id);
                        Some(element_to_bidi_node(&el))
                    }
                    Ok(_) => Some(json!({ "type": "null" })),
                    Err(_) => None,
                }
            } else if let Some(sel) = extract_single_string_arg(expr, "document.querySelectorAll(")
            {
                match sess.find_by_once(&By::css(sel), None) {
                    Ok(found) => {
                        let nodes: Vec<Value> = found
                            .into_iter()
                            .map(|el| {
                                sess.remember_element(el.node_id);
                                element_to_bidi_node(&el)
                            })
                            .collect();
                        Some(json!({ "type": "array", "value": nodes }))
                    }
                    Err(_) => None,
                }
            } else if let Ok(n) = expr.parse::<f64>() {
                if n.is_finite() {
                    Some(json!({ "type": "number", "value": n }))
                } else {
                    None
                }
            } else {
                None
            }
        }
    };
    match remote {
        Some(result) => json!({
            "type": "success",
            "realm": realm,
            "result": result,
        }),
        None => json!({
            "type": "exception",
            "realm": realm,
            "exceptionDetails": {
                "columnNumber": 0,
                "lineNumber": 0,
                "exception": {
                    "type": "error"
                },
                "stackTrace": { "callFrames": [] },
                "text": format!("FerroUI native WebDriver BiDi does not execute arbitrary JavaScript (`{expr}`). Use browsingContext.locateNodes, input.performActions, ferroui.*, or `ferroui-auto bridge` for full Chromium V8 DOM projection.")
            }
        }),
    }
}

fn extract_literal_value_assignment(func: &str) -> Option<String> {
    let idx = func.find(".value")?;
    let after = func[idx + ".value".len()..].trim_start();
    let rhs = after.strip_prefix('=')?.trim_start();
    if rhs.starts_with('=') {
        return None;
    }
    let mut chars = rhs.chars();
    let quote = chars.next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let mut out = String::new();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            let escaped = chars.next()?;
            match escaped {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                '\'' => out.push('\''),
                other => out.push(other),
            }
            continue;
        }
        if ch == quote {
            return Some(out);
        }
        out.push(ch);
    }
    None
}

fn has_value_assignment(func: &str) -> bool {
    let mut search = func;
    while let Some(idx) = search.find(".value") {
        let after = search[idx + ".value".len()..].trim_start();
        if let Some(rest) = after.strip_prefix('=') {
            if !rest.starts_with('=') {
                return true;
            }
        }
        search = &search[idx + ".value".len()..];
    }
    false
}

fn has_negated_disabled(func: &str) -> bool {
    let mut search = func;
    while let Some(idx) = search.find(".disabled") {
        let prefix = search[..idx].trim_end();
        let before_ident = prefix
            .trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$')
            .trim_end();
        if before_ident.ends_with('!') && !before_ident.ends_with("!=") {
            return true;
        }
        search = &search[idx + ".disabled".len()..];
    }
    false
}

fn eval_ferroui_bidi_call_function<D: AutomationDriver + ?Sized>(
    sess: &mut ActiveSession<D>,
    win: &WindowInfo,
    realm: &str,
    func: &str,
    target_this: Option<&Value>,
    args: &[Value],
) -> std::result::Result<Value, (BidiErrorCode, String)> {
    let shared_id = target_this
        .and_then(|v| v.get("sharedId"))
        .and_then(Value::as_str)
        .or_else(|| {
            args.first()
                .and_then(|v| v.get("sharedId"))
                .and_then(Value::as_str)
        })
        .and_then(|s| s.parse::<NodeId>().ok());

    if let Some(node_id) = shared_id {
        let has_other_op = func.contains("getBoundingClientRect")
            || func.contains("scrollIntoView")
            || func.contains(".click(")
            || func.contains(".focus(")
            || has_value_assignment(func)
            || func.contains("getAttribute")
            || func.contains(".textContent")
            || func.contains(".innerText")
            || func.contains(".tagName")
            || func.contains(".className")
            || (func.contains(".id") && !func.contains("sharedId"))
            || func.contains(".value")
            || func.contains(".checked")
            || func.contains(".disabled");
        let is_pure_connected_check = func.contains(".isConnected") && !has_other_op;

        let el = match sess.get_element(node_id) {
            Ok(el) => el,
            Err(_) => {
                if is_pure_connected_check {
                    return Ok(json!({
                        "type": "success",
                        "realm": realm,
                        "result": { "type": "boolean", "value": false }
                    }));
                }
                return Err((
                    BidiErrorCode::NoSuchNode,
                    format!("no node with sharedId '{node_id}'"),
                ));
            }
        };

        // Match concrete element operations BEFORE `.isConnected` so Puppeteer's guarded
        // helpers (`if (!el.isConnected) return ...; el.scrollIntoView() / getBoundingClientRect()`)
        // perform the actual operation rather than returning a boolean.
        if func.contains("getBoundingClientRect") {
            return Ok(json!({
                "type": "success",
                "realm": realm,
                "result": {
                    "type": "object",
                    "value": [
                        ["x", { "type": "number", "value": el.bounds.x }],
                        ["y", { "type": "number", "value": el.bounds.y }],
                        ["width", { "type": "number", "value": el.bounds.width }],
                        ["height", { "type": "number", "value": el.bounds.height }],
                        ["top", { "type": "number", "value": el.bounds.y }],
                        ["left", { "type": "number", "value": el.bounds.x }],
                        ["right", { "type": "number", "value": el.bounds.right() }],
                        ["bottom", { "type": "number", "value": el.bounds.bottom() }]
                    ]
                }
            }));
        }
        if func.contains("scrollIntoView") {
            let _ = sess.driver.send(Command::InvokePattern {
                node_id,
                pattern: AutomationPattern::ScrollIntoView,
            });
            sess.pump();
            return Ok(json!({
                "type": "success",
                "realm": realm,
                "result": { "type": "undefined" }
            }));
        }
        if func.contains(".click(") {
            let _ = sess.driver.send(Command::DispatchInput {
                window_id: Some(el.window_id),
                node_id: Some(node_id),
                input: InputCommand::MouseClick {
                    position: el.click_point(),
                    button: MouseButton::Left,
                    count: 1,
                    modifiers: Modifiers::NONE,
                },
            });
            sess.pump();
            return Ok(json!({
                "type": "success",
                "realm": realm,
                "result": { "type": "undefined" }
            }));
        }
        if func.contains(".focus(") {
            let _ = sess.driver.send(Command::Focus { node_id });
            sess.pump();
            return Ok(json!({
                "type": "success",
                "realm": realm,
                "result": { "type": "undefined" }
            }));
        }
        if has_value_assignment(func) {
            let val_arg = if target_this.and_then(|v| v.get("sharedId")).is_some() {
                args.first()
            } else {
                args.get(1)
            };
            let new_val = val_arg
                .and_then(|v| v.get("value").and_then(Value::as_str).or_else(|| v.as_str()))
                .map(ToOwned::to_owned)
                .or_else(|| extract_literal_value_assignment(func));
            if let Some(new_val) = new_val {
                let _ = sess.driver.send(Command::InvokePattern {
                    node_id,
                    pattern: AutomationPattern::SetValue {
                        value: new_val.clone(),
                    },
                });
                sess.pump();
                return Ok(json!({
                    "type": "success",
                    "realm": realm,
                    "result": { "type": "string", "value": new_val }
                }));
            }
        }
        if func.contains("getAttribute") {
            let attr_arg = if target_this.and_then(|v| v.get("sharedId")).is_some() {
                args.first()
            } else {
                args.get(1)
            };
            let attr_name = attr_arg
                .and_then(|v| v.get("value").and_then(Value::as_str).or_else(|| v.as_str()))
                .or_else(|| {
                    let start = func.find("getAttribute(")? + "getAttribute(".len();
                    let end = func[start..].find(')')?;
                    let inner = func[start..start + end].trim();
                    if inner.len() >= 2
                        && ((inner.starts_with('"') && inner.ends_with('"'))
                            || (inner.starts_with('\'') && inner.ends_with('\'')))
                    {
                        Some(&inner[1..inner.len() - 1])
                    } else {
                        None
                    }
                });
            if let Some(attr) = attr_name {
                let out: Option<String> = match attr {
                    "id" | "data-testid" => el.automation_id.or(el.name),
                    "role" => Some(
                        ferroui_role_to_aria(
                            el.role.as_deref().unwrap_or(&el.type_name),
                            &el.type_name,
                        )
                        .to_owned(),
                    ),
                    "aria-label" => el.automation_name.or(el.text),
                    "class" => Some(el.classes.join(" ")),
                    "data-ferroui-type" => Some(el.type_name),
                    "disabled" => (!el.enabled).then(|| "true".to_owned()),
                    "aria-disabled" => Some((!el.enabled).to_string()),
                    "value" => el.value.or(el.text),
                    other => sess
                        .driver
                        .send(Command::GetProperty {
                            node_id,
                            name: other.to_owned(),
                        })
                        .ok()
                        .and_then(|v| {
                            v.get("value").and_then(Value::as_str).map(ToOwned::to_owned)
                        }),
                };
                let remote = match out {
                    Some(s) => json!({ "type": "string", "value": s }),
                    None => json!({ "type": "null" }),
                };
                return Ok(json!({
                    "type": "success",
                    "realm": realm,
                    "result": remote
                }));
            }
        }
        if func.contains(".textContent") || func.contains(".innerText") {
            let txt = el
                .text
                .or(el.automation_name)
                .or(el.value)
                .unwrap_or_default();
            return Ok(json!({
                "type": "success",
                "realm": realm,
                "result": { "type": "string", "value": txt }
            }));
        }
        if func.contains(".tagName") {
            return Ok(json!({
                "type": "success",
                "realm": realm,
                "result": { "type": "string", "value": el.type_name.to_ascii_uppercase() }
            }));
        }
        if func.contains(".className") {
            return Ok(json!({
                "type": "success",
                "realm": realm,
                "result": { "type": "string", "value": el.classes.join(" ") }
            }));
        }
        if func.contains(".id") && !func.contains("sharedId") {
            return Ok(json!({
                "type": "success",
                "realm": realm,
                "result": {
                    "type": "string",
                    "value": el.automation_id.or(el.name).unwrap_or_default()
                }
            }));
        }
        if func.contains(".value") {
            let val = el
                .value
                .or(el.text)
                .or(el.range_value.map(|v| format!("{v}")))
                .unwrap_or_default();
            return Ok(json!({
                "type": "success",
                "realm": realm,
                "result": { "type": "string", "value": val }
            }));
        }
        if func.contains(".checked") {
            return Ok(json!({
                "type": "success",
                "realm": realm,
                "result": { "type": "boolean", "value": el.checked.unwrap_or(false) }
            }));
        }
        if has_negated_disabled(func) {
            return Ok(json!({
                "type": "success",
                "realm": realm,
                "result": { "type": "boolean", "value": el.enabled }
            }));
        }
        if func.contains(".disabled") {
            return Ok(json!({
                "type": "success",
                "realm": realm,
                "result": { "type": "boolean", "value": !el.enabled }
            }));
        }
        if func.contains(".isConnected") {
            return Ok(json!({
                "type": "success",
                "realm": realm,
                "result": { "type": "boolean", "value": true }
            }));
        }
    }
    Ok(eval_ferroui_bidi_expression(
        sess,
        win,
        realm,
        unwrap_simple_bidi_fn(func),
    ))
}
