//! Strongly typed cross-platform wire protocol shared by all `ferroui-automation` hosts and drivers.

use crate::selector::Selector;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Stable node identifier assigned by the shared UI-thread inspector (`ferroui-inspect`).
pub type NodeId = u64;

/// A 2D point in logical device-independent pixels (DIPs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PointF {
    pub x: f64,
    pub y: f64,
}

impl PointF {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// A 2D size in logical DIPs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SizeF {
    pub width: f64,
    pub height: f64,
}

impl SizeF {
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

/// An axis-aligned rectangle in top-level logical DIPs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RectF {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl RectF {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    pub fn center(self) -> PointF {
        PointF::new(self.x + self.width * 0.5, self.y + self.height * 0.5)
    }

    pub fn right(self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(self) -> f64 {
        self.y + self.height
    }

    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }
}

/// Tree representation to query or snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TreeKind {
    #[default]
    Visual,
    Logical,
    Automation,
}

/// Mouse button for pointer actions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    #[default]
    Left,
    Right,
    Middle,
    XButton1,
    XButton2,
}

/// Keyboard / pointer modifier flags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modifiers {
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub meta: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        alt: false,
        ctrl: false,
        shift: false,
        meta: false,
    };
}

/// Device category that produced a key event (keyboard, gamepad, or remote control).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyDeviceKind {
    #[default]
    Keyboard,
    Gamepad,
    Remote,
}

/// Logical gamepad / remote buttons mapped onto FerroUI's XYFocus & input keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GamepadButton {
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    A,
    B,
    X,
    Y,
    LeftShoulder,
    RightShoulder,
    Back,
    Start,
    Menu,
}

impl GamepadButton {
    /// Returns the FerroUI key name and physical key name for this gamepad button.
    pub fn key_mapping(self) -> (&'static str, &'static str) {
        match self {
            Self::DpadUp => ("Up", "ArrowUp"),
            Self::DpadDown => ("Down", "ArrowDown"),
            Self::DpadLeft => ("Left", "ArrowLeft"),
            Self::DpadRight => ("Right", "ArrowRight"),
            Self::A => ("Enter", "Enter"),
            Self::B => ("Escape", "Escape"),
            Self::X => ("Space", "Space"),
            Self::Y | Self::Menu => ("Apps", "ContextMenu"),
            Self::LeftShoulder => ("PageUp", "PageUp"),
            Self::RightShoulder => ("PageDown", "PageDown"),
            Self::Back => ("BrowserBack", "BrowserBack"),
            Self::Start => ("MediaPlayPause", "MediaPlayPause"),
        }
    }
}

/// Single phase of a touch contact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TouchPhase {
    Begin,
    Update,
    End,
    Cancel,
}

/// Single touch contact sample with optional pressure and contact geometry.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TouchContact {
    pub id: i64,
    pub phase: TouchPhase,
    pub position: PointF,
    #[serde(default = "default_touch_pressure")]
    pub pressure: f32,
    #[serde(default = "default_contact_extent")]
    pub contact_width: f64,
    #[serde(default = "default_contact_extent")]
    pub contact_height: f64,
}

fn default_touch_pressure() -> f32 {
    0.85
}

fn default_contact_extent() -> f64 {
    24.0
}

/// Single phase of a pen/stylus event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PenPhase {
    Hover,
    Down,
    Move,
    Up,
}

/// Single pen/stylus sample carrying full digitizer telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PenSample {
    pub phase: PenPhase,
    pub position: PointF,
    #[serde(default = "default_pen_pressure")]
    pub pressure: f32,
    #[serde(default)]
    pub x_tilt: f32,
    #[serde(default)]
    pub y_tilt: f32,
    #[serde(default)]
    pub twist: f32,
    #[serde(default)]
    pub barrel_button: bool,
    #[serde(default)]
    pub eraser: bool,
    #[serde(default)]
    pub inverted: bool,
}

fn default_pen_pressure() -> f32 {
    0.5
}

/// Automation pattern action executed through the control's `AutomationPeer`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "pattern", rename_all = "snake_case")]
pub enum AutomationPattern {
    Invoke,
    Toggle,
    Expand,
    Collapse,
    Select,
    AddToSelection,
    RemoveFromSelection,
    SetValue { value: String },
    SetRangeValue { value: f64 },
    ScrollIntoView,
}

/// Unified input event dispatched to a target window or control.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InputCommand {
    MouseMove {
        position: PointF,
        #[serde(default)]
        modifiers: Modifiers,
        #[serde(default)]
        buttons_mask: u32,
    },
    MouseDown {
        position: PointF,
        #[serde(default)]
        button: MouseButton,
        #[serde(default)]
        modifiers: Modifiers,
    },
    MouseUp {
        position: PointF,
        #[serde(default)]
        button: MouseButton,
        #[serde(default)]
        modifiers: Modifiers,
    },
    MouseClick {
        position: PointF,
        #[serde(default)]
        button: MouseButton,
        #[serde(default = "default_click_count")]
        count: u32,
        #[serde(default)]
        modifiers: Modifiers,
    },
    MouseDrag {
        from: PointF,
        to: PointF,
        #[serde(default)]
        button: MouseButton,
        #[serde(default = "default_drag_steps")]
        steps: u32,
        #[serde(default)]
        modifiers: Modifiers,
    },
    MouseWheel {
        position: PointF,
        delta_x: f64,
        delta_y: f64,
        #[serde(default)]
        modifiers: Modifiers,
    },
    KeyDown {
        key: String,
        #[serde(default)]
        physical_key: Option<String>,
        #[serde(default)]
        modifiers: Modifiers,
        #[serde(default)]
        device: KeyDeviceKind,
    },
    KeyUp {
        key: String,
        #[serde(default)]
        physical_key: Option<String>,
        #[serde(default)]
        modifiers: Modifiers,
        #[serde(default)]
        device: KeyDeviceKind,
    },
    KeyPress {
        key: String,
        #[serde(default)]
        physical_key: Option<String>,
        #[serde(default)]
        modifiers: Modifiers,
        #[serde(default)]
        device: KeyDeviceKind,
    },
    KeyChord {
        gesture: String,
        #[serde(default)]
        device: KeyDeviceKind,
    },
    TextInput {
        text: String,
    },
    TouchSequence {
        contacts: Vec<TouchContact>,
    },
    PenSequence {
        #[serde(default = "default_pen_id")]
        pointer_id: i64,
        samples: Vec<PenSample>,
    },
    GamepadPress {
        button: GamepadButton,
        #[serde(default)]
        remote: bool,
    },
}

fn default_click_count() -> u32 {
    1
}

fn default_drag_steps() -> u32 {
    10
}

fn default_pen_id() -> i64 {
    9001
}

/// Window state for desktop window management.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowStateDto {
    Normal,
    Minimized,
    Maximized,
    FullScreen,
}

/// Summary of an open top-level window / view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub node_id: NodeId,
    pub type_name: String,
    pub title: Option<String>,
    pub name: Option<String>,
    pub bounds: RectF,
    pub scale: f64,
    pub is_active: bool,
    pub is_visible: bool,
    pub state: Option<WindowStateDto>,
    /// Host process ID of the FerroUI application (when available on native targets).
    #[serde(default)]
    pub pid: Option<u32>,
    /// Top-left client-area origin `(0, 0)` mapped to OS screen pixels via `Visual::point_to_screen`.
    #[serde(default)]
    pub screen_origin: Option<PointF>,
    /// True when this top-level is a floating `PopupRoot` (flyout, menu, tooltip, dropdown).
    #[serde(default)]
    pub is_popup: bool,
}

/// Snapshot metadata for a single discovered element in the live UI tree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ElementInfo {
    pub node_id: NodeId,
    pub window_id: NodeId,
    pub type_name: String,
    pub name: Option<String>,
    pub automation_id: Option<String>,
    pub automation_name: Option<String>,
    pub role: Option<String>,
    pub text: Option<String>,
    pub classes: Vec<String>,
    pub bounds: RectF,
    pub visible: bool,
    pub enabled: bool,
    pub focused: bool,
    pub checked: Option<bool>,
    pub selected: Option<bool>,
    pub expanded: Option<bool>,
    pub value: Option<String>,
    pub range_value: Option<f64>,
    pub hittable: bool,
    /// Verified hit-testable point within `bounds` in window-local DIPs (defaults to `bounds.center()`,
    /// or a verified hit-testable child/glyph point for transparent-background controls like `CheckBox`).
    #[serde(default)]
    pub hit_point: Option<PointF>,
    /// Whether this control is a password/PIN field whose text/value must remain redacted.
    #[serde(default)]
    pub is_password: bool,
    pub child_count: usize,
}

impl ElementInfo {
    /// Returns the best verified click point for this element in window-local logical DIPs.
    pub fn click_point(&self) -> PointF {
        self.hit_point.unwrap_or_else(|| self.bounds.center())
    }
}

/// Tree node returned by `GetTree` / reconstructed from `GetFlatTree`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TreeNode {
    pub info: ElementInfo,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<TreeNode>,
}

/// Wire-safe flat pre-order tree entry (O(1) JSON nesting depth so arbitrarily deep UI visual
/// trees never exceed `serde_json`'s 128-level recursion limit).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlatTreeNode {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<usize>,
    pub info: ElementInfo,
}

impl TreeNode {
    /// Flattens this tree into a pre-order [`FlatTreeNode`] array iteratively (O(1) recursion).
    pub fn to_flat(&self) -> Vec<FlatTreeNode> {
        let mut out = Vec::new();
        let mut stack: Vec<(Option<usize>, &TreeNode)> = vec![(None, self)];
        while let Some((parent, node)) = stack.pop() {
            let my_idx = out.len();
            out.push(FlatTreeNode {
                parent,
                info: node.info.clone(),
            });
            for child in node.children.iter().rev() {
                stack.push((Some(my_idx), child));
            }
        }
        out
    }

    /// Reconstructs a [`TreeNode`] hierarchy from a pre-order [`FlatTreeNode`] array iteratively.
    pub fn from_flat(nodes: Vec<FlatTreeNode>) -> Option<Self> {
        if nodes.is_empty() {
            return None;
        }
        let n = nodes.len();
        let mut parents: Vec<Option<usize>> = Vec::with_capacity(n);
        let mut built: Vec<Option<TreeNode>> = Vec::with_capacity(n);
        for item in nodes {
            parents.push(item.parent);
            built.push(Some(TreeNode {
                info: item.info,
                children: Vec::new(),
            }));
        }
        for i in (1..n).rev() {
            if let Some(p) = parents[i] {
                if p < i {
                    if let Some(child) = built[i].take() {
                        if let Some(parent_node) = built[p].as_mut() {
                            parent_node.children.push(child);
                        }
                    }
                }
            }
        }
        // Children were pushed in reverse index order; reverse each node's children list.
        let mut root = built[0].take()?;
        let mut fix_stack = vec![&mut root];
        while let Some(node) = fix_stack.pop() {
            node.children.reverse();
            for c in &mut node.children {
                fix_stack.push(c);
            }
        }
        Some(root)
    }
}

/// Property entry returned by `GetProperties`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PropertyInfoDto {
    pub name: String,
    pub value: String,
    pub priority: String,
    pub read_only: bool,
    pub has_binding: bool,
}

/// Visual quality / accessibility finding returned by `VisualAudit`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisualFindingDto {
    pub node_id: NodeId,
    pub type_name: String,
    pub name: Option<String>,
    pub code: String,
    pub message: String,
    pub bounds: RectF,
}

/// Aggregated visual & layout audit result for a window or subtree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisualAuditReport {
    pub window_id: NodeId,
    pub inspected_nodes: usize,
    pub findings: Vec<VisualFindingDto>,
}

/// Frame & layout statistics for a window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FrameStatsDto {
    pub window_id: NodeId,
    pub scene_updates: u64,
    pub last_interval_ms: Option<f64>,
    pub layout_passes: u64,
    pub last_layout_ms: Option<f64>,
}

/// Diagnostic log entry captured by the framework.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogEntryDto {
    pub seq: u64,
    pub level: String,
    pub area: String,
    pub message: String,
    #[serde(default)]
    pub timestamp_ms: u64,
}

/// Screenshot response payload (PNG bytes encoded as base64 on the wire).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScreenshotPayload {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub png_base64: String,
}

/// Runtime platform metadata reported by the host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlatformInfo {
    pub os: String,
    pub arch: String,
    pub framework_version: String,
    pub protocol_version: u32,
    pub actions: Vec<String>,
}

/// Current protocol version.
pub const PROTOCOL_VERSION: u32 = 1;

/// Wire request envelope (NDJSON over TCP or JSON string over BrowserBridge).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireRequest {
    pub id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    pub command: Command,
}

/// Wire response envelope.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireResponse {
    pub id: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl WireResponse {
    pub fn ok(id: u64, result: Value) -> Self {
        Self {
            id,
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: u64, error: impl Into<String>) -> Self {
        Self {
            id,
            ok: false,
            result: None,
            error: Some(error.into()),
        }
    }
}

/// All commands supported by `AutomationHost`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum Command {
    Ping,
    PlatformInfo,
    ListWindows,
    GetTree {
        #[serde(default)]
        window_id: Option<NodeId>,
        #[serde(default)]
        root_id: Option<NodeId>,
        #[serde(default)]
        tree: TreeKind,
        #[serde(default = "default_tree_depth")]
        max_depth: usize,
    },
    /// Flat O(1)-JSON-depth equivalent of `GetTree`, safe for arbitrarily deep visual trees.
    GetFlatTree {
        #[serde(default)]
        window_id: Option<NodeId>,
        #[serde(default)]
        root_id: Option<NodeId>,
        #[serde(default)]
        tree: TreeKind,
        #[serde(default = "default_flat_tree_depth")]
        max_depth: usize,
    },
    Find {
        selector: Selector,
        #[serde(default)]
        window_id: Option<NodeId>,
        #[serde(default)]
        root_id: Option<NodeId>,
        #[serde(default)]
        tree: TreeKind,
        #[serde(default = "default_find_limit")]
        limit: usize,
    },
    GetElement {
        node_id: NodeId,
    },
    GetFocused {
        #[serde(default)]
        window_id: Option<NodeId>,
    },
    GetProperties {
        node_id: NodeId,
    },
    GetProperty {
        node_id: NodeId,
        name: String,
    },
    SetProperty {
        node_id: NodeId,
        name: String,
        value: Option<String>,
    },
    Focus {
        node_id: NodeId,
    },
    InvokePattern {
        node_id: NodeId,
        pattern: AutomationPattern,
    },
    DispatchInput {
        #[serde(default)]
        window_id: Option<NodeId>,
        #[serde(default)]
        node_id: Option<NodeId>,
        input: InputCommand,
    },
    Screenshot {
        #[serde(default)]
        window_id: Option<NodeId>,
        #[serde(default)]
        node_id: Option<NodeId>,
        #[serde(default = "default_scale")]
        scale: f64,
    },
    VisualAudit {
        #[serde(default)]
        window_id: Option<NodeId>,
        #[serde(default)]
        root_id: Option<NodeId>,
    },
    Highlight {
        #[serde(default)]
        node_id: Option<NodeId>,
    },
    SetWindowBounds {
        #[serde(default)]
        window_id: Option<NodeId>,
        #[serde(default)]
        x: Option<f64>,
        #[serde(default)]
        y: Option<f64>,
        width: f64,
        height: f64,
    },
    SetWindowState {
        #[serde(default)]
        window_id: Option<NodeId>,
        state: WindowStateDto,
    },
    ActivateWindow {
        #[serde(default)]
        window_id: Option<NodeId>,
    },
    CloseWindow {
        #[serde(default)]
        window_id: Option<NodeId>,
    },
    GetLogs {
        #[serde(default)]
        after_seq: u64,
    },
    GetFrameStats {
        #[serde(default)]
        window_id: Option<NodeId>,
    },
    PumpFrame {
        #[serde(default)]
        window_id: Option<NodeId>,
    },
    InvokeAction {
        name: String,
        #[serde(default)]
        args: Value,
    },
}

fn default_tree_depth() -> usize {
    32
}

fn default_flat_tree_depth() -> usize {
    128
}

fn default_find_limit() -> usize {
    64
}

fn default_scale() -> f64 {
    1.0
}
