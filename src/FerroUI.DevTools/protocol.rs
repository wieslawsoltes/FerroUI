use crate::input::{Input, PreparedInput};
use base64::Engine;
use ferroui_base::input::text_input::{TextInputContentType, TextInputOptions};
use ferroui_base::input::InputElement;
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::{FerroObject, FerroPropertyRegistry, Point, Rect, Ref, StyledElement, Visual};
use ferroui_controls::automation::peers::{AutomationPeer, ControlAutomationPeer};
use ferroui_controls::automation::provider::{
    IExpandCollapseProvider, IRangeValueProvider, ISelectionItemProvider, ITextProvider,
    IToggleProvider, IValueProvider, ToggleState,
};
use ferroui_controls::automation::{
    accessibility_node_for_peer, AutomationProperties, ExpandCollapseState,
};
use ferroui_controls::presenters::TextPresenter;
use ferroui_controls::{Control, ProgressBar, ProgressRing, TextBox, TopLevel, Window};
use ferroui_inspect::target::{aria_role_for_peer, Node, Target};
use ferroui_inspect::{with_document_bridge, NodeId, RuntimeEvents, TreeKind};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_SEARCHES: usize = 16;
const MAX_HISTORY: usize = 64;

static SCHEMA_DOMAINS: OnceLock<Value> = OnceLock::new();

fn epoch_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

fn is_password_content_type(ct: TextInputContentType) -> bool {
    matches!(
        ct,
        TextInputContentType::Password
            | TextInputContentType::NewPassword
            | TextInputContentType::Pin
    )
}

fn has_nonzero_password_char_property(element: &Ref<StyledElement>) -> bool {
    let Some(prop) =
        FerroPropertyRegistry::instance().find_registered(element.get_type(), "PasswordChar")
    else {
        return false;
    };
    let val = element.get_value_untyped(prop);
    if let Some(&ch) = val.downcast_ref::<char>() {
        return ch != '\0';
    }
    false
}

fn is_password_styled_self(element: &Ref<StyledElement>) -> bool {
    if element.get_type().name().contains("Password")
        || element
            .cast::<TextBox>()
            .is_some_and(|tb| tb.password_char() != '\0')
    {
        return true;
    }
    let is_presenter = element.cast::<TextPresenter>().is_some();
    if !is_presenter {
        if has_nonzero_password_char_property(element) {
            return true;
        }
        if is_password_content_type(TextInputOptions::get_effective_content_type(element))
            && (element.cast::<TextBox>().is_some()
                || element.is_set(TextInputOptions::content_type_property())
                || element.is_set(TextInputOptions::input_scope_names_property()))
        {
            return true;
        }
        if let Some(control) = element.cast::<Control>() {
            let peer = ControlAutomationPeer::create_peer_for_element(&control);
            if accessibility_node_for_peer(&peer).is_password() {
                return true;
            }
        }
    }
    false
}

fn is_password_control(control: &Ref<Control>) -> bool {
    let styled = control.clone().upcast::<StyledElement>();
    if is_password_styled_self(&styled) {
        return true;
    }
    if control
        .cast::<TextPresenter>()
        .is_some_and(|tp| tp.password_char() != '\0')
    {
        return true;
    }
    if is_password_content_type(TextInputOptions::get_effective_content_type(&styled)) {
        return true;
    }
    let mut visited: HashSet<usize> = HashSet::new();
    let mut stack: Vec<Ref<StyledElement>> = Vec::new();
    visited.insert(std::ptr::from_ref::<StyledElement>(&*styled) as usize);
    let push_ancestors = |el: &Ref<StyledElement>,
                          visited: &mut HashSet<usize>,
                          stack: &mut Vec<Ref<StyledElement>>| {
        if let Some(tp) = el.templated_parent().and_then(|o| o.cast::<StyledElement>()) {
            let ptr = std::ptr::from_ref::<StyledElement>(&*tp) as usize;
            if visited.insert(ptr) {
                stack.push(tp);
            }
        }
        if let Some(vp) = el
            .cast::<Visual>()
            .and_then(|v| v.visual_parent())
            .and_then(|p| p.cast::<StyledElement>())
        {
            let ptr = std::ptr::from_ref::<StyledElement>(&*vp) as usize;
            if visited.insert(ptr) {
                stack.push(vp);
            }
        }
        if let Some(lp) = el.parent() {
            let ptr = std::ptr::from_ref::<StyledElement>(&*lp) as usize;
            if visited.insert(ptr) {
                stack.push(lp);
            }
        }
    };
    push_ancestors(&styled, &mut visited, &mut stack);
    let mut steps = 0usize;
    while let Some(cur) = stack.pop() {
        steps += 1;
        if steps > 4096 {
            break;
        }
        if is_password_styled_self(&cur)
            || cur
                .cast::<TextPresenter>()
                .is_some_and(|tp| tp.password_char() != '\0')
        {
            return true;
        }
        push_ancestors(&cur, &mut visited, &mut stack);
    }
    false
}

pub(crate) fn invoke_optional_page_action(action: &str, args: &Value) -> Result<()> {
    match ferroui_inspect::invoke_action(action, args) {
        Ok(_) => Ok(()),
        Err(e) if e == format!("Unknown action: {action}") => Ok(()),
        Err(e) => Err(Error::server(e)),
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum StudioCommandKind {
    GetDocument,
    GetHistory,
    DiffRuntime,
    ApplyDiff,
    Undo,
    Redo,
}

pub(crate) fn execute_studio_command(kind: StudioCommandKind, args: &Value) -> Result<Value> {
    let result = match kind {
        StudioCommandKind::GetDocument => with_document_bridge(|bridge| bridge.get_document(args)),
        StudioCommandKind::GetHistory => with_document_bridge(|bridge| bridge.get_history(args)),
        StudioCommandKind::DiffRuntime => with_document_bridge(|bridge| bridge.diff_runtime(args)),
        StudioCommandKind::ApplyDiff => with_document_bridge(|bridge| bridge.apply_diff(args)),
        StudioCommandKind::Undo => with_document_bridge(|bridge| bridge.undo(args)),
        StudioCommandKind::Redo => with_document_bridge(|bridge| bridge.redo(args)),
    };
    Ok(result?)
}

pub(crate) enum PreparedCommand {
    Done(Value),
    Input(PreparedInput),
    InvokePattern {
        element: Ref<StyledElement>,
        pattern: String,
        value: Option<String>,
        range_value: Option<f64>,
    },
    InvokeAction {
        name: String,
        args: Value,
    },
    SimulateInput {
        target: Ref<FerroObject>,
        args: Value,
    },
    CaptureFramebuffer(ferroui_inspect::PreparedFramebufferCapture),
    StudioTool {
        kind: StudioCommandKind,
        args: Value,
    },
    PageAction {
        action: &'static str,
        args: Value,
        reply: Value,
    },
}

fn has_non_null(p: &Value, key: &str) -> bool {
    p.get(key).is_some_and(|v| !v.is_null())
}

pub(crate) type Result<T> = std::result::Result<T, Error>;
#[derive(Debug)]
pub(crate) struct Error {
    pub code: i32,
    pub message: String,
}
impl Error {
    pub fn params(message: impl Into<String>) -> Self {
        Self {
            code: -32602,
            message: message.into(),
        }
    }
    pub fn server(message: impl Into<String>) -> Self {
        Self {
            code: -32000,
            message: message.into(),
        }
    }
    pub fn method(method: &str) -> Self {
        Self {
            code: -32601,
            message: format!("Unsupported method: {method}"),
        }
    }
}
impl From<String> for Error {
    fn from(value: String) -> Self {
        Self::server(value)
    }
}
pub(crate) fn string<'a>(p: &'a Value, key: &str) -> Result<&'a str> {
    p[key]
        .as_str()
        .ok_or_else(|| Error::params(format!("{key} must be a string")))
}
pub(crate) fn number(p: &Value, key: &str) -> Result<f64> {
    p[key]
        .as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| Error::params(format!("{key} must be a finite number")))
}
fn parse_object_node_id(object_id: &str) -> Option<NodeId> {
    object_id
        .strip_prefix("ferroui-node:")
        .and_then(|s| s.parse::<NodeId>().ok())
        .filter(|n| *n > 0)
}
fn node_id(p: &Value) -> Result<NodeId> {
    p["nodeId"]
        .as_u64()
        .or_else(|| p["backendNodeId"].as_u64())
        .or_else(|| p["objectId"].as_str().and_then(parse_object_node_id))
        .filter(|n| *n > 0)
        .ok_or_else(|| Error::params("nodeId is required"))
}
fn depth(p: &Value, default: i64) -> Result<i64> {
    let d = p
        .get("depth")
        .filter(|v| !v.is_null())
        .map(|d| {
            d.as_i64()
                .ok_or_else(|| Error::params("depth must be an integer"))
        })
        .transpose()?
        .unwrap_or(default);
    if d < -1 || d == 0 || d > 256 {
        Err(Error::params("depth must be -1 or 1..256"))
    } else {
        Ok(if d == -1 { 256 } else { d })
    }
}
fn describe_depth(p: &Value) -> Result<i64> {
    match p.get("depth").filter(|v| !v.is_null()) {
        Some(v) if v.as_i64() == Some(0) => Ok(0),
        _ => depth(p, 1),
    }
}
fn quad(r: Rect) -> Value {
    json!([
        r.x,
        r.y,
        r.x + r.width,
        r.y,
        r.x + r.width,
        r.y + r.height,
        r.x,
        r.y + r.height
    ])
}
fn rect(r: Rect) -> Value {
    json!({"x":r.x,"y":r.y,"width":r.width,"height":r.height})
}
fn style(properties: Vec<Value>) -> Value {
    json!({"cssProperties":properties,"shorthandEntries":[]})
}
fn dom_node(id: NodeId, nodes: &HashMap<NodeId, &Node>, depth: i64) -> Option<Value> {
    let n = nodes.get(&id)?;
    let mut value = json!({"nodeId":id,"backendNodeId":id,"nodeType":1,"nodeName":n.name,"localName":n.name,"nodeValue":"","childNodeCount":n.children.len(),"attributes":n.attributes});
    if let Some(parent) = n.parent {
        value["parentId"] = json!(parent);
    }
    if depth > 0 {
        let children: Vec<Value> = n
            .children
            .iter()
            .filter_map(|child_id| dom_node(*child_id, nodes, depth - 1))
            .collect();
        value["children"] = Value::Array(children);
    }
    Some(value)
}

/// A transport-independent CDP connection to a single top-level. All calls run on its UI thread.
/// `handle` returns the response followed by any events; call `poll` for asynchronous events.
pub struct CdpSession {
    pub(crate) inspector: Target,
    input: Input,
    pub(crate) enabled: HashSet<String>,
    target_id: String,
    current_url: String,
    history: Vec<(u64, String)>,
    history_index: usize,
    next_history_id: u64,
    inspect_subscriptions: Vec<Subscription>,
    picked: Rc<RefCell<Vec<(Point, bool)>>>,
    events: Vec<Value>,
    last_tree: Option<Vec<Node>>,
    searches: HashMap<String, Vec<NodeId>>,
    search_order: VecDeque<String>,
    next_search: u64,
    pub(crate) log_cursor: u64,
    pub(crate) event_cursor: u64,
}
impl CdpSession {
    pub fn new(root: &Ref<TopLevel>, target_id: impl Into<String>) -> Self {
        let target_id = target_id.into();
        let current_url = format!("ferroui://{target_id}");
        Self {
            inspector: Target::new(root),
            input: Input::default(),
            enabled: HashSet::new(),
            target_id,
            history: vec![(1, current_url.clone())],
            history_index: 0,
            next_history_id: 2,
            current_url,
            inspect_subscriptions: Vec::new(),
            picked: Rc::new(RefCell::new(Vec::new())),
            events: Vec::new(),
            last_tree: None,
            searches: HashMap::new(),
            search_order: VecDeque::new(),
            next_search: 1,
            log_cursor: 0,
            event_cursor: RuntimeEvents::latest_sequence(),
        }
    }
    /// Drains protocol events queued synchronously by `command` without running a full tree poll.
    pub(crate) fn take_events(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.events)
    }
    pub fn handle(&mut self, message: &str) -> Vec<Value> {
        let request: Value = match serde_json::from_str(message) {
            Ok(v) => v,
            Err(e) => {
                return vec![json!({"id":null,"error":{"code":-32700,"message":e.to_string()}})]
            }
        };
        let id = request["id"].clone();
        let empty = json!({});
        let result = if !request["id"].is_u64() {
            Err(Error {
                code: -32600,
                message: "Request requires a nonnegative integer id".into(),
            })
        } else {
            string(&request, "method").and_then(|method| {
                let params = match request.get("params") {
                    None | Some(Value::Null) => &empty,
                    Some(v) => v,
                };
                self.command(method, params)
            })
        };
        let response = response(id, result);
        if request["method"] == "DOM.requestChildNodes"
            || request["method"] == "DOM.pushNodesByBackendIdsToFrontend"
            || request["method"] == "DOM.pushNodeByPathToFrontend"
        {
            let mut messages = std::mem::take(&mut self.events);
            messages.push(response);
            messages
        } else {
            let mut messages = vec![response];
            messages.append(&mut self.events);
            messages
        }
    }
    pub(crate) fn command(&mut self, method: &str, p: &Value) -> Result<Value> {
        match self.prepare_command(method, p)? {
            PreparedCommand::Done(v) => Ok(v),
            PreparedCommand::Input(prepared) => Input::dispatch_prepared(prepared),
            PreparedCommand::InvokePattern {
                element,
                pattern,
                value,
                range_value,
            } => {
                Target::invoke_pattern_on_element(
                    &element,
                    &pattern,
                    value.as_deref(),
                    range_value,
                )?;
                Ok(json!({}))
            }
            PreparedCommand::InvokeAction { name, args } => {
                let result = ferroui_inspect::invoke_action(&name, &args)?;
                Ok(json!({"result": result}))
            }
            PreparedCommand::SimulateInput { target, args } => {
                Ok(Target::run_simulate_input(&target, &args)?)
            }
            PreparedCommand::CaptureFramebuffer(prepared) => {
                Ok(Target::run_capture_framebuffer(prepared)?)
            }
            PreparedCommand::StudioTool { kind, args } => execute_studio_command(kind, &args),
            PreparedCommand::PageAction {
                action,
                args,
                reply,
            } => {
                invoke_optional_page_action(action, &args)?;
                self.emit_page_navigation_events();
                Ok(reply)
            }
        }
    }

    pub(crate) fn emit_page_navigation_events(&mut self) {
        if self.enabled.contains("Page") {
            self.events.push(json!({
                "method": "Page.frameNavigated",
                "params": { "frame": self.frame_info() }
            }));
            self.events.push(json!({
                "method": "Page.loadEventFired",
                "params": { "timestamp": epoch_seconds() }
            }));
        }
    }

    pub(crate) fn prepare_command(&mut self, method: &str, p: &Value) -> Result<PreparedCommand> {
        if !p.is_object() {
            return Err(Error::params("params must be an object"));
        }
        self.inspector.root()?;
        if let Some(domain) = method.strip_suffix(".enable").filter(|d| {
            matches!(
                *d,
                "DOM"
                    | "CSS"
                    | "Page"
                    | "Runtime"
                    | "Log"
                    | "Accessibility"
                    | "Overlay"
                    | "Performance"
                    | "Emulation"
                    | "FerroUI"
            )
        }) {
            let newly_enabled = self.enabled.insert(domain.into());
            if domain == "Runtime" && newly_enabled {
                self.events.push(json!({"method":"Runtime.executionContextCreated","params":{"context":{"id":1,"origin":"ferroui://","name":"FerroUI (no JavaScript engine)","uniqueId":format!("ferroui-{}",self.target_id),"auxData":{"isDefault":true,"frameId":self.target_id}}}}));
            }
            if domain == "FerroUI" && newly_enabled {
                self.event_cursor = RuntimeEvents::latest_sequence();
            }
            return Ok(PreparedCommand::Done(json!({})));
        }
        if let Some(domain) = method.strip_suffix(".disable").filter(|d| {
            matches!(
                *d,
                "DOM"
                    | "CSS"
                    | "Page"
                    | "Runtime"
                    | "Log"
                    | "Accessibility"
                    | "Overlay"
                    | "Performance"
                    | "Emulation"
                    | "FerroUI"
            )
        }) {
            self.enabled.remove(domain);
            if domain == "Overlay" {
                self.stop_inspecting();
                self.inspector.hide_highlight();
            }
            return Ok(PreparedCommand::Done(json!({})));
        }
        match method {
            "Page.navigateToHistoryEntry" => {
                let entry_id = p["entryId"]
                    .as_u64()
                    .ok_or_else(|| Error::params("entryId must be an integer"))?;
                let idx = self
                    .history
                    .iter()
                    .position(|(id, _)| *id == entry_id)
                    .ok_or_else(|| Error::params("Unknown navigation history entryId"))?;
                self.history_index = idx;
                self.current_url = self.history[idx].1.clone();
                return Ok(PreparedCommand::PageAction {
                    action: "ferroui.navigate",
                    args: json!({"url": self.current_url}),
                    reply: json!({}),
                });
            }
            "Page.navigate" => {
                let url = string(p, "url")?;
                if !url.starts_with("ferroui://") {
                    return Err(Error::params(
                        "Page.navigate only supports ferroui:// application URLs",
                    ));
                }
                self.current_url = url.to_owned();
                if self.history_index + 1 < self.history.len() {
                    self.history.truncate(self.history_index + 1);
                }
                if self.history.last().map(|(_, u)| u.as_str()) != Some(url) {
                    let entry_id = self.next_history_id;
                    self.next_history_id += 1;
                    self.history.push((entry_id, url.to_owned()));
                    if self.history.len() > MAX_HISTORY {
                        self.history.remove(0);
                    }
                    self.history_index = self.history.len() - 1;
                }
                return Ok(PreparedCommand::PageAction {
                    action: "ferroui.navigate",
                    args: json!({"url": url}),
                    reply: json!({"frameId": self.target_id, "loaderId": self.target_id}),
                });
            }
            "Page.reload" => {
                return Ok(PreparedCommand::PageAction {
                    action: "ferroui.reload",
                    args: json!({"url": self.current_url}),
                    reply: json!({}),
                });
            }
            "FerroUI.invokePattern" => {
                let id = node_id(p)?;
                let pattern = string(p, "pattern")?.to_owned();
                let value = match p.get("value") {
                    None | Some(Value::Null) | Some(Value::Number(_)) => None,
                    Some(Value::String(s)) => Some(s.clone()),
                    Some(_) => return Err(Error::params("value must be a string or number")),
                };
                let range_value = match p.get("rangeValue") {
                    None | Some(Value::Null) => match p.get("value") {
                        Some(Value::Number(n)) => {
                            let f = n.as_f64().filter(|x| x.is_finite()).ok_or_else(|| {
                                Error::params("value must be a finite number")
                            })?;
                            Some(f)
                        }
                        _ => None,
                    },
                    Some(v) => Some(
                        v.as_f64()
                            .filter(|x| x.is_finite())
                            .ok_or_else(|| Error::params("rangeValue must be a finite number"))?,
                    ),
                };
                let element = self.inspector.element(id)?;
                return Ok(PreparedCommand::InvokePattern {
                    element,
                    pattern,
                    value,
                    range_value,
                });
            }
            "FerroUI.invokeAction" => {
                let name = string(p, "name")?.to_owned();
                let args = p.get("args").cloned().unwrap_or(Value::Null);
                return Ok(PreparedCommand::InvokeAction { name, args });
            }
            "FerroUI.simulateInput" => {
                let _ = string(p, "action")?;
                let normalized = normalize_snake_args(p);
                let target_id = match normalized.get("node_id") {
                    None | Some(Value::Null) => None,
                    Some(v) => Some(
                        v.as_u64()
                            .filter(|n| *n > 0)
                            .ok_or_else(|| Error::params("nodeId must be a positive integer"))?,
                    ),
                };
                let target = self.inspector.prepare_simulate_input(target_id)?;
                return Ok(PreparedCommand::SimulateInput {
                    target,
                    args: normalized,
                });
            }
            "FerroUI.captureFramebuffer" => {
                let normalized = normalize_snake_args(p);
                let prepared = self.inspector.prepare_capture_framebuffer(&normalized)?;
                return Ok(PreparedCommand::CaptureFramebuffer(prepared));
            }
            "FerroUI.getStudioDocument" => {
                return Ok(PreparedCommand::StudioTool {
                    kind: StudioCommandKind::GetDocument,
                    args: normalize_snake_args(p),
                });
            }
            "FerroUI.getStudioHistory" => {
                return Ok(PreparedCommand::StudioTool {
                    kind: StudioCommandKind::GetHistory,
                    args: normalize_snake_args(p),
                });
            }
            "FerroUI.diffRuntimeToDocument" => {
                return Ok(PreparedCommand::StudioTool {
                    kind: StudioCommandKind::DiffRuntime,
                    args: normalize_snake_args(p),
                });
            }
            "FerroUI.applyDocumentDiff" => {
                return Ok(PreparedCommand::StudioTool {
                    kind: StudioCommandKind::ApplyDiff,
                    args: normalize_snake_args(p),
                });
            }
            "FerroUI.undoDocument" => {
                return Ok(PreparedCommand::StudioTool {
                    kind: StudioCommandKind::Undo,
                    args: normalize_snake_args(p),
                });
            }
            "FerroUI.redoDocument" => {
                return Ok(PreparedCommand::StudioTool {
                    kind: StudioCommandKind::Redo,
                    args: normalize_snake_args(p),
                });
            }
            method if method.starts_with("Input.") => {
                let root = self.inspector.root()?;
                return Ok(PreparedCommand::Input(self.input.prepare(&root, method, p)?));
            }
            _ => {}
        }
        self.immediate_command(method, p).map(PreparedCommand::Done)
    }

    fn immediate_command(&mut self, method: &str, p: &Value) -> Result<Value> {
        match method {
            "DOM.getDocument" => {
                self.enabled.insert("DOM".into());
                let depth = depth(p, 1)?;
                let tree = match p.get("tree") {
                    None | Some(Value::Null) => self.inspector.tree_kind,
                    Some(v) => match v.as_str() {
                        Some("visual") => TreeKind::Visual,
                        Some("logical") => TreeKind::Logical,
                        Some("combined") => TreeKind::Combined,
                        _ => {
                            return Err(Error::params(
                                "tree must be visual, logical, or combined",
                            ))
                        }
                    },
                };
                self.inspector.tree_kind = tree;
                let nodes = self.inspector.snapshot()?;
                self.last_tree = Some(nodes.clone());
                let map = nodes.iter().map(|n| (n.id, n)).collect();
                let mut root_obj = json!({
                    "nodeId": 1,
                    "backendNodeId": 1,
                    "nodeType": 9,
                    "nodeName": "#document",
                    "localName": "",
                    "nodeValue": "",
                    "documentURL": self.url(),
                    "baseURL": self.url(),
                    "xmlVersion": "1.0",
                    "childNodeCount": usize::from(!nodes.is_empty()),
                });
                if depth > 0 {
                    let children: Vec<_> = nodes
                        .first()
                        .and_then(|n| dom_node(n.id, &map, depth - 1))
                        .into_iter()
                        .collect();
                    root_obj["children"] = Value::Array(children);
                }
                Ok(json!({"root": root_obj}))
            }
            "DOM.getFlattenedDocument" => {
                self.enabled.insert("DOM".into());
                let max_depth = depth(p, 1)?;
                let nodes = self.inspector.snapshot()?;
                self.last_tree = Some(nodes.clone());
                let map: HashMap<_, _> = nodes.iter().map(|n| (n.id, n)).collect();
                let mut flat = vec![json!({
                    "nodeId": 1,
                    "backendNodeId": 1,
                    "nodeType": 9,
                    "nodeName": "#document",
                    "localName": "",
                    "nodeValue": "",
                    "documentURL": self.url(),
                    "baseURL": self.url(),
                    "xmlVersion": "1.0",
                    "childNodeCount": usize::from(!nodes.is_empty()),
                })];
                if max_depth > 0 {
                    if let Some(root) = nodes.first() {
                        collect_flattened(root.id, &map, max_depth - 1, &mut flat);
                    }
                }
                Ok(json!({"nodes": flat}))
            }
            "DOM.describeNode" | "DOM.requestChildNodes" => {
                let id = node_id(p)?;
                let depth = if method == "DOM.describeNode" {
                    describe_depth(p)?
                } else {
                    depth(p, 1)?
                };
                let nodes = self.inspector.snapshot()?;
                let map: HashMap<_, _> = nodes.iter().map(|n| (n.id, n)).collect();
                if id == 1 {
                    if method == "DOM.describeNode" {
                        let mut root_obj = json!({
                            "nodeId": 1,
                            "backendNodeId": 1,
                            "nodeType": 9,
                            "nodeName": "#document",
                            "localName": "",
                            "nodeValue": "",
                            "documentURL": self.url(),
                            "baseURL": self.url(),
                            "xmlVersion": "1.0",
                            "childNodeCount": usize::from(!nodes.is_empty()),
                        });
                        if depth > 0 {
                            let children: Vec<_> = nodes
                                .first()
                                .and_then(|n| dom_node(n.id, &map, depth - 1))
                                .into_iter()
                                .collect();
                            root_obj["children"] = Value::Array(children);
                        }
                        return Ok(json!({"node": root_obj}));
                    }
                    let children: Vec<_> = nodes
                        .first()
                        .and_then(|n| dom_node(n.id, &map, (depth - 1).max(0)))
                        .into_iter()
                        .collect();
                    self.events.push(
                        json!({"method":"DOM.setChildNodes","params":{"parentId":1,"nodes":children}}),
                    );
                } else {
                    let node = map
                        .get(&id)
                        .copied()
                        .ok_or_else(|| Error::server("Unknown node"))?;
                    if method == "DOM.describeNode" {
                        let described = dom_node(id, &map, depth)
                            .ok_or_else(|| Error::server("Unknown node"))?;
                        return Ok(json!({"node": described}));
                    }
                    let child_depth = (depth - 1).max(0);
                    let children: Vec<_> = node
                        .children
                        .iter()
                        .filter_map(|cid| dom_node(*cid, &map, child_depth))
                        .collect();
                    self.events.push(
                        json!({"method":"DOM.setChildNodes","params":{"parentId":id,"nodes":children}}),
                    );
                }
                Ok(json!({}))
            }
            "DOM.pushNodeByPathToFrontend" => {
                let path = string(p, "path")?;
                let parts: Vec<_> = path.split(',').collect();
                if parts.is_empty() || parts.len() % 2 != 0 || parts.len() > 512 {
                    return Err(Error::params("Invalid node path"));
                }
                let nodes = self.inspector.snapshot()?;
                let map: HashMap<_, _> = nodes.iter().map(|n| (n.id, n)).collect();
                let mut children: Vec<_> = nodes.first().map(|n| n.id).into_iter().collect();
                let mut id = 0;
                for pair in parts.as_chunks::<2>().0.iter() {
                    let index: usize = pair[0]
                        .parse()
                        .map_err(|_| Error::params("Invalid node path index"))?;
                    let Some(node) = children.get(index).and_then(|id| map.get(id)) else {
                        return Ok(json!({"nodeId":0}));
                    };
                    if node.name != pair[1] {
                        return Ok(json!({"nodeId":0}));
                    }
                    id = node.id;
                    children = node.children.clone();
                }
                self.command(
                    "DOM.pushNodesByBackendIdsToFrontend",
                    &json!({"backendNodeIds":[id]}),
                )?;
                Ok(json!({"nodeId":id}))
            }
            "DOM.pushNodesByBackendIdsToFrontend" => {
                let requested = p["backendNodeIds"]
                    .as_array()
                    .ok_or_else(|| Error::params("backendNodeIds must be an array"))?;
                let ids: Vec<u64> = requested
                    .iter()
                    .map(|id| {
                        id.as_u64()
                            .ok_or_else(|| Error::params("Invalid backendNodeId"))
                    })
                    .collect::<Result<_>>()?;
                let nodes = self.inspector.snapshot()?;
                let map: HashMap<_, _> = nodes.iter().map(|n| (n.id, n)).collect();
                let result: Vec<_> = ids
                    .iter()
                    .map(|id| if *id == 1 || map.contains_key(id) { *id } else { 0 })
                    .collect();
                let mut parents = HashSet::new();
                for id in &result {
                    let mut current = map.get(id).and_then(|n| n.parent);
                    while let Some(parent) = current {
                        parents.insert(parent);
                        current = map.get(&parent).and_then(|n| n.parent);
                    }
                }
                if result.iter().any(|id| *id > 1) {
                    let roots: Vec<_> = nodes
                        .first()
                        .and_then(|n| dom_node(n.id, &map, 0))
                        .into_iter()
                        .collect();
                    self.events.push(
                        json!({"method":"DOM.setChildNodes","params":{"parentId":1,"nodes":roots}}),
                    );
                    for n in nodes.iter().filter(|n| parents.contains(&n.id)) {
                        let children: Vec<_> = n
                            .children
                            .iter()
                            .filter_map(|id| dom_node(*id, &map, 0))
                            .collect();
                        self.events.push(json!({"method":"DOM.setChildNodes","params":{"parentId":n.id,"nodes":children}}));
                    }
                }
                Ok(json!({"nodeIds":result}))
            }
            "DOM.getAttributes" => {
                let id = node_id(p)?;
                let nodes = self.inspector.snapshot()?;
                Ok(json!({"attributes":nodes.iter().find(|n|n.id == id).ok_or_else(||Error::server("Unknown node"))?.attributes}))
            }
            "DOM.getOuterHTML" => {
                let id = if has_non_null(p, "nodeId")
                    || has_non_null(p, "backendNodeId")
                    || has_non_null(p, "objectId")
                {
                    Some(node_id(p)?)
                } else {
                    None
                };
                Ok(json!({"outerHTML": self.inspector.outer_html(id)?}))
            }
            "DOM.resolveNode" => {
                let id = node_id(p)?;
                let class_name = if id == 1 {
                    "#document".to_owned()
                } else {
                    self.inspector.element(id)?.get_type().name().to_owned()
                };
                Ok(json!({
                    "object": {
                        "type": "object",
                        "subtype": "node",
                        "className": class_name,
                        "description": class_name,
                        "objectId": format!("ferroui-node:{id}")
                    }
                }))
            }
            "DOM.requestNode" => {
                let object_id = string(p, "objectId")?;
                let id = parse_object_node_id(object_id)
                    .ok_or_else(|| Error::params("Invalid FerroUI node objectId"))?;
                if id > 1 {
                    self.inspector.element(id)?;
                }
                Ok(json!({"nodeId": id}))
            }
            "DOM.scrollIntoViewIfNeeded" => {
                self.inspector.scroll_into_view(node_id(p)?)?;
                Ok(json!({}))
            }
            "DOM.performSearch" => {
                let query = string(p, "query")?;
                if query.trim().is_empty() {
                    return Err(Error::params("query must not be empty"));
                }
                let matches = self.perform_search(query)?;
                let count = matches.len();
                while self.searches.len() >= MAX_SEARCHES {
                    if let Some(oldest) = self.search_order.pop_front() {
                        self.searches.remove(&oldest);
                    } else {
                        break;
                    }
                }
                let search_id = format!("search-{}", self.next_search);
                self.next_search += 1;
                self.searches.insert(search_id.clone(), matches);
                self.search_order.push_back(search_id.clone());
                Ok(json!({"searchId": search_id, "resultCount": count}))
            }
            "DOM.getSearchResults" => {
                let search_id = string(p, "searchId")?;
                let from = p["fromIndex"]
                    .as_u64()
                    .and_then(|v| usize::try_from(v).ok())
                    .ok_or_else(|| Error::params("fromIndex must be an integer"))?;
                let to = p["toIndex"]
                    .as_u64()
                    .and_then(|v| usize::try_from(v).ok())
                    .ok_or_else(|| Error::params("toIndex must be an integer"))?;
                let results = self
                    .searches
                    .get(search_id)
                    .ok_or_else(|| Error::server("Unknown searchId"))?;
                if from > to || to > results.len() {
                    return Err(Error::params("Search result index out of range"));
                }
                Ok(json!({"nodeIds": &results[from..to]}))
            }
            "DOM.discardSearchResults" => {
                let search_id = string(p, "searchId")?;
                self.searches.remove(search_id);
                self.search_order.retain(|id| id != search_id);
                Ok(json!({}))
            }
            "DOM.querySelector" | "DOM.querySelectorAll" => {
                let scope = node_id(p)?;
                let selector = string(p, "selector")?;
                let ids = self
                    .inspector
                    .query(if scope == 1 { None } else { Some(scope) }, selector)?;
                Ok(if method.ends_with("All") {
                    json!({"nodeIds":ids})
                } else {
                    json!({"nodeId":ids.first().copied().unwrap_or(0)})
                })
            }
            "DOM.setAttributeValue" => {
                let id = node_id(p)?;
                let name = string(p, "name")?;
                let value = string(p, "value")?;
                self.inspector.set_attribute(id, name, value)?;
                RuntimeEvents::emit(
                    "property_changed",
                    "ferroui://tree/combined",
                    json!({ "nodeId": id, "property": name, "cleared": false }),
                );
                Ok(json!({}))
            }
            "DOM.getBoxModel" => {
                let b = self.inspector.box_model(node_id(p)?)?;
                Ok(
                    json!({"model":{"content":quad(b.content),"padding":quad(b.padding),"border":quad(b.border),"margin":quad(b.margin),"width":b.border.width.round() as i64,"height":b.border.height.round() as i64}}),
                )
            }
            "DOM.getContentQuads" => {
                Ok(json!({"quads":[quad(self.inspector.box_model(node_id(p)?)?.content)]}))
            }
            "DOM.getNodeForLocation" => {
                let id = self
                    .inspector
                    .node_for_location(Point::new(number(p, "x")?, number(p, "y")?))?;
                Ok(json!({"nodeId":id,"backendNodeId":id,"frameId":self.target_id}))
            }
            "DOM.focus" => {
                self.inspector
                    .element(node_id(p)?)?
                    .cast::<InputElement>()
                    .ok_or_else(|| Error::server("Node cannot receive input"))?
                    .focus();
                Ok(json!({}))
            }
            "CSS.getComputedStyleForNode" => Ok(
                json!({"computedStyle":self.inspector.properties(node_id(p)?)?.iter().map(|p|json!({"name":p.name,"value":p.value})).collect::<Vec<_>>()}),
            ),
            "CSS.getInlineStylesForNode" => {
                let id = node_id(p)?;
                Ok(
                    json!({"inlineStyle":style(self.inspector.properties(id)?.into_iter().filter(|p|p.local).map(|p|json!({"name":p.name,"value":p.value})).collect())}),
                )
            }
            "CSS.getMatchedStylesForNode" => {
                let id = node_id(p)?;
                let rules: Vec<_> = self
                    .inspector
                    .matched_styles(id)?
                    .into_iter()
                    .map(|s| {
                        let cdp_origin = match s.origin.as_str() {
                            "theme" | "template" | "user-agent" => "user-agent",
                            "local" => "inspector",
                            _ => "regular",
                        };
                        let mut rule = json!({
                            "selectorList": {
                                "selectors": [{ "text": s.selector }],
                                "text": s.selector
                            },
                            "origin": cdp_origin,
                            "ferrouiOrigin": s.origin,
                            "style": style(
                                s.properties
                                    .into_iter()
                                    .map(|(name, value)| json!({"name": name, "value": value}))
                                    .collect()
                            )
                        });
                        if let Some(src) = s.source {
                            rule["source"] = src;
                        }
                        json!({
                            "rule": rule,
                            "matchingSelectors": [0]
                        })
                    })
                    .collect();
                let inherited: Vec<Value> = self
                    .inspector
                    .style_origins(id, None, false, true)
                    .ok()
                    .and_then(|v| v.get("inherited").and_then(Value::as_array).cloned())
                    .unwrap_or_default()
                    .into_iter()
                    .map(|anc| {
                        let props: Vec<Value> = anc["properties"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|prop| {
                                let value = match &prop["value"] {
                                    Value::String(s) => s.clone(),
                                    other => other.to_string(),
                                };
                                json!({ "name": prop["property"], "value": value })
                            })
                            .collect();
                        json!({
                            "inlineStyle": style(props),
                            "matchedCSSRules": []
                        })
                    })
                    .collect();
                Ok(json!({
                    "matchedCSSRules": rules,
                    "inherited": inherited,
                    "pseudoElements": [],
                    "inlineStyle": style(
                        self.inspector
                            .properties(id)?
                            .into_iter()
                            .filter(|p| p.local)
                            .map(|p| json!({"name": p.name, "value": p.value}))
                            .collect()
                    )
                }))
            }
            "Overlay.highlightNode" => {
                self.inspector.highlight(node_id(p)?)?;
                Ok(json!({}))
            }
            "Overlay.hideHighlight" => {
                self.inspector.hide_highlight();
                Ok(json!({}))
            }
            "Overlay.setInspectMode" => {
                self.inspect_mode(string(p, "mode")?)?;
                Ok(json!({}))
            }
            "Page.captureScreenshot" => {
                let format = match p.get("format").filter(|v| !v.is_null()) {
                    None => "png",
                    Some(v) => match v.as_str() {
                        Some("png") => "png",
                        Some("jpeg") => "jpeg",
                        _ => {
                            return Err(Error::params(
                                "format must be 'png' or 'jpeg'",
                            ))
                        }
                    },
                };
                let quality = match p.get("quality").filter(|v| !v.is_null()) {
                    None => None,
                    Some(v) => {
                        let q = v
                            .as_i64()
                            .filter(|n| (0..=100).contains(n))
                            .ok_or_else(|| {
                                Error::params("quality must be an integer in 0..=100")
                            })?;
                        Some(q as i32)
                    }
                };
                let optimize_for_speed = match p.get("optimizeForSpeed") {
                    None | Some(Value::Null) => false,
                    Some(v) => v
                        .as_bool()
                        .ok_or_else(|| Error::params("optimizeForSpeed must be a boolean"))?,
                };
                let (clip, scale) = if let Some(clip_val) = p.get("clip").filter(|v| !v.is_null()) {
                    if !clip_val.is_object() {
                        return Err(Error::params("clip must be an object"));
                    }
                    let x = number(clip_val, "x")?;
                    let y = number(clip_val, "y")?;
                    let w = number(clip_val, "width")?;
                    let h = number(clip_val, "height")?;
                    let s = clip_val
                        .get("scale")
                        .filter(|v| !v.is_null())
                        .map(|v| {
                            v.as_f64()
                                .filter(|n| n.is_finite() && *n > 0.0)
                                .ok_or_else(|| Error::params("clip.scale must be a positive number"))
                        })
                        .transpose()?
                        .unwrap_or(1.0);
                    (Some(Rect::new(x, y, w, h)), s)
                } else {
                    (None, 1.0)
                };
                let bytes = self.inspector.screenshot_encoded(
                    clip,
                    scale,
                    format,
                    quality,
                    optimize_for_speed,
                )?;
                Ok(json!({"data":base64::engine::general_purpose::STANDARD.encode(bytes)}))
            }
            "Page.bringToFront" => {
                self.inspector.bring_to_front()?;
                Ok(json!({}))
            }
            "Page.close" => {
                self.inspector.close()?;
                Ok(json!({}))
            }
            "Page.getNavigationHistory" => {
                let root = self.inspector.root()?;
                let title = root
                    .cast::<Window>()
                    .and_then(|w| w.title())
                    .unwrap_or_else(|| root.get_type().name().to_owned());
                let entries: Vec<Value> = self
                    .history
                    .iter()
                    .map(|(entry_id, url)| {
                        json!({
                            "id": entry_id,
                            "url": url,
                            "userTypedURL": url,
                            "title": title,
                            "transitionType": "typed"
                        })
                    })
                    .collect();
                Ok(json!({
                    "currentIndex": self.history_index,
                    "entries": entries
                }))
            }
            "Page.getLayoutMetrics" => {
                let root = self.inspector.root()?;
                let bounds = self.inspector.bounds()?;
                let raw_scale = root.render_scaling();
                let dpr = if raw_scale.is_finite() && raw_scale > 0.0 {
                    raw_scale
                } else {
                    1.0
                };
                let css_layout = json!({
                    "pageX": 0,
                    "pageY": 0,
                    "clientWidth": bounds.width,
                    "clientHeight": bounds.height
                });
                let css_visual = json!({
                    "offsetX": 0,
                    "offsetY": 0,
                    "pageX": 0,
                    "pageY": 0,
                    "clientWidth": bounds.width,
                    "clientHeight": bounds.height,
                    "scale": 1,
                    "zoom": 1
                });
                let phys_bounds = Rect::new(
                    bounds.x * dpr,
                    bounds.y * dpr,
                    bounds.width * dpr,
                    bounds.height * dpr,
                );
                let layout = json!({
                    "pageX": 0,
                    "pageY": 0,
                    "clientWidth": phys_bounds.width,
                    "clientHeight": phys_bounds.height
                });
                let visual = json!({
                    "offsetX": 0,
                    "offsetY": 0,
                    "pageX": 0,
                    "pageY": 0,
                    "clientWidth": bounds.width,
                    "clientHeight": bounds.height,
                    "scale": 1,
                    "zoom": dpr
                });
                Ok(json!({
                    "layoutViewport": layout,
                    "visualViewport": visual,
                    "contentSize": rect(phys_bounds),
                    "cssLayoutViewport": css_layout,
                    "cssVisualViewport": css_visual,
                    "cssContentSize": rect(bounds)
                }))
            }
            "Page.getFrameTree" | "Page.getResourceTree" => Ok(
                json!({"frameTree":{"resources":[],"frame":self.frame_info()}}),
            ),
            "Emulation.setDeviceMetricsOverride" => {
                let width = number(p, "width")?;
                let height = number(p, "height")?;
                self.inspector.set_viewport_size(width, height)?;
                Ok(json!({}))
            }
            "Emulation.clearDeviceMetricsOverride" => {
                self.inspector.clear_viewport_override()?;
                Ok(json!({}))
            }
            "Emulation.setEmulatedMedia" => {
                if let Some(media) = p.get("media").filter(|v| !v.is_null()) {
                    if !media.is_string() {
                        return Err(Error::params("media must be a string"));
                    }
                }
                match p.get("features") {
                    None => {
                        if !has_non_null(p, "media") {
                            self.inspector.set_color_scheme(None)?;
                        }
                    }
                    Some(Value::Null) => {
                        self.inspector.set_color_scheme(None)?;
                    }
                    Some(Value::Array(features)) => {
                        let mut color_scheme: Option<Option<&str>> = None;
                        for feature in features {
                            if !feature.is_object() {
                                return Err(Error::params("Each media feature must be an object"));
                            }
                            if feature["name"].as_str() == Some("prefers-color-scheme") {
                                let val = match feature.get("value") {
                                    None | Some(Value::Null) => None,
                                    Some(v) => Some(v.as_str().ok_or_else(|| {
                                        Error::params("feature value must be a string")
                                    })?),
                                };
                                color_scheme = Some(val);
                            }
                        }
                        self.inspector.set_color_scheme(color_scheme.flatten())?;
                    }
                    Some(_) => return Err(Error::params("features must be an array")),
                }
                Ok(json!({}))
            }
            "Accessibility.getFullAXTree" | "Accessibility.queryAXTree" => {
                self.accessibility(p, method.ends_with("queryAXTree"))
            }
            "Accessibility.getRootAXNode" => {
                let full = self.accessibility(&json!({"depth": 1}), false)?;
                let node = full["nodes"]
                    .as_array()
                    .and_then(|arr| arr.first())
                    .cloned()
                    .ok_or_else(|| Error::server("No root accessibility node"))?;
                Ok(json!({"node": node}))
            }
            "Accessibility.getPartialAXTree" => {
                let id = node_id(p)?;
                self.accessibility(&json!({"nodeId": id, "depth": 1}), true)
            }
            "FerroUI.getSnapshot" => {
                let tree_override = match p.get("tree") {
                    None | Some(Value::Null) => None,
                    Some(v) => match v.as_str() {
                        Some("visual") => Some(TreeKind::Visual),
                        Some("logical") => Some(TreeKind::Logical),
                        Some("combined") => Some(TreeKind::Combined),
                        _ => {
                            return Err(Error::params(
                                "tree must be visual, logical, or combined",
                            ))
                        }
                    },
                };
                let include_source = p["includeSource"]
                    .as_bool()
                    .or_else(|| p["include_source"].as_bool())
                    .unwrap_or(false);
                let snap = self
                    .inspector
                    .semantic_snapshot_with_options(tree_override, include_source)?;
                serde_json::to_value(snap).map_err(|e| Error::server(e.to_string()))
            }
            "FerroUI.getComputedBounds" => {
                let id = node_id(p)?;
                Ok(self.inspector.computed_bounds(id)?)
            }
            "FerroUI.getStyleOrigins" => {
                let id = node_id(p)?;
                let filter: Option<Vec<String>> = match p.get("properties") {
                    None | Some(Value::Null) => None,
                    Some(Value::Array(arr)) => {
                        let mut out = Vec::with_capacity(arr.len());
                        for item in arr {
                            out.push(
                                item.as_str()
                                    .ok_or_else(|| Error::params("properties entries must be strings"))?
                                    .to_owned(),
                            );
                        }
                        Some(out)
                    }
                    Some(_) => return Err(Error::params("properties must be an array of strings")),
                };
                let include_inactive = p["includeInactive"]
                    .as_bool()
                    .or_else(|| p["include_inactive"].as_bool())
                    .unwrap_or(true);
                let include_inherited = p["includeInherited"]
                    .as_bool()
                    .or_else(|| p["include_inherited"].as_bool())
                    .unwrap_or(true);
                Ok(self.inspector.style_origins(
                    id,
                    filter.as_deref(),
                    include_inactive,
                    include_inherited,
                )?)
            }
            "FerroUI.getRuntimeEvents" => {
                let after = p["after"].as_u64().unwrap_or(0);
                let limit = p["limit"].as_u64().unwrap_or(256).clamp(1, 1024) as usize;
                Ok(RuntimeEvents::snapshot(after, limit))
            }
            "FerroUI.getProperties" => {
                let id = node_id(p)?;
                let props: Vec<Value> = self
                    .inspector
                    .properties(id)?
                    .into_iter()
                    .map(|prop| {
                        json!({
                            "name": prop.name,
                            "value": prop.value,
                            "priority": prop.priority,
                            "local": prop.local,
                            "readOnly": prop.read_only,
                        })
                    })
                    .collect();
                Ok(json!({"properties": props}))
            }
            "FerroUI.setProperty" => {
                let id = node_id(p)?;
                let name = string(p, "name")?;
                let clear = match p.get("clear") {
                    None | Some(Value::Null) => false,
                    Some(v) => v
                        .as_bool()
                        .ok_or_else(|| Error::params("clear must be a boolean"))?,
                };
                if clear {
                    self.inspector.clear_property(id, name)?;
                } else {
                    let value = match p.get("value") {
                        Some(Value::String(s)) => s.clone(),
                        Some(Value::Bool(b)) => b.to_string(),
                        Some(Value::Number(n)) => n.to_string(),
                        _ => return Err(Error::params("value must be a string, boolean, or number")),
                    };
                    self.inspector.set_attribute(id, name, &value)?;
                }
                RuntimeEvents::emit(
                    "property_changed",
                    "ferroui://tree/combined",
                    json!({ "nodeId": id, "property": name, "cleared": clear }),
                );
                Ok(json!({}))
            }
            "FerroUI.listActions" => Ok(json!({"actions": ferroui_inspect::list_actions()})),
            "FerroUI.getFrameStats" => Ok(self.inspector.frame_stats()?),
            "FerroUI.visualAudit" => Ok(self.inspector.visual_audit()?),
            "Runtime.evaluate" | "Runtime.callFunctionOn" => Err(Error::server(
                "FerroUI has no JavaScript runtime. Use DOM, CSS and Input commands through a CDP session, or connect through `ferroui-auto bridge` for full Playwright/Puppeteer DOM projection.",
            )),
            "Schema.getDomains" => {
                let cached = SCHEMA_DOMAINS.get_or_init(|| {
                    let schema: Value = serde_json::from_str(include_str!("protocol.json"))
                        .expect("embedded protocol");
                    json!({
                        "domains": schema["domains"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|d| json!({"name": d["domain"], "version": "1.3"}))
                            .collect::<Vec<_>>()
                    })
                });
                Ok(cached.clone())
            }
            // Addition of the port (#1909): the labelled memory counters, with the visual tree of the
            // target, as the metrics of the Performance domain (`category.name`).
            "Performance.getMetrics" => {
                let root = self.inspector.root()?;
                let mut counters = ferroui_base::diagnostics::MemoryDiagnostics::snapshot();
                counters.extend(
                    ferroui_base::diagnostics::MemoryDiagnostics::visual_tree_counters(&root, 15),
                );
                Ok(
                    json!({"metrics":counters.iter().map(|c|json!({"name":c.key(),"value":c.value})).collect::<Vec<_>>()}),
                )
            }
            "Runtime.runIfWaitingForDebugger" => Ok(json!({})),
            // These client setup commands have no effect on a native, non-navigating target.
            "Page.setLifecycleEventsEnabled"
            | "Page.setInterceptFileChooserDialog"
            | "Emulation.setFocusEmulationEnabled"
            | "Network.enable"
            | "Network.disable"
            | "Target.setAutoAttach" => Ok(json!({})),
            "Page.addScriptToEvaluateOnNewDocument" if p["source"].as_str() == Some("") => {
                Ok(json!({"identifier":"empty-script"}))
            }
            "Page.addScriptToEvaluateOnNewDocument" => {
                Err(Error::server("FerroUI has no document scripts"))
            }
            _ => Err(Error::method(method)),
        }
    }
    fn url(&self) -> String {
        self.current_url.clone()
    }
    fn frame_info(&self) -> Value {
        json!({
            "id": self.target_id,
            "loaderId": self.target_id,
            "url": self.url(),
            "domainAndRegistry": "",
            "securityOrigin": "ferroui://",
            "mimeType": "application/xml",
            "secureContextType": "Secure",
            "crossOriginIsolatedContextType": "NotIsolated",
            "gatedAPIFeatures": []
        })
    }
    fn perform_search(&mut self, query: &str) -> Result<Vec<NodeId>> {
        if let Ok(ids) = self.inspector.query(None, query) {
            if !ids.is_empty() {
                return Ok(ids);
            }
        }
        let needle = query.to_ascii_lowercase();
        let nodes = self.inspector.snapshot()?;
        Ok(nodes
            .into_iter()
            .filter(|n| {
                n.name.to_ascii_lowercase().contains(&needle)
                    || n.attributes
                        .iter()
                        .any(|a| a.to_ascii_lowercase().contains(&needle))
            })
            .map(|n| n.id)
            .collect())
    }
    fn stop_inspecting(&mut self) {
        self.inspect_subscriptions.clear();
        self.picked.borrow_mut().clear();
    }
    fn inspect_mode(&mut self, mode: &str) -> Result<()> {
        if !matches!(mode, "none" | "searchForNode") {
            return Err(Error::params("mode must be none or searchForNode"));
        }
        self.stop_inspecting();
        self.inspector.hide_highlight();
        if mode == "none" {
            return Ok(());
        }
        let root = self.inspector.root()?;
        let queue = self.picked.clone();
        let weak = root.downgrade();
        let token = root.add_handler_with(
            InputElement::pointer_moved_event(),
            move |_, e| {
                if let Some(root) = weak.upgrade() {
                    let mut q = queue.borrow_mut();
                    if q.len() < 64 {
                        q.push((e.get_position(Some(&root)), false));
                    }
                }
            },
            RoutingStrategies::TUNNEL,
            true,
        );
        let weak = root.downgrade();
        self.inspect_subscriptions
            .push(Subscription::new(Disposable::create(move || {
                if let Some(root) = weak.upgrade() {
                    root.remove_handler(InputElement::pointer_moved_event(), token);
                }
            })));
        let queue = self.picked.clone();
        let weak = root.downgrade();
        let token = root.add_handler_with(
            InputElement::pointer_pressed_event(),
            move |_, e| {
                if let Some(root) = weak.upgrade() {
                    let mut q = queue.borrow_mut();
                    if q.len() < 64 {
                        q.push((e.get_position(Some(&root)), true));
                    }
                    e.set_handled(true);
                }
            },
            RoutingStrategies::TUNNEL,
            true,
        );
        let weak = root.downgrade();
        self.inspect_subscriptions
            .push(Subscription::new(Disposable::create(move || {
                if let Some(root) = weak.upgrade() {
                    root.remove_handler(InputElement::pointer_pressed_event(), token);
                }
            })));
        Ok(())
    }
    /// Poll on the UI thread, typically every 100 ms. Tree changes invalidate the document.
    pub fn poll(&mut self) -> Vec<Value> {
        let points = std::mem::take(&mut *self.picked.borrow_mut());
        let mut last_hover: Option<Point> = None;
        let mut coalesced = Vec::new();
        for (point, pressed) in points {
            if pressed {
                if let Some(hover) = last_hover.take() {
                    coalesced.push((hover, false));
                }
                coalesced.push((point, true));
            } else {
                last_hover = Some(point);
            }
        }
        if let Some(hover) = last_hover {
            coalesced.push((hover, false));
        }
        for (point, pressed) in coalesced {
            if let Ok(id) = self.inspector.node_for_location(point) {
                let _ = self.inspector.highlight(id);
                self.events.push(if pressed {
                    json!({"method":"Overlay.inspectNodeRequested","params":{"backendNodeId":id}})
                } else {
                    json!({"method":"Overlay.nodeHighlightRequested","params":{"nodeId":id}})
                });
            }
        }
        if self.enabled.contains("DOM") {
            if let Ok(nodes) = self.inspector.snapshot() {
                if let Some(previous) = &self.last_tree {
                    let topology_changed = previous.len() != nodes.len()
                        || previous.iter().zip(&nodes).any(|(a, b)| {
                            a.id != b.id
                                || a.parent != b.parent
                                || a.name != b.name
                                || a.children != b.children
                        });
                    if topology_changed {
                        self.events
                            .push(json!({"method":"DOM.documentUpdated","params":{}}));
                    } else {
                        for (before, after) in previous.iter().zip(&nodes) {
                            if before.attributes == after.attributes {
                                continue;
                            }
                            let old: HashMap<_, _> = before
                                .attributes
                                .as_chunks::<2>()
                                .0
                                .iter()
                                .map(|p| (&p[0], &p[1]))
                                .collect();
                            let new: HashMap<_, _> = after
                                .attributes
                                .as_chunks::<2>()
                                .0
                                .iter()
                                .map(|p| (&p[0], &p[1]))
                                .collect();
                            for (name, value) in &new {
                                if old.get(name) != Some(value) {
                                    self.events.push(json!({"method":"DOM.attributeModified","params":{"nodeId":after.id,"name":name,"value":value}}));
                                }
                            }
                            for name in old.keys().filter(|name| !new.contains_key(*name)) {
                                self.events.push(json!({"method":"DOM.attributeRemoved","params":{"nodeId":after.id,"name":name}}));
                            }
                        }
                    }
                }
                self.last_tree = Some(nodes);
            }
        }
        if self.enabled.contains("FerroUI") {
            for event in RuntimeEvents::since(&mut self.event_cursor) {
                if event.kind.starts_with("document_") {
                    self.events.push(json!({
                        "method": "FerroUI.documentChanged",
                        "params": event.payload.clone(),
                    }));
                }
                self.events.push(json!({
                    "method": "FerroUI.runtimeEvent",
                    "params": event.to_json(),
                }));
            }
        }
        std::mem::take(&mut self.events)
    }
    fn accessibility(&mut self, p: &Value, query: bool) -> Result<Value> {
        let filter_role = match p.get("role") {
            None | Some(Value::Null) => None,
            Some(v) => Some(
                v.as_str()
                    .ok_or_else(|| Error::params("role must be a string"))?,
            ),
        };
        let filter_name = match p.get("accessibleName") {
            None | Some(Value::Null) => None,
            Some(v) => Some(
                v.as_str()
                    .ok_or_else(|| Error::params("accessibleName must be a string"))?,
            ),
        };
        let window_top = self.inspector.root()?;
        let (root, include_popups): (Ref<Control>, bool) = if query
            && (has_non_null(p, "nodeId")
                || has_non_null(p, "backendNodeId")
                || has_non_null(p, "objectId"))
        {
            let target_id = node_id(p)?;
            if target_id == 1 {
                (window_top.clone().upcast(), true)
            } else {
                let ctrl = self
                    .inspector
                    .element(target_id)?
                    .cast::<Control>()
                    .ok_or_else(|| Error::server("Node has no automation peer"))?;
                let is_root = ctrl == window_top.clone().upcast::<Control>();
                (ctrl, is_root)
            }
        } else {
            (window_top.clone().upcast(), true)
        };
        let popup_peers: Vec<Ref<AutomationPeer>> = if include_popups {
            let mut visited: Vec<Ref<TopLevel>> = vec![window_top.clone()];
            let mut queue: VecDeque<Ref<TopLevel>> = VecDeque::new();
            queue.push_back(window_top);
            let mut peers = Vec::new();
            while let Some(owner) = queue.pop_front() {
                for popup in owner.opened_popups() {
                    let Some(popup_top) = popup
                        .host()
                        .and_then(|h| h.as_popup_root())
                        .map(|r| r.upcast::<TopLevel>())
                        .filter(|t| t.platform_impl().is_some())
                    else {
                        continue;
                    };
                    if visited.contains(&popup_top) {
                        continue;
                    }
                    visited.push(popup_top.clone());
                    let popup_ctrl: Ref<Control> = popup_top.clone().upcast();
                    peers.push(ControlAutomationPeer::create_peer_for_element(&popup_ctrl));
                    queue.push_back(popup_top);
                }
            }
            peers
        } else {
            Vec::new()
        };
        let peer = ControlAutomationPeer::create_peer_for_element(&root);
        let max_depth = if has_non_null(p, "depth") {
            depth(p, 256)?
        } else {
            256
        };
        let mut pending: Vec<(Ref<AutomationPeer>, Option<String>, i64)> = vec![(peer, None, 0)];
        let mut nodes = Vec::new();
        let mut seen = HashSet::new();
        while let Some((peer, parent, d)) = pending.pop() {
            let Some(owner) = peer
                .cast::<ControlAutomationPeer>()
                .and_then(|p| p.try_owner())
            else {
                continue;
            };
            let owner_styled = owner.clone().upcast::<StyledElement>();
            let id = self.inspector.id_for(&owner_styled);
            if !seen.insert(id) {
                continue;
            }
            let mut children = if d < max_depth {
                peer.get_children().iter().cloned().collect::<Vec<_>>()
            } else {
                vec![]
            };
            if parent.is_none() && d < max_depth && !popup_peers.is_empty() {
                let mut existing_ids: HashSet<NodeId> = children
                    .iter()
                    .filter_map(|c| {
                        c.cast::<ControlAutomationPeer>()
                            .and_then(|p| p.try_owner())
                    })
                    .map(|c| self.inspector.id_for(&c.upcast::<StyledElement>()))
                    .collect();
                for pp in &popup_peers {
                    if let Some(p_owner) = pp
                        .cast::<ControlAutomationPeer>()
                        .and_then(|p| p.try_owner())
                    {
                        let pid = self.inspector.id_for(&p_owner.upcast::<StyledElement>());
                        if existing_ids.insert(pid) {
                            children.push(pp.clone());
                        }
                    }
                }
            }
            let child_ids: Vec<_> = children
                .iter()
                .filter_map(|c| {
                    c.cast::<ControlAutomationPeer>()
                        .and_then(|p| p.try_owner())
                })
                .map(|c| {
                    self.inspector
                        .id_for(&c.upcast::<StyledElement>())
                        .to_string()
                })
                .collect();
            let ferro_role = format!("{:?}", peer.get_automation_control_type());
            let aria = aria_role_for_peer(&peer);
            let role_value = if aria.is_empty() {
                ferro_role.as_str()
            } else {
                aria
            };
            let name = peer.get_name();
            let role_matches = filter_role.is_none_or(|r| {
                r.eq_ignore_ascii_case(role_value) || r.eq_ignore_ascii_case(&ferro_role)
            });
            if !query || (filter_name.is_none_or(|n| n == name) && role_matches) {
                let mut props = vec![
                    json!({"name":"disabled","value":{"type":"boolean","value":!peer.is_enabled()}}),
                    json!({"name":"focusable","value":{"type":"boolean","value":peer.is_keyboard_focusable()}}),
                    json!({"name":"focused","value":{"type":"boolean","value":peer.has_keyboard_focus()}}),
                ];
                if AutomationProperties::get_is_required_for_form(&owner_styled) {
                    props.push(json!({"name":"required","value":{"type":"boolean","value":true}}));
                }
                let type_name = owner.get_type().name();
                let expand_provider = peer.get_provider::<dyn IExpandCollapseProvider>();
                if role_value == "combobox" {
                    props.push(json!({"name":"haspopup","value":{"type":"token","value":"listbox"}}));
                } else if matches!(type_name, "SplitButton" | "DropDownButton")
                    || expand_provider.as_ref().is_some_and(|e| e.shows_menu())
                {
                    props.push(json!({"name":"haspopup","value":{"type":"token","value":"menu"}}));
                }
                let mut has_checked = false;
                if let Some(toggle) = peer.get_provider::<dyn IToggleProvider>() {
                    let s = match toggle.toggle_state() {
                        ToggleState::On => "true",
                        ToggleState::Off => "false",
                        ToggleState::Indeterminate => "mixed",
                    };
                    let prop_name = if role_value == "button" {
                        "pressed"
                    } else {
                        has_checked = true;
                        "checked"
                    };
                    props.push(json!({"name":prop_name,"value":{"type":"tristate","value":s}}));
                }
                if let Some(expand) = expand_provider {
                    match expand.expand_collapse_state() {
                        ExpandCollapseState::Expanded | ExpandCollapseState::PartiallyExpanded => {
                            props.push(json!({"name":"expanded","value":{"type":"boolean","value":true}}));
                        }
                        ExpandCollapseState::Collapsed => {
                            props.push(json!({"name":"expanded","value":{"type":"boolean","value":false}}));
                        }
                        ExpandCollapseState::LeafNode => {}
                    }
                }
                if let Some(sel) = peer.get_provider::<dyn ISelectionItemProvider>() {
                    let selected = sel.is_selected();
                    if role_value == "radio" && !has_checked {
                        props.push(json!({"name":"checked","value":{"type":"tristate","value":if selected { "true" } else { "false" }}}));
                    } else {
                        props.push(json!({"name":"selected","value":{"type":"boolean","value":selected}}));
                    }
                }
                let value_provider = peer.get_provider::<dyn IValueProvider>();
                let mut emitted_readonly = false;
                if let Some(val) = value_provider.as_ref() {
                    if val.is_read_only() {
                        props.push(json!({"name":"readonly","value":{"type":"boolean","value":true}}));
                        emitted_readonly = true;
                    }
                }
                if !emitted_readonly && owner.cast::<TextBox>().is_some_and(|tb| tb.is_read_only()) {
                    props.push(json!({"name":"readonly","value":{"type":"boolean","value":true}}));
                    emitted_readonly = true;
                }
                if let Some(range) = peer.get_provider::<dyn IRangeValueProvider>() {
                    let is_indeterminate = owner
                        .cast::<ProgressBar>()
                        .is_some_and(|pb| pb.is_indeterminate())
                        || owner
                            .cast::<ProgressRing>()
                            .is_some_and(|pr| pr.is_indeterminate());
                    props.push(json!({"name":"valuemin","value":{"type":"number","value":range.minimum()}}));
                    props.push(json!({"name":"valuemax","value":{"type":"number","value":range.maximum()}}));
                    if !is_indeterminate {
                        props.push(json!({"name":"valuenow","value":{"type":"number","value":range.value()}}));
                    }
                    if !emitted_readonly && range.is_read_only() {
                        props.push(json!({"name":"readonly","value":{"type":"boolean","value":true}}));
                    }
                }
                let is_multiline = peer
                    .get_provider::<dyn ITextProvider>()
                    .is_some_and(|tp| tp.is_multiline())
                    || owner
                        .cast::<TextBox>()
                        .is_some_and(|tb| tb.accepts_return());
                if is_multiline {
                    props.push(json!({"name":"multiline","value":{"type":"boolean","value":true}}));
                }
                let level = peer.get_heading_level();
                if level > 0 {
                    props.push(json!({"name":"level","value":{"type":"integer","value":level}}));
                }
                if let Some(aid) = peer.get_automation_id().filter(|s| !s.is_empty()) {
                    props.push(json!({"name":"automationId","value":{"type":"string","value":aid}}));
                }
                let description = peer
                    .get_full_description()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| peer.get_help_text());
                let mut node = json!({
                    "nodeId": id.to_string(),
                    "backendDOMNodeId": id,
                    "ignored": !peer.is_control_element(),
                    "role": {"type": "role", "value": role_value},
                    "name": {"type": "computedString", "value": name},
                    "description": {"type": "computedString", "value": description},
                    "childIds": child_ids,
                    "properties": props
                });
                if !is_password_control(&owner) {
                    if let Some(val) = value_provider.and_then(|v| v.value()) {
                        node["value"] = json!({"type": "string", "value": val});
                    }
                }
                if let Some(parent) = parent {
                    node["parentId"] = json!(parent);
                }
                nodes.push(node);
            }
            pending.extend(
                children
                    .into_iter()
                    .rev()
                    .map(|c| (c, Some(id.to_string()), d + 1)),
            );
        }
        Ok(json!({"nodes":nodes}))
    }
}
impl Drop for CdpSession {
    fn drop(&mut self) {
        self.stop_inspecting();
    }
}
fn collect_flattened(
    id: NodeId,
    nodes: &HashMap<NodeId, &Node>,
    depth: i64,
    out: &mut Vec<Value>,
) {
    let Some(n) = nodes.get(&id) else {
        return;
    };
    let value = json!({
        "nodeId": id,
        "backendNodeId": id,
        "parentId": n.parent.unwrap_or(1),
        "nodeType": 1,
        "nodeName": n.name,
        "localName": n.name,
        "nodeValue": "",
        "childNodeCount": n.children.len(),
        "attributes": n.attributes,
    });
    out.push(value);
    if depth > 0 {
        for child in &n.children {
            collect_flattened(*child, nodes, depth - 1, out);
        }
    }
}
pub(crate) fn response(id: Value, result: Result<Value>) -> Value {
    match result {
        Ok(result) => json!({"id":id,"result":result}),
        Err(e) => json!({"id":id,"error":{"code":e.code,"message":e.message}}),
    }
}

fn camel_to_snake(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 4);
    for (idx, ch) in key.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn normalize_snake_object(map: &serde_json::Map<String, Value>) -> Value {
    let mut out = serde_json::Map::with_capacity(map.len());
    for (k, v) in map {
        let snake = camel_to_snake(k);
        let normalized_val = match (snake.as_str(), v) {
            ("sequence" | "operations" | "patches", Value::Array(items)) => Value::Array(
                items
                    .iter()
                    .map(|item| match item.as_object() {
                        Some(obj) => normalize_snake_object(obj),
                        None => item.clone(),
                    })
                    .collect(),
            ),
            ("clip", Value::Object(obj)) => normalize_snake_object(obj),
            _ => v.clone(),
        };
        if snake != *k {
            out.entry(snake).or_insert(normalized_val);
        } else {
            out.insert(k.clone(), normalized_val);
        }
    }
    Value::Object(out)
}

/// Normalizes camelCase CDP parameter keys (e.g. `nodeId`, `expectedRevision`, `dryRun`,
/// `unifiedDiff`, `preferLive`, and nested `sequence`/`operations`/`patches`/`clip` keys)
/// into the snake_case keys expected by `ferroui-inspect` and [`DocumentBridge`], while
/// preserving any already-snake_case keys and literal values verbatim.
fn normalize_snake_args(p: &Value) -> Value {
    match p.as_object() {
        Some(map) => normalize_snake_object(map),
        None => json!({}),
    }
}
