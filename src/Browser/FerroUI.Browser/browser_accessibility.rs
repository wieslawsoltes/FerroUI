//! The accessibility tree of a view in the page.
//!
//! Not in the original, whose browser backend draws to its canvas only: a
//! screen reader finds nothing in the page and the element picker of the
//! developer tools finds the canvas. A view mirrors its [`IAccessibilityNode`]
//! tree into the accessibility host of the view: one element per node, nested
//! as the nodes are, at the bounds of the node, with the ARIA role, name,
//! states and value of the node (`webapp/modules/ferroui/accessibility.ts`,
//! docs/porting/browser-accessibility.md).
//!
//! What changes is sent once per animation frame, and only what changed:
//!
//! - a node whose children changed has its subtree walked again; the rest
//!   of the tree is not walked, and a subtree under another one that is
//!   walked is not walked a second time;
//! - a node whose properties changed has its attributes read again;
//! - a layout pass reads the bounds of the known nodes and nothing else;
//! - each element is sent only the fields that differ from what the page
//!   has;
//! - a frame in which nothing changed does no work.
//!
//! A page cannot tell whether a screen reader runs, so by default the mirror
//! is built on demand, as Flutter and Uno Platform do on the web: the host
//! holds a visually hidden "Enable accessibility" button, which a screen
//! reader finds first, and activating it builds the mirror.

use crate::browser_options::BrowserAccessibilityMode;
use crate::interop::{accessibility_helper, JsObject};
use ferroui_accessibility_contracts::{
    AccessibilityLandmark, AccessibilityLiveSetting, AccessibilityRole, ExpandCollapseState, IAccessibilityNode,
    ToggleState,
};
use ferroui_geometry::Rect;
use ferroui_platform_core::Subscription;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Write;
use std::rc::{Rc, Weak};

/// Maximum number of unchanged nodes whose bounds are recomputed in a single
/// animation frame after a layout pass (#2220). Newly placed, attribute-dirty,
/// and focused nodes always update immediately; remaining nodes are prioritized
/// by viewport proximity and spread across subsequent animation frames.
pub(crate) const LAYOUT_BOUNDS_BUDGET_PER_FRAME: usize = 128;

/// Margin (in CSS pixels) around the root viewport used to prioritize
/// near-viewport nodes ahead of far off-screen nodes during incremental layout
/// bounds sweeps (#2220).
pub(crate) const LAYOUT_VIEWPORT_MARGIN: f64 = 128.0;

/// Whether a node's last known absolute bounds intersect the expanded viewport
/// (or have not been laid out yet), giving it priority in incremental bounds
/// refreshes (#2220).
pub(crate) fn is_near_viewport(bounds: Rect, viewport: Rect, margin: f64) -> bool {
    if bounds.width <= 0.0 || bounds.height <= 0.0 || viewport.width <= 0.0 || viewport.height <= 0.0 {
        return true;
    }
    let expanded = Rect::new(
        viewport.x - margin,
        viewport.y - margin,
        viewport.width + 2.0 * margin,
        viewport.height + 2.0 * margin,
    );
    bounds.x <= expanded.x + expanded.width
        && bounds.x + bounds.width >= expanded.x
        && bounds.y <= expanded.y + expanded.height
        && bounds.y + bounds.height >= expanded.y
}

ferroui_platform_core::ferro_thread_local! {
    /// The accessibility trees of the views, by the id of their top-level.
    static TREES: RefCell<HashMap<i32, Weak<BrowserAccessibility>>> = RefCell::new(HashMap::new());
}

/// The ARIA role of an accessibility role; `None` for an element without a role
/// (its text is read as it is).
pub(crate) fn aria_role(role: AccessibilityRole, toggles: bool) -> Option<&'static str> {
    use AccessibilityRole as R;
    Some(match role {
        R::Button | R::SplitButton => "button",
        R::CheckBox => "checkbox",
        R::RadioButton => "radio",
        R::ComboBox => "combobox",
        R::ComboBoxItem | R::ListItem => "option",
        R::List => "listbox",
        R::Edit => "textbox",
        R::Hyperlink => "link",
        R::Image => "img",
        R::Menu => "menu",
        R::MenuBar => "menubar",
        R::MenuItem if toggles => "menuitemcheckbox",
        R::MenuItem => "menuitem",
        R::ProgressBar => "progressbar",
        R::ScrollBar => "scrollbar",
        R::Slider => "slider",
        R::Spinner => "spinbutton",
        R::StatusBar => "status",
        R::Tab => "tablist",
        R::TabItem => "tab",
        R::ToolBar => "toolbar",
        R::ToolTip => "tooltip",
        R::Tree => "tree",
        R::TreeItem => "treeitem",
        R::DataGrid | R::Table | R::Calendar => "grid",
        R::DataItem => "row",
        R::Header => "rowgroup",
        R::HeaderItem => "columnheader",
        R::Document => "document",
        R::Separator => "separator",
        R::Group | R::Expander => "group",
        R::Window | R::Pane | R::ScrollViewer => "region",
        R::TitleBar => "banner",
        R::Text | R::Thumb | R::Custom | R::None => return None,
    })
}

/// The ARIA landmark role of a landmark type.
pub(crate) fn landmark_role(landmark: AccessibilityLandmark) -> &'static str {
    match landmark {
        AccessibilityLandmark::Banner => "banner",
        AccessibilityLandmark::Complementary => "complementary",
        AccessibilityLandmark::ContentInfo => "contentinfo",
        AccessibilityLandmark::Region => "region",
        AccessibilityLandmark::Form => "form",
        AccessibilityLandmark::Main => "main",
        AccessibilityLandmark::Navigation => "navigation",
        AccessibilityLandmark::Search => "search",
        // A custom landmark is a named region; aria-roledescription carries its name.
        AccessibilityLandmark::Custom => "region",
    }
}

/// What the page shows of a node. The bounds are relative to the element
/// of the parent; the states are ARIA attributes by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct NodeState {
    pub role: String,
    pub name: String,
    pub help: String,
    pub text: String,
    pub placeholder: String,
    pub bounds: [f64; 4],
    pub states: Vec<(&'static str, String)>,
    pub class_name: String,
    pub automation_id: String,
}

/// Reads the attributes of a node (everything but the bounds).
pub(crate) fn read_attributes(node: &dyn IAccessibilityNode, state: &mut NodeState) {
    let control_type = node.role();
    let toggle = node.as_toggle();
    let level = node.heading_level();
    let class_name = node.class_name();
    let is_password = node.is_password() || class_name.contains("Password");
    let is_radio_menu_item = control_type == AccessibilityRole::MenuItem
        && (node.as_selection_item().is_some()
            || node
                .item_type()
                .is_some_and(|t| t.to_ascii_lowercase().contains("radio"))
            || class_name.to_ascii_lowercase().contains("radio"));
    // A landmark (AutomationProperties.LandmarkType) names the region a container is.
    let role = if node.is_dialog() {
        "dialog"
    } else if level > 0 && matches!(control_type, AccessibilityRole::Text | AccessibilityRole::None) {
        "heading"
    } else if class_name == "ToggleSwitch" {
        "switch"
    } else if class_name.eq_ignore_ascii_case("toggleswitch") {
        "switch"
    } else if is_radio_menu_item {
        "menuitemradio"
    } else {
        match (aria_role(control_type, toggle.is_some()), node.landmark_type()) {
            (None | Some("group" | "region"), Some(landmark)) => landmark_role(landmark),
            (role, _) => role.unwrap_or(""),
        }
    };
    let name = node.name().unwrap_or_default();
    let value = node.as_value();
    let range = node.as_range_value();

    state.role.clear();
    state.role.push_str(role);
    // An element without a role (a text) is read by its text; one with a role by its name.
    // Headings expose both accessible name and text content so ARIA queries and text locators match.
    if role.is_empty() {
        state.name.clear();
        state.text = name;
    } else if role == "heading" {
        state.text = name.clone();
        state.name = name;
    } else {
        state.text = if is_password {
            String::new()
        } else {
            match (&value, control_type) {
                (Some(value), AccessibilityRole::Edit | AccessibilityRole::ComboBox | AccessibilityRole::Spinner) => {
                    value.value().unwrap_or_default()
                }
                (None, AccessibilityRole::Spinner) => range
                    .as_ref()
                    .map(|r| r.value())
                    .filter(|v| v.is_finite())
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
                _ => String::new(),
            }
        };
        state.name = name;
    }
    // Merge FullDescription and HelpText into a single `aria-description` channel (`h`)
    // so neither attribute clobbers the other in the browser DOM.
    state.help = match (
        node.full_description().filter(|s| !s.is_empty()),
        node.help_text().filter(|s| !s.is_empty()),
    ) {
        (Some(full), Some(help)) if full != help => format!("{full} {help}"),
        (Some(full), _) => full,
        (None, Some(help)) => help,
        (None, None) => String::new(),
    };
    state.placeholder = node.placeholder_text().unwrap_or_default();
    state.class_name = class_name;
    state.automation_id = node.automation_id().unwrap_or_default();

    state.states.clear();
    let states = &mut state.states;
    let flag = |on: bool| if on { "true".to_owned() } else { String::new() };
    states.push(("aria-disabled", flag(!node.is_enabled())));
    let toggle_value = toggle.map(|toggle| match toggle.toggle_state() {
        ToggleState::On => "true",
        ToggleState::Off => "false",
        ToggleState::Indeterminate => "mixed",
    });
    let selected = node.as_selection_item().map(|provider| provider.is_selected());
    let (checked, pressed) = match (role, toggle_value) {
        ("button", Some(value)) => (None, Some(value)),
        ("radio" | "menuitemradio", None) => (selected.map(|s| if s { "true" } else { "false" }), None),
        (_, Some(value)) => (Some(value), None),
        _ => (None, None),
    };
    states.push(("aria-checked", checked.unwrap_or_default().to_owned()));
    states.push(("aria-pressed", pressed.unwrap_or_default().to_owned()));
    let expand_collapse = node.as_expand_collapse();
    let expanded = expand_collapse.as_ref().and_then(|provider| {
        match provider.expand_collapse_state() {
            ExpandCollapseState::Expanded | ExpandCollapseState::PartiallyExpanded => Some("true"),
            ExpandCollapseState::Collapsed => Some("false"),
            ExpandCollapseState::LeafNode => None,
        }
    });
    states.push(("aria-expanded", expanded.unwrap_or_default().to_owned()));
    let aria_selected = if role == "radio" || role == "menuitemradio" {
        String::new()
    } else {
        selected.map(|selected| selected.to_string()).unwrap_or_default()
    };
    states.push(("aria-selected", aria_selected));
    let read_only = value
        .as_ref()
        .map(|value| value.is_read_only())
        .or(range.as_ref().map(|range| range.is_read_only()));
    states.push(("aria-readonly", flag(read_only == Some(true) && role != "progressbar")));
    states.push(("aria-required", flag(node.is_required_for_form())));
    states.push(("aria-modal", flag(node.is_dialog())));
    let has_popup = if role == "combobox" {
        "listbox"
    } else if expand_collapse.as_ref().is_some_and(|p| p.shows_menu())
        || (role == "button" && expanded.is_some())
    {
        "menu"
    } else {
        ""
    };
    states.push(("aria-haspopup", has_popup.to_owned()));
    let multiselectable = node
        .as_selection()
        .is_some_and(|selection| selection.can_select_multiple());
    states.push(("aria-multiselectable", flag(multiselectable)));
    let multiline = role == "textbox"
        && node.as_text().is_some_and(|text| text.is_multiline());
    states.push(("aria-multiline", flag(multiline)));
    let fmt_finite = |v: f64| if v.is_finite() { v.to_string() } else { String::new() };
    match &range {
        Some(range) => {
            states.push(("aria-valuemin", fmt_finite(range.minimum())));
            states.push(("aria-valuemax", fmt_finite(range.maximum())));
            states.push(("aria-valuenow", fmt_finite(range.value())));
        }
        None => {
            states.push(("aria-valuemin", String::new()));
            states.push(("aria-valuemax", String::new()));
            states.push(("aria-valuenow", String::new()));
        }
    }
    states.push((
        "aria-level",
        if role == "heading" && level > 0 {
            level.clamp(1, 6).to_string()
        } else {
            String::new()
        },
    ));
    states.push((
        "aria-posinset",
        node.position_in_set()
            .filter(|&p| p > 0)
            .map(|p| p.to_string())
            .unwrap_or_default(),
    ));
    states.push((
        "aria-setsize",
        node.size_of_set()
            .filter(|&s| s > 0)
            .map(|s| s.to_string())
            .unwrap_or_default(),
    ));
    states.push((
        "aria-keyshortcuts",
        node.accelerator_key()
            .or_else(|| node.access_key())
            .unwrap_or_default(),
    ));
    states.push((
        "aria-live",
        match node.live_setting() {
            AccessibilityLiveSetting::Polite => "polite".to_owned(),
            AccessibilityLiveSetting::Assertive => "assertive".to_owned(),
            _ => String::new(),
        },
    ));
    let landmark_name = node.landmark_type().and_then(|_| node.localized_landmark_type());
    states.push(("aria-roledescription", landmark_name.unwrap_or_default()));
    states.push(("tabindex", if node.is_keyboard_focusable() { "0".to_owned() } else { String::new() }));
}

/// The change of an element from `old` (what the page has, `None` for a
/// new element) to `new`, as a JSON object of the changed fields; `None`
/// when nothing changed.
pub(crate) fn change_json(id: u32, place: Option<(u32, usize)>, old: Option<&NodeState>, new: &NodeState) -> Option<String> {
    let mut out = String::new();
    let _ = write!(out, "{{\"i\":{id}");
    let mut changed = false;
    if let Some((parent, index)) = place {
        let _ = write!(out, ",\"p\":{parent},\"x\":{index}");
        changed = true;
    }
    let mut field = |key: &str, old: Option<&String>, new: &String| {
        if old != Some(new) {
            out.push_str(",\"");
            out.push_str(key);
            out.push_str("\":");
            push_json_string(&mut out, new);
            changed = true;
        }
    };
    field("r", old.map(|old| &old.role), &new.role);
    field("n", old.map(|old| &old.name), &new.name);
    field("h", old.map(|old| &old.help), &new.help);
    field("t", old.map(|old| &old.text), &new.text);
    field("ph", old.map(|old| &old.placeholder), &new.placeholder);
    field("ct", old.map(|old| &old.class_name), &new.class_name);
    field("ci", old.map(|old| &old.automation_id), &new.automation_id);
    if old.map(|old| old.bounds) != Some(new.bounds) {
        let [x, y, width, height] = new.bounds;
        let _ = write!(out, ",\"b\":[{},{},{},{}]", round(x), round(y), round(width), round(height));
        changed = true;
    }
    let mut states = String::new();
    for (index, (name, value)) in new.states.iter().enumerate() {
        let before = old.and_then(|old| old.states.get(index)).map(|(_, value)| value);
        // A new element has no attributes: an empty state needs no removal.
        if before != Some(value) && !(before.is_none() && value.is_empty()) {
            states.push(if states.is_empty() { '{' } else { ',' });
            push_json_string(&mut states, name);
            states.push(':');
            push_json_string(&mut states, value);
        }
    }
    if !states.is_empty() {
        states.push('}');
        out.push_str(",\"s\":");
        out.push_str(&states);
        changed = true;
    }
    out.push('}');
    changed.then_some(out)
}

fn round(value: f64) -> f64 {
    if value.is_finite() {
        (value * 100.0).round() / 100.0
    } else {
        0.0
    }
}

fn push_json_string(out: &mut String, value: &str) {
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn node_key(node: &dyn IAccessibilityNode) -> u64 {
    node.node_id().0
}

/// A node that has an element in the page.
struct Node {
    id: u32,
    node: Rc<dyn IAccessibilityNode>,
    parent: u32,
    index: usize,
    children: Vec<u64>,
    // What the page has; `None` until the element was sent.
    sent: Option<NodeState>,
    // The bounds of the node in the view, for the relative bounds of its children.
    absolute: Rect,
    subscriptions: Vec<Subscription>,
}

/// Resolves the root [`IAccessibilityNode`] when accessibility mirroring is enabled.
pub type AccessibilityRootFactory = Rc<dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>>;

/// Subscribes to layout updates on the hosting view when accessibility mirroring is enabled.
pub type AccessibilityLayoutSubscriber = Rc<dyn Fn(Rc<dyn Fn()>) -> Subscription>;

/// The accessibility tree of one view.
pub struct BrowserAccessibility {
    this: Weak<BrowserAccessibility>,
    root_factory: AccessibilityRootFactory,
    layout_subscriber: Option<AccessibilityLayoutSubscriber>,
    top_level_id: i32,
    host: JsObject,
    // Configured accessibility activation mode (Enabled, OnDemand, or Disabled).
    mode: BrowserAccessibilityMode,
    enabled: Cell<bool>,
    initial_sync_pending: Cell<bool>,
    root: RefCell<Option<Rc<dyn IAccessibilityNode>>>,
    nodes: RefCell<HashMap<u64, Node>>,
    ids: RefCell<HashMap<u32, u64>>,
    next_id: Cell<u32>,
    // What changed since the last frame.
    structure_dirty: RefCell<HashSet<u64>>,
    attributes_dirty: RefCell<HashSet<u64>>,
    layout_dirty: Cell<bool>,
    // Incremental layout bounds queue: near-viewport nodes first, then off-viewport (#2220).
    bounds_queue: RefCell<VecDeque<u64>>,
    bounds_queued: RefCell<HashSet<u64>>,
    layout_bounds_budget: Cell<usize>,
    focus_dirty: Cell<bool>,
    focused: Cell<u32>,
    requested: Cell<bool>,
    subscriptions: RefCell<Vec<Subscription>>,
    // The nodes walked, ordered, and bounds refreshed, for tests of a frame's work.
    #[cfg(test)]
    walked: Cell<usize>,
    #[cfg(test)]
    ordered: Cell<usize>,
    #[cfg(test)]
    bounds_refreshed: Cell<usize>,
}

impl BrowserAccessibility {
    /// Creates an accessibility mirror in `host` of `container` for `top_level_id`,
    /// pulling its root [`IAccessibilityNode`] from `root_factory` when enabled.
    pub fn new(
        root_factory: AccessibilityRootFactory,
        layout_subscriber: Option<AccessibilityLayoutSubscriber>,
        top_level_id: i32,
        host: JsObject,
        container: &JsObject,
        mode: BrowserAccessibilityMode,
    ) -> Rc<Self> {
        accessibility_helper::attach(&host, container, top_level_id);
        let this = Rc::new_cyclic(|this| Self {
            this: this.clone(),
            root_factory,
            layout_subscriber,
            top_level_id,
            host,
            mode,
            enabled: Cell::new(false),
            initial_sync_pending: Cell::new(false),
            root: RefCell::new(None),
            nodes: RefCell::new(HashMap::new()),
            ids: RefCell::new(HashMap::new()),
            next_id: Cell::new(1),
            structure_dirty: RefCell::new(HashSet::new()),
            attributes_dirty: RefCell::new(HashSet::new()),
            layout_dirty: Cell::new(false),
            bounds_queue: RefCell::new(VecDeque::new()),
            bounds_queued: RefCell::new(HashSet::new()),
            layout_bounds_budget: Cell::new(LAYOUT_BOUNDS_BUDGET_PER_FRAME),
            focus_dirty: Cell::new(false),
            focused: Cell::new(0),
            requested: Cell::new(false),
            subscriptions: RefCell::new(Vec::new()),
            #[cfg(test)]
            walked: Cell::new(0),
            #[cfg(test)]
            ordered: Cell::new(0),
            #[cfg(test)]
            bounds_refreshed: Cell::new(0),
        });
        TREES.with(|trees| trees.borrow_mut().insert(top_level_id, Rc::downgrade(&this)));
        match mode {
            BrowserAccessibilityMode::Enabled => this.set_enabled(true),
            BrowserAccessibilityMode::OnDemand => accessibility_helper::set_enable_button(&this.host, true),
            BrowserAccessibilityMode::Disabled => {}
        }
        this
    }

    /// The tree of the view of a top-level.
    pub fn get(top_level_id: i32) -> Option<Rc<BrowserAccessibility>> {
        TREES.with(|trees| trees.borrow().get(&top_level_id).and_then(Weak::upgrade))
    }

    /// The id of the top-level this accessibility tree belongs to.
    pub fn top_level_id(&self) -> i32 {
        self.top_level_id
    }

    /// Marks layout bounds dirty and schedules a frame update when enabled.
    pub fn notify_layout_dirty(&self) {
        self.layout_dirty.set(true);
        self.request();
    }

    /// Whether the tree is mirrored into the page.
    pub fn is_enabled(&self) -> bool {
        self.enabled.get()
    }

    /// Turns the mirror on (the whole tree is sent at the next frame) or
    /// off (every element is removed and nothing is followed any more).
    pub fn set_enabled(&self, enabled: bool) {
        if self.enabled.replace(enabled) == enabled {
            return;
        }
        let show_on_demand = self.mode == BrowserAccessibilityMode::OnDemand;
        if enabled {
            accessibility_helper::set_enable_button(&self.host, false);
            let Some(root) = (self.root_factory)() else {
                self.enabled.set(false);
                accessibility_helper::set_enable_button(&self.host, show_on_demand);
                return;
            };
            let mut subscriptions: Vec<Subscription> = Vec::new();
            if let Some(subscriber) = &self.layout_subscriber {
                let weak = self.this.clone();
                subscriptions.push(subscriber(Rc::new(move || {
                    if let Some(this) = weak.upgrade() {
                        this.notify_layout_dirty();
                    }
                })));
            }
            if let Some(provider) = root.as_embedded_root() {
                let weak = self.this.clone();
                subscriptions.push(Subscription::new(provider.on_focus_changed(Rc::new(move || {
                    if let Some(this) = weak.upgrade() {
                        this.focus_dirty.set(true);
                        this.request();
                    }
                }))));
            }
            *self.subscriptions.borrow_mut() = subscriptions;
            let key = node_key(&*root);
            *self.root.borrow_mut() = Some(root);
            self.initial_sync_pending.set(true);
            self.structure_dirty.borrow_mut().insert(key);
            self.layout_dirty.set(true);
            self.focus_dirty.set(true);
            self.request();
        } else {
            self.initial_sync_pending.set(false);
            drop(self.subscriptions.take());
            drop(self.nodes.take());
            self.ids.borrow_mut().clear();
            self.structure_dirty.borrow_mut().clear();
            self.attributes_dirty.borrow_mut().clear();
            self.bounds_queue.borrow_mut().clear();
            self.bounds_queued.borrow_mut().clear();
            self.root.borrow_mut().take();
            self.focused.set(0);
            self.requested.set(false);
            accessibility_helper::clear(&self.host);
            accessibility_helper::set_enable_button(&self.host, show_on_demand);
        }
        // A screen reader reads the named input element, which the text of a text box then goes
        // through instead of the `EditContext` of the view (#1871, `uses_edit_context`).
        if let Some(handler) = crate::BrowserTopLevelImpl::try_get_top_level(self.top_level_id)
            .and_then(|top_level| top_level.try_input_handler())
        {
            handler.text_input_method().set_accessible(enabled);
        }
    }

    fn request(&self) {
        if self.enabled.get() && !self.requested.replace(true) {
            accessibility_helper::request_update(&self.host);
        }
    }

    /// Whether incremental layout bounds work remains for subsequent frames (#2220).
    pub(crate) fn has_pending_bounds(&self) -> bool {
        !self.bounds_queue.borrow().is_empty()
    }

    /// Sends what changed since the last frame (the animation frame the
    /// page asked for with `request`).
    pub(crate) fn on_frame(&self) {
        self.requested.set(false);
        if let Some(batch) = self.frame_batch() {
            accessibility_helper::apply(&self.host, &batch);
        }
        if self.has_pending_bounds() {
            self.request();
        }
    }

    /// What changed since the last frame, as a batch of changes for the page (see
    /// `accessibility.ts`); `None` when the page has nothing to change.
    pub fn frame_batch(&self) -> Option<String> {
        if !self.enabled.get() {
            return None;
        }
        let root = self.root.borrow().clone()?;
        // A frame in which nothing changed does no work (#2215): without this, it would go through
        // every node of the tree to find that nothing is to be sent.
        if !self.initial_sync_pending.get()
            && self.structure_dirty.borrow().is_empty()
            && self.attributes_dirty.borrow().is_empty()
            && !self.layout_dirty.get()
            && self.bounds_queue.borrow().is_empty()
            && !self.focus_dirty.get()
        {
            return None;
        }
        let root_key = node_key(&*root);
        let mut changes: Vec<String> = Vec::new();

        // The subtrees whose children changed, each walked again once: from the highest dirty
        // nodes only (#2215).
        let dirty: Vec<u64> = {
            let structure_dirty = std::mem::take(&mut *self.structure_dirty.borrow_mut());
            let nodes = self.nodes.borrow();
            let ids = self.ids.borrow();
            highest_dirty(structure_dirty, root_key, nodes.len(), |key| {
                // The root's children have the parent 0, the id of the root, which has no element.
                let parent = nodes.get(&key)?.parent;
                if parent == 0 {
                    None
                } else {
                    ids.get(&parent).copied()
                }
            })
        };
        let mut placed: Vec<u64> = Vec::new();
        let mut reached: HashSet<u64> = HashSet::new();
        let mut released: Vec<u64> = Vec::new();
        for key in dirty {
            let (node, parent, index) = if key == root_key {
                (root.clone(), 0, 0)
            } else {
                let nodes = self.nodes.borrow();
                match nodes.get(&key) {
                    Some(node) => (node.node.clone(), node.parent, node.index),
                    None => continue,
                }
            };
            if reached.contains(&key) {
                continue;
            }
            // What the subtree had, to release what it no longer has.
            self.collect_subtree(key, &mut released);
            if key == root_key {
                // The root itself has no element: the view is the container. Its children are
                // the top elements of the host.
                let children = node.children();
                let mut child_keys = Vec::with_capacity(children.len());
                for (child_index, child) in children.iter().enumerate() {
                    child_keys.push(self.walk(child, 0, child_index, &mut placed, &mut reached));
                }
                reached.insert(root_key);
                self.ensure_root_node(&root, child_keys);
            } else {
                self.walk(&node, parent, index, &mut placed, &mut reached);
            }
        }
        for key in released {
            if !reached.contains(&key) && key != root_key {
                self.bounds_queued.borrow_mut().remove(&key);
                if let Some(node) = self.nodes.borrow_mut().remove(&key) {
                    self.ids.borrow_mut().remove(&node.id);
                    drop(node.subscriptions);
                    if node.sent.is_some() {
                        changes.push(format!("{{\"i\":{},\"d\":1}}", node.id));
                    }
                }
            }
        }

        // Attributes of new and changed nodes, and incremental layout bounds (#2220). Newly
        // placed, attribute-dirty, and focused nodes update immediately; remaining unchanged
        // nodes from a layout pass are queued with near-viewport nodes first and drained under
        // `layout_bounds_budget` per frame so large apps never stall a single frame.
        let attributes_dirty: HashSet<u64> = std::mem::take(&mut *self.attributes_dirty.borrow_mut());
        let placed: HashSet<u64> = placed.into_iter().collect();
        let layout = self.layout_dirty.replace(false);
        let mut order: Vec<u64> = Vec::new();
        let mut nodes = self.nodes.borrow_mut();
        if layout || !placed.is_empty() {
            self.tree_order_from(&nodes, root_key, &mut order);
        } else if !attributes_dirty.is_empty() {
            // Attribute-only updates touch only the dirty nodes in O(k) without an O(N) full-tree DFS.
            order.extend(
                attributes_dirty
                    .iter()
                    .copied()
                    .filter(|key| *key != root_key && nodes.contains_key(key)),
            );
        }
        let ids = self.ids.borrow();
        let root_bounds = root.bounding_rectangle();
        let focused_key = {
            let focused_id = self.focused.get();
            if focused_id != 0 { ids.get(&focused_id).copied() } else { None }
        };
        let mut bounds_queue = self.bounds_queue.borrow_mut();
        let mut bounds_queued = self.bounds_queued.borrow_mut();
        if layout {
            bounds_queue.clear();
            bounds_queued.clear();
        }
        let mut near_layout: Vec<u64> = Vec::new();
        let mut far_layout: Vec<u64> = Vec::new();
        let mut shifted_children: Vec<u64> = Vec::new();
        let mut scratch = NodeState::default();
        for key in order {
            if key == root_key {
                continue;
            }
            let is_placed = placed.contains(&key);
            let is_new = nodes.get(&key).map(|node| node.sent.is_none()).unwrap_or(false);
            let read_attributes_now = is_new || attributes_dirty.contains(&key);
            let is_focused_layout = layout && focused_key == Some(key);
            if !(is_placed || read_attributes_now || layout) {
                continue;
            }
            // Existing, unchanged non-focused nodes during a layout pass are queued for
            // viewport-prioritized incremental refresh instead of recomputing all nodes in one
            // synchronous frame (#2220).
            if !is_placed && !read_attributes_now && !is_focused_layout {
                if is_near_viewport(nodes[&key].absolute, root_bounds, LAYOUT_VIEWPORT_MARGIN) {
                    near_layout.push(key);
                } else {
                    far_layout.push(key);
                }
                continue;
            }
            bounds_queued.remove(&key);
            let parent_absolute = {
                let node = &nodes[&key];
                match ids.get(&node.parent).and_then(|parent_key| nodes.get(parent_key)) {
                    Some(parent) => parent.absolute,
                    None => root_bounds,
                }
            };
            let node = nodes.get_mut(&key).expect("a node in tree order is known");
            if !is_placed && !read_attributes_now {
                let absolute = node.node.bounding_rectangle();
                #[cfg(test)]
                self.bounds_refreshed.set(self.bounds_refreshed.get() + 1);
                let origin_shifted = node.absolute.x != absolute.x || node.absolute.y != absolute.y;
                node.absolute = absolute;
                if origin_shifted && !layout {
                    shifted_children.extend_from_slice(&node.children);
                }
                let new_bounds = [
                    round(absolute.x - parent_absolute.x),
                    round(absolute.y - parent_absolute.y),
                    round(absolute.width.max(0.0)),
                    round(absolute.height.max(0.0)),
                ];
                if let Some(sent) = node.sent.as_mut() {
                    if sent.bounds != new_bounds {
                        sent.bounds = new_bounds;
                        let [x, y, width, height] = new_bounds;
                        changes.push(format!("{{\"i\":{},\"b\":[{x},{y},{width},{height}]}}", node.id));
                    }
                }
                continue;
            }
            if read_attributes_now {
                read_attributes(&*node.node, &mut scratch);
                scratch.bounds = node.sent.as_ref().map(|s| s.bounds).unwrap_or_default();
            } else if let Some(sent) = &node.sent {
                scratch.clone_from(sent);
            } else {
                scratch = NodeState::default();
            }
            if layout || is_new || is_placed {
                let absolute = node.node.bounding_rectangle();
                #[cfg(test)]
                self.bounds_refreshed.set(self.bounds_refreshed.get() + 1);
                let origin_shifted = node.absolute.x != absolute.x || node.absolute.y != absolute.y;
                node.absolute = absolute;
                if origin_shifted && !layout {
                    shifted_children.extend_from_slice(&node.children);
                }
                scratch.bounds = [
                    round(absolute.x - parent_absolute.x),
                    round(absolute.y - parent_absolute.y),
                    round(absolute.width.max(0.0)),
                    round(absolute.height.max(0.0)),
                ];
            }
            let place = is_placed.then_some((node.parent, node.index));
            if let Some(change) = change_json(node.id, place, node.sent.as_ref(), &scratch) {
                changes.push(change);
                match node.sent.as_mut() {
                    Some(sent) => sent.clone_from(&scratch),
                    None => node.sent = Some(scratch.clone()),
                }
            } else if node.sent.is_none() {
                node.sent = Some(scratch.clone());
            }
        }
        if layout {
            for key in near_layout.into_iter().chain(far_layout) {
                if bounds_queued.insert(key) {
                    bounds_queue.push_back(key);
                }
            }
        }
        for child_key in shifted_children {
            if nodes.contains_key(&child_key) && bounds_queued.insert(child_key) {
                bounds_queue.push_back(child_key);
            }
        }
        let budget = self.layout_bounds_budget.get().max(1);
        let mut refreshed_in_budget = 0usize;
        while refreshed_in_budget < budget {
            let Some(key) = bounds_queue.pop_front() else {
                break;
            };
            if !bounds_queued.remove(&key) {
                continue;
            }
            let Some(parent_id) = nodes.get(&key).map(|node| node.parent) else {
                continue;
            };
            let parent_absolute = match ids.get(&parent_id).and_then(|parent_key| nodes.get(parent_key)) {
                Some(parent) => parent.absolute,
                None => root_bounds,
            };
            let node = nodes.get_mut(&key).expect("queued node was checked present");
            let absolute = node.node.bounding_rectangle();
            #[cfg(test)]
            self.bounds_refreshed.set(self.bounds_refreshed.get() + 1);
            refreshed_in_budget += 1;
            let origin_shifted = node.absolute.x != absolute.x || node.absolute.y != absolute.y;
            node.absolute = absolute;
            let children_to_requeue = if origin_shifted && !node.children.is_empty() {
                Some(node.children.clone())
            } else {
                None
            };
            let new_bounds = [
                round(absolute.x - parent_absolute.x),
                round(absolute.y - parent_absolute.y),
                round(absolute.width.max(0.0)),
                round(absolute.height.max(0.0)),
            ];
            if let Some(sent) = node.sent.as_mut() {
                if sent.bounds != new_bounds {
                    sent.bounds = new_bounds;
                    let [x, y, width, height] = new_bounds;
                    changes.push(format!("{{\"i\":{},\"b\":[{x},{y},{width},{height}]}}", node.id));
                }
            }
            if let Some(children) = children_to_requeue {
                for child_key in children {
                    if nodes.contains_key(&child_key) && bounds_queued.insert(child_key) {
                        bounds_queue.push_back(child_key);
                    }
                }
            }
        }
        drop(bounds_queued);
        drop(bounds_queue);
        drop(ids);
        drop(nodes);

        let mut focus = String::new();
        if self.focus_dirty.replace(false) {
            let focused = root
                .as_embedded_root()
                .and_then(|provider| provider.get_focus())
                .and_then(|node| self.nodes.borrow().get(&node_key(&*node)).map(|n| n.id))
                .unwrap_or(0);
            if self.focused.replace(focused) != focused || !changes.is_empty() {
                let _ = write!(focus, ",\"f\":{focused}");
            }
        }
        let initial_sync = self.initial_sync_pending.replace(false);
        if changes.is_empty() && focus.is_empty() && !initial_sync {
            return None;
        }
        let mut batch = String::with_capacity(changes.iter().map(String::len).sum::<usize>() + 16);
        batch.push_str("{\"c\":[");
        for (index, change) in changes.iter().enumerate() {
            if index > 0 {
                batch.push(',');
            }
            batch.push_str(change);
        }
        batch.push(']');
        batch.push_str(&focus);
        batch.push('}');
        Some(batch)
    }

    /// Walks a node and its descendants, creating the entries it does not
    /// have; answers the key of the node.
    fn walk(
        &self,
        node: &Rc<dyn IAccessibilityNode>,
        parent: u32,
        index: usize,
        placed: &mut Vec<u64>,
        reached: &mut HashSet<u64>,
    ) -> u64 {
        let key = node_key(&**node);
        let id = self.node_for(node, key);
        #[cfg(test)]
        self.walked.set(self.walked.get() + 1);
        {
            let mut nodes = self.nodes.borrow_mut();
            let entry = nodes.get_mut(&key).expect("node_for made the node");
            if entry.parent != parent || entry.index != index || entry.sent.is_none() {
                entry.parent = parent;
                entry.index = index;
                placed.push(key);
            }
        }
        reached.insert(key);
        let children = node.children();
        let mut child_keys = Vec::with_capacity(children.len());
        for (child_index, child) in children.iter().enumerate() {
            child_keys.push(self.walk(child, id, child_index, placed, reached));
        }
        if let Some(entry) = self.nodes.borrow_mut().get_mut(&key) {
            entry.children = child_keys;
        }
        key
    }

    /// The id of the node, which is made (and followed) when the node has none.
    fn node_for(&self, node: &Rc<dyn IAccessibilityNode>, key: u64) -> u32 {
        if let Some(entry) = self.nodes.borrow().get(&key) {
            return entry.id;
        }
        let ids = self.ids.borrow();
        let mut id = self.next_id.get();
        if id == 0 {
            id = 1;
        }
        while ids.contains_key(&id) {
            let next = id.wrapping_add(1);
            id = if next == 0 { 1 } else { next };
        }
        drop(ids);
        let next = id.wrapping_add(1);
        self.next_id.set(if next == 0 { 1 } else { next });
        let weak = self.this.clone();
        let children_changed = Subscription::new(node.on_children_changed(Rc::new(move || {
            if let Some(this) = weak.upgrade() {
                this.structure_dirty.borrow_mut().insert(key);
                this.request();
            }
        })));
        let weak = self.this.clone();
        let attributes_changed = Rc::new(move || {
            if let Some(this) = weak.upgrade() {
                this.attributes_dirty.borrow_mut().insert(key);
                this.request();
            }
        });
        let property_changed = Subscription::new(node.on_property_changed({
            let attributes_changed = attributes_changed.clone();
            Rc::new(move |_| attributes_changed())
        }));
        let mut subscriptions = vec![children_changed, property_changed];
        if node.role() == AccessibilityRole::Edit {
            if let Some(text_changed) = node
                .as_text()
                .and_then(|text| text.text_changed(attributes_changed).ok())
            {
                subscriptions.push(Subscription::new(text_changed));
            }
        }
        self.nodes.borrow_mut().insert(
            key,
            Node {
                id,
                node: node.clone(),
                parent: 0,
                index: 0,
                children: Vec::new(),
                sent: None,
                absolute: Rect::default(),
                subscriptions,
            },
        );
        self.ids.borrow_mut().insert(id, key);
        id
    }

    /// The root has a node without an element: it is followed for its
    /// children and keeps the top elements in order.
    fn ensure_root_node(&self, root: &Rc<dyn IAccessibilityNode>, children: Vec<u64>) {
        let key = node_key(&**root);
        if !self.nodes.borrow().contains_key(&key) {
            let weak = self.this.clone();
            let children_changed = Subscription::new(root.on_children_changed(Rc::new(move || {
                if let Some(this) = weak.upgrade() {
                    this.structure_dirty.borrow_mut().insert(key);
                    this.request();
                }
            })));
            self.nodes.borrow_mut().insert(
                key,
                Node {
                    id: 0,
                    node: root.clone(),
                    parent: 0,
                    index: 0,
                    children: Vec::new(),
                    sent: Some(NodeState::default()),
                    absolute: Rect::default(),
                    subscriptions: vec![children_changed],
                },
            );
        }
        if let Some(node) = self.nodes.borrow_mut().get_mut(&key) {
            node.children = children;
        }
    }

    /// The keys of a subtree, without its root.
    fn collect_subtree(&self, key: u64, out: &mut Vec<u64>) {
        let nodes = self.nodes.borrow();
        Self::collect_subtree_from(&nodes, key, out);
    }

    fn collect_subtree_from(nodes: &HashMap<u64, Node>, key: u64, out: &mut Vec<u64>) {
        if let Some(node) = nodes.get(&key) {
            for &child in &node.children {
                out.push(child);
                Self::collect_subtree_from(nodes, child, out);
            }
        }
    }

    /// The keys of the tree, parents before children.
    fn tree_order_from(&self, nodes: &HashMap<u64, Node>, key: u64, out: &mut Vec<u64>) {
        #[cfg(test)]
        self.ordered.set(self.ordered.get() + 1);
        out.push(key);
        if let Some(node) = nodes.get(&key) {
            for &child in &node.children {
                self.tree_order_from(nodes, child, out);
            }
        }
    }

    /// An action of the page on the element of a node: `enable`, `disable`, `click`,
    /// `focus`, `scrollIntoView`, `setValue:<text>`, or `setRangeValue:<number>`.
    pub(crate) fn on_action(&self, id: u32, action: &str) {
        if action == "enable" {
            if self.mode == BrowserAccessibilityMode::Disabled {
                return;
            }
            self.set_enabled(true);
            return;
        }
        if action == "disable" {
            self.set_enabled(false);
            return;
        }
        let node = {
            let ids = self.ids.borrow();
            let nodes = self.nodes.borrow();
            ids.get(&id).and_then(|key| nodes.get(key)).map(|entry| entry.node.clone())
        };
        let Some(node) = node else {
            return;
        };
        if action == "scrollIntoView" {
            node.bring_into_view();
            return;
        }
        if !node.is_enabled() {
            return;
        }
        if action == "focus" {
            node.set_focus();
            return;
        }
        if let Some(new_val) = action.strip_prefix("setValue:") {
            if let Some(value) = node.as_value() {
                if !value.is_read_only() {
                    let _ = value.set_value(Some(new_val));
                }
            }
            return;
        }
        if let Some(raw_num) = action.strip_prefix("setRangeValue:") {
            if let Ok(parsed) = raw_num.trim().parse::<f64>() {
                if parsed.is_finite() {
                    if let Some(range) = node.as_range_value() {
                        if !range.is_read_only() {
                            let _ = range.set_value(parsed);
                        }
                    }
                }
            }
            return;
        }
        if action != "click" {
            return;
        }
        if let Some(invoke) = node.as_invoke() {
            let _ = invoke.invoke();
        } else if let Some(toggle) = node.as_toggle() {
            let _ = toggle.toggle();
        } else if let Some(selection) = node.as_selection_item() {
            let _ = selection.select();
        } else if let Some(expand) = node.as_expand_collapse() {
            let _ = match expand.expand_collapse_state() {
                ExpandCollapseState::Collapsed => expand.expand(),
                _ => expand.collapse(),
            };
        } else if node.is_keyboard_focusable() {
            node.set_focus();
        }
    }

    /// The number of nodes with an element in the page.
    pub fn element_count(&self) -> usize {
        self.nodes.borrow().values().filter(|node| node.id != 0).count()
    }
}

/// The dirty nodes to walk in a frame (#2215): a dirty node under a dirty ancestor is left out, the
/// walk of the ancestor goes through its subtree.
fn highest_dirty(
    dirty: HashSet<u64>,
    root_key: u64,
    limit: usize,
    parent_of: impl Fn(u64) -> Option<u64>,
) -> Vec<u64> {
    if dirty.contains(&root_key) {
        return vec![root_key];
    }
    if dirty.len() < 2 {
        return dirty.into_iter().collect();
    }
    dirty
        .iter()
        .copied()
        .filter(|&key| {
            let mut ancestor = parent_of(key);
            for _ in 0..limit {
                let Some(parent) = ancestor else {
                    return true;
                };
                if dirty.contains(&parent) {
                    return false;
                }
                ancestor = parent_of(parent);
            }
            true
        })
        .collect()
}

impl Drop for BrowserAccessibility {
    fn drop(&mut self) {
        TREES.with(|trees| {
            if let Ok(mut trees) = trees.try_borrow_mut() {
                if trees
                    .get(&self.top_level_id)
                    .is_some_and(|weak| weak.ptr_eq(&self.this))
                {
                    trees.remove(&self.top_level_id);
                }
            }
        });
        drop(std::mem::take(self.subscriptions.get_mut()));
        drop(std::mem::take(self.nodes.get_mut()));
        accessibility_helper::detach(&self.host);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_accessibility_contracts::{AccessibilityState, IValuePattern, ProviderError};

    #[test]
    fn aria_roles_map_controls_and_leave_text_without_role() {
        assert_eq!(Some("button"), aria_role(AccessibilityRole::Button, false));
        assert_eq!(Some("checkbox"), aria_role(AccessibilityRole::CheckBox, false));
        assert_eq!(Some("textbox"), aria_role(AccessibilityRole::Edit, false));
        assert_eq!(Some("menuitem"), aria_role(AccessibilityRole::MenuItem, false));
        assert_eq!(Some("menuitemcheckbox"), aria_role(AccessibilityRole::MenuItem, true));
        assert_eq!(None, aria_role(AccessibilityRole::Text, false));
    }

    #[test]
    fn change_json_emits_only_changed_fields_and_guards_non_finite_bounds() {
        let state = NodeState {
            role: "button".into(),
            name: "Save".into(),
            bounds: [10.0, 20.0, 80.0, 30.0],
            ..Default::default()
        };
        let created = change_json(1, Some((0, 0)), None, &state).expect("new node emits json");
        assert!(created.contains("\"r\":\"button\""));
        assert!(created.contains("\"n\":\"Save\""));
        assert!(change_json(1, None, Some(&state), &state).is_none());

        // NaN/Infinity bounds must serialize as 0.0 so browser JSON.parse never crashes.
        let nan_state = NodeState {
            bounds: [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 12.345],
            ..Default::default()
        };
        let encoded = change_json(2, None, None, &nan_state).expect("non-finite bounds serialize");
        assert!(encoded.contains("\"b\":[0,0,0,12.35]"), "unexpected json: {encoded}");
    }

    #[test]
    fn highest_dirty_prunes_descendants_of_dirty_ancestors() {
        let dirty: HashSet<u64> = [2, 3, 4].into_iter().collect();
        let result = highest_dirty(dirty, 1, 10, |key| match key {
            2 => None,
            3 => Some(2),
            4 => Some(3),
            _ => None,
        });
        assert_eq!(vec![2], result);
    }

    #[test]
    fn viewport_proximity_check_includes_margin_and_zero_sized_nodes() {
        let viewport = Rect::new(0.0, 0.0, 800.0, 600.0);
        assert!(is_near_viewport(Rect::new(10.0, 10.0, 50.0, 20.0), viewport, 128.0));
        assert!(is_near_viewport(Rect::new(0.0, 700.0, 50.0, 20.0), viewport, 128.0));
        assert!(!is_near_viewport(Rect::new(0.0, 1200.0, 50.0, 20.0), viewport, 128.0));
        assert!(is_near_viewport(Rect::default(), viewport, 128.0));
    }

    struct StubValue {
        value: String,
        owner: Rc<dyn IAccessibilityNode>,
    }
    impl IValuePattern for StubValue {
        fn node(&self) -> Rc<dyn IAccessibilityNode> { self.owner.clone() }
        fn is_read_only(&self) -> bool { false }
        fn value(&self) -> Option<String> { Some(self.value.clone()) }
        fn set_value(&self, _value: Option<&str>) -> Result<(), ProviderError> { Ok(()) }
    }

    struct TestA11yNode {
        id: u64,
        role: AccessibilityRole,
        class_name: &'static str,
        name: Option<&'static str>,
        automation_id: Option<&'static str>,
        heading_level: i32,
        help_text: Option<&'static str>,
        full_description: Option<&'static str>,
        item_type: Option<&'static str>,
        state_flags: AccessibilityState,
        value_text: Option<&'static str>,
        pos_in_set: Option<i32>,
        size_of_set: Option<i32>,
    }

    impl TestA11yNode {
        fn basic(
            id: u64,
            role: AccessibilityRole,
            class_name: &'static str,
            name: Option<&'static str>,
            automation_id: Option<&'static str>,
            heading_level: i32,
        ) -> Self {
            Self {
                id,
                role,
                class_name,
                name,
                automation_id,
                heading_level,
                help_text: None,
                full_description: None,
                item_type: None,
                state_flags: AccessibilityState::ENABLED
                    | AccessibilityState::CONTROL_ELEMENT
                    | AccessibilityState::CONTENT_ELEMENT
                    | AccessibilityState::ELEMENT_AVAILABLE,
                value_text: None,
                pos_in_set: None,
                size_of_set: None,
            }
        }
    }

    impl IAccessibilityNode for TestA11yNode {
        fn node_id(&self) -> ferroui_accessibility_contracts::AccessibilityNodeId {
            ferroui_accessibility_contracts::AccessibilityNodeId(self.id)
        }
        fn as_any(&self) -> &(dyn std::any::Any + 'static) { self }
        fn parent(&self) -> Option<Rc<dyn IAccessibilityNode>> { None }
        fn children(&self) -> Vec<Rc<dyn IAccessibilityNode>> { Vec::new() }
        fn role(&self) -> AccessibilityRole { self.role }
        fn class_name(&self) -> String { self.class_name.to_owned() }
        fn name(&self) -> Option<String> { self.name.map(str::to_owned) }
        fn automation_id(&self) -> Option<String> { self.automation_id.map(str::to_owned) }
        fn heading_level(&self) -> i32 { self.heading_level }
        fn help_text(&self) -> Option<String> { self.help_text.map(str::to_owned) }
        fn full_description(&self) -> Option<String> { self.full_description.map(str::to_owned) }
        fn item_type(&self) -> Option<String> { self.item_type.map(str::to_owned) }
        fn state(&self) -> AccessibilityState { self.state_flags }
        fn position_in_set(&self) -> Option<i32> { self.pos_in_set }
        fn size_of_set(&self) -> Option<i32> { self.size_of_set }
        fn as_value(&self) -> Option<Rc<dyn IValuePattern>> {
            self.value_text.map(|s| {
                let owner: Rc<dyn IAccessibilityNode> = Rc::new(TestA11yNode::basic(
                    self.id,
                    self.role,
                    self.class_name,
                    self.name,
                    self.automation_id,
                    self.heading_level,
                ));
                Rc::new(StubValue {
                    value: s.to_owned(),
                    owner,
                }) as Rc<dyn IValuePattern>
            })
        }
    }

    #[test]
    fn read_attributes_maps_headings_toggle_switches_passwords_and_merged_descriptions() {
        let heading = TestA11yNode::basic(
            1,
            AccessibilityRole::Text,
            "TextBlock",
            Some("Showcase Title"),
            Some("TitleHeading"),
            1,
        );
        let mut heading_state = NodeState::default();
        read_attributes(&heading, &mut heading_state);
        assert_eq!(heading_state.role, "heading");
        assert_eq!(heading_state.name, "Showcase Title");
        assert_eq!(heading_state.text, "Showcase Title");
        assert_eq!(heading_state.automation_id, "TitleHeading");
        assert!(heading_state.states.iter().any(|(k, v)| *k == "aria-level" && v == "1"));

        let plain_text = TestA11yNode::basic(
            2,
            AccessibilityRole::Text,
            "TextBlock",
            Some("Fluent theme"),
            None,
            0,
        );
        let mut plain_state = NodeState::default();
        read_attributes(&plain_text, &mut plain_state);
        assert_eq!(plain_state.role, "");
        assert_eq!(plain_state.name, "");
        assert_eq!(plain_state.text, "Fluent theme");

        let toggle_switch = TestA11yNode::basic(
            3,
            AccessibilityRole::CheckBox,
            "ToggleSwitch",
            Some("Dark mode"),
            Some("DarkModeToggle"),
            0,
        );
        let mut switch_state = NodeState::default();
        read_attributes(&toggle_switch, &mut switch_state);
        assert_eq!(switch_state.role, "switch");
        assert_eq!(switch_state.name, "Dark mode");
        assert_eq!(switch_state.class_name, "ToggleSwitch");

        // Case-insensitive ToggleSwitch, radio MenuItem -> menuitemradio, and heading aria-level alignment
        let lower_switch = TestA11yNode::basic(
            5,
            AccessibilityRole::CheckBox,
            "toggleswitch",
            Some("Mute"),
            None,
            0,
        );
        let mut lower_switch_state = NodeState::default();
        read_attributes(&lower_switch, &mut lower_switch_state);
        assert_eq!(lower_switch_state.role, "switch");

        let mut radio_menu = TestA11yNode::basic(
            6,
            AccessibilityRole::MenuItem,
            "MenuItem",
            Some("Dark"),
            None,
            0,
        );
        radio_menu.item_type = Some("radio");
        let mut radio_menu_state = NodeState::default();
        read_attributes(&radio_menu, &mut radio_menu_state);
        assert_eq!(radio_menu_state.role, "menuitemradio");

        // Non-heading controls must not emit aria-level even if heading_level > 0, and heading clamps to 1..=6.
        let btn_with_level = TestA11yNode::basic(
            7,
            AccessibilityRole::Button,
            "Button",
            Some("Submit"),
            None,
            3,
        );
        let mut btn_state = NodeState::default();
        read_attributes(&btn_with_level, &mut btn_state);
        assert_eq!(btn_state.role, "button");
        assert!(btn_state.states.iter().any(|(k, v)| *k == "aria-level" && v.is_empty()));

        let clamped_heading = TestA11yNode::basic(
            8,
            AccessibilityRole::Text,
            "TextBlock",
            Some("Deep"),
            None,
            9,
        );
        let mut clamped_state = NodeState::default();
        read_attributes(&clamped_heading, &mut clamped_state);
        assert_eq!(clamped_state.role, "heading");
        assert!(clamped_state.states.iter().any(|(k, v)| *k == "aria-level" && v == "6"));

        // Password values must never leak into mirrored text, and full_description + help_text merge cleanly.
        let mut password = TestA11yNode::basic(
            4,
            AccessibilityRole::Edit,
            "TextBox",
            Some("Password"),
            Some("SecretInput"),
            0,
        );
        password.state_flags |= AccessibilityState::PASSWORD
            | AccessibilityState::REQUIRED_FOR_FORM
            | AccessibilityState::KEYBOARD_FOCUSABLE;
        password.value_text = Some("s3cr3t");
        password.full_description = Some("Must be 12+ chars.");
        password.help_text = Some("Use letters and numbers.");
        password.pos_in_set = Some(2);
        password.size_of_set = Some(5);
        let mut pwd_state = NodeState::default();
        read_attributes(&password, &mut pwd_state);
        assert_eq!(pwd_state.text, "", "password text must be redacted");
        assert_eq!(pwd_state.help, "Must be 12+ chars. Use letters and numbers.");
        assert!(pwd_state.states.iter().all(|(k, _)| *k != "aria-description"));
        assert!(pwd_state.states.iter().any(|(k, v)| *k == "aria-required" && v == "true"));
        assert!(pwd_state.states.iter().any(|(k, v)| *k == "aria-posinset" && v == "2"));
        assert!(pwd_state.states.iter().any(|(k, v)| *k == "aria-setsize" && v == "5"));
        assert!(pwd_state.states.iter().any(|(k, v)| *k == "tabindex" && v == "0"));
    }
}
