//! One top level (a window or a popup) as the target of the Chrome DevTools Protocol endpoint
//! (`ferroui-devtools`). A target is a view of the shared [`Inspector`]: the node IDs, selectors,
//! properties, styles, layout boxes, screenshots and highlights are the inspector's; the target
//! keeps its root, the tree it shows (visual or logical), which nodes are in that tree, and its
//! highlight. Every operation checks that the node is in the current tree, so a control that has
//! been detached cannot be driven through its ID until it is attached again. UI thread only.
use crate::{check_visual, display_value, Highlight, Inspector, NodeId, TreeKind};
use ferroui_base::input::InputElement;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{
    FerroObject, FerroPropertyRegistry, Rect, Ref, Size, StyledElement, Visual, WeakRef,
};
use ferroui_controls::automation::peers::{
    AutomationControlType, AutomationLandmarkType, AutomationPeer, ControlAutomationPeer,
};
use ferroui_controls::automation::provider::{
    IExpandCollapseProvider, IInvokeProvider, IRangeValueProvider, ISelectionItemProvider,
    ITextProvider, IToggleProvider, IValueProvider, ToggleState,
};
use ferroui_controls::automation::{AutomationError, ExpandCollapseState};
use ferroui_controls::{Application, Control, TextBox, TopLevel, Window};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub type InspectResult<T> = Result<T, String>;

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
    if let Some(owner) = peer
        .to_ref()
        .cast::<ControlAutomationPeer>()
        .and_then(|p| p.try_owner())
    {
        if owner.get_type().name() == "ToggleSwitch" {
            return "switch";
        }
    }
    let has_toggle = peer.get_provider::<dyn IToggleProvider>().is_some();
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

pub struct Target {
    inspector: Rc<RefCell<Inspector>>,
    root: WeakRef<TopLevel>,
    /// The tree of the snapshots: visual or logical.
    pub tree_kind: TreeKind,
    members: HashSet<NodeId>,
    highlight: Option<Highlight>,
    revision: u64,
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
        let root = self.root()?.upcast::<FerroObject>();
        let tree = if self.tree_kind == TreeKind::Logical {
            TreeKind::Logical
        } else {
            TreeKind::Visual
        };
        let mut inspector = self.inspector.borrow_mut();
        let mut result = Vec::new();
        let mut pending = vec![(root, None)];
        let mut seen = HashSet::new();
        while let Some((object, parent)) = pending.pop() {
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
                .filter(|c| c.cast::<StyledElement>().is_some())
                .collect();
            let child_ids = children.iter().map(|c| inspector.node_id(c)).collect();
            let type_name = element.get_type().name().to_owned();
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
                let help = peer.get_help_text();
                if !help.is_empty() {
                    attributes.extend(["aria-description".into(), help]);
                }
                let placeholder = peer.get_placeholder_text();
                if !placeholder.is_empty() {
                    attributes.extend(["aria-placeholder".into(), placeholder]);
                }
                if !peer.is_enabled() {
                    attributes.extend(["aria-disabled".into(), "true".into()]);
                }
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
                    }
                }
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
                }
                if let Some(sel) = peer.get_provider::<dyn ISelectionItemProvider>() {
                    attributes.extend([
                        "aria-selected".into(),
                        sel.is_selected().to_string(),
                    ]);
                }
                if let Some(val) = peer.get_provider::<dyn IValueProvider>() {
                    if let Some(v) = val.value() {
                        attributes.extend(["Value".into(), v]);
                    }
                    if val.is_read_only() {
                        attributes.extend(["aria-readonly".into(), "true".into()]);
                    }
                }
                if let Some(range) = peer.get_provider::<dyn IRangeValueProvider>() {
                    attributes.extend([
                        "aria-valuemin".into(),
                        range.minimum().to_string(),
                        "aria-valuemax".into(),
                        range.maximum().to_string(),
                        "aria-valuenow".into(),
                        range.value().to_string(),
                    ]);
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
            pending.extend(children.into_iter().rev().map(|c| (c, Some(id))));
        }
        self.members = seen;
        Ok(result)
    }

    /// Captures a single-RTT atomic semantic snapshot of the entire top-level tree,
    /// including exact window-relative DIP bounds, WAI-ARIA metadata, states, focus,
    /// window size, render scaling, and active theme variant.
    pub fn semantic_snapshot(&mut self) -> InspectResult<SemanticSnapshot> {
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
        let focused_element = root_top.focus_manager().get_focused_element();

        let tree = if self.tree_kind == TreeKind::Logical {
            TreeKind::Logical
        } else {
            TreeKind::Visual
        };

        let mut inspector = self.inspector.borrow_mut();
        let focused_node_id = focused_element
            .as_ref()
            .map(|el| inspector.node_id(&el.clone().upcast::<FerroObject>()));

        let root_node_id = inspector.node_id(&root_obj);
        let root_screen = root_top.point_to_screen(ferroui_base::Point::new(0.0, 0.0));
        let mut popup_roots: Vec<(Ref<FerroObject>, Ref<Visual>, f64, f64)> = Vec::new();
        for popup in root_top.opened_popups() {
            if let Some(popup_top) = popup
                .host()
                .and_then(|h| h.as_popup_root())
                .map(|r| r.upcast::<TopLevel>())
            {
                let p_screen = popup_top.point_to_screen(ferroui_base::Point::new(0.0, 0.0));
                let ox = f64::from(p_screen.x - root_screen.x) / scale;
                let oy = f64::from(p_screen.y - root_screen.y) / scale;
                let p_vis = popup_top.clone().upcast::<Visual>();
                let p_obj = popup_top.upcast::<FerroObject>();
                popup_roots.push((p_obj, p_vis, ox, oy));
            }
        }

        struct WalkItem {
            object: Ref<FerroObject>,
            parent_id: Option<NodeId>,
            ref_visual: Ref<Visual>,
            offset_x: f64,
            offset_y: f64,
            z_boost: i32,
        }

        let mut nodes = Vec::new();
        let mut pending: Vec<WalkItem> = Vec::new();
        for (p_obj, p_vis, ox, oy) in popup_roots.iter().rev() {
            pending.push(WalkItem {
                object: p_obj.clone(),
                parent_id: Some(root_node_id),
                ref_visual: p_vis.clone(),
                offset_x: *ox,
                offset_y: *oy,
                z_boost: 10_000,
            });
        }
        pending.push(WalkItem {
            object: root_obj,
            parent_id: None,
            ref_visual: root_visual.clone(),
            offset_x: 0.0,
            offset_y: 0.0,
            z_boost: 0,
        });
        let mut seen = HashSet::new();

        while let Some(WalkItem {
            object,
            parent_id,
            ref_visual,
            offset_x,
            offset_y,
            z_boost,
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
                .filter(|c| c.cast::<StyledElement>().is_some())
                .collect();
            let mut children: Vec<NodeId> = children_objs
                .iter()
                .map(|c| inspector.node_id(c))
                .collect();
            if parent_id.is_none() {
                for (p_obj, _, _, _) in &popup_roots {
                    let pid = inspector.node_id(p_obj);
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

            let (enabled, focusable, is_hit_test_visible) =
                if let Some(input) = element.cast::<InputElement>() {
                    (
                        input.is_effectively_enabled(),
                        input.focusable(),
                        input.is_hit_test_visible(),
                    )
                } else {
                    (true, false, false)
                };

            let registry = FerroPropertyRegistry::instance();
            let prop_text = registry
                .find_registered(element.get_type(), "Text")
                .map(|p| display_value(Some(&element.get_value_untyped(p))));
            let watermark = registry
                .find_registered(element.get_type(), "Watermark")
                .or_else(|| registry.find_registered(element.get_type(), "PlaceholderText"))
                .map(|p| display_value(Some(&element.get_value_untyped(p))))
                .filter(|s| !s.is_empty());

            let mut is_password = control_type.contains("Password");
            if let Some(tb) = element.cast::<TextBox>() {
                if tb.password_char() != '\0' {
                    is_password = true;
                }
            }

            let mut automation_id = None;
            let mut role = String::new();
            let mut accessible_name = String::new();
            let mut description = String::new();
            let mut value = None;
            let mut placeholder = watermark;
            let mut multiline = false;
            let mut read_only = false;
            let mut checked = None;
            let mut pressed = None;
            let mut expanded = None;
            let mut selected = None;
            let mut range_min = None;
            let mut range_max = None;
            let mut range_value = None;
            let mut heading_level = None;
            let mut is_dialog = false;
            let mut peer_enabled = enabled;
            let mut peer_focusable = focusable;
            let mut peer_focused = focused_node_id == Some(node_id);

            if let Some(control) = element.cast::<Control>() {
                let peer = ControlAutomationPeer::create_peer_for_element(&control);
                automation_id = peer.get_automation_id().filter(|s| !s.is_empty());
                role = aria_role_for_peer(&peer).to_owned();
                accessible_name = peer.get_name();
                description = peer.get_help_text();
                let peer_ph = peer.get_placeholder_text();
                if !peer_ph.is_empty() {
                    placeholder = Some(peer_ph);
                }
                peer_enabled = enabled && peer.is_enabled();
                peer_focusable = focusable || peer.is_keyboard_focusable();
                peer_focused = peer_focused || peer.has_keyboard_focus();
                is_dialog = peer.is_dialog();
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
                }
                if let Some(sel) = peer.get_provider::<dyn ISelectionItemProvider>() {
                    selected = Some(sel.is_selected());
                }
                if let Some(vp) = peer.get_provider::<dyn IValueProvider>() {
                    value = vp.value();
                    read_only = vp.is_read_only();
                }
                if let Some(rp) = peer.get_provider::<dyn IRangeValueProvider>() {
                    range_min = Some(rp.minimum());
                    range_max = Some(rp.maximum());
                    range_value = Some(rp.value());
                    if rp.is_read_only() {
                        read_only = true;
                    }
                }
                if let Some(tp) = peer.get_provider::<dyn ITextProvider>() {
                    multiline = tp.is_multiline();
                }
            }

            if value.is_none() && (role == "textbox" || control_type.contains("TextBox")) {
                value = prop_text.clone();
            }

            let test_id = automation_id.clone().or_else(|| name.clone());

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
            });
            pending.extend(children_objs.into_iter().rev().map(|c| WalkItem {
                object: c,
                parent_id: Some(node_id),
                ref_visual: ref_visual.clone(),
                offset_x,
                offset_y,
                z_boost,
            }));
        }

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

    /// The element of a node of the current tree.
    pub fn element(&mut self, id: NodeId) -> InspectResult<Ref<StyledElement>> {
        self.snapshot()?;
        if !self.members.contains(&id) {
            return Err(format!("Unknown or detached node {id}"));
        }
        self.inspector
            .borrow()
            .resolve(id)?
            .cast::<StyledElement>()
            .ok_or_else(|| format!("Node {id} is not an element"))
    }

    /// The nodes below `scope` (the whole tree without one) that match the selector, in document
    /// order. Supports both the framework's selector syntax (including logical ancestry) and
    /// standard CSS attribute selectors (`[data-testid="..."]`, `[role="button"]`,
    /// `[aria-label="..."]`, `Button[data-testid="..."]`).
    pub fn query(&mut self, scope: Option<NodeId>, query: &str) -> InspectResult<Vec<NodeId>> {
        let nodes = self.snapshot()?;
        if let Some(scope) = scope {
            self.element(scope)?;
        }
        let trimmed = query.trim();
        if trimmed.contains('[') {
            if let Some(matcher) = parse_css_attr_selector(trimmed)? {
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
                return Ok(found);
            }
        }
        let inspector = self.inspector.borrow();
        let selector = inspector.parse_selector(query)?;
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
        Ok(Inspector::properties(&element)
            .into_iter()
            .map(|p| Property {
                value: display_value(Some(&p.value)),
                priority: p.priority_name(),
                local: p.is_local(),
                read_only: p.read_only,
                name: p.name,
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
                Inspector::set_property(&element, name, Some(Rc::new(value.to_owned()))).map(|_| ())
            }
        }
    }

    /// Clears a local property value on a node.
    pub fn clear_property(&mut self, id: NodeId, name: &str) -> InspectResult<()> {
        let element = self.element(id)?;
        Inspector::clear_property(&element, name).map(|_| ())
    }

    /// The active frames that apply to the node, with their setters.
    pub fn matched_styles(&mut self, id: NodeId) -> InspectResult<Vec<MatchedStyle>> {
        let element = self.element(id)?;
        Ok(Inspector::styles(&element)
            .into_iter()
            .filter(|frame| frame.active)
            .map(|frame| MatchedStyle {
                selector: frame.selector.unwrap_or(frame.kind),
                properties: frame
                    .setters
                    .into_iter()
                    .map(|(name, value)| (name, display_value(value.as_ref())))
                    .collect(),
            })
            .collect())
    }

    pub fn box_model(&mut self, id: NodeId) -> InspectResult<BoxModel> {
        let visual = self
            .element(id)?
            .cast::<Visual>()
            .ok_or("Node is not a visual")?;
        Inspector::box_model(&visual, &self.root()?.upcast())
    }

    /// The bounds of the top level, from its origin.
    pub fn bounds(&self) -> InspectResult<Rect> {
        Ok(Rect::from_size(self.root()?.bounds().size()))
    }

    /// A PNG of the whole top level.
    pub fn screenshot(&self) -> InspectResult<Vec<u8>> {
        Ok(Inspector::screenshot(&self.root()?.upcast(), 1.0)?.data)
    }

    /// A PNG of the top level, optionally clipped to `clip` (in logical DIPs) at `scale`.
    pub fn screenshot_clipped(&self, clip: Option<Rect>, scale: f64) -> InspectResult<Vec<u8>> {
        Ok(Inspector::screenshot_clipped(&self.root()?.upcast(), clip, scale)?.data)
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
    /// `add_to_selection`, `remove_from_selection`, `set_value`, `set_range_value`,
    /// `scroll_into_view`) on the target control.
    pub fn invoke_pattern(
        &mut self,
        id: NodeId,
        pattern: &str,
        value: Option<&str>,
        range_value: Option<f64>,
    ) -> InspectResult<()> {
        let element = self.element(id)?;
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
                if let Some(provider) = peer.get_provider::<dyn IValueProvider>() {
                    if provider.is_read_only() {
                        return Err("Value is read-only".into());
                    }
                    return provider.set_value(Some(text)).map_err(|e| e.to_string());
                }
                if FerroPropertyRegistry::instance()
                    .find_registered(element.get_type(), "Text")
                    .is_some()
                {
                    Inspector::set_property(&element, "Text", Some(Rc::new(text.to_owned())))
                        .map(|_| ())
                } else {
                    Err(unsupported())
                }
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
            _ => Err(format!("Unknown automation pattern: {pattern}")),
        }
    }

    /// Resizes the target top-level window to logical DIPs `(width, height)`.
    pub fn set_viewport_size(&self, width: f64, height: f64) -> InspectResult<()> {
        if !width.is_finite()
            || !height.is_finite()
            || !(1.0..=16384.0).contains(&width)
            || !(1.0..=16384.0).contains(&height)
        {
            return Err("Viewport dimensions must be finite numbers in 1..=16384".into());
        }
        let root = self.root()?;
        root.set_width(width);
        root.set_height(height);
        root.measure(Size::new(width, height));
        root.arrange(Rect::new(0.0, 0.0, width, height));
        Ok(())
    }

    /// Switches the application's requested theme variant (`"light"`, `"dark"`, or `None` for default).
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
        if let Some(app) = Application::current() {
            app.set_requested_theme_variant(variant);
        }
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

    /// Returns layout pass & frame statistics for this target.
    pub fn frame_stats(&mut self) -> InspectResult<Value> {
        let root = self.root()?;
        let layout = root.layout_manager();
        let timing = layout.last_pass_timing();
        let id = self.inspector.borrow_mut().node_id(&root);
        Ok(json!({
            "nodeId": id,
            "layoutPassCount": layout.total_pass_count(),
            "layoutTimingAvailable": timing.is_some(),
            "layoutMs": timing.map_or(0.0, |t| t.elapsed.as_secs_f64() * 1000.0),
        }))
    }

    /// Runs FerroUI's WCAG contrast & layout visual audit across all visible nodes of this target.
    pub fn visual_audit(&mut self) -> InspectResult<Value> {
        let root = self.root()?;
        let viewport = root.upcast::<Visual>();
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
            for finding in check_visual(&visual, &viewport) {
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

fn write_node_markup(id: NodeId, map: &HashMap<NodeId, &Node>, out: &mut String, depth: usize) {
    if depth > 256 {
        return;
    }
    let Some(node) = map.get(&id) else {
        return;
    };
    out.push('<');
    out.push_str(&node.name);
    for pair in node.attributes.as_chunks::<2>().0 {
        if pair[1].is_empty() {
            continue;
        }
        out.push(' ');
        out.push_str(&pair[0]);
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
        out.push_str(&node.name);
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
    Equals(String),
    Contains(String),
    StartsWith(String),
    EndsWith(String),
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
                AttrOp::Equals(v) => actual == Some(v.as_str()),
                AttrOp::Contains(v) => actual.is_some_and(|a| a.contains(v.as_str())),
                AttrOp::StartsWith(v) => actual.is_some_and(|a| a.starts_with(v.as_str())),
                AttrOp::EndsWith(v) => actual.is_some_and(|a| a.ends_with(v.as_str())),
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

/// Parses a simple CSS compound selector containing `[...]` attribute filters (e.g.
/// `[data-testid="Submit"]`, `Button[role="button"]`, `#SearchBox[aria-label*="Search"]`).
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

    // Parse optional leading tag/id/class tokens before `[`.
    while i < bytes.len() && bytes[i] != b'[' {
        if bytes[i].is_ascii_whitespace() || matches!(bytes[i], b'>' | b',' | b'+') {
            return Ok(None);
        }
        if bytes[i] == b'#' {
            i += 1;
            let start = i;
            while i < bytes.len() && !matches!(bytes[i], b'.' | b'#' | b'[' | b':' | b' ') {
                i += 1;
            }
            if i == start {
                return Err("Empty id in selector".into());
            }
            id = Some(input[start..i].to_owned());
        } else if bytes[i] == b'.' {
            i += 1;
            let start = i;
            while i < bytes.len() && !matches!(bytes[i], b'.' | b'#' | b'[' | b':' | b' ') {
                i += 1;
            }
            if i == start {
                return Err("Empty class in selector".into());
            }
            classes.push(input[start..i].to_owned());
        } else if bytes[i] == b':' {
            return Ok(None);
        } else {
            let start = i;
            while i < bytes.len() && !matches!(bytes[i], b'.' | b'#' | b'[' | b':' | b' ') {
                i += 1;
            }
            tag = Some(input[start..i].to_owned());
        }
    }

    while i < bytes.len() {
        if bytes[i] != b'[' {
            return Ok(None);
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len()
            && !matches!(
                bytes[i],
                b'=' | b'*' | b'^' | b'$' | b']' | b' ' | b'\t' | b'\n' | b'\r'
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
                        val.push(bytes[i] as char);
                        i += 1;
                        continue;
                    }
                    if bytes[i] == quote {
                        i += 1;
                        closed = true;
                        break;
                    }
                    let ch = input[i..].chars().next().unwrap();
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
            if bytes.get(i) != Some(&b']') {
                return Err("Expected ']' closing attribute selector".into());
            }
            i += 1;
            match kind {
                0 => AttrOp::Equals(value),
                1 => AttrOp::Contains(value),
                2 => AttrOp::StartsWith(value),
                _ => AttrOp::EndsWith(value),
            }
        };
        attrs.push((attr_name.to_owned(), op));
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
