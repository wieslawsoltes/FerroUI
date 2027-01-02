//! One top level (a window or a popup) as the target of the Chrome DevTools Protocol endpoint
//! (`ferroui-devtools`). A target is a view of the shared [`Inspector`]: the node IDs, selectors,
//! properties, styles, layout boxes, screenshots and highlights are the inspector's; the target
//! keeps its root, the tree it shows (visual or logical), which nodes are in that tree, and its
//! highlight. Every operation checks that the node is in the current tree, so a control that has
//! been detached cannot be driven through its ID until it is attached again. UI thread only.
use crate::{check_visual, display_value, Highlight, Inspector, NodeId, TreeKind};
use ferroui_base::input::text_input::{TextInputContentType, TextInputOptions};
use ferroui_base::input::InputElement;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{
    FerroObject, FerroPropertyRegistry, Point, Rect, Ref, Size, StyledElement, Visual, WeakRef,
};
use ferroui_controls::automation::peers::{
    AutomationControlType, AutomationLandmarkType, AutomationPeer, ControlAutomationPeer,
};
use ferroui_controls::automation::provider::{
    IExpandCollapseProvider, IInvokeProvider, IRangeValueProvider, IScrollProvider,
    ISelectionItemProvider, ISelectionProvider, ITextProvider, IToggleProvider, IValueProvider,
    ScrollAmount, ToggleState,
};
use ferroui_controls::automation::{
    accessibility_node_for_peer, AutomationError, AutomationProperties, ExpandCollapseState,
};
use ferroui_controls::presenters::TextPresenter;
use ferroui_controls::{
    Control, MenuItem, MenuItemToggleType, ProgressBar, ProgressRing, TextBlock, TextBox,
    ToggleSwitch, TopLevel, Window,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub type InspectResult<T> = Result<T, String>;

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Clone, Debug)]
pub struct Node {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    pub name: String,
    /// Name and value pairs: `class`, `id`, `Name`, `Text`, `IsEnabled`, `IsVisible`,
    /// `data-ferroui-type`, `data-ferroui-node-id`, `data-testid`, and WAI-ARIA metadata.
    pub attributes: Vec<String>,
    pub children: Vec<NodeId>,
}

#[derive(Clone, Debug)]
pub struct Property {
    pub name: String,
    pub value: String,
    pub priority: String,
    /// Whether the value is a local value (CSS's inline style).
    pub local: bool,
    pub read_only: bool,
}

#[derive(Clone, Debug)]
pub struct MatchedStyle {
    pub selector: String,
    pub origin: String,
    pub source: Option<Value>,
    pub properties: Vec<(String, String)>,
}

pub use crate::BoxModel;

/// Axis-aligned layout rectangle in window-relative logical DIPs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SemanticBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Complete semantic, visual, and accessibility projection of one live FerroUI node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticNode {
    pub node_id: NodeId,
    pub parent_id: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub control_type: String,
    pub name: Option<String>,
    pub automation_id: Option<String>,
    pub test_id: Option<String>,
    pub role: String,
    pub accessible_name: String,
    pub description: String,
    pub text: Option<String>,
    pub value: Option<String>,
    pub placeholder: Option<String>,
    pub classes: Vec<String>,
    pub pseudo_classes: Vec<String>,
    pub bounds: SemanticBounds,
    pub visible: bool,
    pub enabled: bool,
    pub focusable: bool,
    pub focused: bool,
    pub is_password: bool,
    pub multiline: bool,
    pub read_only: bool,
    pub checked: Option<String>,
    pub pressed: Option<String>,
    pub expanded: Option<bool>,
    pub selected: Option<bool>,
    pub range_min: Option<f64>,
    pub range_max: Option<f64>,
    pub range_value: Option<f64>,
    pub heading_level: Option<i32>,
    pub is_dialog: bool,
    pub is_hit_test_visible: bool,
    pub opacity: f64,
    pub z_index: i32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub required: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_popup: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub multiselectable: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_popup: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range_step: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visual_parent_id: Option<NodeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logical_parent_id: Option<NodeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub templated_parent_id: Option<NodeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_visual_tree: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_logical_tree: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_location: Option<Value>,
}

/// Single-RTT atomic snapshot of a FerroUI top-level window for CDP bridges and test harnesses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticSnapshot {
    pub revision: u64,
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
    pub theme_variant: String,
    pub focused_node_id: Option<NodeId>,
    pub nodes: Vec<SemanticNode>,
}

/// Maps a FerroUI [`AutomationPeer`] to its canonical WAI-ARIA 1.2 role string.
pub fn aria_role_for_peer(peer: &AutomationPeer) -> &'static str {
    if peer.is_dialog() {
        return "dialog";
    }
    if peer.get_heading_level() > 0 {
        return "heading";
    }
    let owner = peer
        .to_ref()
        .cast::<ControlAutomationPeer>()
        .and_then(|p| p.try_owner());
    if let Some(owner) = &owner {
        if owner.cast::<ToggleSwitch>().is_some() || owner.get_type().name() == "ToggleSwitch" {
            return "switch";
        }
    }
    let has_toggle = peer.get_provider::<dyn IToggleProvider>().is_some();
    let menu_item_toggle = owner
        .as_ref()
        .and_then(|o| o.cast::<MenuItem>())
        .map(|m| m.toggle_type());
    let role = match peer.get_automation_control_type() {
        AutomationControlType::Button | AutomationControlType::SplitButton => Some("button"),
        AutomationControlType::CheckBox => Some("checkbox"),
        AutomationControlType::RadioButton => Some("radio"),
        AutomationControlType::ComboBox => Some("combobox"),
        AutomationControlType::ComboBoxItem | AutomationControlType::ListItem => Some("option"),
        AutomationControlType::List => Some("listbox"),
        AutomationControlType::Edit => Some("textbox"),
        AutomationControlType::Hyperlink => Some("link"),
        AutomationControlType::Image => Some("img"),
        AutomationControlType::Menu => Some("menu"),
        AutomationControlType::MenuBar => Some("menubar"),
        AutomationControlType::MenuItem
            if menu_item_toggle == Some(MenuItemToggleType::Radio) =>
        {
            Some("menuitemradio")
        }
        AutomationControlType::MenuItem if has_toggle => Some("menuitemcheckbox"),
        AutomationControlType::MenuItem => Some("menuitem"),
        AutomationControlType::ProgressBar => Some("progressbar"),
        AutomationControlType::ScrollBar => Some("scrollbar"),
        AutomationControlType::Slider => Some("slider"),
        AutomationControlType::Spinner => Some("spinbutton"),
        AutomationControlType::StatusBar => Some("status"),
        AutomationControlType::Tab => Some("tablist"),
        AutomationControlType::TabItem => Some("tab"),
        AutomationControlType::ToolBar => Some("toolbar"),
        AutomationControlType::ToolTip => Some("tooltip"),
        AutomationControlType::Tree => Some("tree"),
        AutomationControlType::TreeItem => Some("treeitem"),
        AutomationControlType::DataGrid
        | AutomationControlType::Table
        | AutomationControlType::Calendar => Some("grid"),
        AutomationControlType::DataItem => Some("row"),
        AutomationControlType::Header => Some("rowgroup"),
        AutomationControlType::HeaderItem => Some("columnheader"),
        AutomationControlType::Document => Some("document"),
        AutomationControlType::Separator => Some("separator"),
        AutomationControlType::Group | AutomationControlType::Expander => Some("group"),
        AutomationControlType::Window
        | AutomationControlType::Pane
        | AutomationControlType::ScrollViewer => Some("region"),
        AutomationControlType::TitleBar => Some("banner"),
        AutomationControlType::Text
        | AutomationControlType::Thumb
        | AutomationControlType::Custom
        | AutomationControlType::None => None,
    };
    match (role, peer.get_landmark_type()) {
        (None | Some("group" | "region"), Some(landmark)) => match landmark {
            AutomationLandmarkType::Banner => "banner",
            AutomationLandmarkType::Complementary => "complementary",
            AutomationLandmarkType::ContentInfo => "contentinfo",
            AutomationLandmarkType::Region | AutomationLandmarkType::Custom => "region",
            AutomationLandmarkType::Form => "form",
            AutomationLandmarkType::Main => "main",
            AutomationLandmarkType::Navigation => "navigation",
            AutomationLandmarkType::Search => "search",
        },
        (Some(r), _) => r,
        (None, None) => "",
    }
}

/// Discovered open `PopupRoot` top-level with its window-relative logical DIP offset and monotonic z-boost.
pub(crate) struct PopupEntry {
    pub(crate) top: Ref<TopLevel>,
    pub(crate) visual: Ref<Visual>,
    pub(crate) object: Ref<FerroObject>,
    pub(crate) offset_x: f64,
    pub(crate) offset_y: f64,
    pub(crate) z_boost: i32,
}

/// Transitively collects all open `PopupRoot` top-levels rooted at `root_top` (including nested
/// submenus and popups inside flyouts) in stacking order with window-relative DIP offsets.
pub(crate) fn collect_popup_roots(root_top: &Ref<TopLevel>) -> Vec<PopupEntry> {
    let root_scale = root_top.render_scaling().max(0.1);
    let root_screen = root_top.point_to_screen(Point::new(0.0, 0.0));
    let mut visited: Vec<Ref<TopLevel>> = vec![root_top.clone()];
    let mut queue: std::collections::VecDeque<Ref<TopLevel>> = std::collections::VecDeque::new();
    queue.push_back(root_top.clone());
    let mut result = Vec::new();
    let mut level = 0i32;

    while let Some(owner) = queue.pop_front() {
        for popup in owner.opened_popups() {
            let Some(popup_top) = popup
                .host()
                .and_then(|h| h.as_popup_root())
                .map(|r| r.upcast::<TopLevel>())
            else {
                continue;
            };
            if visited.contains(&popup_top) || popup_top.platform_impl().is_none() {
                continue;
            }
            visited.push(popup_top.clone());
            level = level.saturating_add(1);
            let p_screen = popup_top.point_to_screen(Point::new(0.0, 0.0));
            let ox = f64::from(p_screen.x - root_screen.x) / root_scale;
            let oy = f64::from(p_screen.y - root_screen.y) / root_scale;
            let visual = popup_top.clone().upcast::<Visual>();
            let object = popup_top.clone().upcast::<FerroObject>();
            result.push(PopupEntry {
                top: popup_top.clone(),
                visual,
                object,
                offset_x: ox,
                offset_y: oy,
                z_boost: level.saturating_mul(10_000),
            });
            queue.push_back(popup_top);
        }
    }
    result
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

fn is_password_control_self(element: &Ref<StyledElement>, control_type: &str) -> bool {
    if control_type.contains("Password") {
        return true;
    }
    if let Some(tb) = element.cast::<TextBox>() {
        if tb.password_char() != '\0' {
            return true;
        }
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

pub(crate) fn should_redact_password(element: &Ref<StyledElement>, control_type: &str) -> bool {
    if is_password_control_self(element, control_type) {
        return true;
    }
    if element
        .cast::<TextPresenter>()
        .is_some_and(|tp| tp.password_char() != '\0')
    {
        return true;
    }
    if is_password_content_type(TextInputOptions::get_effective_content_type(element)) {
        return true;
    }
    let mut visited: HashSet<usize> = HashSet::new();
    let mut stack: Vec<Ref<StyledElement>> = Vec::new();
    visited.insert(std::ptr::from_ref::<StyledElement>(&**element) as usize);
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
    push_ancestors(element, &mut visited, &mut stack);
    let mut steps = 0usize;
    while let Some(cur) = stack.pop() {
        steps += 1;
        if steps > 4096 {
            break;
        }
        if is_password_control_self(&cur, cur.get_type().name())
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

pub(crate) fn is_sensitive_password_property(name: &str) -> bool {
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

fn is_indeterminate_progress(element: &Ref<StyledElement>) -> bool {
    element
        .cast::<ProgressBar>()
        .is_some_and(|pb| pb.is_indeterminate())
        || element
            .cast::<ProgressRing>()
            .is_some_and(|pr| pr.is_indeterminate())
}

fn read_orientation(element: &Ref<StyledElement>) -> Option<String> {
    let p = FerroPropertyRegistry::instance().find_registered(element.get_type(), "Orientation")?;
    let val = display_value(Some(&element.get_value_untyped(p)));
    let lower = val.trim().to_ascii_lowercase();
    if lower == "horizontal" || lower == "vertical" {
        Some(lower)
    } else {
        None
    }
}

pub struct Target {
    inspector: Rc<RefCell<Inspector>>,
    root: WeakRef<TopLevel>,
    /// The tree of the snapshots: visual or logical.
    pub tree_kind: TreeKind,
    members: HashSet<NodeId>,
    highlight: Option<Highlight>,
    revision: u64,
    saved_viewport: Option<(f64, f64)>,
}

impl Target {
    /// A target on the shared inspector of this thread.
    pub fn new(root: &Ref<TopLevel>) -> Self {
        Self::with_inspector(Inspector::shared(), root)
    }

    pub fn with_inspector(inspector: Rc<RefCell<Inspector>>, root: &Ref<TopLevel>) -> Self {
        Self {
            inspector,
            root: root.downgrade(),
            tree_kind: TreeKind::Visual,
            members: HashSet::new(),
            highlight: None,
            revision: 0,
            saved_viewport: None,
        }
    }

    pub fn root(&self) -> InspectResult<Ref<TopLevel>> {
        self.root
            .upgrade()
            .filter(|root| root.platform_impl().is_some())
            .ok_or_else(|| "Target has closed".into())
    }

    pub fn id_for(&mut self, element: &Ref<StyledElement>) -> NodeId {
        self.inspector.borrow_mut().node_id(element)
    }

    pub fn snapshot(&mut self) -> InspectResult<Vec<Node>> {
        let root_top = self.root()?;
        let root = root_top.clone().upcast::<FerroObject>();
        let tree = match self.tree_kind {
            TreeKind::Logical => TreeKind::Logical,
            TreeKind::Combined => TreeKind::Combined,
            _ => TreeKind::Visual,
        };
        let popup_roots = collect_popup_roots(&root_top);
        let mut inspector = self.inspector.borrow_mut();
        inspector.prune_if_needed();
        let root_node_id = inspector.node_id(&root);
        let popup_id_set: HashSet<NodeId> = popup_roots
            .iter()
            .map(|p| inspector.node_id(&p.object))
            .collect();
        let mut result = Vec::new();
        let mut pending: Vec<(Ref<FerroObject>, Option<NodeId>, bool)> = Vec::new();
        for p in popup_roots.iter().rev() {
            pending.push((p.object.clone(), Some(root_node_id), false));
        }
        pending.push((root, None, false));
        let mut seen = HashSet::new();
        while let Some((object, parent, parent_in_password)) = pending.pop() {
            let Some(element) = object.cast::<StyledElement>() else {
                continue;
            };
            let id = inspector.node_id(&object);
            if !seen.insert(id) {
                continue;
            }
            let children: Vec<_> = inspector
                .children(&object, tree)
                .into_iter()
                .filter(|c| {
                    c.cast::<StyledElement>().is_some()
                        && (parent.is_some() || !popup_id_set.contains(&inspector.node_id(c)))
                })
                .collect();
            let mut child_ids: Vec<NodeId> =
                children.iter().map(|c| inspector.node_id(c)).collect();
            if parent.is_none() {
                for p in &popup_roots {
                    let pid = inspector.node_id(&p.object);
                    if !child_ids.contains(&pid) {
                        child_ids.push(pid);
                    }
                }
            }
            let type_name = element.get_type().name().to_owned();
            let is_password = parent_in_password || should_redact_password(&element, &type_name);
            let mut attributes = vec![
                "class".into(),
                element.classes().snapshot().join(" "),
                "data-ferroui-type".into(),
                type_name.clone(),
                "data-ferroui-node-id".into(),
                id.to_string(),
            ];
            let elem_name = element.name();
            if let Some(name) = elem_name.clone() {
                attributes.extend(["id".into(), name.clone(), "Name".into(), name]);
            }
            for prop_name in ["Text", "IsEnabled", "IsVisible"] {
                if prop_name == "Text" && is_password {
                    continue;
                }
                if let Some(p) =
                    FerroPropertyRegistry::instance().find_registered(element.get_type(), prop_name)
                {
                    attributes.extend([
                        prop_name.into(),
                        display_value(Some(&element.get_value_untyped(p))),
                    ]);
                }
            }
            if let Some(control) = element.cast::<Control>() {
                let peer = ControlAutomationPeer::create_peer_for_element(&control);
                let auto_id = peer.get_automation_id().filter(|s| !s.is_empty());
                if let Some(aid) = &auto_id {
                    attributes.extend(["AutomationId".into(), aid.clone()]);
                }
                if let Some(test_id) = auto_id.or(elem_name) {
                    attributes.extend(["data-testid".into(), test_id]);
                }
                let role = aria_role_for_peer(&peer);
                if !role.is_empty() {
                    attributes.extend(["role".into(), role.into()]);
                }
                let accessible_name = peer.get_name();
                if !accessible_name.is_empty() {
                    attributes.extend(["aria-label".into(), accessible_name]);
                }
                let desc = peer
                    .get_full_description()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| peer.get_help_text());
                if !desc.is_empty() {
                    attributes.extend(["aria-description".into(), desc]);
                }
                let placeholder = peer.get_placeholder_text();
                if !placeholder.is_empty() {
                    attributes.extend(["aria-placeholder".into(), placeholder]);
                }
                if !peer.is_enabled() {
                    attributes.extend(["aria-disabled".into(), "true".into()]);
                }
                if AutomationProperties::get_is_required_for_form(&control) {
                    attributes.extend(["aria-required".into(), "true".into()]);
                }
                let mut emitted_checked = false;
                if let Some(toggle) = peer.get_provider::<dyn IToggleProvider>() {
                    let state = match toggle.toggle_state() {
                        ToggleState::On => "true",
                        ToggleState::Off => "false",
                        ToggleState::Indeterminate => "mixed",
                    };
                    if role == "button" {
                        attributes.extend(["aria-pressed".into(), state.into()]);
                    } else {
                        attributes.extend(["aria-checked".into(), state.into()]);
                        emitted_checked = true;
                    }
                }
                let mut shows_menu = false;
                if let Some(expand) = peer.get_provider::<dyn IExpandCollapseProvider>() {
                    match expand.expand_collapse_state() {
                        ExpandCollapseState::Expanded | ExpandCollapseState::PartiallyExpanded => {
                            attributes.extend(["aria-expanded".into(), "true".into()]);
                        }
                        ExpandCollapseState::Collapsed => {
                            attributes.extend(["aria-expanded".into(), "false".into()]);
                        }
                        ExpandCollapseState::LeafNode => {}
                    }
                    shows_menu = expand.shows_menu();
                }
                if role == "combobox" {
                    attributes.extend(["aria-haspopup".into(), "listbox".into()]);
                } else if shows_menu || matches!(type_name.as_str(), "SplitButton" | "DropDownButton")
                {
                    attributes.extend(["aria-haspopup".into(), "menu".into()]);
                }
                if let Some(sel) = peer.get_provider::<dyn ISelectionItemProvider>() {
                    if role == "radio" {
                        if !emitted_checked {
                            attributes.extend([
                                "aria-checked".into(),
                                sel.is_selected().to_string(),
                            ]);
                        }
                    } else {
                        attributes.extend([
                            "aria-selected".into(),
                            sel.is_selected().to_string(),
                        ]);
                    }
                }
                if let Some(sp) = peer.get_provider::<dyn ISelectionProvider>() {
                    if sp.can_select_multiple() {
                        attributes.extend(["aria-multiselectable".into(), "true".into()]);
                    }
                }
                let mut emitted_readonly = false;
                if let Some(val) = peer.get_provider::<dyn IValueProvider>() {
                    if !is_password {
                        if let Some(v) = val.value() {
                            attributes.extend(["Value".into(), v]);
                        }
                    }
                    if val.is_read_only() {
                        attributes.extend(["aria-readonly".into(), "true".into()]);
                        emitted_readonly = true;
                    }
                }
                if !emitted_readonly
                    && element
                        .cast::<TextBox>()
                        .is_some_and(|tb| tb.is_read_only())
                {
                    attributes.extend(["aria-readonly".into(), "true".into()]);
                    emitted_readonly = true;
                }
                if let Some(range) = peer.get_provider::<dyn IRangeValueProvider>() {
                    attributes.extend([
                        "aria-valuemin".into(),
                        range.minimum().to_string(),
                        "aria-valuemax".into(),
                        range.maximum().to_string(),
                    ]);
                    if !is_indeterminate_progress(&element) {
                        attributes.extend(["aria-valuenow".into(), range.value().to_string()]);
                    }
                    if !emitted_readonly && range.is_read_only() {
                        attributes.extend(["aria-readonly".into(), "true".into()]);
                    }
                }
                let is_multiline = peer
                    .get_provider::<dyn ITextProvider>()
                    .is_some_and(|tp| tp.is_multiline())
                    || element
                        .cast::<TextBox>()
                        .is_some_and(|tb| tb.accepts_return());
                if is_multiline {
                    attributes.extend(["aria-multiline".into(), "true".into()]);
                }
                if let Some(orient) = read_orientation(&element) {
                    attributes.extend(["aria-orientation".into(), orient]);
                }
                let level = peer.get_heading_level();
                if level > 0 {
                    attributes.extend(["aria-level".into(), level.to_string()]);
                }
            } else if let Some(test_id) = elem_name {
                attributes.extend(["data-testid".into(), test_id]);
            }
            result.push(Node {
                id,
                parent,
                name: type_name,
                attributes,
                children: child_ids,
            });
            pending.extend(children.into_iter().rev().map(|c| (c, Some(id), is_password)));
        }
        self.members = seen;
        Ok(result)
    }

    /// Captures a single-RTT atomic semantic snapshot of the entire top-level tree (including
    /// transitively open `PopupRoot`s), with exact window-relative DIP bounds, WAI-ARIA metadata,
    /// states, focus, window size, render scaling, and active theme variant.
    pub fn semantic_snapshot(&mut self) -> InspectResult<SemanticSnapshot> {
        self.semantic_snapshot_with_options(None, false)
    }

    pub fn semantic_snapshot_with_options(
        &mut self,
        tree_override: Option<TreeKind>,
        include_source: bool,
    ) -> InspectResult<SemanticSnapshot> {
        let root_top = self.root()?;
        let root_visual = root_top.clone().upcast::<Visual>();
        let root_obj = root_top.clone().upcast::<FerroObject>();
        let title = root_top
            .cast::<Window>()
            .and_then(|w| w.title())
            .unwrap_or_else(|| root_top.get_type().name().to_owned());
        let bounds = root_top.bounds().size();
        let client = root_top.client_size();
        let width = if client.width > 0.0 {
            client.width
        } else {
            bounds.width
        };
        let height = if client.height > 0.0 {
            client.height
        } else {
            bounds.height
        };
        let scale = root_top.render_scaling().max(0.1);
        let theme_variant = root_top
            .actual_theme_variant()
            .map(|v| format!("{:?}", v.key()))
            .unwrap_or_else(|| "Default".to_owned());

        let popup_roots = collect_popup_roots(&root_top);
        // Check popup focus scopes first (top-most open popup takes precedence if focused),
        // falling back to the main window's focus manager. Because FocusManager can be shared
        // across top-levels, verify the focused element actually belongs to the candidate TopLevel.
        let focused_in = |top: &Ref<TopLevel>| {
            top.focus_manager()
                .get_focused_element()
                .filter(|el| {
                    TopLevel::get_top_level(Some(&el.clone().upcast::<Visual>())).as_ref()
                        == Some(top)
                })
        };
        let focused_element = popup_roots
            .iter()
            .rev()
            .find_map(|p| focused_in(&p.top))
            .or_else(|| focused_in(&root_top));

        let tree = match tree_override.unwrap_or(self.tree_kind) {
            TreeKind::Logical => TreeKind::Logical,
            TreeKind::Combined => TreeKind::Combined,
            _ => TreeKind::Visual,
        };
        let include_tree_links = tree == TreeKind::Combined;

        let mut inspector = self.inspector.borrow_mut();
        inspector.prune_if_needed();
        let mut focused_node_id = focused_element
            .as_ref()
            .map(|el| inspector.node_id(&el.clone().upcast::<FerroObject>()));

        let root_node_id = inspector.node_id(&root_obj);
        let popup_id_set: HashSet<NodeId> = popup_roots
            .iter()
            .map(|p| inspector.node_id(&p.object))
            .collect();

        struct WalkItem {
            object: Ref<FerroObject>,
            parent_id: Option<NodeId>,
            ref_visual: Ref<Visual>,
            offset_x: f64,
            offset_y: f64,
            z_boost: i32,
            is_popup: bool,
            ancestor_hit_test_visible: bool,
            in_password: bool,
        }

        let mut nodes = Vec::new();
        let mut pending: Vec<WalkItem> = Vec::new();
        for p in popup_roots.iter().rev() {
            pending.push(WalkItem {
                object: p.object.clone(),
                parent_id: Some(root_node_id),
                ref_visual: p.visual.clone(),
                offset_x: p.offset_x,
                offset_y: p.offset_y,
                z_boost: p.z_boost,
                is_popup: true,
                ancestor_hit_test_visible: true,
                in_password: false,
            });
        }
        pending.push(WalkItem {
            object: root_obj,
            parent_id: None,
            ref_visual: root_visual,
            offset_x: 0.0,
            offset_y: 0.0,
            z_boost: 0,
            is_popup: false,
            ancestor_hit_test_visible: true,
            in_password: false,
        });
        let mut seen = HashSet::new();

        while let Some(WalkItem {
            object,
            parent_id,
            ref_visual,
            offset_x,
            offset_y,
            z_boost,
            is_popup,
            ancestor_hit_test_visible,
            in_password,
        }) = pending.pop()
        {
            let Some(element) = object.cast::<StyledElement>() else {
                continue;
            };
            let node_id = inspector.node_id(&object);
            if !seen.insert(node_id) {
                continue;
            }
            let children_objs: Vec<_> = inspector
                .children(&object, tree)
                .into_iter()
                .filter(|c| {
                    c.cast::<StyledElement>().is_some()
                        && (is_popup || !popup_id_set.contains(&inspector.node_id(c)))
                })
                .collect();
            let mut children: Vec<NodeId> = children_objs
                .iter()
                .map(|c| inspector.node_id(c))
                .collect();
            if parent_id.is_none() {
                for p in &popup_roots {
                    let pid = inspector.node_id(&p.object);
                    if !children.contains(&pid) {
                        children.push(pid);
                    }
                }
            }

            let control_type = element.get_type().name().to_owned();
            let name = element.name().filter(|s| !s.is_empty());

            let mut classes = Vec::new();
            let mut pseudo_classes = Vec::new();
            for cls in element.classes().snapshot().iter() {
                if cls.starts_with(':') {
                    pseudo_classes.push(cls.clone());
                } else {
                    classes.push(cls.clone());
                }
            }

            let (node_bounds, visible, opacity, z_index) =
                if let Some(visual) = element.cast::<Visual>() {
                    let local = Rect::from_size(visual.bounds().size());
                    let mapped = visual
                        .transform_to_visual(&ref_visual)
                        .map(|m| local.transform_to_aabb(m))
                        .unwrap_or(local);
                    (
                        SemanticBounds {
                            x: mapped.x + offset_x,
                            y: mapped.y + offset_y,
                            width: mapped.width,
                            height: mapped.height,
                        },
                        visual.is_effectively_visible(),
                        visual.opacity(),
                        visual.z_index().saturating_add(z_boost),
                    )
                } else {
                    (SemanticBounds::default(), true, 1.0, z_boost)
                };

            let (enabled, focusable, is_hit_test_visible, child_hit_test_visible) =
                if let Some(input) = element.cast::<InputElement>() {
                    let effective_ht = ancestor_hit_test_visible && input.is_hit_test_visible();
                    (
                        input.is_effectively_enabled(),
                        input.focusable(),
                        effective_ht,
                        effective_ht,
                    )
                } else {
                    (true, false, false, ancestor_hit_test_visible)
                };

            let text_box = element.cast::<TextBox>();
            let is_password = is_password_control_self(&element, &control_type);
            let redact_password =
                in_password || is_password || should_redact_password(&element, &control_type);
            let registry = FerroPropertyRegistry::instance();
            let mut password_is_empty = if let Some(tb) = &text_box {
                tb.text().is_none_or(|t| t.is_empty())
            } else if is_password {
                registry
                    .find_registered(element.get_type(), "Text")
                    .map(|p| display_value(Some(&element.get_value_untyped(p))))
                    .is_none_or(|s| s.is_empty())
            } else {
                false
            };

            let prop_text = if redact_password {
                None
            } else if let Some(tb) = &text_box {
                tb.text()
            } else if let Some(tb) = element.cast::<TextBlock>() {
                tb.text()
            } else {
                registry
                    .find_registered(element.get_type(), "Text")
                    .map(|p| display_value(Some(&element.get_value_untyped(p))))
            };
            let watermark = registry
                .find_registered(element.get_type(), "Watermark")
                .or_else(|| registry.find_registered(element.get_type(), "PlaceholderText"))
                .map(|p| display_value(Some(&element.get_value_untyped(p))))
                .filter(|s| !s.is_empty());

            let mut automation_id = None;
            let mut role = String::new();
            let mut accessible_name = String::new();
            let mut description = String::new();
            let mut value = None;
            let mut placeholder = watermark;
            let mut multiline = text_box.as_ref().is_some_and(|tb| tb.accepts_return());
            let mut read_only = text_box.as_ref().is_some_and(|tb| tb.is_read_only());
            let mut checked = None;
            let mut pressed = None;
            let mut expanded = None;
            let mut selected = None;
            let mut range_min = None;
            let mut range_max = None;
            let mut range_value = None;
            let mut range_step = None;
            let mut heading_level = None;
            let mut is_dialog = false;
            let mut required = false;
            let mut has_popup = false;
            let mut multiselectable = false;
            let orientation = read_orientation(&element);
            let mut peer_enabled = enabled;
            let mut peer_focusable = focusable;
            let mut peer_focused = focused_node_id == Some(node_id);

            if let Some(control) = element.cast::<Control>() {
                let peer = ControlAutomationPeer::create_peer_for_element(&control);
                automation_id = peer.get_automation_id().filter(|s| !s.is_empty());
                role = aria_role_for_peer(&peer).to_owned();
                accessible_name = peer.get_name();
                description = peer
                    .get_full_description()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| peer.get_help_text());
                let peer_ph = peer.get_placeholder_text();
                if !peer_ph.is_empty() {
                    placeholder = Some(peer_ph);
                }
                peer_enabled = enabled && peer.is_enabled();
                peer_focusable = focusable || peer.is_keyboard_focusable();
                peer_focused = peer_focused || peer.has_keyboard_focus();
                if peer_focused && focused_node_id.is_none() {
                    focused_node_id = Some(node_id);
                }
                is_dialog = peer.is_dialog();
                required = AutomationProperties::get_is_required_for_form(&control);
                let hl = peer.get_heading_level();
                if hl > 0 {
                    heading_level = Some(hl);
                }
                if let Some(toggle) = peer.get_provider::<dyn IToggleProvider>() {
                    let s = match toggle.toggle_state() {
                        ToggleState::On => "true",
                        ToggleState::Off => "false",
                        ToggleState::Indeterminate => "mixed",
                    };
                    if role == "button" {
                        pressed = Some(s.to_owned());
                    } else {
                        checked = Some(s.to_owned());
                    }
                }
                if let Some(exp) = peer.get_provider::<dyn IExpandCollapseProvider>() {
                    expanded = match exp.expand_collapse_state() {
                        ExpandCollapseState::Expanded | ExpandCollapseState::PartiallyExpanded => {
                            Some(true)
                        }
                        ExpandCollapseState::Collapsed => Some(false),
                        ExpandCollapseState::LeafNode => None,
                    };
                    has_popup = exp.shows_menu();
                }
                if role == "combobox"
                    || matches!(control_type.as_str(), "SplitButton" | "DropDownButton")
                {
                    has_popup = true;
                }
                if let Some(sel) = peer.get_provider::<dyn ISelectionItemProvider>() {
                    if role == "radio" {
                        if checked.is_none() {
                            checked = Some(sel.is_selected().to_string());
                        }
                    } else {
                        selected = Some(sel.is_selected());
                    }
                }
                if let Some(sp) = peer.get_provider::<dyn ISelectionProvider>() {
                    multiselectable = sp.can_select_multiple();
                }
                if let Some(vp) = peer.get_provider::<dyn IValueProvider>() {
                    if !redact_password {
                        value = vp.value();
                    } else if is_password && text_box.is_none() {
                        if let Some(v) = vp.value() {
                            password_is_empty = v.is_empty();
                        }
                    }
                    if vp.is_read_only() {
                        read_only = true;
                    }
                }
                if let Some(rp) = peer.get_provider::<dyn IRangeValueProvider>() {
                    range_min = Some(rp.minimum());
                    range_max = Some(rp.maximum());
                    if !is_indeterminate_progress(&element) {
                        range_value = Some(rp.value());
                    }
                    let sc = rp.small_change();
                    if sc.is_finite() && sc > 0.0 {
                        range_step = Some(sc);
                    }
                    if rp.is_read_only() {
                        read_only = true;
                    }
                }
                if let Some(tp) = peer.get_provider::<dyn ITextProvider>() {
                    if tp.is_multiline() {
                        multiline = true;
                    }
                }
            }

            if is_password {
                // Never disclose non-empty password plaintext over CDP/accessibility,
                // while signaling empty string on reset so projected `<input type="password">` clears.
                value = if password_is_empty {
                    Some(String::new())
                } else {
                    None
                };
            } else if redact_password {
                value = None;
            } else if value.is_none() && (role == "textbox" || control_type.contains("TextBox")) {
                value = prop_text.clone();
            }

            let test_id = automation_id.clone().or_else(|| name.clone());

            let (
                visual_parent_id,
                logical_parent_id,
                templated_parent_id,
                in_visual_tree,
                in_logical_tree,
            ) = if include_tree_links {
                let vp = object
                    .cast::<Visual>()
                    .and_then(|v| v.visual_parent())
                    .map(|p| inspector.node_id(&p.upcast::<FerroObject>()));
                let lp = element
                    .parent()
                    .map(|p| inspector.node_id(&p.upcast::<FerroObject>()));
                let tp = element
                    .templated_parent()
                    .map(|p| inspector.node_id(&p));
                let in_vis = object
                    .cast::<Visual>()
                    .is_some_and(|v| v.visual_root().is_some() || v.cast::<TopLevel>().is_some());
                let in_log = element.parent().is_some() || element.cast::<TopLevel>().is_some();
                (vp, lp, tp, Some(in_vis), Some(in_log))
            } else {
                (None, None, None, None, None)
            };
            let source_location = if include_source || include_tree_links {
                crate::source::location(&object)
            } else {
                None
            };

            nodes.push(SemanticNode {
                node_id,
                parent_id,
                children,
                control_type,
                name,
                automation_id,
                test_id,
                role,
                accessible_name,
                description,
                text: prop_text,
                value,
                placeholder,
                classes,
                pseudo_classes,
                bounds: node_bounds,
                visible,
                enabled: peer_enabled,
                focusable: peer_focusable,
                focused: peer_focused,
                is_password,
                multiline,
                read_only,
                checked,
                pressed,
                expanded,
                selected,
                range_min,
                range_max,
                range_value,
                heading_level,
                is_dialog,
                is_hit_test_visible,
                opacity,
                z_index,
                required,
                has_popup,
                multiselectable,
                is_popup,
                orientation,
                range_step,
                visual_parent_id,
                logical_parent_id,
                templated_parent_id,
                in_visual_tree,
                in_logical_tree,
                source_location,
            });
            pending.extend(children_objs.into_iter().rev().map(|c| WalkItem {
                object: c,
                parent_id: Some(node_id),
                ref_visual: ref_visual.clone(),
                offset_x,
                offset_y,
                z_boost,
                is_popup,
                ancestor_hit_test_visible: child_hit_test_visible,
                in_password: redact_password,
            }));
        }

        focused_node_id = focused_node_id.filter(|id| seen.contains(id));
        self.members = seen;
        self.revision = self.revision.saturating_add(1);
        Ok(SemanticSnapshot {
            revision: self.revision,
            title,
            width,
            height,
            scale,
            theme_variant,
            focused_node_id,
            nodes,
        })
    }

    /// Resolves `id` to its live [`StyledElement`] in O(depth) by walking ancestry up to
    /// `self.root()` or any transitively open `PopupRoot` owned by `self.root()`.
    pub fn element(&mut self, id: NodeId) -> InspectResult<Ref<StyledElement>> {
        let root_top = self.root()?;
        let inspector = self.inspector.borrow();
        let object = inspector.resolve(id)?;
        let element = object
            .cast::<StyledElement>()
            .ok_or_else(|| format!("Node {id} is not an element"))?;
        let attached = self.is_attached_to_target(&inspector, &root_top, &element);
        drop(inspector);
        if attached {
            self.members.insert(id);
            Ok(element)
        } else {
            self.members.remove(&id);
            Err(format!("Unknown or detached node {id}"))
        }
    }

    /// Returns `true` if `element` is attached to `root_top` or any transitively open `PopupRoot`
    /// owned by `root_top` in O(depth) without walking the entire window tree.
    fn is_attached_to_target(
        &self,
        inspector: &Inspector,
        root_top: &Ref<TopLevel>,
        element: &Ref<StyledElement>,
    ) -> bool {
        let root_visual = root_top.clone().upcast::<Visual>();
        let root_styled = root_top.clone().upcast::<StyledElement>();
        let check_logical = || {
            let mut popup_styleds: Option<Vec<Ref<StyledElement>>> = None;
            let mut cur = Some(element.clone());
            let mut steps = 0usize;
            while let Some(el) = cur {
                if inspector.is_overlay(&el) {
                    return false;
                }
                if el == root_styled {
                    return true;
                }
                let p_list = popup_styleds.get_or_insert_with(|| {
                    collect_popup_roots(root_top)
                        .into_iter()
                        .map(|p| p.top.upcast::<StyledElement>())
                        .collect()
                });
                if p_list.contains(&el) {
                    return true;
                }
                steps += 1;
                if steps > 512 {
                    break;
                }
                cur = el.parent();
            }
            false
        };
        let check_visual = || {
            let mut popup_visuals: Option<Vec<Ref<Visual>>> = None;
            let Some(vis) = element.cast::<Visual>() else {
                return false;
            };
            let mut cur = Some(vis);
            let mut steps = 0usize;
            while let Some(v) = cur {
                if inspector.is_overlay(&v) {
                    return false;
                }
                if v == root_visual {
                    return true;
                }
                let next = v.visual_parent();
                if next.is_none() {
                    let list = popup_visuals.get_or_insert_with(|| {
                        collect_popup_roots(root_top)
                            .into_iter()
                            .map(|p| p.visual)
                            .collect()
                    });
                    if list.contains(&v) {
                        return true;
                    }
                }
                steps += 1;
                if steps > 512 {
                    break;
                }
                cur = next;
            }
            false
        };

        match self.tree_kind {
            TreeKind::Logical => check_logical(),
            TreeKind::Combined => check_visual() || check_logical(),
            _ => check_visual(),
        }
    }

    /// The nodes below `scope` (the whole tree without one) that match the selector, in document
    /// order. Supports both the framework's selector syntax (including logical ancestry) and
    /// standard CSS attribute selectors (`[data-testid="..."]`, `[role="button"]`,
    /// `[aria-label="..."]`, `Button[data-testid="..."]`).
    pub fn query(&mut self, scope: Option<NodeId>, query: &str) -> InspectResult<Vec<NodeId>> {
        let nodes = self.snapshot()?;
        if let Some(scope_id) = scope {
            if !self.members.contains(&scope_id) {
                return Err(format!("Unknown or detached node {scope_id}"));
            }
        }
        let trimmed = query.trim();
        let mut css_matched = None;
        if trimmed.contains('[') && !trimmed.contains("[(") {
            if let Ok(Some(matcher)) = parse_css_attr_selector(trimmed) {
                let mut descendants = HashSet::new();
                let mut found = Vec::new();
                for node in &nodes {
                    let in_scope = scope.is_none()
                        || node.parent == scope
                        || node.parent.is_some_and(|p| descendants.contains(&p));
                    if in_scope {
                        descendants.insert(node.id);
                    }
                    if in_scope && Some(node.id) != scope && matcher.matches(node) {
                        found.push(node.id);
                    }
                }
                if !found.is_empty() {
                    return Ok(found);
                }
                css_matched = Some(found);
            }
        }
        let inspector = self.inspector.borrow();
        let (selector, reads_sensitive_password_prop) =
            match inspector.parse_selector_with_meta(query) {
                Ok(parsed) => parsed,
                Err(err) => {
                    if let Some(empty) = css_matched {
                        return Ok(empty);
                    }
                    return Err(err);
                }
            };
        let mut descendants = HashSet::new();
        let mut found = Vec::new();
        for node in nodes {
            let in_scope = scope.is_none()
                || node.parent == scope
                || node.parent.is_some_and(|p| descendants.contains(&p));
            if in_scope {
                descendants.insert(node.id);
            }
            if in_scope && Some(node.id) != scope {
                let Some(element) = inspector
                    .resolve(node.id)
                    .ok()
                    .and_then(|o| o.cast::<StyledElement>())
                else {
                    continue;
                };
                if reads_sensitive_password_prop
                    && should_redact_password(&element, element.get_type().name())
                {
                    continue;
                }
                if selector
                    .as_ref()
                    .is_none_or(|s| s.match_(&element, None, false).is_match())
                {
                    found.push(node.id);
                }
            }
        }
        Ok(found)
    }

    pub fn properties(&mut self, id: NodeId) -> InspectResult<Vec<Property>> {
        let element = self.element(id)?;
        let redact = should_redact_password(&element, element.get_type().name());
        Ok(Inspector::properties(&element)
            .into_iter()
            .map(|p| {
                let raw_value = display_value(Some(&p.value));
                let value = if redact && is_sensitive_password_property(&p.name) {
                    if raw_value.is_empty() {
                        String::new()
                    } else {
                        "[redacted]".into()
                    }
                } else {
                    raw_value
                };
                Property {
                    value,
                    priority: p.priority_name(),
                    local: p.is_local(),
                    read_only: p.read_only,
                    name: p.name,
                }
            })
            .collect())
    }

    /// `class` replaces the classes (not the pseudo-classes); any other name sets the local value
    /// of a property from text. The name of an element cannot change after it has been styled.
    pub fn set_attribute(&mut self, id: NodeId, name: &str, value: &str) -> InspectResult<()> {
        let element = self.element(id)?;
        match name {
            "id" | "Name" => Err("Name is immutable after styling".into()),
            "class" => {
                let classes = element.classes();
                // Pseudo-classes are framework state, not editable CSS classes.
                if value.split_whitespace().any(|c| c.starts_with(':')) {
                    return Err("Pseudo-classes are read-only".into());
                }
                for class in classes.snapshot().iter().filter(|c| !c.starts_with(':')) {
                    classes.remove(class);
                }
                classes.add_range(value.split_whitespace());
                Ok(())
            }
            _ => {
                if should_redact_password(&element, element.get_type().name())
                    && is_password_protection_property(name)
                {
                    let base = name.rsplit('.').next().unwrap_or(name);
                    let allows_safe_reveal_off = base == "RevealPassword"
                        && value.trim().eq_ignore_ascii_case("false");
                    if !allows_safe_reveal_off {
                        return Err(format!(
                            "Cannot modify password protection property '{name}' on a password control"
                        ));
                    }
                }
                Inspector::set_property(&element, name, Some(Rc::new(value.to_owned()))).map(|_| ())
            }
        }
    }

    /// Clears a local property value on a node.
    pub fn clear_property(&mut self, id: NodeId, name: &str) -> InspectResult<()> {
        let element = self.element(id)?;
        if should_redact_password(&element, element.get_type().name())
            && is_password_protection_property(name)
        {
            let base = name.rsplit('.').next().unwrap_or(name);
            if base != "RevealPassword" {
                return Err(format!(
                    "Cannot clear password protection property '{name}' on a password control"
                ));
            }
        }
        Inspector::clear_property(&element, name).map(|_| ())
    }

    /// The active frames that apply to the node, with their origin, source, and setters.
    pub fn matched_styles(&mut self, id: NodeId) -> InspectResult<Vec<MatchedStyle>> {
        let element = self.element(id)?;
        let redact = should_redact_password(&element, element.get_type().name());
        Ok(Inspector::styles(&element)
            .into_iter()
            .filter(|frame| frame.active)
            .map(|frame| MatchedStyle {
                selector: frame.selector.unwrap_or(frame.kind),
                origin: frame.origin,
                source: frame.source,
                properties: frame
                    .setters
                    .into_iter()
                    .map(|(name, value)| {
                        let raw = display_value(value.as_ref());
                        let val = if redact && is_sensitive_password_property(&name) {
                            if raw.is_empty() {
                                String::new()
                            } else {
                                "[redacted]".into()
                            }
                        } else {
                            raw
                        };
                        (name, val)
                    })
                    .collect(),
            })
            .collect())
    }

    /// Computes full local, window, and physical bounds, DPI, thicknesses, affine transform,
    /// and layout validity state for `id`.
    pub fn computed_bounds(&mut self, id: NodeId) -> InspectResult<Value> {
        let root_top = self.root()?;
        let element = self.element(id)?;
        let obj: Ref<FerroObject> = element.upcast();
        self.inspector
            .borrow_mut()
            .computed_bounds(&obj, Some(&root_top))
    }

    /// Returns full applied style/theme/template/local frames, per-property effective origins,
    /// contributor cascades, and inherited ancestor styles for `id`.
    pub fn style_origins(
        &mut self,
        id: NodeId,
        properties: Option<&[String]>,
        include_inactive: bool,
        include_inherited: bool,
    ) -> InspectResult<Value> {
        let element = self.element(id)?;
        let obj: Ref<FerroObject> = element.upcast();
        self.inspector
            .borrow_mut()
            .style_origins(&obj, properties, include_inactive, include_inherited)
    }

    /// Resolves the target object (`node_id` or this target's root window) for simulated input
    /// so callers can drop mutable session borrows before dispatching input.
    #[doc(hidden)]
    pub fn prepare_simulate_input(&mut self, node_id: Option<NodeId>) -> InspectResult<Ref<FerroObject>> {
        match node_id {
            Some(id) => Ok(self.element(id)?.upcast()),
            None => Ok(self.root()?.upcast()),
        }
    }

    /// Dispatches a structured `simulate_input` payload on a previously resolved target object.
    #[doc(hidden)]
    pub fn run_simulate_input(target: &Ref<FerroObject>, args: &Value) -> InspectResult<Value> {
        crate::headless_input::simulate_input(target, args)
    }

    /// Prepares a live ProGPU/compositor or headless framebuffer capture for this target while
    /// validating any optional `node_id` against this target's tree so callers can release outer
    /// borrows (e.g. CDP `RefCell<Browser>`) before waiting on the compositor.
    #[doc(hidden)]
    pub fn prepare_capture_framebuffer(
        &mut self,
        args: &Value,
    ) -> InspectResult<crate::framebuffer::PreparedFramebufferCapture> {
        let root_top = self.root()?;
        let mut effective_args = args.clone();
        match effective_args.get("node_id") {
            None | Some(Value::Null) => {
                let root_id = self.inspector.borrow_mut().node_id(&root_top);
                if let Some(obj) = effective_args.as_object_mut() {
                    obj.insert("node_id".into(), json!(root_id));
                }
            }
            Some(v) => {
                let id = v
                    .as_u64()
                    .filter(|n| *n > 0)
                    .ok_or("node_id must be a positive integer")?;
                let _ = self.element(id)?;
            }
        }
        let mut inspector = self.inspector.borrow_mut();
        crate::framebuffer::prepare_capture_framebuffer(&mut inspector, &effective_args)
    }

    /// Executes a prepared framebuffer capture without borrowing `Target` or [`Inspector`].
    #[doc(hidden)]
    pub fn run_capture_framebuffer(
        prepared: crate::framebuffer::PreparedFramebufferCapture,
    ) -> InspectResult<Value> {
        crate::framebuffer::run_capture_framebuffer(prepared)
    }

    /// Captures a live ProGPU/compositor or headless framebuffer for this target (or a cropped
    /// child node), releasing the shared [`Inspector`] borrow before waiting for the compositor.
    pub fn capture_framebuffer(&mut self, args: &Value) -> InspectResult<Value> {
        let prepared = self.prepare_capture_framebuffer(args)?;
        Self::run_capture_framebuffer(prepared)
    }

    pub fn box_model(&mut self, id: NodeId) -> InspectResult<BoxModel> {
        let root_top = self.root()?;
        let visual = self
            .element(id)?
            .cast::<Visual>()
            .ok_or("Node is not a visual")?;
        if let Ok(model) = Inspector::box_model(&visual, &root_top.clone().upcast()) {
            return Ok(model);
        }
        // Visual lives inside an open `PopupRoot`: compute relative to that popup and translate.
        for popup in collect_popup_roots(&root_top) {
            if let Ok(mut model) = Inspector::box_model(&visual, &popup.visual) {
                let shift = |r: Rect| {
                    Rect::new(r.x + popup.offset_x, r.y + popup.offset_y, r.width, r.height)
                };
                model.content = shift(model.content);
                model.padding = shift(model.padding);
                model.border = shift(model.border);
                model.margin = shift(model.margin);
                return Ok(model);
            }
        }
        Err("Node has no transform to the root".into())
    }

    /// The bounds of the top level, from its origin.
    pub fn bounds(&self) -> InspectResult<Rect> {
        let root = self.root()?;
        let client = root.client_size();
        let size = if client.width > 0.0 && client.height > 0.0 {
            client
        } else {
            root.bounds().size()
        };
        Ok(Rect::from_size(size))
    }

    /// A PNG of the whole top level (including open popups).
    pub fn screenshot(&self) -> InspectResult<Vec<u8>> {
        self.screenshot_clipped(None, 1.0)
    }

    /// A PNG of the top level (including open popups), optionally clipped to `clip` (in logical
    /// DIPs) at `scale`.
    pub fn screenshot_clipped(&self, clip: Option<Rect>, scale: f64) -> InspectResult<Vec<u8>> {
        self.screenshot_encoded(clip, scale, "png", None, false)
    }

    /// Captures the top level (compositing any transitively open `PopupRoot`s) in `"png"` or
    /// `"jpeg"` format, optionally clipped to `clip` at `scale`, with JPEG `quality` (0..=100)
    /// or fast PNG compression (`optimize_for_speed`).
    pub fn screenshot_encoded(
        &self,
        clip: Option<Rect>,
        scale: f64,
        format: &str,
        quality: Option<i32>,
        optimize_for_speed: bool,
    ) -> InspectResult<Vec<u8>> {
        let root = self.root()?;
        let options = match format {
            "png" => Inspector::png_options(optimize_for_speed),
            "jpeg" | "jpg" => Inspector::jpeg_options(quality.unwrap_or(85)),
            other => {
                return Err(format!(
                    "Unsupported screenshot format '{other}' (expected png or jpeg)"
                ))
            }
        };
        let popups: Vec<(Ref<Visual>, f64, f64)> = collect_popup_roots(&root)
            .into_iter()
            .map(|p| (p.visual, p.offset_x, p.offset_y))
            .collect();
        Ok(
            Inspector::screenshot_with_options(&root.upcast(), &popups, clip, scale, options)?
                .data,
        )
    }

    /// Hit-tests `point` (window-relative logical DIPs) against open `PopupRoot`s first in
    /// reverse stacking order, then against `self.root()`, excluding inspector highlight adorners
    /// and click-through popups.
    pub fn node_for_location(&mut self, point: Point) -> InspectResult<NodeId> {
        let root_top = self.root()?;
        let inspector = self.inspector.borrow();
        let hit_popup = |top: &Ref<TopLevel>, local: Point| {
            top.get_visual_at_filtered(local, &|v: &Visual| {
                v.is_visible()
                    && !inspector.is_overlay(v)
                    && v.to_ref()
                        .cast::<InputElement>()
                        .is_none_or(|ie| ie.is_hit_test_visible())
            })
        };
        let hit_root = |top: &Ref<TopLevel>, local: Point| {
            top.get_visual_at_filtered(local, &|v: &Visual| {
                v.is_visible() && !inspector.is_overlay(v)
            })
        };
        let mut found = None;
        for popup in collect_popup_roots(&root_top).into_iter().rev() {
            if !popup.top.is_visible() || !popup.top.is_hit_test_visible() {
                continue;
            }
            let local = Point::new(point.x - popup.offset_x, point.y - popup.offset_y);
            let client = popup.top.client_size();
            let bounds = popup.top.bounds().size();
            let w = if client.width > 0.0 {
                client.width
            } else {
                bounds.width
            };
            let h = if client.height > 0.0 {
                client.height
            } else {
                bounds.height
            };
            if local.x >= 0.0 && local.y >= 0.0 && local.x <= w && local.y <= h {
                if let Some(visual) = hit_popup(&popup.top, local) {
                    found = Some(visual);
                    break;
                }
            }
        }
        let visual = match found {
            Some(v) => v,
            None => hit_root(&root_top, point).ok_or_else(|| "No node at point".to_owned())?,
        };
        drop(inspector);
        Ok(self.id_for(&visual.upcast::<StyledElement>()))
    }

    /// Scrolls the control into view through its automation peer and `Control::bring_into_view`.
    pub fn scroll_into_view(&mut self, id: NodeId) -> InspectResult<()> {
        let control = self
            .element(id)?
            .cast::<Control>()
            .ok_or("Node is not a control")?;
        let peer = ControlAutomationPeer::create_peer_for_element(&control);
        peer.bring_into_view();
        control.bring_into_view();
        Ok(())
    }

    /// Invokes a UI Automation pattern (`invoke`, `toggle`, `expand`, `collapse`, `select`,
    /// `add_to_selection`, `remove_from_selection`, `set_value`, `select_all`, `set_range_value`,
    /// `scroll_into_view`, `scroll`, `set_scroll_percent`) on the target control.
    pub fn invoke_pattern(
        &mut self,
        id: NodeId,
        pattern: &str,
        value: Option<&str>,
        range_value: Option<f64>,
    ) -> InspectResult<()> {
        let element = self.element(id)?;
        Self::invoke_pattern_on_element(&element, pattern, value, range_value)
    }

    /// Invokes a UI Automation pattern directly on an already-resolved [`StyledElement`] so
    /// callers such as `ferroui-devtools` can drop mutable session borrows before dispatching
    /// patterns that may enter a nested UI modal loop.
    #[doc(hidden)]
    pub fn invoke_pattern_on_element(
        element: &Ref<StyledElement>,
        pattern: &str,
        value: Option<&str>,
        range_value: Option<f64>,
    ) -> InspectResult<()> {
        let control = element
            .cast::<Control>()
            .ok_or("Node has no automation peer")?;
        let peer = ControlAutomationPeer::create_peer_for_element(&control);
        let unsupported = || format!("Automation pattern '{pattern}' is not supported by this node");
        match pattern {
            "invoke" => peer
                .get_provider::<dyn IInvokeProvider>()
                .ok_or_else(unsupported)?
                .invoke()
                .map_err(|e| AutomationError::from(e).to_string()),
            "toggle" => peer
                .get_provider::<dyn IToggleProvider>()
                .ok_or_else(unsupported)?
                .toggle()
                .map_err(|e| e.to_string()),
            "expand" => peer
                .get_provider::<dyn IExpandCollapseProvider>()
                .ok_or_else(unsupported)?
                .expand()
                .map_err(|e| e.to_string()),
            "collapse" => peer
                .get_provider::<dyn IExpandCollapseProvider>()
                .ok_or_else(unsupported)?
                .collapse()
                .map_err(|e| e.to_string()),
            "select" => peer
                .get_provider::<dyn ISelectionItemProvider>()
                .ok_or_else(unsupported)?
                .select()
                .map_err(|e| e.to_string()),
            "add_to_selection" | "addToSelection" => peer
                .get_provider::<dyn ISelectionItemProvider>()
                .ok_or_else(unsupported)?
                .add_to_selection()
                .map_err(|e| e.to_string()),
            "remove_from_selection" | "removeFromSelection" => peer
                .get_provider::<dyn ISelectionItemProvider>()
                .ok_or_else(unsupported)?
                .remove_from_selection()
                .map_err(|e| e.to_string()),
            "set_value" | "setValue" => {
                let text = value.ok_or("value is required for set_value")?;
                if !peer.is_enabled() {
                    return Err("Control is disabled".into());
                }
                if let Some(provider) = peer.get_provider::<dyn IValueProvider>() {
                    if provider.is_read_only() {
                        return Err("Value is read-only".into());
                    }
                    return provider.set_value(Some(text)).map_err(|e| e.to_string());
                }
                if let Some(tb) = element.cast::<TextBox>() {
                    if tb.is_read_only() {
                        return Err("Value is read-only".into());
                    }
                    tb.set_text(Some(text));
                    return Ok(());
                }
                Err(unsupported())
            }
            "select_all" | "selectAll" => {
                if !peer.is_enabled() {
                    return Err("Control is disabled".into());
                }
                if let Some(tb) = element.cast::<TextBox>() {
                    tb.focus();
                    tb.select_all();
                    return Ok(());
                }
                Err(unsupported())
            }
            "set_range_value" | "setRangeValue" => {
                let v = range_value
                    .or_else(|| value.and_then(|s| s.parse::<f64>().ok()))
                    .filter(|n| n.is_finite())
                    .ok_or("finite numeric value is required for set_range_value")?;
                let provider = peer
                    .get_provider::<dyn IRangeValueProvider>()
                    .ok_or_else(unsupported)?;
                if provider.is_read_only() {
                    return Err("Range value is read-only".into());
                }
                provider.set_value(v).map_err(|e| e.to_string())
            }
            "scroll_into_view" | "scrollIntoView" => {
                peer.bring_into_view();
                control.bring_into_view();
                Ok(())
            }
            "scroll" => {
                let provider = peer
                    .get_provider::<dyn IScrollProvider>()
                    .ok_or_else(unsupported)?;
                let spec = value.unwrap_or("no_amount,small_increment").trim();
                let (h, v) = if let Some((h_raw, v_raw)) = spec.split_once(',') {
                    if v_raw.contains(',') {
                        return Err("scroll expects at most two comma-separated amounts".into());
                    }
                    (
                        parse_scroll_amount(h_raw.trim())?,
                        parse_scroll_amount(v_raw.trim())?,
                    )
                } else {
                    let amt = parse_scroll_amount(spec)?;
                    if spec.eq_ignore_ascii_case("left") || spec.eq_ignore_ascii_case("right") {
                        (amt, ScrollAmount::NoAmount)
                    } else {
                        (ScrollAmount::NoAmount, amt)
                    }
                };
                provider.scroll(h, v).map_err(|e| e.to_string())
            }
            "set_scroll_percent" | "setScrollPercent" => {
                let provider = peer
                    .get_provider::<dyn IScrollProvider>()
                    .ok_or_else(unsupported)?;
                let (h, v) = if let Some(s) = value {
                    let trimmed = s.trim();
                    if let Some((h_raw, v_raw)) = trimmed.split_once(',') {
                        if v_raw.contains(',') {
                            return Err(
                                "set_scroll_percent expects at most two comma-separated numbers"
                                    .into(),
                            );
                        }
                        (parse_scroll_percent(h_raw)?, parse_scroll_percent(v_raw)?)
                    } else {
                        (-1.0, parse_scroll_percent(trimmed)?)
                    }
                } else {
                    let vp = range_value.unwrap_or(0.0);
                    validate_scroll_percent(vp)?;
                    (-1.0, vp)
                };
                provider.set_scroll_percent(h, v).map_err(|e| e.to_string())
            }
            _ => Err(format!("Unknown automation pattern: {pattern}")),
        }
    }

    /// Resizes the target top-level window to logical DIPs `(width, height)`.
    /// Either dimension may be `0.0` to retain its current size (matching CDP `Emulation`).
    pub fn set_viewport_size(&mut self, width: f64, height: f64) -> InspectResult<()> {
        if !width.is_finite() || !height.is_finite() || width < 0.0 || height < 0.0 {
            return Err("Viewport dimensions must be finite nonnegative numbers".into());
        }
        let root = self.root()?;
        let cur = {
            let c = root.client_size();
            if c.width > 0.0 && c.height > 0.0 {
                c
            } else {
                root.bounds().size()
            }
        };
        let target_w = if width == 0.0 { cur.width } else { width };
        let target_h = if height == 0.0 { cur.height } else { height };
        if !(1.0..=16384.0).contains(&target_w) || !(1.0..=16384.0).contains(&target_h) {
            return Err("Viewport dimensions must be finite numbers in 1..=16384".into());
        }
        if self.saved_viewport.is_none() && cur.width >= 1.0 && cur.height >= 1.0 {
            self.saved_viewport = Some((cur.width, cur.height));
        }
        root.set_width(target_w);
        root.set_height(target_h);
        root.measure(Size::new(target_w, target_h));
        root.arrange(Rect::new(0.0, 0.0, target_w, target_h));
        Ok(())
    }

    /// Restores the viewport dimensions saved prior to [`Self::set_viewport_size`], if any.
    pub fn clear_viewport_override(&mut self) -> InspectResult<()> {
        if let Some((w, h)) = self.saved_viewport.take() {
            let root = self.root()?;
            root.set_width(w);
            root.set_height(h);
            root.measure(Size::new(w, h));
            root.arrange(Rect::new(0.0, 0.0, w, h));
        }
        Ok(())
    }

    /// Switches this target top-level's requested theme variant (`"light"`, `"dark"`, or `None`
    /// for default), without mutating unrelated windows.
    pub fn set_color_scheme(&self, scheme: Option<&str>) -> InspectResult<()> {
        let variant = match scheme.map(str::trim) {
            None | Some("") | Some("default") | Some("no-preference") => None,
            Some(s) if s.eq_ignore_ascii_case("dark") => Some(ThemeVariant::dark()),
            Some(s) if s.eq_ignore_ascii_case("light") => Some(ThemeVariant::light()),
            Some(other) => {
                return Err(format!(
                    "Unsupported color scheme '{other}' (expected dark, light, or empty)"
                ))
            }
        };
        let root = self.root()?;
        root.set_requested_theme_variant(variant);
        Ok(())
    }

    /// Activates / brings the target window to the front when supported.
    pub fn bring_to_front(&self) -> InspectResult<()> {
        let root = self.root()?;
        if let Some(win) = root.cast::<Window>() {
            win.activate();
        }
        Ok(())
    }

    /// Closes the target window when it is a `Window`.
    pub fn close(&self) -> InspectResult<()> {
        let root = self.root()?;
        if let Some(win) = root.cast::<Window>() {
            win.close();
            Ok(())
        } else {
            Err("Target is not a closable window".into())
        }
    }

    /// Serializes a node (or the entire document root) as clean XML/HTML markup for `DOM.getOuterHTML`.
    pub fn outer_html(&mut self, id: Option<NodeId>) -> InspectResult<String> {
        let nodes = self.snapshot()?;
        let map: HashMap<NodeId, &Node> = nodes.iter().map(|n| (n.id, n)).collect();
        let root_id = match id {
            None | Some(1) => nodes
                .first()
                .map(|n| n.id)
                .ok_or_else(|| "Empty document".to_owned())?,
            Some(nid) => {
                if !map.contains_key(&nid) {
                    return Err(format!("Unknown or detached node {nid}"));
                }
                nid
            }
        };
        let mut out = String::new();
        write_node_markup(root_id, &map, &mut out, 0);
        Ok(out)
    }

    /// Returns layout pass & render frame statistics for this target.
    pub fn frame_stats(&mut self) -> InspectResult<Value> {
        let root = self.root()?;
        let layout = root.layout_manager();
        let timing = layout.last_pass_timing();
        let mut inspector = self.inspector.borrow_mut();
        let id = inspector.node_id(&root);
        let render = inspector.frame_stats_snapshot(&root);
        Ok(json!({
            "nodeId": id,
            "layoutPassCount": layout.total_pass_count(),
            "layoutTimingAvailable": timing.is_some(),
            "layoutMs": timing.map_or(0.0, |t| t.elapsed.as_secs_f64() * 1000.0),
            "renderUpdates": render
                .get("rendered_scene_updates")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            "lastFrameIntervalMs": render.get("last_interval_ms").and_then(Value::as_f64),
            "sinceLastFrameMs": render
                .get("since_last_update_ms")
                .and_then(Value::as_f64),
        }))
    }

    /// Runs FerroUI's WCAG contrast & layout visual audit across all visible nodes of this target.
    pub fn visual_audit(&mut self) -> InspectResult<Value> {
        let root = self.root()?;
        let root_viewport = root.upcast::<Visual>();
        let nodes = self.snapshot()?;
        let inspector = self.inspector.borrow();
        let mut items = Vec::new();
        for node in &nodes {
            let Some(visual) = inspector
                .resolve(node.id)
                .ok()
                .and_then(|o| o.cast::<Visual>())
            else {
                continue;
            };
            let owning_viewport = TopLevel::get_top_level(Some(&visual))
                .map(|tl| tl.upcast::<Visual>())
                .unwrap_or_else(|| root_viewport.clone());
            for finding in check_visual(&visual, &owning_viewport) {
                items.push(json!({
                    "code": finding.code(),
                    "message": finding.message(),
                    "nodeId": node.id,
                    "controlType": node.name,
                }));
            }
        }
        Ok(json!({ "findings": items }))
    }

    pub fn hide_highlight(&mut self) {
        self.highlight = None;
    }

    pub fn highlight(&mut self, id: NodeId) -> InspectResult<()> {
        self.hide_highlight();
        let visual = self
            .element(id)?
            .cast::<Visual>()
            .ok_or("Node is not a visual")?;
        self.highlight = Some(self.inspector.borrow_mut().highlight(&visual)?);
        Ok(())
    }
}

fn validate_scroll_percent(v: f64) -> InspectResult<()> {
    if v.is_finite() && (v == -1.0 || (0.0..=100.0).contains(&v)) {
        Ok(())
    } else {
        Err("Scroll percent must be -1 or a finite number in 0..=100".into())
    }
}

fn parse_scroll_percent(raw: &str) -> InspectResult<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("none")
        || trimmed.eq_ignore_ascii_case("no_scroll")
    {
        return Ok(-1.0);
    }
    let v = trimmed
        .parse::<f64>()
        .map_err(|_| format!("Invalid scroll percent '{trimmed}'"))?;
    validate_scroll_percent(v)?;
    Ok(v)
}

fn parse_scroll_amount(name: &str) -> InspectResult<ScrollAmount> {
    match name.to_ascii_lowercase().as_str() {
        "none" | "no_amount" | "noamount" => Ok(ScrollAmount::NoAmount),
        "small_increment" | "smallincrement" | "down" | "right" => Ok(ScrollAmount::SmallIncrement),
        "large_increment" | "largeincrement" | "pagedown" => Ok(ScrollAmount::LargeIncrement),
        "small_decrement" | "smalldecrement" | "up" | "left" => Ok(ScrollAmount::SmallDecrement),
        "large_decrement" | "largedecrement" | "pageup" => Ok(ScrollAmount::LargeDecrement),
        other => Err(format!("Unsupported scroll amount '{other}'")),
    }
}

fn sanitize_xml_name(raw: &str, out: &mut String) {
    let mut first = true;
    for ch in raw.chars() {
        let valid = if first {
            ch.is_ascii_alphabetic() || ch == '_'
        } else {
            ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.')
        };
        if valid {
            out.push(ch);
        } else {
            out.push('_');
        }
        first = false;
    }
    if first {
        out.push_str("Node");
    }
}

fn write_node_markup(id: NodeId, map: &HashMap<NodeId, &Node>, out: &mut String, depth: usize) {
    if depth > 256 {
        return;
    }
    let Some(node) = map.get(&id) else {
        return;
    };
    out.push('<');
    let tag_start = out.len();
    sanitize_xml_name(&node.name, out);
    let tag = out[tag_start..].to_owned();
    for pair in node.attributes.as_chunks::<2>().0 {
        if pair[1].is_empty() {
            continue;
        }
        out.push(' ');
        sanitize_xml_name(&pair[0], out);
        out.push_str("=\"");
        escape_xml_attr(&pair[1], out);
        out.push('"');
    }
    if node.children.is_empty() {
        out.push_str("/>");
    } else {
        out.push('>');
        for child in &node.children {
            write_node_markup(*child, map, out, depth + 1);
        }
        out.push_str("</");
        out.push_str(&tag);
        out.push('>');
    }
}

fn escape_xml_attr(value: &str, out: &mut String) {
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
}

#[derive(Clone, Debug)]
enum AttrOp {
    Exists,
    Equals(String, bool),
    WordMatch(String, bool),
    DashMatch(String, bool),
    Contains(String, bool),
    StartsWith(String, bool),
    EndsWith(String, bool),
}

#[derive(Clone, Debug)]
struct CssAttrSelector {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<(String, AttrOp)>,
}

impl CssAttrSelector {
    fn matches(&self, node: &Node) -> bool {
        if let Some(tag) = &self.tag {
            if tag != "*" && !node.name.eq_ignore_ascii_case(tag) {
                return false;
            }
        }
        if let Some(expected_id) = &self.id {
            let actual = node_attr(node, "id").or_else(|| node_attr(node, "Name"));
            if actual != Some(expected_id.as_str()) {
                return false;
            }
        }
        if !self.classes.is_empty() {
            let class_str = node_attr(node, "class").unwrap_or("");
            for cls in &self.classes {
                if !class_str.split_whitespace().any(|c| c == cls) {
                    return false;
                }
            }
        }
        for (name, op) in &self.attrs {
            let actual = node_attr(node, name);
            let ok = match op {
                AttrOp::Exists => actual.is_some(),
                AttrOp::Equals(v, ci) => actual.is_some_and(|a| {
                    if *ci {
                        a.eq_ignore_ascii_case(v)
                    } else {
                        a == v
                    }
                }),
                AttrOp::WordMatch(v, ci) => actual.is_some_and(|a| {
                    !v.is_empty()
                        && !v.chars().any(char::is_whitespace)
                        && a.split_whitespace().any(|w| {
                            if *ci {
                                w.eq_ignore_ascii_case(v)
                            } else {
                                w == v
                            }
                        })
                }),
                AttrOp::DashMatch(v, ci) => actual.is_some_and(|a| {
                    if *ci {
                        a.eq_ignore_ascii_case(v)
                            || (a.len() > v.len()
                                && a.is_char_boundary(v.len())
                                && a[..v.len()].eq_ignore_ascii_case(v)
                                && a.as_bytes()[v.len()] == b'-')
                    } else {
                        a == v || a.strip_prefix(v.as_str()).is_some_and(|r| r.starts_with('-'))
                    }
                }),
                AttrOp::Contains(v, ci) => actual.is_some_and(|a| {
                    !v.is_empty()
                        && if *ci {
                            a.to_ascii_lowercase().contains(&v.to_ascii_lowercase())
                        } else {
                            a.contains(v.as_str())
                        }
                }),
                AttrOp::StartsWith(v, ci) => actual.is_some_and(|a| {
                    !v.is_empty()
                        && if *ci {
                            a.len() >= v.len()
                                && a.is_char_boundary(v.len())
                                && a[..v.len()].eq_ignore_ascii_case(v)
                        } else {
                            a.starts_with(v.as_str())
                        }
                }),
                AttrOp::EndsWith(v, ci) => actual.is_some_and(|a| {
                    !v.is_empty()
                        && if *ci {
                            a.len() >= v.len()
                                && a.is_char_boundary(a.len() - v.len())
                                && a[a.len() - v.len()..].eq_ignore_ascii_case(v)
                        } else {
                            a.ends_with(v.as_str())
                        }
                }),
            };
            if !ok {
                return false;
            }
        }
        true
    }
}

fn node_attr<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    node.attributes
        .as_chunks::<2>()
        .0
        .iter()
        .find(|pair| pair[0].eq_ignore_ascii_case(name))
        .map(|pair| pair[1].as_str())
}

fn is_selector_delim(b: u8) -> bool {
    b.is_ascii_whitespace() || matches!(b, b'.' | b'#' | b'[' | b':' | b'>' | b',' | b'+' | b'~')
}

/// Parses a simple CSS compound selector containing `[...]` attribute filters (e.g.
/// `[data-testid="Submit"]`, `Button[role="button"].primary`, `#SearchBox[aria-label*="Search" i]`).
/// Returns `Ok(None)` if the input contains combinators or FerroUI-specific syntax so the
/// caller falls back to the framework selector parser.
fn parse_css_attr_selector(input: &str) -> InspectResult<Option<CssAttrSelector>> {
    if input.len() > 4096 {
        return Err("Selector must contain 1..4096 bytes".into());
    }
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut tag: Option<String> = None;
    let mut id: Option<String> = None;
    let mut classes = Vec::new();
    let mut attrs = Vec::new();

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() || matches!(b, b'>' | b',' | b'+' | b'~' | b':') {
            return Ok(None);
        }
        if b == b'#' {
            i += 1;
            let start = i;
            while i < bytes.len() && !is_selector_delim(bytes[i]) {
                i += 1;
            }
            if i == start {
                return Err("Empty id in selector".into());
            }
            id = Some(input[start..i].to_owned());
        } else if b == b'.' {
            i += 1;
            let start = i;
            while i < bytes.len() && !is_selector_delim(bytes[i]) {
                i += 1;
            }
            if i == start {
                return Err("Empty class in selector".into());
            }
            classes.push(input[start..i].to_owned());
        } else if b == b'[' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let name_start = i;
            while i < bytes.len()
                && !matches!(
                    bytes[i],
                    b'=' | b'*' | b'^' | b'$' | b'~' | b'|' | b']' | b' ' | b'\t' | b'\n' | b'\r'
                )
            {
                i += 1;
            }
            let attr_name = input[name_start..i].trim();
            if attr_name.is_empty() {
                return Err("Empty attribute name in selector".into());
            }
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() {
                return Err("Unclosed attribute selector".into());
            }
            let op = if bytes[i] == b']' {
                i += 1;
                AttrOp::Exists
            } else {
                let kind = match bytes[i] {
                    b'=' => {
                        i += 1;
                        0
                    }
                    b'*' if bytes.get(i + 1) == Some(&b'=') => {
                        i += 2;
                        1
                    }
                    b'^' if bytes.get(i + 1) == Some(&b'=') => {
                        i += 2;
                        2
                    }
                    b'$' if bytes.get(i + 1) == Some(&b'=') => {
                        i += 2;
                        3
                    }
                    b'~' if bytes.get(i + 1) == Some(&b'=') => {
                        i += 2;
                        4
                    }
                    b'|' if bytes.get(i + 1) == Some(&b'=') => {
                        i += 2;
                        5
                    }
                    _ => return Err("Unsupported operator in attribute selector".into()),
                };
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                let value = if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                    let quote = bytes[i];
                    i += 1;
                    let mut val = String::new();
                    let mut closed = false;
                    while i < bytes.len() {
                        if bytes[i] == b'\\' && i + 1 < bytes.len() {
                            i += 1;
                            if let Some(ch) = input[i..].chars().next() {
                                val.push(ch);
                                i += ch.len_utf8();
                            }
                            continue;
                        }
                        if bytes[i] == quote {
                            i += 1;
                            closed = true;
                            break;
                        }
                        let Some(ch) = input[i..].chars().next() else {
                            break;
                        };
                        val.push(ch);
                        i += ch.len_utf8();
                    }
                    if !closed {
                        return Err("Unterminated quoted attribute value".into());
                    }
                    val
                } else {
                    let val_start = i;
                    while i < bytes.len() && bytes[i] != b']' && !bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    input[val_start..i].to_owned()
                };
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                let mut case_insensitive = false;
                if i < bytes.len() && matches!(bytes[i], b'i' | b'I' | b's' | b'S') {
                    case_insensitive = matches!(bytes[i], b'i' | b'I');
                    i += 1;
                    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                }
                if bytes.get(i) != Some(&b']') {
                    return Err("Expected ']' closing attribute selector".into());
                }
                i += 1;
                match kind {
                    0 => AttrOp::Equals(value, case_insensitive),
                    1 => AttrOp::Contains(value, case_insensitive),
                    2 => AttrOp::StartsWith(value, case_insensitive),
                    3 => AttrOp::EndsWith(value, case_insensitive),
                    4 => AttrOp::WordMatch(value, case_insensitive),
                    _ => AttrOp::DashMatch(value, case_insensitive),
                }
            };
            attrs.push((attr_name.to_owned(), op));
        } else if tag.is_none() && attrs.is_empty() && id.is_none() && classes.is_empty() {
            let start = i;
            while i < bytes.len() && !is_selector_delim(bytes[i]) {
                i += 1;
            }
            tag = Some(input[start..i].to_owned());
        } else {
            return Ok(None);
        }
    }

    if attrs.is_empty() {
        Ok(None)
    } else {
        Ok(Some(CssAttrSelector {
            tag,
            id,
            classes,
            attrs,
        }))
    }
}
