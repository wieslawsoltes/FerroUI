//! UI-thread automation execution engine built on `ferroui-inspect`, `ferroui-base`, and `ferroui-controls`.
//!
//! Runs identically on Desktop (macOS, Windows, Linux), Headless, Browser (WASM), Android, and iOS.

use crate::protocol::{
    AutomationPattern, Command, ElementInfo, FrameStatsDto, InputCommand, KeyDeviceKind, LogEntryDto,
    Modifiers, MouseButton, NodeId, PenPhase, PlatformInfo, PropertyInfoDto, RectF,
    ScreenshotPayload, TouchPhase, TreeKind, TreeNode, VisualAuditReport, VisualFindingDto,
    WindowInfo, WindowStateDto, WireRequest, WireResponse, PROTOCOL_VERSION,
};
use crate::selector::{AttrMatchOp, Selector};
use base64::Engine;
use ferroui_base::input::raw::{
    IRawInputEventArgs, RawKeyEventArgs, RawKeyEventType, RawMouseWheelEventArgs,
    RawPointerEventArgs, RawPointerEventType, RawPointerPoint, RawTextInputEventArgs,
    RawTouchEventArgs,
};
use ferroui_base::input::text_input::{TextInputContentType, TextInputOptions};
use ferroui_base::input::{
    IInputDevice, IKeyboardDevice, InputElement, InputManager, Key, KeyDeviceType, KeyGesture,
    KeyboardDevice, MouseDevice, PenDevice, PhysicalKey, RawInputModifiers, TouchDevice,
};
use ferroui_base::rendering::composition::ElementComposition;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{
    FerroLocator, FerroObject, FerroPropertyRegistry, LocatorExtensions, PixelPoint, Point, Rect,
    Ref, StyledElement, Vector, Visual,
};
use ferroui_controls::automation::peers::{AutomationControlType, ControlAutomationPeer};
use ferroui_controls::automation::provider::{
    IExpandCollapseProvider, IInvokeProvider, IRangeValueProvider, ISelectionItemProvider,
    IToggleProvider, IValueProvider, ToggleState,
};
use ferroui_controls::automation::{
    accessibility_node_for_peer, AutomationError as ControlAutomationError, AutomationProperties,
    ExpandCollapseState,
};
use ferroui_controls::presenters::TextPresenter;
use ferroui_controls::{Application, Control, TextBlock, TextBox, TopLevel, Window, WindowState};
use ferroui_inspect::{
    check_visual_with_layout, display_value, Highlight, Inspector, LogCapture, LogGuard,
    TreeKind as InspectTreeKind,
};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Type-erased UI-thread custom application action callback.
pub type ActionHandler = Rc<dyn Fn(&Value) -> std::result::Result<Value, String>>;

ferroui_base::ferro_thread_local! {
    static ACTIONS: RefCell<HashMap<String, ActionHandler>> = RefCell::new(HashMap::new());
    static ACTIVE_HIGHLIGHT: RefCell<Option<Highlight>> = const { RefCell::new(None) };
    static TOUCH_DEVICE: RefCell<Option<Rc<TouchDevice>>> = const { RefCell::new(None) };
    static PEN_DEVICE: RefCell<Option<Rc<PenDevice>>> = const { RefCell::new(None) };
}

/// Registers an application-defined action callable via `Command::InvokeAction` (for example,
/// `catalog.list_pages`, `catalog.navigate`, or app fixture resets). Must be called on the UI thread.
/// Actions are also mirrored into `ferroui_inspect` so `FerroUI.invokeAction` over CDP sees them.
pub fn register_action(
    name: impl Into<String>,
    handler: impl Fn(&Value) -> std::result::Result<Value, String> + 'static,
) {
    Dispatcher::ui_thread().verify_access();
    let key = name.into();
    let shared: ActionHandler = Rc::new(handler);
    let mirror = shared.clone();
    ACTIONS.with(|map| {
        map.borrow_mut().insert(key.clone(), shared);
    });
    ferroui_inspect::register_action(key, move |args| mirror(args));
}

/// Removes a previously registered application action.
pub fn unregister_action(name: &str) {
    ACTIONS.with(|map| {
        map.borrow_mut().remove(name);
    });
    ferroui_inspect::unregister_action(name);
}

/// Registers an explicit `TopLevel` root with the shared UI-thread inspector (needed for single-view
/// mobile, browser, or custom lifetimes).
pub fn register_root(root: &TopLevel) {
    Inspector::shared().borrow_mut().register_root(root);
}

/// Returns all open top-level windows/views currently known to the UI-thread inspector, including
/// explicitly registered roots and lifetime-managed windows.
pub fn open_top_levels() -> Vec<Ref<TopLevel>> {
    Inspector::shared().borrow_mut().windows()
}

/// Stateful UI-thread automation host. Retains log capture while alive.
pub struct AutomationHost {
    _log_guard: LogGuard,
    allow_property_writes: bool,
    allow_input: bool,
}

impl Default for AutomationHost {
    fn default() -> Self {
        Self::new()
    }
}

impl AutomationHost {
    /// Creates a new UI-thread host with input and property writes enabled (intended for test harnesses
    /// and opt-in automation endpoints).
    pub fn new() -> Self {
        Self {
            _log_guard: LogCapture::install(),
            allow_property_writes: true,
            allow_input: true,
        }
    }

    pub fn with_permissions(mut self, allow_input: bool, allow_property_writes: bool) -> Self {
        self.allow_input = allow_input;
        self.allow_property_writes = allow_property_writes;
        self
    }

    /// Executes a wire request and returns a wire response.
    pub fn handle_wire(&self, request: WireRequest) -> WireResponse {
        match self.execute(request.command) {
            Ok(value) => WireResponse::ok(request.id, value),
            Err(error) => WireResponse::err(request.id, error),
        }
    }

    /// Executes a single [`Command`] synchronously on the UI thread.
    pub fn execute(&self, command: Command) -> std::result::Result<Value, String> {
        Dispatcher::ui_thread().verify_access();
        match command {
            Command::Ping => Ok(json!({ "pong": true, "protocol_version": PROTOCOL_VERSION })),
            Command::PlatformInfo => {
                let mut actions: Vec<String> = ACTIONS.with(|map| map.borrow().keys().cloned().collect());
                for a in ferroui_inspect::list_actions() {
                    if !actions.contains(&a) {
                        actions.push(a);
                    }
                }
                actions.sort();
                let info = PlatformInfo {
                    os: std::env::consts::OS.to_owned(),
                    arch: std::env::consts::ARCH.to_owned(),
                    framework_version: env!("CARGO_PKG_VERSION").to_owned(),
                    protocol_version: PROTOCOL_VERSION,
                    actions,
                };
                serde_json::to_value(info).map_err(|e| e.to_string())
            }
            Command::ListWindows => {
                let windows = self.collect_windows();
                let shared = Inspector::shared();
                let mut inspector = shared.borrow_mut();
                let list: Vec<WindowInfo> = windows
                    .iter()
                    .map(|root| window_info(&mut inspector, root))
                    .collect();
                serde_json::to_value(list).map_err(|e| e.to_string())
            }
            Command::GetTree {
                window_id,
                root_id,
                tree,
                max_depth,
            } => {
                let top = self.resolve_window(window_id)?;
                let root_obj = match root_id {
                    Some(id) => Inspector::shared().borrow().resolve(id)?,
                    None => top.clone().upcast::<FerroObject>(),
                };
                let ctx = ElementInfoContext::new(&top, false);
                let shared = Inspector::shared();
                let mut inspector = shared.borrow_mut();
                let win_id = inspector.node_id(&top);
                let mut seen = HashSet::new();
                let node = build_tree_node(
                    &mut inspector,
                    &top,
                    win_id,
                    &root_obj,
                    &ctx,
                    to_inspect_tree(tree),
                    0,
                    max_depth.min(50),
                    &mut seen,
                );
                serde_json::to_value(node).map_err(|e| e.to_string())
            }
            Command::GetFlatTree {
                window_id,
                root_id,
                tree,
                max_depth,
            } => {
                let top = self.resolve_window(window_id)?;
                let root_obj = match root_id {
                    Some(id) => Inspector::shared().borrow().resolve(id)?,
                    None => top.clone().upcast::<FerroObject>(),
                };
                let ctx = ElementInfoContext::new(&top, false);
                let shared = Inspector::shared();
                let mut inspector = shared.borrow_mut();
                let win_id = inspector.node_id(&top);
                let flat = build_flat_tree(
                    &mut inspector,
                    &top,
                    win_id,
                    &root_obj,
                    &ctx,
                    to_inspect_tree(tree),
                    max_depth.min(256),
                );
                serde_json::to_value(flat).map_err(|e| e.to_string())
            }
            Command::Find {
                selector,
                window_id,
                root_id,
                tree,
                limit,
            } => {
                let found = self.find_elements(&selector, window_id, root_id, tree, limit.min(512))?;
                serde_json::to_value(found).map_err(|e| e.to_string())
            }
            Command::GetElement { node_id } => {
                let obj = Inspector::shared().borrow().resolve(node_id)?;
                let top = match top_level_for(&obj) {
                    Some(t) => t,
                    None => {
                        if Inspector::visual_object(&obj).cast::<Visual>().is_some() {
                            return Err(format!(
                                "stale element reference: node {node_id} is detached from visual tree"
                            ));
                        }
                        self.collect_windows()
                            .into_iter()
                            .next()
                            .ok_or_else(|| "no open top-level window".to_owned())?
                    }
                };
                let ctx = ElementInfoContext::new(&top, true);
                let shared = Inspector::shared();
                let mut inspector = shared.borrow_mut();
                let win_id = inspector.node_id(&top);
                let info = element_info(&mut inspector, &top, win_id, &obj, &ctx, None);
                serde_json::to_value(info).map_err(|e| e.to_string())
            }
            Command::GetFocused { window_id } => {
                let top = self.resolve_window(window_id)?;
                let ctx = ElementInfoContext::new(&top, true);
                let shared = Inspector::shared();
                let mut inspector = shared.borrow_mut();
                let win_id = inspector.node_id(&top);
                let info = ctx
                    .focused_obj
                    .as_ref()
                    .map(|el| element_info(&mut inspector, &top, win_id, el, &ctx, None));
                serde_json::to_value(info).map_err(|e| e.to_string())
            }
            Command::GetProperties { node_id } => {
                let obj = Inspector::shared().borrow().resolve(node_id)?;
                let target = Inspector::visual_object(&obj);
                let redact = should_redact_password_node(&target);
                let props: Vec<PropertyInfoDto> = Inspector::properties(&target)
                    .into_iter()
                    .map(|p| {
                        let raw = display_value(Some(&p.value));
                        let value = if redact && is_sensitive_password_property(&p.name) {
                            if raw.is_empty() {
                                String::new()
                            } else {
                                "[redacted]".to_owned()
                            }
                        } else {
                            raw
                        };
                        PropertyInfoDto {
                            value,
                            priority: p.priority_name(),
                            name: p.name,
                            read_only: p.read_only,
                            has_binding: p.has_binding,
                        }
                    })
                    .collect();
                serde_json::to_value(props).map_err(|e| e.to_string())
            }
            Command::GetProperty { node_id, name } => {
                let obj = Inspector::shared().borrow().resolve(node_id)?;
                let target = Inspector::visual_object(&obj);
                let prop = Inspector::property(&target, &name)?;
                let raw = display_value(Some(&target.get_value_untyped(prop)));
                let value = if should_redact_password_node(&target)
                    && is_sensitive_password_property(&name)
                {
                    if raw.is_empty() {
                        String::new()
                    } else {
                        "[redacted]".to_owned()
                    }
                } else {
                    raw
                };
                Ok(json!({ "name": name, "value": value }))
            }
            Command::SetProperty {
                node_id,
                name,
                value,
            } => {
                if !self.allow_property_writes {
                    return Err("property writes are disabled".to_owned());
                }
                let obj = Inspector::shared().borrow().resolve(node_id)?;
                let target = Inspector::visual_object(&obj);
                if should_redact_password_node(&target) && is_password_protection_property(&name) {
                    let base = name.rsplit('.').next().unwrap_or(&name);
                    let safe_reveal_off = base == "RevealPassword"
                        && value
                            .as_deref()
                            .is_none_or(|v| v.trim().eq_ignore_ascii_case("false"));
                    if !safe_reveal_off {
                        return Err(format!(
                            "cannot modify password protection property '{name}' on a password control"
                        ));
                    }
                }
                match value {
                    Some(text) => {
                        Inspector::set_property(&target, &name, Some(Rc::new(text)))?;
                    }
                    None => {
                        Inspector::clear_property(&target, &name)?;
                    }
                }
                Ok(json!({ "updated": true }))
            }
            Command::Focus { node_id } => {
                if !self.allow_input {
                    return Err("input is disabled".to_owned());
                }
                let obj = Inspector::shared().borrow().resolve(node_id)?;
                let target = Inspector::visual_object(&obj);
                let input = target
                    .cast::<InputElement>()
                    .ok_or_else(|| "node is not focusable input element".to_owned())?;
                let ok = input.focus();
                Ok(json!({ "focused": ok }))
            }
            Command::InvokePattern { node_id, pattern } => {
                if !self.allow_input {
                    return Err("input is disabled".to_owned());
                }
                let obj = Inspector::shared().borrow().resolve(node_id)?;
                self.invoke_pattern(&obj, pattern)?;
                Ok(json!({ "ok": true }))
            }
            Command::DispatchInput {
                window_id,
                node_id,
                input,
            } => {
                if !self.allow_input {
                    return Err("input is disabled".to_owned());
                }
                let top = match node_id {
                    Some(id) => {
                        let obj = Inspector::shared().borrow().resolve(id)?;
                        top_level_for(&obj).or_else(|| self.resolve_window(window_id).ok())
                            .ok_or_else(|| "node is not attached to a top-level".to_owned())?
                    }
                    None => self.resolve_window(window_id)?,
                };
                self.dispatch_input(&top, node_id, input)?;
                Ok(json!({ "dispatched": true }))
            }
            Command::Screenshot {
                window_id,
                node_id,
                scale,
            } => {
                let scale = scale.clamp(0.25, 4.0);
                let visual = match node_id {
                    Some(id) => {
                        let obj = Inspector::shared().borrow().resolve(id)?;
                        Inspector::visual_object(&obj)
                            .cast::<Visual>()
                            .ok_or_else(|| "node is not a visual".to_owned())?
                    }
                    None => self.resolve_window(window_id)?.upcast::<Visual>(),
                };
                let png = Inspector::screenshot(&visual, scale)?;
                let payload = ScreenshotPayload {
                    width: png.width.round().max(1.0) as u32,
                    height: png.height.round().max(1.0) as u32,
                    scale,
                    png_base64: base64::engine::general_purpose::STANDARD.encode(&png.data),
                };
                serde_json::to_value(payload).map_err(|e| e.to_string())
            }
            Command::VisualAudit { window_id, root_id } => {
                let top = self.resolve_window(window_id)?;
                let viewport = top.clone().upcast::<Visual>();
                let root_visual = match root_id {
                    Some(id) => {
                        let obj = Inspector::shared().borrow().resolve(id)?;
                        Inspector::visual_object(&obj)
                            .cast::<Visual>()
                            .ok_or_else(|| "root node is not a visual".to_owned())?
                    }
                    None => viewport.clone(),
                };
                let shared = Inspector::shared();
                let mut inspector = shared.borrow_mut();
                let win_id = inspector.node_id(&top);
                let mut inspected_nodes = 0usize;
                let mut findings = Vec::new();
                for visual in std::iter::once(root_visual.clone()).chain(root_visual.get_visual_descendants()) {
                    if inspector.is_overlay(&visual) {
                        continue;
                    }
                    inspected_nodes += 1;
                    if let Some(checks) = check_visual_with_layout(&visual, &viewport) {
                        let mut items = checks.accessibility;
                        if let Some(overflow) = checks.overflow.filter(|o| o.clipped) {
                            items.push(ferroui_inspect::VisualFinding::ClippedLayout(overflow.boundary));
                        }
                        if !items.is_empty() {
                            let node_id = inspector.node_id(&visual);
                            let bounds = visual_bounds_in(&visual, &top);
                            let type_name = visual.get_type().name().to_owned();
                            let name = visual.cast::<StyledElement>().and_then(|s| s.name());
                            for f in items {
                                findings.push(VisualFindingDto {
                                    node_id,
                                    type_name: type_name.clone(),
                                    name: name.clone(),
                                    code: f.code().to_owned(),
                                    message: f.message(),
                                    bounds,
                                });
                            }
                        }
                    }
                }
                let report = VisualAuditReport {
                    window_id: win_id,
                    inspected_nodes,
                    findings,
                };
                serde_json::to_value(report).map_err(|e| e.to_string())
            }
            Command::Highlight { node_id } => {
                ACTIVE_HIGHLIGHT.with(|slot| *slot.borrow_mut() = None);
                if let Some(id) = node_id {
                    let obj = Inspector::shared().borrow().resolve(id)?;
                    let visual = Inspector::visual_object(&obj)
                        .cast::<Visual>()
                        .ok_or_else(|| "node is not a visual".to_owned())?;
                    let h = Inspector::shared().borrow_mut().highlight(&visual)?;
                    ACTIVE_HIGHLIGHT.with(|slot| *slot.borrow_mut() = Some(h));
                }
                Ok(json!({ "ok": true }))
            }
            Command::SetWindowBounds {
                window_id,
                x,
                y,
                width,
                height,
            } => {
                if !width.is_finite() || !height.is_finite() || width < 1.0 || height < 1.0 {
                    return Err("window width and height must be finite numbers >= 1".to_owned());
                }
                if let Some(xv) = x {
                    if !xv.is_finite() {
                        return Err("window x coordinate must be finite".to_owned());
                    }
                }
                if let Some(yv) = y {
                    if !yv.is_finite() {
                        return Err("window y coordinate must be finite".to_owned());
                    }
                }
                let top = self.resolve_window(window_id)?;
                if let Some(window) = top.cast::<Window>() {
                    if x.is_some() || y.is_some() {
                        let cur = top.point_to_screen(Point::new(0.0, 0.0));
                        let px = x.map(|v| v.round() as i32).unwrap_or(cur.x);
                        let py = y.map(|v| v.round() as i32).unwrap_or(cur.y);
                        window.set_position(PixelPoint::new(px, py));
                    }
                    window.set_width(width);
                    window.set_height(height);
                    window.update_layout();
                    let origin = top.point_to_screen(Point::new(0.0, 0.0));
                    Ok(json!({
                        "x": origin.x,
                        "y": origin.y,
                        "width": width,
                        "height": height
                    }))
                } else {
                    Err("top-level is not a resizable desktop Window".to_owned())
                }
            }
            Command::SetWindowState { window_id, state } => {
                let top = self.resolve_window(window_id)?;
                if let Some(window) = top.cast::<Window>() {
                    let next = match state {
                        WindowStateDto::Normal => WindowState::Normal,
                        WindowStateDto::Minimized => WindowState::Minimized,
                        WindowStateDto::Maximized => WindowState::Maximized,
                        WindowStateDto::FullScreen => WindowState::FullScreen,
                    };
                    window.set_window_state(next);
                    Ok(json!({ "state": state }))
                } else {
                    Err("top-level is not a desktop Window".to_owned())
                }
            }
            Command::ActivateWindow { window_id } => {
                let top = self.resolve_window(window_id)?;
                if let Some(wb) = top.cast::<ferroui_controls::WindowBase>() {
                    wb.activate();
                    Ok(json!({ "activated": true }))
                } else {
                    Err("top-level is not an activatable WindowBase".to_owned())
                }
            }
            Command::CloseWindow { window_id } => {
                let top = self.resolve_window(window_id)?;
                if let Some(window) = top.cast::<Window>() {
                    window.close();
                    Ok(json!({ "closed": true }))
                } else if let Some(wb) = top.cast::<ferroui_controls::WindowBase>() {
                    ferroui_controls::WindowBase::hide(&wb);
                    Ok(json!({ "closed": true }))
                } else {
                    Err("top-level cannot be closed".to_owned())
                }
            }
            Command::GetLogs { after_seq } => {
                let mut cursor = after_seq;
                let entries: Vec<LogEntryDto> = LogCapture::since(&mut cursor)
                    .into_iter()
                    .map(|e| LogEntryDto {
                        seq: e.sequence,
                        level: format!("{:?}", e.level),
                        area: e.area.clone(),
                        message: e.message(),
                        timestamp_ms: if e.timestamp.is_finite() && e.timestamp > 0.0 {
                            e.timestamp.round() as u64
                        } else {
                            0
                        },
                    })
                    .collect();
                serde_json::to_value(entries).map_err(|e| e.to_string())
            }
            Command::GetFrameStats { window_id } => {
                let top = self.resolve_window(window_id)?;
                let win_id = Inspector::shared().borrow_mut().node_id(&top);
                let val = ferroui_inspect::execute(
                    "get_frame_stats",
                    &json!({}),
                    ferroui_inspect::Permissions::default(),
                )?;
                let entry = val.as_array().and_then(|arr| {
                    arr.iter()
                        .find(|e| e["node_id"].as_u64() == Some(win_id))
                        .or_else(|| arr.first())
                });
                let stats = FrameStatsDto {
                    window_id: win_id,
                    scene_updates: entry
                        .and_then(|e| e["rendered_scene_updates"].as_u64())
                        .unwrap_or(0),
                    last_interval_ms: entry.and_then(|e| e["last_interval_ms"].as_f64()),
                    layout_passes: entry
                        .and_then(|e| {
                            e["layout_pass_count"]
                                .as_u64()
                                .or_else(|| e["layout_passes"].as_u64())
                        })
                        .unwrap_or(0),
                    last_layout_ms: entry.and_then(|e| {
                        e["layout_ms"]
                            .as_f64()
                            .or_else(|| e["last_layout_ms"].as_f64())
                    }),
                };
                serde_json::to_value(stats).map_err(|e| e.to_string())
            }
            Command::PumpFrame { window_id } => {
                let top = self.resolve_window(window_id)?;
                top.update_layout();
                if let Some(visual) = ElementComposition::get_element_visual(&top) {
                    let _ = visual.compositor().request_commit_async();
                }
                Ok(json!({ "pumped": true }))
            }
            Command::InvokeAction { name, args } => {
                let handler = ACTIONS.with(|map| map.borrow().get(&name).cloned());
                match handler {
                    Some(cb) => cb(&args),
                    None => ferroui_inspect::invoke_action(&name, &args),
                }
            }
        }
    }

    fn collect_windows(&self) -> Vec<Ref<TopLevel>> {
        let mut roots = Inspector::shared().borrow_mut().windows();
        if let Some(lifetime) = Application::current().and_then(|a| a.application_lifetime()) {
            if let Some(single) = lifetime.as_single_top_level_application_lifetime() {
                if let Some(top) = single.top_level() {
                    if !roots.contains(&top) {
                        Inspector::shared().borrow_mut().register_root(&top);
                        roots.push(top);
                    }
                }
            }
            if let Some(single_view) = lifetime.as_single_view_application_lifetime() {
                if let Some(view) = single_view.main_view() {
                    if let Some(top) = TopLevel::get_top_level(Some(&view)) {
                        if !roots.contains(&top) {
                            Inspector::shared().borrow_mut().register_root(&top);
                            roots.push(top);
                        }
                    }
                }
            }
        }
        // Also discover open popups hosted in separate TopLevels AND owned child/dialog windows
        // (ensuring multi-window discovery works identically on both Desktop and Headless).
        let mut idx = 0;
        while idx < roots.len() {
            let popups = roots[idx].opened_popups();
            for popup in popups {
                if let Some(top) = popup
                    .host()
                    .and_then(|h| h.as_popup_root())
                    .map(|r| r.upcast::<TopLevel>())
                {
                    if !roots.contains(&top) {
                        roots.push(top);
                    }
                }
            }
            if let Some(win) = roots[idx].cast::<Window>() {
                for owned in win.owned_windows() {
                    let top = owned.upcast::<TopLevel>();
                    if top.platform_impl().is_some() && !roots.contains(&top) {
                        roots.push(top);
                    }
                }
            }
            idx += 1;
        }
        roots
    }

    fn resolve_window(&self, window_id: Option<NodeId>) -> std::result::Result<Ref<TopLevel>, String> {
        if let Some(id) = window_id {
            let obj = Inspector::shared().borrow().resolve(id)?;
            return obj
                .cast::<TopLevel>()
                .or_else(|| top_level_for(&obj))
                .ok_or_else(|| format!("node {id} is not a TopLevel"));
        }
        self.collect_windows()
            .into_iter()
            .next()
            .ok_or_else(|| "no open FerroUI top-level window".to_owned())
    }

    fn collect_window_with_popups(&self, root: Ref<TopLevel>) -> Vec<Ref<TopLevel>> {
        let mut list = vec![root];
        let mut idx = 0;
        while idx < list.len() {
            for popup in list[idx].opened_popups() {
                if let Some(top) = popup
                    .host()
                    .and_then(|h| h.as_popup_root())
                    .map(|r| r.upcast::<TopLevel>())
                    .filter(|t| t.platform_impl().is_some())
                {
                    if !list.contains(&top) {
                        list.push(top);
                    }
                }
            }
            idx += 1;
        }
        list
    }

    fn find_elements(
        &self,
        selector: &Selector,
        window_id: Option<NodeId>,
        root_id: Option<NodeId>,
        tree: TreeKind,
        limit: usize,
    ) -> std::result::Result<Vec<ElementInfo>, String> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let inspect_tree = to_inspect_tree(tree);
        // When root_id is explicitly provided, scope strictly to that subtree and exclude the
        // start element itself (matching W3C element-scoped findElement / querySelector).
        if let Some(rid) = root_id {
            let start_obj = Inspector::shared().borrow().resolve(rid)?;
            let top = top_level_for(&start_obj)
                .or_else(|| window_id.and_then(|wid| self.resolve_window(Some(wid)).ok()))
                .or_else(|| self.collect_windows().into_iter().next())
                .ok_or_else(|| "no open FerroUI top-level window".to_owned())?;
            let ctx = ElementInfoContext::new(&top, true);
            let mut css_cache = HashMap::new();
            let matched = eval_selector_on_subtree(
                selector,
                &top,
                &start_obj,
                inspect_tree,
                limit.saturating_add(1),
                &ctx,
                &mut css_cache,
            )?;
            let shared = Inspector::shared();
            let mut inspector = shared.borrow_mut();
            let win_id = inspector.node_id(&top);
            return Ok(matched
                .into_iter()
                .filter_map(|obj| {
                    if inspector.node_id(&obj) == rid {
                        return None;
                    }
                    Some(element_info(&mut inspector, &top, win_id, &obj, &ctx, None))
                })
                .take(limit)
                .collect());
        }
        let windows = match window_id {
            Some(id) => {
                let root = self.resolve_window(Some(id))?;
                self.collect_window_with_popups(root)
            }
            None => self.collect_windows(),
        };
        if windows.is_empty() {
            return Ok(Vec::new());
        }
        let mut matches = Vec::new();
        let mut css_cache = HashMap::new();
        for top in windows {
            let remaining = limit.saturating_sub(matches.len());
            if remaining == 0 {
                break;
            }
            let start_obj = top.clone().upcast::<FerroObject>();
            let ctx = ElementInfoContext::new(&top, true);
            let matched = eval_selector_on_subtree(
                selector,
                &top,
                &start_obj,
                inspect_tree,
                remaining,
                &ctx,
                &mut css_cache,
            )?;
            let shared = Inspector::shared();
            let mut inspector = shared.borrow_mut();
            let win_id = inspector.node_id(&top);
            for obj in matched {
                matches.push(element_info(&mut inspector, &top, win_id, &obj, &ctx, None));
                if matches.len() >= limit {
                    return Ok(matches);
                }
            }
        }
        Ok(matches)
    }

    fn invoke_pattern(
        &self,
        object: &Ref<FerroObject>,
        pattern: AutomationPattern,
    ) -> std::result::Result<(), String> {
        if matches!(pattern, AutomationPattern::ScrollIntoView) {
            let visual = Inspector::visual_object(object);
            if let Some(control) = visual.cast::<Control>() {
                control.bring_into_view();
                return Ok(());
            }
            return Err("node is not a Control for ScrollIntoView".to_owned());
        }
        let peer = Inspector::peer(object)?;
        let unsupported = || "automation pattern not supported by this element".to_owned();
        match pattern {
            AutomationPattern::Invoke => peer
                .get_provider::<dyn IInvokeProvider>()
                .ok_or_else(unsupported)?
                .invoke()
                .map_err(|e| ControlAutomationError::from(e).to_string()),
            AutomationPattern::Toggle => peer
                .get_provider::<dyn IToggleProvider>()
                .ok_or_else(unsupported)?
                .toggle()
                .map_err(|e| e.to_string()),
            AutomationPattern::Expand => peer
                .get_provider::<dyn IExpandCollapseProvider>()
                .ok_or_else(unsupported)?
                .expand()
                .map_err(|e| e.to_string()),
            AutomationPattern::Collapse => peer
                .get_provider::<dyn IExpandCollapseProvider>()
                .ok_or_else(unsupported)?
                .collapse()
                .map_err(|e| e.to_string()),
            AutomationPattern::Select => peer
                .get_provider::<dyn ISelectionItemProvider>()
                .ok_or_else(unsupported)?
                .select()
                .map_err(|e| e.to_string()),
            AutomationPattern::AddToSelection => peer
                .get_provider::<dyn ISelectionItemProvider>()
                .ok_or_else(unsupported)?
                .add_to_selection()
                .map_err(|e| e.to_string()),
            AutomationPattern::RemoveFromSelection => peer
                .get_provider::<dyn ISelectionItemProvider>()
                .ok_or_else(unsupported)?
                .remove_from_selection()
                .map_err(|e| e.to_string()),
            AutomationPattern::SetValue { value } => {
                if !self.allow_property_writes {
                    return Err("property writes are disabled".to_owned());
                }
                let provider = peer
                    .get_provider::<dyn IValueProvider>()
                    .ok_or_else(unsupported)?;
                if provider.is_read_only() {
                    return Err("value provider is read-only".to_owned());
                }
                provider.set_value(Some(&value)).map_err(|e| e.to_string())
            }
            AutomationPattern::SetRangeValue { value } => {
                if !self.allow_property_writes {
                    return Err("property writes are disabled".to_owned());
                }
                let provider = peer
                    .get_provider::<dyn IRangeValueProvider>()
                    .ok_or_else(unsupported)?;
                if provider.is_read_only() {
                    return Err("range value provider is read-only".to_owned());
                }
                provider.set_value(value).map_err(|e| e.to_string())
            }
            AutomationPattern::ScrollIntoView => Ok(()),
        }
    }

    fn dispatch_input(
        &self,
        top: &Ref<TopLevel>,
        node_id: Option<NodeId>,
        input: InputCommand,
    ) -> std::result::Result<(), String> {
        if let Some(id) = node_id {
            if matches!(
                input,
                InputCommand::KeyDown { .. }
                    | InputCommand::KeyUp { .. }
                    | InputCommand::KeyPress { .. }
                    | InputCommand::KeyChord { .. }
                    | InputCommand::TextInput { .. }
            ) {
                let obj = Inspector::shared().borrow().resolve(id)?;
                if let Some(el) = Inspector::visual_object(&obj).cast::<InputElement>() {
                    let _ = el.focus();
                }
            }
        }
        let timestamp = Dispatcher::ui_thread().now().max(0) as u64;
        let root = top.input_root();
        match input {
            InputCommand::MouseMove {
                position,
                modifiers,
                buttons_mask,
            } => {
                let mut raw_mods = to_raw_modifiers(modifiers);
                if buttons_mask & 1 != 0 {
                    raw_mods |= RawInputModifiers::LEFT_MOUSE_BUTTON;
                }
                if buttons_mask & 2 != 0 {
                    raw_mods |= RawInputModifiers::RIGHT_MOUSE_BUTTON;
                }
                if buttons_mask & 4 != 0 {
                    raw_mods |= RawInputModifiers::MIDDLE_MOUSE_BUTTON;
                }
                dispatch_raw(
                    top,
                    Rc::new(RawPointerEventArgs::new(
                        MouseDevice::primary(),
                        timestamp,
                        root,
                        RawPointerEventType::Move,
                        Point::new(position.x, position.y),
                        raw_mods,
                    )),
                );
            }
            InputCommand::MouseDown {
                position,
                button,
                modifiers,
            } => {
                let (down, _, btn_mod) = mouse_button_parts(button);
                dispatch_raw(
                    top,
                    Rc::new(RawPointerEventArgs::new(
                        MouseDevice::primary(),
                        timestamp,
                        root,
                        down,
                        Point::new(position.x, position.y),
                        to_raw_modifiers(modifiers) | btn_mod,
                    )),
                );
            }
            InputCommand::MouseUp {
                position,
                button,
                modifiers,
            } => {
                let (_, up, _) = mouse_button_parts(button);
                dispatch_raw(
                    top,
                    Rc::new(RawPointerEventArgs::new(
                        MouseDevice::primary(),
                        timestamp,
                        root,
                        up,
                        Point::new(position.x, position.y),
                        to_raw_modifiers(modifiers),
                    )),
                );
            }
            InputCommand::MouseClick {
                position,
                button,
                count,
                modifiers,
            } => {
                let (down, up, btn_mod) = mouse_button_parts(button);
                let base_mods = to_raw_modifiers(modifiers);
                let pt = Point::new(position.x, position.y);
                let mouse = MouseDevice::primary();
                dispatch_raw(
                    top,
                    Rc::new(RawPointerEventArgs::new(
                        mouse.clone(),
                        timestamp,
                        root.clone(),
                        RawPointerEventType::Move,
                        pt,
                        base_mods,
                    )),
                );
                for i in 0..count.max(1) {
                    let ts = timestamp.saturating_add(u64::from(i) * 40 + 4);
                    dispatch_raw(
                        top,
                        Rc::new(RawPointerEventArgs::new(
                            mouse.clone(),
                            ts,
                            root.clone(),
                            down,
                            pt,
                            base_mods | btn_mod,
                        )),
                    );
                    dispatch_raw(
                        top,
                        Rc::new(RawPointerEventArgs::new(
                            mouse.clone(),
                            ts.saturating_add(12),
                            root.clone(),
                            up,
                            pt,
                            base_mods,
                        )),
                    );
                }
            }
            InputCommand::MouseDrag {
                from,
                to,
                button,
                steps,
                modifiers,
            } => {
                let (down, up, btn_mod) = mouse_button_parts(button);
                let base_mods = to_raw_modifiers(modifiers);
                let steps = steps.max(1);
                let mouse = MouseDevice::primary();
                let start_pt = Point::new(from.x, from.y);
                dispatch_raw(
                    top,
                    Rc::new(RawPointerEventArgs::new(
                        mouse.clone(),
                        timestamp,
                        root.clone(),
                        RawPointerEventType::Move,
                        start_pt,
                        base_mods,
                    )),
                );
                dispatch_raw(
                    top,
                    Rc::new(RawPointerEventArgs::new(
                        mouse.clone(),
                        timestamp.saturating_add(4),
                        root.clone(),
                        down,
                        start_pt,
                        base_mods | btn_mod,
                    )),
                );
                for s in 1..=steps {
                    let t = f64::from(s) / f64::from(steps);
                    let pt = Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
                    dispatch_raw(
                        top,
                        Rc::new(RawPointerEventArgs::new(
                            mouse.clone(),
                            timestamp.saturating_add(4 + u64::from(s) * 12),
                            root.clone(),
                            RawPointerEventType::Move,
                            pt,
                            base_mods | btn_mod,
                        )),
                    );
                }
                dispatch_raw(
                    top,
                    Rc::new(RawPointerEventArgs::new(
                        mouse,
                        timestamp.saturating_add(16 + u64::from(steps) * 12),
                        root,
                        up,
                        Point::new(to.x, to.y),
                        base_mods,
                    )),
                );
            }
            InputCommand::MouseWheel {
                position,
                delta_x,
                delta_y,
                modifiers,
            } => {
                dispatch_raw(
                    top,
                    Rc::new(RawMouseWheelEventArgs::new(
                        MouseDevice::primary(),
                        timestamp,
                        root,
                        Point::new(position.x, position.y),
                        Vector::new(delta_x, delta_y),
                        to_raw_modifiers(modifiers),
                    )),
                );
            }
            InputCommand::KeyDown {
                key,
                physical_key,
                modifiers,
                device,
            } => {
                let parsed_key = parse_key(&key)?;
                let parsed_phys = parse_physical_key(physical_key.as_deref(), &key);
                let kb = keyboard_device()?;
                dispatch_raw(
                    top,
                    Rc::new(RawKeyEventArgs::new(
                        kb,
                        timestamp,
                        root,
                        RawKeyEventType::KeyDown,
                        parsed_key,
                        to_raw_modifiers(modifiers),
                        parsed_phys,
                        None,
                        to_key_device_type(device),
                    )),
                );
            }
            InputCommand::KeyUp {
                key,
                physical_key,
                modifiers,
                device,
            } => {
                let parsed_key = parse_key(&key)?;
                let parsed_phys = parse_physical_key(physical_key.as_deref(), &key);
                let kb = keyboard_device()?;
                dispatch_raw(
                    top,
                    Rc::new(RawKeyEventArgs::new(
                        kb,
                        timestamp,
                        root,
                        RawKeyEventType::KeyUp,
                        parsed_key,
                        to_raw_modifiers(modifiers),
                        parsed_phys,
                        None,
                        to_key_device_type(device),
                    )),
                );
            }
            InputCommand::KeyPress {
                key,
                physical_key,
                modifiers,
                device,
            } => {
                let parsed_key = parse_key(&key)?;
                let parsed_phys = parse_physical_key(physical_key.as_deref(), &key);
                let kb = keyboard_device()?;
                let raw_mods = to_raw_modifiers(modifiers);
                let dev_ty = to_key_device_type(device);
                dispatch_raw(
                    top,
                    Rc::new(RawKeyEventArgs::new(
                        kb.clone(),
                        timestamp,
                        root.clone(),
                        RawKeyEventType::KeyDown,
                        parsed_key,
                        raw_mods,
                        parsed_phys,
                        None,
                        dev_ty,
                    )),
                );
                dispatch_raw(
                    top,
                    Rc::new(RawKeyEventArgs::new(
                        kb,
                        timestamp.saturating_add(8),
                        root,
                        RawKeyEventType::KeyUp,
                        parsed_key,
                        raw_mods,
                        parsed_phys,
                        None,
                        dev_ty,
                    )),
                );
            }
            InputCommand::KeyChord { gesture, device } => {
                let parsed = KeyGesture::parse(&gesture).map_err(|e| e.to_string())?;
                if parsed.key() == Key::None {
                    return Err(format!("key gesture '{gesture}' has no key"));
                }
                let kb = keyboard_device()?;
                let raw_mods = RawInputModifiers::from_bits_truncate(parsed.key_modifiers().bits());
                let dev_ty = to_key_device_type(device);
                for (i, kind) in [RawKeyEventType::KeyDown, RawKeyEventType::KeyUp].into_iter().enumerate() {
                    dispatch_raw(
                        top,
                        Rc::new(RawKeyEventArgs::new(
                            kb.clone(),
                            timestamp.saturating_add(i as u64 * 8),
                            root.clone(),
                            kind,
                            parsed.key(),
                            raw_mods,
                            PhysicalKey::None,
                            None,
                            dev_ty,
                        )),
                    );
                }
            }
            InputCommand::TextInput { text } => {
                let kb = keyboard_device()?;
                dispatch_raw(
                    top,
                    Rc::new(RawTextInputEventArgs::new(kb, timestamp, root, &text)),
                );
            }
            InputCommand::TouchSequence { contacts } => {
                let touch: Rc<dyn IInputDevice> = TOUCH_DEVICE.with(|slot| {
                    slot.borrow_mut().get_or_insert_with(TouchDevice::new).clone()
                });
                for (i, contact) in contacts.iter().enumerate() {
                    let ev_type = match contact.phase {
                        TouchPhase::Begin => RawPointerEventType::TouchBegin,
                        TouchPhase::Update => RawPointerEventType::TouchUpdate,
                        TouchPhase::End => RawPointerEventType::TouchEnd,
                        TouchPhase::Cancel => RawPointerEventType::TouchCancel,
                    };
                    let mut raw_point = RawPointerPoint::new();
                    raw_point.position = Point::new(contact.position.x, contact.position.y);
                    raw_point.pressure = contact.pressure;
                    raw_point.set_contact_rect(Rect::new(
                        contact.position.x - contact.contact_width * 0.5,
                        contact.position.y - contact.contact_height * 0.5,
                        contact.contact_width,
                        contact.contact_height,
                    ));
                    dispatch_raw(
                        top,
                        Rc::new(RawTouchEventArgs::with_point(
                            touch.clone(),
                            timestamp.saturating_add(i as u64 * 12),
                            root.clone(),
                            ev_type,
                            raw_point,
                            RawInputModifiers::NONE,
                            contact.id,
                        )),
                    );
                }
            }
            InputCommand::PenSequence {
                pointer_id,
                samples,
            } => {
                let pen: Rc<dyn IInputDevice> = PEN_DEVICE.with(|slot| {
                    slot.borrow_mut().get_or_insert_with(|| PenDevice::new(true)).clone()
                });
                for (i, sample) in samples.iter().enumerate() {
                    let mut raw_point = RawPointerPoint::new();
                    raw_point.position = Point::new(sample.position.x, sample.position.y);
                    raw_point.pressure = sample.pressure;
                    raw_point.x_tilt = sample.x_tilt;
                    raw_point.y_tilt = sample.y_tilt;
                    raw_point.twist = sample.twist;
                    raw_point.set_contact_rect(Rect::new(
                        sample.position.x - 2.0,
                        sample.position.y - 2.0,
                        4.0,
                        4.0,
                    ));
                    let mut mods = RawInputModifiers::NONE;
                    if sample.barrel_button {
                        mods |= RawInputModifiers::PEN_BARREL_BUTTON;
                    }
                    if sample.eraser {
                        mods |= RawInputModifiers::PEN_ERASER;
                    }
                    if sample.inverted {
                        mods |= RawInputModifiers::PEN_INVERTED;
                    }
                    let ev_type = match sample.phase {
                        PenPhase::Hover => RawPointerEventType::Move,
                        PenPhase::Down => {
                            mods |= RawInputModifiers::LEFT_MOUSE_BUTTON;
                            RawPointerEventType::LeftButtonDown
                        }
                        PenPhase::Move => {
                            mods |= RawInputModifiers::LEFT_MOUSE_BUTTON;
                            RawPointerEventType::Move
                        }
                        PenPhase::Up => RawPointerEventType::LeftButtonUp,
                    };
                    let args = Rc::new(RawPointerEventArgs::with_point(
                        pen.clone(),
                        timestamp.saturating_add(i as u64 * 8),
                        root.clone(),
                        ev_type,
                        raw_point,
                        mods,
                    ));
                    args.set_raw_pointer_id(pointer_id);
                    dispatch_raw(top, args);
                }
            }
            InputCommand::GamepadPress { button, remote } => {
                let (key_name, phys_name) = button.key_mapping();
                let key = parse_key(key_name)?;
                let phys = parse_physical_key(Some(phys_name), key_name);
                let kb = keyboard_device()?;
                let dev_ty = if remote {
                    KeyDeviceType::Remote
                } else {
                    KeyDeviceType::Gamepad
                };
                for (i, kind) in [RawKeyEventType::KeyDown, RawKeyEventType::KeyUp].into_iter().enumerate() {
                    dispatch_raw(
                        top,
                        Rc::new(RawKeyEventArgs::new(
                            kb.clone(),
                            timestamp.saturating_add(i as u64 * 12),
                            root.clone(),
                            kind,
                            key,
                            RawInputModifiers::NONE,
                            phys,
                            None,
                            dev_ty,
                        )),
                    );
                }
            }
        }
        Ok(())
    }
}

fn dispatch_raw(top: &TopLevel, args: Rc<dyn IRawInputEventArgs>) {
    if let Some(platform) = top.platform_impl() {
        if let Some(input) = platform.input() {
            ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*input, platform.window_id(), &args);
            return;
        }
    }
    if let Some(manager) = InputManager::instance() {
        manager.process_input(args);
    }
}

fn keyboard_device() -> std::result::Result<Rc<dyn IInputDevice>, String> {
    if let Some(kb) = FerroLocator::current().get_service::<dyn IKeyboardDevice>() {
        return Ok(kb);
    }
    KeyboardDevice::instance()
        .map(|kb| kb as Rc<dyn IInputDevice>)
        .ok_or_else(|| "keyboard device is unavailable".to_owned())
}

fn parse_key(name: &str) -> std::result::Result<Key, String> {
    let normalized = match name {
        "ArrowUp" => "Up",
        "ArrowDown" => "Down",
        "ArrowLeft" => "Left",
        "ArrowRight" => "Right",
        " " => "Space",
        "Backspace" => "Back",
        "Control" => "LeftCtrl",
        "Shift" => "LeftShift",
        "Alt" => "LeftAlt",
        "Meta" => "LWin",
        "-" | "_" => "OemMinus",
        "=" | "+" => "OemPlus",
        "[" | "{" => "OemOpenBrackets",
        "]" | "}" => "OemCloseBrackets",
        "\\" | "|" => "OemPipe",
        ";" | ":" => "OemSemicolon",
        "'" | "\"" => "OemQuotes",
        "," | "<" => "OemComma",
        "." | ">" => "OemPeriod",
        "/" | "?" => "OemQuestion",
        "`" | "~" => "OemTilde",
        other => other,
    };
    let digit;
    let candidate = if normalized.len() == 1 && normalized.as_bytes()[0].is_ascii_digit() {
        digit = format!("D{normalized}");
        digit.as_str()
    } else {
        normalized
    };
    Key::parse(candidate)
        .or_else(|_| Key::parse(&candidate.to_uppercase()))
        .map_err(|_| format!("unsupported key '{name}'"))
}

fn parse_physical_key(explicit: Option<&str>, fallback: &str) -> PhysicalKey {
    explicit
        .and_then(|s| PhysicalKey::parse(s).ok())
        .or_else(|| PhysicalKey::parse(fallback).ok())
        .unwrap_or(PhysicalKey::None)
}

fn to_key_device_type(kind: KeyDeviceKind) -> KeyDeviceType {
    match kind {
        KeyDeviceKind::Keyboard => KeyDeviceType::Keyboard,
        KeyDeviceKind::Gamepad => KeyDeviceType::Gamepad,
        KeyDeviceKind::Remote => KeyDeviceType::Remote,
    }
}

fn to_raw_modifiers(m: Modifiers) -> RawInputModifiers {
    let mut out = RawInputModifiers::NONE;
    if m.alt {
        out |= RawInputModifiers::ALT;
    }
    if m.ctrl {
        out |= RawInputModifiers::CONTROL;
    }
    if m.shift {
        out |= RawInputModifiers::SHIFT;
    }
    if m.meta {
        out |= RawInputModifiers::META;
    }
    out
}

fn mouse_button_parts(button: MouseButton) -> (RawPointerEventType, RawPointerEventType, RawInputModifiers) {
    match button {
        MouseButton::Left => (
            RawPointerEventType::LeftButtonDown,
            RawPointerEventType::LeftButtonUp,
            RawInputModifiers::LEFT_MOUSE_BUTTON,
        ),
        MouseButton::Right => (
            RawPointerEventType::RightButtonDown,
            RawPointerEventType::RightButtonUp,
            RawInputModifiers::RIGHT_MOUSE_BUTTON,
        ),
        MouseButton::Middle => (
            RawPointerEventType::MiddleButtonDown,
            RawPointerEventType::MiddleButtonUp,
            RawInputModifiers::MIDDLE_MOUSE_BUTTON,
        ),
        MouseButton::XButton1 => (
            RawPointerEventType::XButton1Down,
            RawPointerEventType::XButton1Up,
            RawInputModifiers::X_BUTTON_1_MOUSE_BUTTON,
        ),
        MouseButton::XButton2 => (
            RawPointerEventType::XButton2Down,
            RawPointerEventType::XButton2Up,
            RawInputModifiers::X_BUTTON_2_MOUSE_BUTTON,
        ),
    }
}

fn to_inspect_tree(tree: TreeKind) -> InspectTreeKind {
    match tree {
        TreeKind::Visual => InspectTreeKind::Visual,
        TreeKind::Logical => InspectTreeKind::Logical,
        TreeKind::Automation => InspectTreeKind::Automation,
    }
}

fn top_level_for(object: &Ref<FerroObject>) -> Option<Ref<TopLevel>> {
    let visual = Inspector::visual_object(object).cast::<Visual>()?;
    TopLevel::get_top_level(Some(&visual))
}

fn window_info(inspector: &mut Inspector, top: &Ref<TopLevel>) -> WindowInfo {
    let node_id = inspector.node_id(top);
    let bounds = top.bounds();
    let window = top.cast::<Window>();
    let state = window.as_ref().map(|w| match w.window_state() {
        WindowState::Normal => WindowStateDto::Normal,
        WindowState::Minimized => WindowStateDto::Minimized,
        WindowState::Maximized => WindowStateDto::Maximized,
        WindowState::FullScreen => WindowStateDto::FullScreen,
    });
    let screen_pt = top.point_to_screen(Point::new(0.0, 0.0));
    #[cfg(not(target_arch = "wasm32"))]
    let pid = Some(std::process::id());
    #[cfg(target_arch = "wasm32")]
    let pid = None;
    let is_popup = top.cast::<ferroui_controls::primitives::PopupRoot>().is_some();
    WindowInfo {
        node_id,
        type_name: top.get_type().name().to_owned(),
        title: window.as_ref().and_then(|w| w.title()),
        name: top.name(),
        bounds: RectF::new(bounds.x, bounds.y, bounds.width, bounds.height),
        scale: top.render_scaling(),
        is_active: window.as_ref().is_none_or(|w| w.is_active()),
        is_visible: top.is_effectively_visible(),
        state,
        pid,
        screen_origin: Some(crate::protocol::PointF::new(
            f64::from(screen_pt.x),
            f64::from(screen_pt.y),
        )),
        is_popup,
    }
}

fn visual_bounds_in(visual: &Visual, top: &TopLevel) -> RectF {
    let size = visual.bounds();
    if let Some(origin) = visual.translate_point(Point::new(0.0, 0.0), top) {
        RectF::new(origin.x, origin.y, size.width, size.height)
    } else {
        RectF::new(size.x, size.y, size.width, size.height)
    }
}

struct ElementInfoContext {
    focused_obj: Option<Ref<FerroObject>>,
    viewport: Rect,
    compute_hit_point: bool,
}

impl ElementInfoContext {
    fn new(top: &Ref<TopLevel>, compute_hit_point: bool) -> Self {
        Self {
            focused_obj: top
                .focus_manager()
                .get_focused_element()
                .map(|f| f.upcast::<FerroObject>()),
            viewport: top.bounds(),
            compute_hit_point,
        }
    }
}

fn control_type_name(ct: AutomationControlType) -> &'static str {
    match ct {
        AutomationControlType::None => "None",
        AutomationControlType::Button => "Button",
        AutomationControlType::Calendar => "Calendar",
        AutomationControlType::CheckBox => "CheckBox",
        AutomationControlType::ComboBox => "ComboBox",
        AutomationControlType::ComboBoxItem => "ComboBoxItem",
        AutomationControlType::Edit => "Edit",
        AutomationControlType::Hyperlink => "Hyperlink",
        AutomationControlType::Image => "Image",
        AutomationControlType::ListItem => "ListItem",
        AutomationControlType::List => "List",
        AutomationControlType::Menu => "Menu",
        AutomationControlType::MenuBar => "MenuBar",
        AutomationControlType::MenuItem => "MenuItem",
        AutomationControlType::ProgressBar => "ProgressBar",
        AutomationControlType::RadioButton => "RadioButton",
        AutomationControlType::ScrollBar => "ScrollBar",
        AutomationControlType::Slider => "Slider",
        AutomationControlType::Spinner => "Spinner",
        AutomationControlType::StatusBar => "StatusBar",
        AutomationControlType::Tab => "Tab",
        AutomationControlType::TabItem => "TabItem",
        AutomationControlType::Text => "Text",
        AutomationControlType::ToolBar => "ToolBar",
        AutomationControlType::ToolTip => "ToolTip",
        AutomationControlType::Tree => "Tree",
        AutomationControlType::TreeItem => "TreeItem",
        AutomationControlType::Custom => "Custom",
        AutomationControlType::Group => "Group",
        AutomationControlType::Thumb => "Thumb",
        AutomationControlType::DataGrid => "DataGrid",
        AutomationControlType::DataItem => "DataItem",
        AutomationControlType::Document => "Document",
        AutomationControlType::SplitButton => "SplitButton",
        AutomationControlType::Window => "Window",
        AutomationControlType::Pane => "Pane",
        AutomationControlType::Header => "Header",
        AutomationControlType::HeaderItem => "HeaderItem",
        AutomationControlType::Table => "Table",
        AutomationControlType::TitleBar => "TitleBar",
        AutomationControlType::Separator => "Separator",
        AutomationControlType::Expander => "Expander",
        AutomationControlType::ScrollViewer => "ScrollViewer",
    }
}

fn contains_ascii_icase(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.len() > h.len() {
        return false;
    }
    h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

fn element_info(
    inspector: &mut Inspector,
    top: &Ref<TopLevel>,
    window_id: NodeId,
    object: &Ref<FerroObject>,
    ctx: &ElementInfoContext,
    child_count_override: Option<usize>,
) -> ElementInfo {
    let node_id = inspector.node_id(object);
    let visual_obj = Inspector::visual_object(object);
    let styled = visual_obj.cast::<StyledElement>();
    let visual = visual_obj.cast::<Visual>();
    let control = visual_obj.cast::<Control>();
    let peer = Inspector::peer(object).ok();

    let name = styled.as_ref().and_then(|s| s.name());
    let automation_id = styled
        .as_ref()
        .and_then(|s| AutomationProperties::get_automation_id(s))
        .filter(|s| !s.is_empty())
        .or_else(|| peer.as_ref().and_then(|p| p.get_automation_id()).filter(|s| !s.is_empty()));
    let automation_name = peer
        .as_ref()
        .map(|p| p.get_name())
        .filter(|s| !s.is_empty());
    let role = peer.as_ref().map(|p| {
        let aria = ferroui_inspect::target::aria_role_for_peer(p);
        if !aria.is_empty() {
            aria.to_owned()
        } else {
            control_type_name(p.get_automation_control_type()).to_owned()
        }
    });

    let is_password = is_password_object_self(&visual_obj);
    let redact_password = is_password || should_redact_password_node(&visual_obj);

    let value = if redact_password {
        None
    } else if let Some(tb) = visual_obj.cast::<TextBox>() {
        Some(
            peer.as_ref()
                .and_then(|p| p.get_provider::<dyn IValueProvider>())
                .and_then(|v| v.value())
                .unwrap_or_else(|| tb.text().unwrap_or_default()),
        )
    } else {
        peer.as_ref()
            .and_then(|p| p.get_provider::<dyn IValueProvider>())
            .and_then(|v| v.value())
    };

    let text = if redact_password {
        if visual_obj.cast::<TextBox>().is_some() {
            Some(String::new())
        } else {
            None
        }
    } else if let Some(tb) = visual_obj.cast::<TextBox>() {
        Some(tb.text().unwrap_or_default())
    } else {
        visual_obj
            .cast::<TextBlock>()
            .and_then(|tb| tb.text())
            .or_else(|| value.clone())
            .or_else(|| automation_name.clone())
    };

    let classes = styled
        .as_ref()
        .map(|s| s.classes().snapshot().to_vec())
        .unwrap_or_default();

    let bounds = visual
        .as_ref()
        .map(|v| visual_bounds_in(v, top))
        .unwrap_or_default();
    let visible = visual.as_ref().is_some_and(|v| v.is_effectively_visible());
    let enabled = control
        .as_ref()
        .is_none_or(|c| c.is_effectively_enabled());
    let focused = ctx
        .focused_obj
        .as_ref()
        .is_some_and(|f| *f == visual_obj);

    let checked = peer
        .as_ref()
        .and_then(|p| p.get_provider::<dyn IToggleProvider>())
        .map(|t| t.toggle_state() == ToggleState::On);
    let selected = peer
        .as_ref()
        .and_then(|p| p.get_provider::<dyn ISelectionItemProvider>())
        .map(|s| s.is_selected());
    let expanded = peer
        .as_ref()
        .and_then(|p| p.get_provider::<dyn IExpandCollapseProvider>())
        .map(|e| matches!(e.expand_collapse_state(), ExpandCollapseState::Expanded | ExpandCollapseState::PartiallyExpanded));
    let range_value = peer
        .as_ref()
        .and_then(|p| p.get_provider::<dyn IRangeValueProvider>())
        .map(|r| r.value());

    let (hittable, hit_point) = if ctx.compute_hit_point {
        let hp = if let Some(v) = &visual {
            if visible && !bounds.is_empty() {
                find_verified_hit_point(top, v, bounds, ctx.viewport, inspector, object)
            } else {
                None
            }
        } else {
            None
        };
        (hp.is_some(), hp)
    } else {
        let in_viewport = visible
            && !bounds.is_empty()
            && bounds.right() > 0.0
            && bounds.bottom() > 0.0
            && bounds.x < ctx.viewport.width
            && bounds.y < ctx.viewport.height;
        (in_viewport, None)
    };

    let child_count = child_count_override
        .unwrap_or_else(|| inspector.children(object, InspectTreeKind::Visual).len());

    ElementInfo {
        node_id,
        window_id,
        type_name: visual_obj.get_type().name().to_owned(),
        name,
        automation_id,
        automation_name,
        role,
        text,
        classes,
        bounds,
        visible,
        enabled,
        focused,
        checked,
        selected,
        expanded,
        value,
        range_value,
        hittable,
        hit_point,
        is_password,
        child_count,
    }
}

fn is_password_content_type(ct: TextInputContentType) -> bool {
    matches!(
        ct,
        TextInputContentType::Password
            | TextInputContentType::NewPassword
            | TextInputContentType::Pin
    )
}

fn is_sensitive_password_property(name: &str) -> bool {
    let base = name.rsplit('.').next().unwrap_or(name);
    matches!(base, "Text" | "PreeditText" | "SelectedText" | "Value")
}

fn is_password_protection_property(name: &str) -> bool {
    let base = name.rsplit('.').next().unwrap_or(name);
    matches!(
        base,
        "PasswordChar" | "RevealPassword" | "ContentType" | "InputScopeNames"
    )
}

fn is_password_styled_self(element: &Ref<StyledElement>) -> bool {
    if element.get_type().name().contains("Password")
        || element
            .cast::<TextBox>()
            .is_some_and(|tb| tb.password_char() != '\0')
    {
        return true;
    }
    if element.cast::<TextPresenter>().is_none() {
        if let Some(prop) =
            FerroPropertyRegistry::instance().find_registered(element.get_type(), "PasswordChar")
        {
            if element
                .get_value_untyped(prop)
                .downcast_ref::<char>()
                .is_some_and(|&ch| ch != '\0')
            {
                return true;
            }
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

fn is_password_object_self(obj: &Ref<FerroObject>) -> bool {
    obj.cast::<StyledElement>()
        .is_some_and(|se| is_password_styled_self(&se))
}

fn should_redact_password_node(obj: &Ref<FerroObject>) -> bool {
    if obj
        .cast::<TextPresenter>()
        .is_some_and(|tp| tp.password_char() != '\0')
    {
        return true;
    }
    let Some(styled) = obj.cast::<StyledElement>() else {
        return false;
    };
    if is_password_styled_self(&styled)
        || is_password_content_type(TextInputOptions::get_effective_content_type(&styled))
    {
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

fn find_verified_hit_point(
    top: &Ref<TopLevel>,
    visual: &Ref<Visual>,
    bounds: RectF,
    viewport: ferroui_base::Rect,
    inspector: &mut Inspector,
    object: &Ref<FerroObject>,
) -> Option<crate::protocol::PointF> {
    let hits_visual = |pt: crate::protocol::PointF| -> bool {
        if pt.x < 0.0 || pt.y < 0.0 || pt.x >= viewport.width || pt.y >= viewport.height {
            return false;
        }
        top.input_hit_test_with(Point::new(pt.x, pt.y), false)
            .is_some_and(|hit| {
                let hit_v: &Visual = &hit;
                std::ptr::eq(hit_v, &**visual) || visual.is_visual_ancestor_of(hit_v)
            })
    };

    let center = bounds.center();
    if hits_visual(center) {
        return Some(center);
    }

    // For controls with transparent trailing regions (e.g. stretched CheckBox / RadioButton),
    // inspect immediate visual descendants (such as the check glyph or label presenter) and
    // left-edge anchor points to locate a genuine hit-testable pixel owned by this control.
    let left_probe = crate::protocol::PointF::new(
        bounds.x + (bounds.width * 0.15).clamp(4.0, 14.0),
        center.y,
    );
    if hits_visual(left_probe) {
        return Some(left_probe);
    }

    let mut queue = inspector.children(object, InspectTreeKind::Visual);
    let mut visited = 0usize;
    while let Some(child) = queue.pop() {
        visited += 1;
        if visited > 24 {
            break;
        }
        let cv_obj = Inspector::visual_object(&child);
        if let Some(cv) = cv_obj.cast::<Visual>() {
            if cv.is_effectively_visible() {
                let cb = visual_bounds_in(&cv, top);
                if !cb.is_empty() {
                    let cpt = cb.center();
                    if hits_visual(cpt) {
                        return Some(cpt);
                    }
                }
            }
        }
        if visited < 12 {
            queue.extend(inspector.children(&child, InspectTreeKind::Visual));
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn build_tree_node(
    inspector: &mut Inspector,
    top: &Ref<TopLevel>,
    window_id: NodeId,
    object: &Ref<FerroObject>,
    ctx: &ElementInfoContext,
    tree: InspectTreeKind,
    depth: usize,
    max_depth: usize,
    seen: &mut HashSet<NodeId>,
) -> TreeNode {
    let raw_children = if depth < max_depth {
        Some(inspector.children(object, tree))
    } else {
        None
    };
    let count_override = if matches!(tree, InspectTreeKind::Visual) {
        raw_children.as_ref().map(Vec::len)
    } else {
        None
    };
    let info = element_info(inspector, top, window_id, object, ctx, count_override);
    let mut children = Vec::new();
    if let Some(list) = raw_children {
        if seen.insert(info.node_id) {
            for child in list {
                children.push(build_tree_node(
                    inspector,
                    top,
                    window_id,
                    &child,
                    ctx,
                    tree,
                    depth + 1,
                    max_depth,
                    seen,
                ));
            }
        }
    }
    TreeNode { info, children }
}

fn build_flat_tree(
    inspector: &mut Inspector,
    top: &Ref<TopLevel>,
    window_id: NodeId,
    root: &Ref<FerroObject>,
    ctx: &ElementInfoContext,
    tree: InspectTreeKind,
    max_depth: usize,
) -> Vec<crate::protocol::FlatTreeNode> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut stack: Vec<(Option<usize>, usize, Ref<FerroObject>)> = vec![(None, 0, root.clone())];
    while let Some((parent, depth, obj)) = stack.pop() {
        let can_expand = depth < max_depth && out.len() < 20_000;
        let raw_children = if can_expand {
            Some(inspector.children(&obj, tree))
        } else {
            None
        };
        let count_override = if matches!(tree, InspectTreeKind::Visual) {
            raw_children.as_ref().map(Vec::len)
        } else {
            None
        };
        let info = element_info(inspector, top, window_id, &obj, ctx, count_override);
        let my_idx = out.len();
        let node_id = info.node_id;
        out.push(crate::protocol::FlatTreeNode { parent, info });
        if let Some(children) = raw_children {
            if seen.insert(node_id) {
                for child in children.into_iter().rev() {
                    stack.push((Some(my_idx), depth + 1, child));
                }
            }
        }
    }
    out
}

fn has_structural_selector(selector: &Selector) -> bool {
    match selector {
        Selector::Descendant { .. }
        | Selector::Child { .. }
        | Selector::AdjacentSibling { .. }
        | Selector::GeneralSibling { .. }
        | Selector::Nth { .. } => true,
        Selector::And { terms } | Selector::Or { terms } => {
            terms.iter().any(has_structural_selector)
        }
        Selector::Not { inner } => has_structural_selector(inner),
        _ => false,
    }
}

fn eval_sibling_combinator(
    sibling: (&Selector, &Selector, bool),
    top: &Ref<TopLevel>,
    root: &Ref<FerroObject>,
    tree: InspectTreeKind,
    limit: usize,
    ctx: &ElementInfoContext,
    css_cache: &mut HashMap<String, (Option<ferroui_base::styling::Selector>, bool)>,
) -> std::result::Result<Vec<Ref<FerroObject>>, String> {
    let (prev, next, adjacent_only) = sibling;
    let prev_matches =
        eval_selector_on_subtree(prev, top, root, tree, usize::MAX, ctx, css_cache)?;
    if prev_matches.is_empty() {
        return Ok(Vec::new());
    }
    let prev_ids: HashSet<NodeId> = {
        let shared = Inspector::shared();
        let mut insp = shared.borrow_mut();
        prev_matches.iter().map(|o| insp.node_id(o)).collect()
    };

    let (target_sel, nth_index) = match next {
        Selector::Nth { inner, index } => (inner.as_ref(), Some(*index)),
        other => (other, None),
    };
    let effective_limit = nth_index.map_or(limit, |i| i.saturating_add(1));

    let mut visited = HashSet::new();
    let mut stack = vec![root.clone()];
    let mut seen_out = HashSet::new();
    let mut out = Vec::new();
    let mut traversed = 0usize;

    while let Some(parent) = stack.pop() {
        if traversed >= 15_000 || out.len() >= effective_limit {
            break;
        }
        let pid = Inspector::shared().borrow_mut().node_id(&parent);
        if !visited.insert(pid) {
            continue;
        }
        traversed += 1;

        let kids = Inspector::shared().borrow().children(&parent, tree);
        let mut matched_prev_before = false;
        let mut prev_was_last = false;
        for kid in &kids {
            let kid_id = Inspector::shared().borrow_mut().node_id(kid);
            let eligible = if adjacent_only {
                prev_was_last
            } else {
                matched_prev_before
            };
            if eligible && !seen_out.contains(&kid_id) {
                let is_match = if has_structural_selector(target_sel) {
                    let found = eval_selector_on_subtree(
                        target_sel,
                        top,
                        kid,
                        tree,
                        1,
                        ctx,
                        css_cache,
                    )?;
                    found
                        .first()
                        .is_some_and(|f| Inspector::shared().borrow_mut().node_id(f) == kid_id)
                } else {
                    matches_node(target_sel, top, kid, ctx, css_cache)?
                };
                if is_match {
                    seen_out.insert(kid_id);
                    out.push(kid.clone());
                    if out.len() >= effective_limit {
                        break;
                    }
                }
            }
            let is_prev = prev_ids.contains(&kid_id);
            prev_was_last = is_prev;
            if is_prev {
                matched_prev_before = true;
            }
        }
        if out.len() >= effective_limit {
            break;
        }
        for child in kids.into_iter().rev() {
            stack.push(child);
        }
    }

    if let Some(idx) = nth_index {
        Ok(out.into_iter().nth(idx).into_iter().collect())
    } else {
        Ok(out)
    }
}

fn eval_selector_on_subtree(
    selector: &Selector,
    top: &Ref<TopLevel>,
    root: &Ref<FerroObject>,
    tree: InspectTreeKind,
    limit: usize,
    ctx: &ElementInfoContext,
    css_cache: &mut HashMap<String, (Option<ferroui_base::styling::Selector>, bool)>,
) -> std::result::Result<Vec<Ref<FerroObject>>, String> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    match selector {
        Selector::Nth { inner, index } => {
            let need = index.saturating_add(1);
            let all = eval_selector_on_subtree(inner, top, root, tree, need, ctx, css_cache)?;
            Ok(all.into_iter().nth(*index).into_iter().collect())
        }
        Selector::AdjacentSibling { prev, next } => eval_sibling_combinator(
            (prev, next, true),
            top,
            root,
            tree,
            limit,
            ctx,
            css_cache,
        ),
        Selector::GeneralSibling { prev, next } => eval_sibling_combinator(
            (prev, next, false),
            top,
            root,
            tree,
            limit,
            ctx,
            css_cache,
        ),
        Selector::Child { parent, child } => {
            let parents =
                eval_selector_on_subtree(parent, top, root, tree, usize::MAX, ctx, css_cache)?;
            let mut out = Vec::new();
            let mut seen = HashSet::new();
            if let Selector::Nth { inner, index } = child.as_ref() {
                let mut matched_kids = Vec::new();
                for p in parents {
                    let kids = Inspector::shared().borrow().children(&p, tree);
                    for kid in kids {
                        let id = Inspector::shared().borrow_mut().node_id(&kid);
                        if !seen.contains(&id)
                            && !has_structural_selector(inner)
                            && matches_node(inner, top, &kid, ctx, css_cache)?
                        {
                            seen.insert(id);
                            matched_kids.push(kid);
                            if matched_kids.len() > *index {
                                return Ok(matched_kids.into_iter().nth(*index).into_iter().collect());
                            }
                        }
                    }
                }
                return Ok(matched_kids.into_iter().nth(*index).into_iter().collect());
            }
            let child_structural = has_structural_selector(child);
            for p in parents {
                let kids = Inspector::shared().borrow().children(&p, tree);
                for kid in kids {
                    if !child_structural {
                        let id = Inspector::shared().borrow_mut().node_id(&kid);
                        if !seen.contains(&id) && matches_node(child, top, &kid, ctx, css_cache)? {
                            seen.insert(id);
                            out.push(kid);
                            if out.len() >= limit {
                                return Ok(out);
                            }
                        }
                    } else {
                        for found in
                            eval_selector_on_subtree(child, top, &kid, tree, limit, ctx, css_cache)?
                        {
                            let id = Inspector::shared().borrow_mut().node_id(&found);
                            if seen.insert(id) {
                                out.push(found);
                                if out.len() >= limit {
                                    return Ok(out);
                                }
                            }
                        }
                    }
                }
            }
            Ok(out)
        }
        Selector::Descendant { ancestor, child } => {
            let ancestors =
                eval_selector_on_subtree(ancestor, top, root, tree, usize::MAX, ctx, css_cache)?;
            let mut out = Vec::new();
            let mut seen = HashSet::new();
            if let Selector::Nth { inner, index } = child.as_ref() {
                let mut matched = Vec::new();
                for anc in ancestors {
                    let kids = Inspector::shared().borrow().children(&anc, tree);
                    for kid in kids {
                        let need = index.saturating_add(1).saturating_sub(matched.len());
                        if need == 0 {
                            break;
                        }
                        for found in
                            eval_selector_on_subtree(inner, top, &kid, tree, need, ctx, css_cache)?
                        {
                            let id = Inspector::shared().borrow_mut().node_id(&found);
                            if seen.insert(id) {
                                matched.push(found);
                                if matched.len() > *index {
                                    return Ok(matched.into_iter().nth(*index).into_iter().collect());
                                }
                            }
                        }
                    }
                }
                return Ok(matched.into_iter().nth(*index).into_iter().collect());
            }
            for anc in ancestors {
                let kids = Inspector::shared().borrow().children(&anc, tree);
                for kid in kids {
                    let rem = limit.saturating_sub(out.len());
                    if rem == 0 {
                        return Ok(out);
                    }
                    for found in
                        eval_selector_on_subtree(child, top, &kid, tree, rem, ctx, css_cache)?
                    {
                        let id = Inspector::shared().borrow_mut().node_id(&found);
                        if seen.insert(id) {
                            out.push(found);
                            if out.len() >= limit {
                                return Ok(out);
                            }
                        }
                    }
                }
            }
            Ok(out)
        }
        Selector::Or { terms } if has_structural_selector(selector) => {
            let mut out = Vec::new();
            let mut seen = HashSet::new();
            for term in terms {
                let rem = limit.saturating_sub(out.len());
                if rem == 0 {
                    break;
                }
                for found in eval_selector_on_subtree(term, top, root, tree, rem, ctx, css_cache)? {
                    let id = Inspector::shared().borrow_mut().node_id(&found);
                    if seen.insert(id) {
                        out.push(found);
                        if out.len() >= limit {
                            return Ok(out);
                        }
                    }
                }
            }
            Ok(out)
        }
        Selector::And { terms } if has_structural_selector(selector) => {
            let mut iter = terms.iter();
            let Some(first) = iter.next() else {
                return Ok(Vec::new());
            };
            let mut current =
                eval_selector_on_subtree(first, top, root, tree, usize::MAX, ctx, css_cache)?;
            for term in iter {
                if current.is_empty() {
                    break;
                }
                if has_structural_selector(term) {
                    let rhs = eval_selector_on_subtree(
                        term,
                        top,
                        root,
                        tree,
                        usize::MAX,
                        ctx,
                        css_cache,
                    )?;
                    let rhs_ids: HashSet<NodeId> = {
                        let shared = Inspector::shared();
                        let mut insp = shared.borrow_mut();
                        rhs.iter().map(|o| insp.node_id(o)).collect()
                    };
                    let shared = Inspector::shared();
                    let mut insp = shared.borrow_mut();
                    current.retain(|o| rhs_ids.contains(&insp.node_id(o)));
                } else {
                    let mut kept = Vec::with_capacity(current.len());
                    for obj in current {
                        if matches_node(term, top, &obj, ctx, css_cache)? {
                            kept.push(obj);
                        }
                    }
                    current = kept;
                }
            }
            current.truncate(limit);
            Ok(current)
        }
        Selector::Not { inner } if has_structural_selector(inner) => {
            let excluded =
                eval_selector_on_subtree(inner, top, root, tree, usize::MAX, ctx, css_cache)?;
            let excluded_ids: HashSet<NodeId> = {
                let shared = Inspector::shared();
                let mut insp = shared.borrow_mut();
                excluded.iter().map(|o| insp.node_id(o)).collect()
            };
            let mut visited = HashSet::new();
            let mut stack = vec![root.clone()];
            let mut out = Vec::new();
            let mut traversed = 0usize;
            while let Some(obj) = stack.pop() {
                if traversed >= 15_000 || out.len() >= limit {
                    break;
                }
                let id = Inspector::shared().borrow_mut().node_id(&obj);
                if !visited.insert(id) {
                    continue;
                }
                traversed += 1;
                if !excluded_ids.contains(&id) {
                    out.push(obj.clone());
                }
                let children = Inspector::shared().borrow().children(&obj, tree);
                for child in children.into_iter().rev() {
                    stack.push(child);
                }
            }
            Ok(out)
        }
        _ => {
            let mut visited = HashSet::new();
            let mut stack = vec![root.clone()];
            let mut out = Vec::new();
            let mut traversed = 0usize;
            while let Some(obj) = stack.pop() {
                if traversed >= 15_000 || out.len() >= limit {
                    break;
                }
                let id = Inspector::shared().borrow_mut().node_id(&obj);
                if !visited.insert(id) {
                    continue;
                }
                traversed += 1;
                if matches_node(selector, top, &obj, ctx, css_cache)? {
                    out.push(obj.clone());
                    if out.len() >= limit {
                        break;
                    }
                }
                let children = Inspector::shared().borrow().children(&obj, tree);
                for child in children.into_iter().rev() {
                    stack.push(child);
                }
            }
            Ok(out)
        }
    }
}

fn attr_value_matches(candidate: &str, op: AttrMatchOp, needle: &str, ci: bool) -> bool {
    match op {
        AttrMatchOp::Exists => true,
        AttrMatchOp::Equals => {
            if ci {
                candidate.to_lowercase() == needle.to_lowercase()
            } else {
                candidate == needle
            }
        }
        AttrMatchOp::Contains => {
            if needle.is_empty() {
                return false;
            }
            if ci {
                candidate.to_lowercase().contains(&needle.to_lowercase())
            } else {
                candidate.contains(needle)
            }
        }
        AttrMatchOp::StartsWith => {
            if needle.is_empty() {
                return false;
            }
            if ci {
                candidate.to_lowercase().starts_with(&needle.to_lowercase())
            } else {
                candidate.starts_with(needle)
            }
        }
        AttrMatchOp::EndsWith => {
            if needle.is_empty() {
                return false;
            }
            if ci {
                candidate.to_lowercase().ends_with(&needle.to_lowercase())
            } else {
                candidate.ends_with(needle)
            }
        }
        AttrMatchOp::WordMatch => {
            if needle.is_empty() || needle.chars().any(char::is_whitespace) {
                return false;
            }
            if ci {
                let low_needle = needle.to_lowercase();
                candidate
                    .split_whitespace()
                    .any(|w| w.to_lowercase() == low_needle)
            } else {
                candidate.split_whitespace().any(|w| w == needle)
            }
        }
        AttrMatchOp::DashMatch => {
            if ci {
                let low_c = candidate.to_lowercase();
                let low_n = needle.to_lowercase();
                low_c == low_n || low_c.strip_prefix(&low_n).is_some_and(|r| r.starts_with('-'))
            } else {
                candidate == needle
                    || candidate
                        .strip_prefix(needle)
                        .is_some_and(|r| r.starts_with('-'))
            }
        }
    }
}

fn node_attr_candidates(
    name: &str,
    object: &Ref<FerroObject>,
    visual_obj: &Ref<FerroObject>,
) -> Vec<String> {
    let mut vals = Vec::new();
    let styled = visual_obj.cast::<StyledElement>();
    let peer = Inspector::peer(object).ok();
    match name {
        "id" | "data-testid" | "data-test-id" | "data-test" | "automation-id"
        | "accessibility-id" => {
            if let Some(s) = &styled {
                if let Some(aid) = AutomationProperties::get_automation_id(s).filter(|v| !v.is_empty()) {
                    vals.push(aid);
                }
                if let Some(n) = s.name().filter(|v| !v.is_empty()) {
                    if !vals.contains(&n) {
                        vals.push(n);
                    }
                }
            }
            if let Some(p) = &peer {
                if let Some(aid) = p.get_automation_id().filter(|v| !v.is_empty()) {
                    if !vals.contains(&aid) {
                        vals.push(aid);
                    }
                }
            }
        }
        "name" => {
            if let Some(n) = styled.as_ref().and_then(|s| s.name()).filter(|v| !v.is_empty()) {
                vals.push(n);
            }
        }
        "aria-label" | "label" => {
            if let Some(p) = &peer {
                let n = p.get_name();
                if !n.is_empty() {
                    vals.push(n);
                }
            }
            if vals.is_empty() {
                vals = node_texts(object, visual_obj);
            }
        }
        "text" => {
            vals = node_texts(object, visual_obj);
        }
        "role" => {
            if let Some(p) = &peer {
                let aria = ferroui_inspect::target::aria_role_for_peer(p);
                if !aria.is_empty() {
                    vals.push(aria.to_owned());
                }
                let ct = control_type_name(p.get_automation_control_type()).to_owned();
                if !vals.iter().any(|v| v.eq_ignore_ascii_case(&ct)) {
                    vals.push(ct);
                }
            }
        }
        "type" | "data-ferroui-type" => {
            let mut ty = Some(visual_obj.get_type());
            while let Some(t) = ty {
                vals.push(t.name().to_owned());
                ty = t.base_type();
            }
        }
        "class" => {
            if let Some(s) = &styled {
                let classes = s.classes().snapshot();
                if !classes.is_empty() {
                    vals.push(classes.join(" "));
                }
            }
        }
        "value" => {
            if !should_redact_password_node(visual_obj) {
                if let Some(tb) = visual_obj.cast::<TextBox>() {
                    vals.push(tb.text().unwrap_or_default());
                } else if let Some(v) = peer
                    .as_ref()
                    .and_then(|p| p.get_provider::<dyn IValueProvider>())
                    .and_then(|vp| vp.value())
                {
                    vals.push(v);
                } else if let Some(rv) = peer
                    .as_ref()
                    .and_then(|p| p.get_provider::<dyn IRangeValueProvider>())
                    .map(|rp| rp.value())
                {
                    vals.push(rv.to_string());
                }
            }
        }
        "aria-disabled" => {
            let en = visual_obj
                .cast::<Control>()
                .is_none_or(|c| c.is_effectively_enabled());
            vals.push(if en { "false" } else { "true" }.to_owned());
        }
        "disabled" => {
            let en = visual_obj
                .cast::<Control>()
                .is_none_or(|c| c.is_effectively_enabled());
            if !en {
                vals.push("disabled".to_owned());
                vals.push(String::new());
            }
        }
        "aria-checked" => {
            if let Some(t) = peer
                .as_ref()
                .and_then(|p| p.get_provider::<dyn IToggleProvider>())
            {
                vals.push(
                    match t.toggle_state() {
                        ToggleState::On => "true",
                        ToggleState::Off => "false",
                        ToggleState::Indeterminate => "mixed",
                    }
                    .to_owned(),
                );
            }
        }
        "checked" => {
            if peer
                .as_ref()
                .and_then(|p| p.get_provider::<dyn IToggleProvider>())
                .is_some_and(|t| t.toggle_state() == ToggleState::On)
            {
                vals.push("checked".to_owned());
                vals.push(String::new());
            }
        }
        "aria-selected" => {
            if let Some(s) = peer
                .as_ref()
                .and_then(|p| p.get_provider::<dyn ISelectionItemProvider>())
            {
                vals.push(if s.is_selected() { "true" } else { "false" }.to_owned());
            }
        }
        "aria-expanded" => {
            if let Some(e) = peer
                .as_ref()
                .and_then(|p| p.get_provider::<dyn IExpandCollapseProvider>())
            {
                let exp = matches!(
                    e.expand_collapse_state(),
                    ExpandCollapseState::Expanded | ExpandCollapseState::PartiallyExpanded
                );
                vals.push(if exp { "true" } else { "false" }.to_owned());
            }
        }
        _ => {}
    }
    vals
}

fn css_selector_references_sensitive_password_property(selector: &str) -> bool {
    let bytes = selector.as_bytes();
    let mut i = 0usize;
    let mut in_quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                in_quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            in_quote = Some(b);
            i += 1;
            continue;
        }
        if b == b'[' {
            i += 1;
            let start = i;
            let mut bracket_quote: Option<u8> = None;
            while i < bytes.len() {
                let c = bytes[i];
                if let Some(q) = bracket_quote {
                    if c == b'\\' && i + 1 < bytes.len() {
                        i += 2;
                        continue;
                    }
                    if c == q {
                        bracket_quote = None;
                    }
                } else if c == b'"' || c == b'\'' {
                    bracket_quote = Some(c);
                } else if c == b']' {
                    break;
                }
                i += 1;
            }
            if i >= bytes.len() {
                return true;
            }
            let clause = &selector[start..i];
            let lhs = clause.split('=').next().unwrap_or(clause).trim();
            let lhs = lhs
                .trim_start_matches('(')
                .trim_end_matches(')')
                .trim();
            let prop = lhs.rsplit('.').next().unwrap_or(lhs).trim();
            if is_sensitive_password_property(prop) {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn matches_node(
    selector: &Selector,
    top: &Ref<TopLevel>,
    object: &Ref<FerroObject>,
    ctx: &ElementInfoContext,
    css_cache: &mut HashMap<String, (Option<ferroui_base::styling::Selector>, bool)>,
) -> std::result::Result<bool, String> {
    let visual_obj = Inspector::visual_object(object);
    match selector {
        Selector::Any => Ok(true),
        Selector::Id { value } => {
            if let Some(styled) = visual_obj.cast::<StyledElement>() {
                if styled.name().as_deref() == Some(value.as_str()) {
                    return Ok(true);
                }
                if AutomationProperties::get_automation_id(&styled).as_deref()
                    == Some(value.as_str())
                {
                    return Ok(true);
                }
            }
            if let Ok(peer) = Inspector::peer(object) {
                if peer.get_automation_id().as_deref() == Some(value.as_str()) {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Selector::Name { value } => {
            let styled_name = visual_obj.cast::<StyledElement>().and_then(|s| s.name());
            Ok(styled_name.as_deref() == Some(value.as_str()))
        }
        Selector::Text { value } => {
            let texts = node_texts(object, &visual_obj);
            Ok(texts.iter().any(|t| t == value))
        }
        Selector::TextContains { value } => {
            let texts = node_texts(object, &visual_obj);
            Ok(texts.iter().any(|t| contains_ascii_icase(t, value)))
        }
        Selector::Role { value } => {
            if let Ok(peer) = Inspector::peer(object) {
                let role = control_type_name(peer.get_automation_control_type());
                if role.eq_ignore_ascii_case(value) {
                    return Ok(true);
                }
                let aria = ferroui_inspect::target::aria_role_for_peer(&peer);
                return Ok(aria.eq_ignore_ascii_case(value));
            }
            Ok(false)
        }
        Selector::Type { value } => {
            let mut ty = Some(visual_obj.get_type());
            while let Some(t) = ty {
                if t.name().eq_ignore_ascii_case(value) {
                    return Ok(true);
                }
                ty = t.base_type();
            }
            Ok(false)
        }
        Selector::Class { value } => {
            if let Some(styled) = visual_obj.cast::<StyledElement>() {
                return Ok(styled.classes().snapshot().iter().any(|c| c == value));
            }
            Ok(false)
        }
        Selector::Css { value } => {
            let Some(styled) = visual_obj.cast::<StyledElement>() else {
                return Ok(false);
            };
            if !css_cache.contains_key(value) {
                let parsed = Inspector::shared().borrow().parse_selector(value)?;
                let sensitive = css_selector_references_sensitive_password_property(value);
                css_cache.insert(value.clone(), (parsed, sensitive));
            }
            let (cached, sensitive) = css_cache
                .get(value)
                .map(|(s, sens)| (s.as_ref(), *sens))
                .unwrap_or((None, false));
            if sensitive && should_redact_password_node(&visual_obj) {
                return Ok(false);
            }
            Ok(cached.is_none_or(|s| s.match_(&styled, None, false).is_match()))
        }
        Selector::Attr {
            name,
            attr_op,
            value,
            case_insensitive,
        } => {
            let candidates = node_attr_candidates(name, object, &visual_obj);
            if matches!(attr_op, AttrMatchOp::Exists) {
                return Ok(!candidates.is_empty());
            }
            let needle = value.as_deref().unwrap_or("");
            Ok(candidates
                .iter()
                .any(|c| attr_value_matches(c, *attr_op, needle, *case_insensitive)))
        }
        Selector::Visible { value } => {
            let vis = visual_obj
                .cast::<Visual>()
                .is_some_and(|v| v.is_effectively_visible() && !v.bounds().is_empty());
            Ok(vis == *value)
        }
        Selector::Enabled { value } => {
            let en = visual_obj
                .cast::<Control>()
                .is_none_or(|c| c.is_effectively_enabled());
            Ok(en == *value)
        }
        Selector::Checked { value } => {
            let chk = Inspector::peer(object)
                .ok()
                .and_then(|p| p.get_provider::<dyn IToggleProvider>())
                .map(|t| t.toggle_state() == ToggleState::On);
            Ok(chk == Some(*value))
        }
        Selector::Focused { value } => {
            let foc = ctx.focused_obj.as_ref().is_some_and(|f| *f == visual_obj);
            Ok(foc == *value)
        }
        Selector::Hittable { value } => {
            let hit = if let Some(v) = visual_obj.cast::<Visual>() {
                let b = visual_bounds_in(&v, top);
                let vp = ctx.viewport;
                v.is_effectively_visible()
                    && !b.is_empty()
                    && b.center().x >= 0.0
                    && b.center().y >= 0.0
                    && b.center().x < vp.width
                    && b.center().y < vp.height
                    && top
                        .input_hit_test_with(Point::new(b.center().x, b.center().y), false)
                        .is_some_and(|h| {
                            let hv: &Visual = &h;
                            std::ptr::eq(hv, &*v) || hv.is_visual_ancestor_of(&v) || v.is_visual_ancestor_of(hv)
                        })
            } else {
                false
            };
            Ok(hit == *value)
        }
        Selector::And { terms } => {
            for t in terms {
                if !matches_node(t, top, object, ctx, css_cache)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        Selector::Or { terms } => {
            for t in terms {
                if matches_node(t, top, object, ctx, css_cache)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Selector::Not { inner } => Ok(!matches_node(inner, top, object, ctx, css_cache)?),
        Selector::Descendant { .. }
        | Selector::Child { .. }
        | Selector::AdjacentSibling { .. }
        | Selector::GeneralSibling { .. }
        | Selector::Nth { .. } => Ok(false),
    }
}

fn node_texts(object: &Ref<FerroObject>, visual_obj: &Ref<FerroObject>) -> Vec<String> {
    let mut out = Vec::new();
    if should_redact_password_node(visual_obj) || should_redact_password_node(object) {
        return out;
    }
    if let Some(tb) = visual_obj.cast::<TextBox>() {
        if let Some(t) = tb.text() {
            out.push(t);
        }
    }
    if let Some(tb) = visual_obj.cast::<TextBlock>() {
        if let Some(t) = tb.text() {
            out.push(t);
        }
    }
    if let Some(hcc) = visual_obj.cast::<ferroui_controls::primitives::HeaderedContentControl>() {
        if let Some(hdr) = hcc.header() {
            if let Some(s) = hdr.downcast_ref::<String>() {
                out.push(s.clone());
            }
        }
    }
    if let Some(hsic) =
        visual_obj.cast::<ferroui_controls::primitives::HeaderedSelectingItemsControl>()
    {
        if let Some(hdr) = hsic.header() {
            if let Some(s) = hdr.downcast_ref::<String>() {
                out.push(s.clone());
            }
        }
    }
    if let Some(hic) = visual_obj.cast::<ferroui_controls::primitives::HeaderedItemsControl>() {
        if let Some(hdr) = hic.header() {
            if let Some(s) = hdr.downcast_ref::<String>() {
                out.push(s.clone());
            }
        }
    }
    if let Some(cc) = visual_obj.cast::<ferroui_controls::ContentControl>() {
        if let Some(content) = cc.content() {
            if let Some(s) = content.downcast_ref::<String>() {
                out.push(s.clone());
            }
        }
    }
    if let Some(styled) = visual_obj.cast::<StyledElement>() {
        if let Some(name) = styled.name() {
            out.push(name);
        }
    }
    if let Ok(peer) = Inspector::peer(object) {
        let name = peer.get_name();
        if !name.is_empty() {
            out.push(name);
        }
        if let Some(vp) = peer.get_provider::<dyn IValueProvider>() {
            if let Some(v) = vp.value() {
                out.push(v);
            }
        }
    }
    out
}
