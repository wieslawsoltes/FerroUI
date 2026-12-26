//! The access helper of a view: UI-agnostic [`IAccessibilityNode`] trees as
//! virtual views of the Android accessibility tree.
//!
//! Each node that is reached gets a virtual view ID and the node info providers
//! of the accessibility patterns it supports. The system asks for the node of a
//! virtual view, performs actions on it and asks which virtual view is at a
//! point; changes of a node are sent as accessibility events.

use crate::automation::expand_collapse_node_info_provider::ExpandCollapseNodeInfoProvider;
use crate::automation::invoke_node_info_provider::InvokeNodeInfoProvider;
use crate::automation::node_info::{
    NodeInfo, ACTION_CLEAR_FOCUS, ACTION_FOCUS, CONTENT_CHANGE_TYPE_CONTENT_DESCRIPTION, CONTENT_CHANGE_TYPE_SUBTREE,
    CONTENT_CHANGE_TYPE_TEXT, FOCUS_INPUT,
};
use crate::automation::range_value_node_info_provider::RangeValueNodeInfoProvider;
use crate::automation::scroll_node_info_provider::ScrollNodeInfoProvider;
use crate::automation::selection_item_node_info_provider::SelectionItemNodeInfoProvider;
use crate::automation::toggle_node_info_provider::ToggleNodeInfoProvider;
use crate::automation::value_node_info_provider::ValueNodeInfoProvider;
use crate::automation::{INodeInfoProvider, NodeActionArguments};
use crate::explore_by_touch_helper::{
    ExploreByTouchHelper, IAccessibilityHost, IExploreByTouchCallbacks, IVirtualViewOwner, INVALID_ID,
};
use ferroui_accessibility_contracts::{
    AccessibilityNodeId, AutomationControlType, AutomationElementIdentifiers, IAccessibilityNode,
};
use ferroui_geometry::{PixelPoint, PixelRect, Point};
use ferroui_platform_core::{IDisposable, Subscription};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

/// Whether a node of the control type is a container of other elements.
pub(crate) fn is_container_type(control_type: AutomationControlType) -> bool {
    matches!(
        control_type,
        AutomationControlType::Calendar
            | AutomationControlType::ComboBoxItem
            | AutomationControlType::Custom
            | AutomationControlType::DataGrid
            | AutomationControlType::DataItem
            | AutomationControlType::Document
            | AutomationControlType::Expander
            | AutomationControlType::Group
            | AutomationControlType::List
            | AutomationControlType::ListItem
            | AutomationControlType::Menu
            | AutomationControlType::MenuBar
            | AutomationControlType::MenuItem
            | AutomationControlType::None
            | AutomationControlType::Pane
            | AutomationControlType::ScrollViewer
            | AutomationControlType::SplitButton
            | AutomationControlType::Tab
            | AutomationControlType::TabItem
            | AutomationControlType::Table
            | AutomationControlType::TitleBar
            | AutomationControlType::ToolBar
            | AutomationControlType::Tree
            | AutomationControlType::TreeItem
            | AutomationControlType::Window
    )
}

/// The bounds of a node (left, top, right, bottom): the rectangle between
/// the two corners of the bounds of its node on the screen.
pub(crate) fn bounds_in_screen_of(top_left: PixelPoint, bottom_right: PixelPoint) -> (i32, i32, i32, i32) {
    let screen_rect = PixelRect::from_points(top_left, bottom_right);
    (screen_rect.x, screen_rect.y, screen_rect.x + screen_rect.width, screen_rect.y + screen_rect.height)
}

/// What the helper asks of the view it belongs to and of its top-level.
pub(crate) trait IAccessHelperView {
    /// A pixel of the view (not of the screen: hover events are relative to the view) as a
    /// point of the client area of the top-level.
    fn point_to_client(&self, point: PixelPoint) -> Point;

    /// A point of the root element of the top-level on the screen, or
    /// `None` while the top-level has no screen origin.
    fn point_to_screen(&self, point: Point) -> Option<PixelPoint>;
}

/// What the helper keeps for a node it gave a virtual view.
struct PeerRegistration {
    node_info_providers: Vec<Box<dyn INodeInfoProvider>>,
    /// The handlers on the events of the node.
    subscriptions: RefCell<Vec<Subscription>>,
}

impl PeerRegistration {
    fn dispose(&self) {
        drop(self.subscriptions.take());
    }
}

pub struct FerroAccessHelper {
    this: Weak<FerroAccessHelper>,
    base: ExploreByTouchHelper,

    nodes: RefCell<HashMap<i32, Rc<dyn IAccessibilityNode>>>,
    /// The virtual view of a node, keyed by its stable [`AccessibilityNodeId`].
    node_ids: RefCell<HashMap<AccessibilityNodeId, i32>>,

    node_info_providers: RefCell<HashMap<AccessibilityNodeId, Rc<PeerRegistration>>>,

    /// Virtual view IDs must be allocated from a monotonic counter rather
    /// than derived from the size of `node_info_providers`: entries
    /// are removed when their owner leaves the tree, so the count of
    /// the map does not grow monotonically and reusing it would hand out an
    /// ID that is still in use.
    next_peer_view_id: Cell<i32>,

    view: Rc<dyn IAccessHelperView>,

    root_focus_subscription: RefCell<Option<Subscription>>,
    host_has_focus: Cell<Option<bool>>,
}

impl FerroAccessHelper {
    /// Creates an access helper for a view; if `root_node` is provided it is
    /// registered immediately as virtual view `0`.
    pub(crate) fn new(
        view: Rc<dyn IAccessHelperView>,
        host: Rc<dyn IAccessibilityHost>,
        root_node: Option<Rc<dyn IAccessibilityNode>>,
    ) -> Rc<Self> {
        let this = Rc::new_cyclic(|this: &Weak<Self>| Self {
            this: this.clone(),
            base: ExploreByTouchHelper::new(host),
            nodes: RefCell::new(HashMap::new()),
            node_ids: RefCell::new(HashMap::new()),
            node_info_providers: RefCell::new(HashMap::new()),
            next_peer_view_id: Cell::new(0),
            view,
            root_focus_subscription: RefCell::new(None),
            host_has_focus: Cell::new(None),
        });

        if let Some(root) = root_node {
            this.set_root_node(Some(root));
        }

        this
    }

    /// Installs or clears the root accessibility node for this view (virtual view `0`).
    pub fn set_root_node(&self, root_node: Option<Rc<dyn IAccessibilityNode>>) {
        *self.root_focus_subscription.borrow_mut() = None;
        let old_registrations: Vec<Rc<PeerRegistration>> =
            self.node_info_providers.borrow_mut().drain().map(|(_, reg)| reg).collect();
        for reg in old_registrations {
            reg.dispose();
        }
        self.nodes.borrow_mut().clear();
        self.node_ids.borrow_mut().clear();
        self.next_peer_view_id.set(0);

        if let Some(root) = root_node {
            self.get_or_create_node_info_providers_from_node(&root);
            if let Some(provider) = root.as_embedded_root() {
                let weak = self.this.clone();
                let subscription = provider.on_focus_changed(Rc::new(move || {
                    if let Some(this) = weak.upgrade() {
                        this.synchronize_input_focus();
                    }
                }));
                *self.root_focus_subscription.borrow_mut() = Some(Subscription::new(subscription));
                self.synchronize_input_focus();
            }
        }
    }

    /// Gives the keyboard focus of the virtual views to the node that has the focus of the
    /// framework, or to none while the host view does not have the focus of the system; returns
    /// the virtual view it gave the focus to, or `None` for a root without `IEmbeddedRootAccessibilityNode`.
    fn synchronize_input_focus(&self) -> Option<i32> {
        let provider = self.root_node()?.as_embedded_root()?;
        let node = if self.host_has_focus.get() == Some(false) {
            None
        } else {
            provider.get_focus().filter(|node| node.has_keyboard_focus() && !node.is_interop())
        };
        let id = node.map_or(INVALID_ID, |node| self.get_or_create_node_info_providers_from_node(&node));
        self.base.synchronize_keyboard_focus(id);
        Some(id)
    }

    /// `ACTION_FOCUS` and `ACTION_CLEAR_FOCUS` of a virtual view of an embedded root.
    fn perform_input_focus_action(&self, virtual_view_id: i32, action: i32) -> bool {
        let Some(node) = self.nodes.borrow().get(&virtual_view_id).cloned() else {
            return false;
        };
        if action == ACTION_FOCUS {
            if node.has_keyboard_focus() || !node.is_enabled() || !node.is_keyboard_focusable() || node.is_offscreen() {
                return false;
            }
            if !self.base.ensure_host_input_focus() {
                return false;
            }
            self.host_has_focus.set(Some(true));
            node.set_focus();
            self.synchronize_input_focus();
            node.has_keyboard_focus()
        } else {
            if !node.has_keyboard_focus() {
                return false;
            }
            if !node.clear_focus() {
                return false;
            }
            self.synchronize_input_focus();
            !node.has_keyboard_focus()
        }
    }

    fn get_node_info_providers_from_virtual_view_id(&self, virtual_view_id: i32) -> Option<Rc<PeerRegistration>> {
        let node = self.nodes.borrow().get(&virtual_view_id).cloned()?;
        self.node_info_providers.borrow().get(&node.node_id()).cloned()
    }

    /// The virtual view ID of a node the helper already knows.
    fn node_virtual_id(&self, node: &dyn IAccessibilityNode) -> Option<i32> {
        self.node_ids.borrow().get(&node.node_id()).copied()
    }

    /// Returns the virtual view ID of `node`, assigning and registering one when it has none.
    pub fn get_or_create_node_info_providers_from_node(&self, node: &Rc<dyn IAccessibilityNode>) -> i32 {
        let key = node.node_id();
        if let Some(peer_view_id) = self.node_virtual_id(node.as_ref()) {
            if self.node_info_providers.borrow().contains_key(&key) {
                return peer_view_id;
            }
        }

        let peer_view_id = self.next_peer_view_id.get();
        self.next_peer_view_id.set(peer_view_id + 1);
        self.nodes.borrow_mut().insert(peer_view_id, node.clone());
        self.node_ids.borrow_mut().insert(key, peer_view_id);

        let mut subscriptions: Vec<Subscription> = Vec::new();

        let weak = self.this.clone();
        subscriptions.push(Subscription::new(node.on_children_changed(Rc::new(move || {
            if let Some(this) = weak.upgrade() {
                this.base.invalidate_virtual_view_with(peer_view_id, CONTENT_CHANGE_TYPE_SUBTREE);
            }
        }))));

        let weak = self.this.clone();
        subscriptions.push(Subscription::new(node.on_property_changed(Rc::new(move |ev| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            if ev.property() == AutomationElementIdentifiers::name_property() {
                this.base.invalidate_virtual_view_with(peer_view_id, CONTENT_CHANGE_TYPE_TEXT);
            } else if ev.property() == AutomationElementIdentifiers::help_text_property() {
                this.base.invalidate_virtual_view_with(peer_view_id, CONTENT_CHANGE_TYPE_CONTENT_DESCRIPTION);
            } else if ev.property() == AutomationElementIdentifiers::bounding_rectangle_property()
                || ev.property() == AutomationElementIdentifiers::class_name_property()
                || ev.property() == AutomationElementIdentifiers::is_enabled_property()
            {
                this.base.invalidate_virtual_view(peer_view_id);
            }
        }))));

        // Drop the registration once the non-root node leaves the tree so detached
        // subtrees are not retained by the accessibility maps.
        if peer_view_id != 0 {
            let weak = self.this.clone();
            let detached_sub: Rc<dyn IDisposable> = node.on_detached(Rc::new(move || {
                let Some(this) = weak.upgrade() else {
                    return;
                };
                this.nodes.borrow_mut().remove(&peer_view_id);
                this.node_ids.borrow_mut().remove(&key);
                let registration = this.node_info_providers.borrow_mut().remove(&key);
                if let Some(registration) = registration {
                    registration.dispose();
                }
            }));
            subscriptions.push(Subscription::new(detached_sub));
        }

        let owner: Weak<dyn IVirtualViewOwner> = self.this.clone();
        let mut node_info_providers: Vec<Box<dyn INodeInfoProvider>> = Vec::new();
        if node.as_expand_collapse().is_some() {
            node_info_providers.push(Box::new(ExpandCollapseNodeInfoProvider::new(owner.clone(), node.clone(), peer_view_id)));
        }
        if node.as_invoke().is_some() {
            node_info_providers.push(Box::new(InvokeNodeInfoProvider::new(owner.clone(), node.clone(), peer_view_id)));
        }
        if node.as_range_value().is_some() {
            node_info_providers.push(Box::new(RangeValueNodeInfoProvider::new(owner.clone(), node.clone(), peer_view_id)));
        }
        if node.as_scroll().is_some() {
            node_info_providers.push(Box::new(ScrollNodeInfoProvider::new(owner.clone(), node.clone(), peer_view_id)));
        }
        if node.as_selection_item().is_some() {
            node_info_providers.push(Box::new(SelectionItemNodeInfoProvider::new(owner.clone(), node.clone(), peer_view_id)));
        }
        if node.as_toggle().is_some() {
            node_info_providers.push(Box::new(ToggleNodeInfoProvider::new(owner.clone(), node.clone(), peer_view_id)));
        }
        if node.as_value().is_some() {
            node_info_providers.push(Box::new(ValueNodeInfoProvider::new(owner.clone(), node.clone(), peer_view_id)));
        }

        self.node_info_providers.borrow_mut().insert(
            key,
            Rc::new(PeerRegistration { node_info_providers, subscriptions: RefCell::new(subscriptions) }),
        );

        peer_view_id
    }

    fn root_node(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        self.nodes.borrow().get(&0).cloned()
    }

    fn try_perform_node_action(
        node_info_provider: &dyn INodeInfoProvider,
        action: i32,
        arguments: Option<&NodeActionArguments>,
    ) -> bool {
        node_info_provider.perform_node_action(action, arguments).unwrap_or(false)
    }

    // ---- what the node provider and the view of the Java layer call -----------------------

    /// The node of a virtual view.
    pub(crate) fn create_node_for_virtual_view(&self, virtual_view_id: i32) -> NodeInfo {
        self.synchronize_input_focus();
        self.base.create_node_for_child(self, virtual_view_id)
    }

    /// An action of a virtual view; whether it was performed.
    pub(crate) fn perform_action(&self, virtual_view_id: i32, action: i32, arguments: Option<&NodeActionArguments>) -> bool {
        let rooted = self.synchronize_input_focus().is_some();
        if rooted && matches!(action, ACTION_FOCUS | ACTION_CLEAR_FOCUS) {
            self.perform_input_focus_action(virtual_view_id, action)
        } else {
            self.base.perform_action_for_child(self, virtual_view_id, action, arguments)
        }
    }

    /// The virtual view that has the focus of the type, or [`INVALID_ID`].
    pub(crate) fn find_focus(&self, focus_type: i32) -> i32 {
        if focus_type == FOCUS_INPUT {
            if let Some(id) = self.synchronize_input_focus() {
                return id;
            }
        }
        self.base.find_focus(focus_type)
    }

    /// A hover event of the view; whether the helper took it.
    pub(crate) fn dispatch_hover_event(&self, action: i32, x: f32, y: f32) -> bool {
        self.base.dispatch_hover_event(self, action, x, y)
    }

    /// A key event of the view that the framework did not handle; whether
    /// the helper took it.
    pub(crate) fn dispatch_key_event(&self, action: i32, key_code: i32, has_no_modifiers: bool, repeat_count: i32) -> bool {
        self.synchronize_input_focus();
        self.base.dispatch_key_event(self, action, key_code, has_no_modifiers, repeat_count)
    }

    /// The focus of the view changed.
    pub(crate) fn on_focus_changed(&self, gain_focus: bool) {
        self.host_has_focus.set(Some(gain_focus));
        if self.synchronize_input_focus().is_none() {
            self.base.on_focus_changed(gain_focus);
        }
    }

    /// The base of the helper: the focus and hover state of its virtual
    /// views.
    #[cfg(test)]
    pub(crate) fn base(&self) -> &ExploreByTouchHelper {
        &self.base
    }
}

impl IVirtualViewOwner for FerroAccessHelper {
    fn invalidate_virtual_view(&self, virtual_view_id: i32) {
        self.base.invalidate_virtual_view(virtual_view_id);
    }

    fn invalidate_virtual_view_with(&self, virtual_view_id: i32, change_types: i32) {
        self.base.invalidate_virtual_view_with(virtual_view_id, change_types);
    }
}

impl IExploreByTouchCallbacks for FerroAccessHelper {
    fn get_virtual_view_at(&self, x: f32, y: f32) -> i32 {
        let p = self.view.point_to_client(PixelPoint::new(x as i32, y as i32));
        let embedded_root = self.root_node().and_then(|root| root.as_embedded_root());
        let node = embedded_root.as_ref().and_then(|provider| provider.get_node_from_point(p));
        match node {
            Some(node) => {
                if node.is_interop() {
                    return INVALID_ID;
                }

                let parent = node.parent().filter(|parent| !is_container_type(parent.role()));
                let virtual_view_id = match parent {
                    Some(parent) => self.get_or_create_node_info_providers_from_node(&parent),
                    None => self.get_or_create_node_info_providers_from_node(&node),
                };

                if virtual_view_id == 0 {
                    INVALID_ID
                } else {
                    virtual_view_id
                }
            }
            None => {
                let node = embedded_root.and_then(|provider| provider.get_focus());
                match node {
                    Some(node) if !node.is_interop() => self.node_virtual_id(node.as_ref()).unwrap_or(INVALID_ID),
                    _ => INVALID_ID,
                }
            }
        }
    }

    fn get_visible_virtual_views(&self) -> Vec<i32> {
        let Some(root) = self.root_node() else {
            return Vec::new();
        };

        let mut virtual_view_ids = Vec::new();
        for child in root.children() {
            if child.is_interop() {
                continue;
            }

            virtual_view_ids.push(self.get_or_create_node_info_providers_from_node(&child));
        }
        virtual_view_ids
    }

    fn on_perform_action_for_virtual_view(
        &self,
        virtual_view_id: i32,
        action: i32,
        arguments: Option<&NodeActionArguments>,
    ) -> bool {
        let Some(providers) = self.get_node_info_providers_from_virtual_view_id(virtual_view_id) else {
            return false;
        };

        let mut result = false;
        for provider in &providers.node_info_providers {
            result |= Self::try_perform_node_action(&**provider, action, arguments);
        }
        result
    }

    fn on_populate_node_for_virtual_view(&self, virtual_view_id: i32, node_info: &mut NodeInfo) {
        let node = self.nodes.borrow().get(&virtual_view_id).cloned();
        let Some(node) = node else {
            node_info.content_description = Some(String::new());
            node_info.enabled = false;
            node_info.focusable = false;
            node_info.screen_reader_focusable = false;
            node_info.bounds_in_screen = Some((0, 0, 0, 0));
            return;
        };

        // UI logical structure
        for child in node.children() {
            if child.is_interop() {
                continue;
            }

            let child_id = self.get_or_create_node_info_providers_from_node(&child);
            node_info.children.push(child_id);
        }

        // UI labels
        if let Some(labeled_by) = node.labeled_by() {
            let labeled_by_id = self.get_or_create_node_info_providers_from_node(&labeled_by);
            node_info.labeled_by.push(labeled_by_id);
        }

        // UI debug metadata
        node_info.class_name = Some(crate::android_access_role_helper::get_class_name(node.as_ref()));
        let automation_id = node.automation_id();
        node_info.unique_id = automation_id.clone();
        node_info.view_id_resource_name = automation_id;

        // Common control state
        node_info.enabled = node.is_enabled();

        // Control focus state
        let can_focus_at_all = node.is_control_element() && !node.is_offscreen();
        node_info.screen_reader_focusable = can_focus_at_all;
        node_info.focusable = can_focus_at_all && node.is_keyboard_focusable();

        node_info.accessibility_focused = node.has_keyboard_focus();
        node_info.focused = node.has_keyboard_focus();

        // On-screen bounds
        let bounds = node.bounding_rectangle();
        node_info.bounds_in_screen = Some(bounds_in_screen_of(
            self.view.point_to_screen(bounds.top_left()).unwrap_or_default(),
            self.view.point_to_screen(bounds.bottom_right()).unwrap_or_default(),
        ));

        // UI provider specifics
        let providers = self.node_info_providers.borrow().get(&node.node_id()).cloned();
        if let Some(providers) = providers {
            for node_info_provider in &providers.node_info_providers {
                let _ = node_info_provider.populate_node_info(node_info);
            }
        }

        // Control text contents
        if node_info.text.is_none() {
            node_info.text = Some(node.name().unwrap_or_default());
        }
        if node_info.content_description.is_none() {
            node_info.content_description = Some(node.help_text().unwrap_or_default());
        }
    }
}

#[cfg(target_os = "android")]
pub(crate) use jni::{populate_host_node, write_node_info, JavaAccessibilityHost, TopLevelAccessView};

#[cfg(target_os = "android")]
mod jni {
    use super::IAccessHelperView;
    use crate::automation::node_info::NodeInfo;
    use crate::explore_by_touch_helper::IAccessibilityHost;
    use crate::interop::java::{
        call_boolean, call_static_object, call_void, new_object, JavaClass, JavaObject, JavaRef, JavaValue,
    };
    use crate::interop::natives::sdk_int;
    use crate::platform::skia_platform::TopLevelImpl;
    use ferroui_geometry::{PixelPoint, Point};
    use ferroui_windowing_contracts::ITopLevelImpl;
    use std::rc::Weak;

    /// The top-level of a view as the helper asks it.
    pub(crate) struct TopLevelAccessView {
        top_level_impl: Weak<TopLevelImpl>,
    }

    impl TopLevelAccessView {
        pub(crate) fn new(top_level_impl: Weak<TopLevelImpl>) -> Self {
            Self { top_level_impl }
        }
    }

    impl IAccessHelperView for TopLevelAccessView {
        fn point_to_client(&self, point: PixelPoint) -> Point {
            match self.top_level_impl.upgrade() {
                Some(top_level_impl) => point.to_point(ITopLevelImpl::render_scaling(&*top_level_impl)),
                None => Point::default(),
            }
        }

        fn point_to_screen(&self, point: Point) -> Option<PixelPoint> {
            let top_level_impl = self.top_level_impl.upgrade()?;
            Some(ITopLevelImpl::point_to_screen(&*top_level_impl, point))
        }
    }

    /// The Java class `FerroAccessHelper` as the host of the helper.
    pub(crate) struct JavaAccessibilityHost {
        java: JavaObject,
    }

    impl JavaAccessibilityHost {
        pub(crate) fn new(java: JavaObject) -> Self {
            Self { java }
        }
    }

    impl IAccessibilityHost for JavaAccessibilityHost {
        fn is_accessibility_enabled(&self) -> bool {
            call_boolean(&self.java, "isAccessibilityEnabled", "()Z", &[])
        }

        fn is_touch_exploration_enabled(&self) -> bool {
            call_boolean(&self.java, "isTouchExplorationEnabled", "()Z", &[])
        }

        fn invalidate(&self) {
            call_void(&self.java, "invalidateHost", "()V", &[]);
        }

        fn is_focused_or_request_focus(&self) -> bool {
            call_boolean(&self.java, "isHostFocusedOrRequestFocus", "()Z", &[])
        }

        fn send_event_for_virtual_view(&self, virtual_view_id: i32, event_type: i32) -> bool {
            call_boolean(
                &self.java,
                "sendEventForVirtualView",
                "(II)Z",
                &[JavaValue::Int(virtual_view_id), JavaValue::Int(event_type)],
            )
        }

        fn send_content_changed(&self, virtual_view_id: i32, change_types: i32) {
            call_void(
                &self.java,
                "sendContentChanged",
                "(II)V",
                &[JavaValue::Int(virtual_view_id), JavaValue::Int(change_types)],
            );
        }
    }

    fn set_boolean(info: &JavaObject, name: &str, value: bool) {
        call_void(info, name, "(Z)V", &[JavaValue::Boolean(value)]);
    }

    fn set_text(info: &JavaObject, name: &str, value: Option<&str>) {
        match value {
            Some(value) => call_void(info, name, "(Ljava/lang/CharSequence;)V", &[JavaValue::String(value)]),
            None => call_void(info, name, "(Ljava/lang/CharSequence;)V", &[JavaValue::Object(None)]),
        }
    }

    /// Adds the virtual views that are the children of the host view to
    /// the node of the host view.
    pub(crate) fn populate_host_node(children: &[i32], info: &JavaObject, host: &JavaObject) {
        for child in children {
            call_void(
                info,
                "addChild",
                "(Landroid/view/View;I)V",
                &[JavaValue::Object(Some(host)), JavaValue::Int(*child)],
            );
        }
    }

    /// Writes the values of a node to the node of the system. `host` is
    /// the view the virtual views belong to.
    pub(crate) fn write_node_info(node: &NodeInfo, info: &JavaObject, host: &JavaObject) {
        for child in &node.children {
            call_void(
                info,
                "addChild",
                "(Landroid/view/View;I)V",
                &[JavaValue::Object(Some(host)), JavaValue::Int(*child)],
            );
        }
        for labeled_by in &node.labeled_by {
            call_void(
                info,
                "setLabeledBy",
                "(Landroid/view/View;I)V",
                &[JavaValue::Object(Some(host)), JavaValue::Int(*labeled_by)],
            );
        }

        set_text(info, "setClassName", node.class_name.as_deref());
        if sdk_int() >= 33 {
            match node.unique_id.as_deref() {
                Some(unique_id) => {
                    call_void(info, "setUniqueId", "(Ljava/lang/String;)V", &[JavaValue::String(unique_id)])
                }
                None => call_void(info, "setUniqueId", "(Ljava/lang/String;)V", &[JavaValue::Object(None)]),
            }
        }
        match node.view_id_resource_name.as_deref() {
            Some(name) => {
                call_void(info, "setViewIdResourceName", "(Ljava/lang/String;)V", &[JavaValue::String(name)])
            }
            None => call_void(info, "setViewIdResourceName", "(Ljava/lang/String;)V", &[JavaValue::Object(None)]),
        }

        set_boolean(info, "setEnabled", node.enabled);
        if sdk_int() >= 28 {
            set_boolean(info, "setScreenReaderFocusable", node.screen_reader_focusable);
        }
        set_boolean(info, "setFocusable", node.focusable);
        set_boolean(info, "setAccessibilityFocused", node.accessibility_focused);
        set_boolean(info, "setFocused", node.focused);

        if let Some((left, top, right, bottom)) = node.bounds_in_screen {
            let rect = new_object(
                &JavaClass::find("android/graphics/Rect"),
                "(IIII)V",
                &[JavaValue::Int(left), JavaValue::Int(top), JavaValue::Int(right), JavaValue::Int(bottom)],
            );
            let rect: &dyn JavaRef = &rect;
            call_void(info, "setBoundsInScreen", "(Landroid/graphics/Rect;)V", &[JavaValue::Object(Some(rect))]);
        }

        set_text(info, "setText", node.text.as_deref());
        set_text(info, "setContentDescription", node.content_description.as_deref());

        for action in &node.actions {
            call_void(info, "addAction", "(I)V", &[JavaValue::Int(*action)]);
        }

        set_boolean(info, "setClickable", node.clickable);
        set_boolean(info, "setCheckable", node.checkable);
        if sdk_int() >= 36 {
            call_void(info, "setChecked", "(I)V", &[JavaValue::Int(node.checked)]);
        } else {
            set_boolean(info, "setChecked", node.checked == crate::automation::node_info::CHECKED_STATE_TRUE);
        }
        set_boolean(info, "setScrollable", node.scrollable);
        set_boolean(info, "setSelected", node.selected);
        set_boolean(info, "setEditable", node.editable);

        if let Some(range_info) = node.range_info {
            let range = call_static_object(
                &JavaClass::find("android/view/accessibility/AccessibilityNodeInfo$RangeInfo"),
                "obtain",
                "(IFFF)Landroid/view/accessibility/AccessibilityNodeInfo$RangeInfo;",
                &[
                    JavaValue::Int(range_info.range_type),
                    JavaValue::Float(range_info.min),
                    JavaValue::Float(range_info.max),
                    JavaValue::Float(range_info.current),
                ],
            );
            if let Some(range) = range {
                let range: &dyn JavaRef = &range;
                call_void(
                    info,
                    "setRangeInfo",
                    "(Landroid/view/accessibility/AccessibilityNodeInfo$RangeInfo;)V",
                    &[JavaValue::Object(Some(range))],
                );
            }
        }
        if let Some((start, end)) = node.text_selection {
            call_void(info, "setTextSelection", "(II)V", &[JavaValue::Int(start), JavaValue::Int(end)]);
        }
        call_void(info, "setLiveRegion", "(I)V", &[JavaValue::Int(node.live_region)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::node_info::*;
    use ferroui_accessibility_contracts::{
        AccessibilityPropertyChangedEventArgs, AccessibilityPropertyValue, AccessibilityRole, AccessibilityState,
        AutomationError, IEmbeddedRootAccessibilityNode, IInvokePattern, IRangeValuePattern, ITogglePattern,
        IValuePattern, ProviderError, ToggleState,
    };
    use ferroui_geometry::Rect;
    use ferroui_platform_core::Disposable;
    use std::any::Any;

    #[derive(Default)]
    struct TestHost {
        events: RefCell<Vec<(i32, i32)>>,
        content_changes: RefCell<Vec<(i32, i32)>>,
    }

    impl IAccessibilityHost for TestHost {
        fn is_accessibility_enabled(&self) -> bool {
            true
        }
        fn is_touch_exploration_enabled(&self) -> bool {
            true
        }
        fn invalidate(&self) {}
        fn is_focused_or_request_focus(&self) -> bool {
            true
        }
        fn send_event_for_virtual_view(&self, virtual_view_id: i32, event_type: i32) -> bool {
            self.events.borrow_mut().push((virtual_view_id, event_type));
            true
        }
        fn send_content_changed(&self, virtual_view_id: i32, change_types: i32) {
            self.content_changes.borrow_mut().push((virtual_view_id, change_types));
        }
    }

    struct TestView;
    impl IAccessHelperView for TestView {
        fn point_to_client(&self, point: PixelPoint) -> Point {
            Point::new(point.x as f64, point.y as f64)
        }
        fn point_to_screen(&self, point: Point) -> Option<PixelPoint> {
            Some(PixelPoint::new(point.x as i32, point.y as i32))
        }
    }

    struct MockNode {
        id: AccessibilityNodeId,
        role: AccessibilityRole,
        class_name: String,
        class_override: Option<String>,
        name: RefCell<Option<String>>,
        help_text: RefCell<Option<String>>,
        bounds: Rect,
        focused: Cell<bool>,
        children: RefCell<Vec<Rc<dyn IAccessibilityNode>>>,
        parent: RefCell<Option<Weak<MockNode>>>,
        invoked: Cell<u32>,
        toggled: Cell<ToggleState>,
        value: RefCell<Option<String>>,
        range: Option<(f64, f64, f64)>,
        enable_invoke: bool,
        enable_toggle: bool,
        enable_value: bool,
        is_root: bool,
        focus_node: RefCell<Option<Rc<dyn IAccessibilityNode>>>,
        prop_handlers: RefCell<Vec<Rc<dyn Fn(&AccessibilityPropertyChangedEventArgs)>>>,
        detach_handlers: RefCell<Vec<Rc<dyn Fn()>>>,
        this: Weak<MockNode>,
    }

    impl MockNode {
        fn new(id: u64, role: AccessibilityRole, class_name: &str, name: &str) -> Rc<Self> {
            Rc::new_cyclic(|this| Self {
                id: AccessibilityNodeId(id),
                role,
                class_name: class_name.to_string(),
                class_override: None,
                name: RefCell::new(Some(name.to_string())),
                help_text: RefCell::new(None),
                bounds: Rect::new(10.0, 20.0, 100.0, 40.0),
                focused: Cell::new(false),
                children: RefCell::new(Vec::new()),
                parent: RefCell::new(None),
                invoked: Cell::new(0),
                toggled: Cell::new(ToggleState::Off),
                value: RefCell::new(None),
                range: None,
                enable_invoke: false,
                enable_toggle: false,
                enable_value: false,
                is_root: false,
                focus_node: RefCell::new(None),
                prop_handlers: RefCell::new(Vec::new()),
                detach_handlers: RefCell::new(Vec::new()),
                this: this.clone(),
            })
        }

        fn detach(&self) {
            for handler in self.detach_handlers.borrow().clone() {
                handler();
            }
        }
    }

    struct MockInvoke(Rc<MockNode>);
    impl IInvokePattern for MockInvoke {
        fn node(&self) -> Rc<dyn IAccessibilityNode> {
            self.0.clone()
        }
        fn invoke(&self) -> Result<(), AutomationError> {
            self.0.invoked.set(self.0.invoked.get() + 1);
            Ok(())
        }
    }

    struct MockToggle(Rc<MockNode>);
    impl ITogglePattern for MockToggle {
        fn node(&self) -> Rc<dyn IAccessibilityNode> {
            self.0.clone()
        }
        fn toggle_state(&self) -> ToggleState {
            self.0.toggled.get()
        }
        fn toggle(&self) -> Result<(), AutomationError> {
            self.0.toggled.set(match self.0.toggled.get() {
                ToggleState::Off => ToggleState::On,
                _ => ToggleState::Off,
            });
            Ok(())
        }
    }

    struct MockValue(Rc<MockNode>);
    impl IValuePattern for MockValue {
        fn node(&self) -> Rc<dyn IAccessibilityNode> {
            self.0.clone()
        }
        fn is_read_only(&self) -> bool {
            false
        }
        fn value(&self) -> Option<String> {
            self.0.value.borrow().clone()
        }
        fn set_value(&self, value: Option<&str>) -> Result<(), ProviderError> {
            *self.0.value.borrow_mut() = value.map(str::to_string);
            Ok(())
        }
    }

    struct MockRange(Rc<MockNode>);
    impl IRangeValuePattern for MockRange {
        fn node(&self) -> Rc<dyn IAccessibilityNode> {
            self.0.clone()
        }
        fn is_read_only(&self) -> bool {
            false
        }
        fn minimum(&self) -> f64 {
            self.0.range.unwrap().0
        }
        fn maximum(&self) -> f64 {
            self.0.range.unwrap().1
        }
        fn value(&self) -> f64 {
            self.0.range.unwrap().2
        }
        fn large_change(&self) -> f64 {
            10.0
        }
        fn small_change(&self) -> f64 {
            1.0
        }
        fn set_value(&self, _: f64) -> Result<(), AutomationError> {
            Ok(())
        }
    }

    struct MockEmbeddedRoot(Rc<MockNode>);
    impl IEmbeddedRootAccessibilityNode for MockEmbeddedRoot {
        fn node(&self) -> Rc<dyn IAccessibilityNode> {
            self.0.clone()
        }
        fn get_focus(&self) -> Option<Rc<dyn IAccessibilityNode>> {
            self.0.focus_node.borrow().clone()
        }
        fn get_node_from_point(&self, point: Point) -> Option<Rc<dyn IAccessibilityNode>> {
            self.0.children.borrow().iter().find(|c| c.bounding_rectangle().contains(point)).cloned()
        }
        fn on_focus_changed(&self, _handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
            Disposable::empty()
        }
    }

    impl IAccessibilityNode for MockNode {
        fn node_id(&self) -> AccessibilityNodeId {
            self.id
        }
        fn parent(&self) -> Option<Rc<dyn IAccessibilityNode>> {
            self.parent.borrow().as_ref()?.upgrade().map(|p| p as Rc<dyn IAccessibilityNode>)
        }
        fn children(&self) -> Vec<Rc<dyn IAccessibilityNode>> {
            self.children.borrow().clone()
        }
        fn role(&self) -> AccessibilityRole {
            self.role
        }
        fn class_name(&self) -> String {
            self.class_name.clone()
        }
        fn class_name_override(&self) -> Option<String> {
            self.class_override.clone()
        }
        fn name(&self) -> Option<String> {
            self.name.borrow().clone()
        }
        fn help_text(&self) -> Option<String> {
            self.help_text.borrow().clone()
        }
        fn bounding_rectangle(&self) -> Rect {
            self.bounds
        }
        fn state(&self) -> AccessibilityState {
            let mut s = AccessibilityState::ENABLED
                | AccessibilityState::KEYBOARD_FOCUSABLE
                | AccessibilityState::CONTROL_ELEMENT
                | AccessibilityState::CONTENT_ELEMENT
                | AccessibilityState::ELEMENT_AVAILABLE;
            if self.focused.get() {
                s |= AccessibilityState::HAS_KEYBOARD_FOCUS;
            }
            s
        }
        fn set_focus(&self) {
            self.focused.set(true);
        }
        fn clear_focus(&self) -> bool {
            self.focused.set(false);
            true
        }
        fn on_property_changed(&self, handler: Rc<dyn Fn(&AccessibilityPropertyChangedEventArgs)>) -> Rc<dyn IDisposable> {
            self.prop_handlers.borrow_mut().push(handler);
            Disposable::empty()
        }
        fn on_detached(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
            self.detach_handlers.borrow_mut().push(handler);
            Disposable::empty()
        }
        fn as_invoke(&self) -> Option<Rc<dyn IInvokePattern>> {
            self.enable_invoke.then(|| Rc::new(MockInvoke(self.this.upgrade().unwrap())) as Rc<dyn IInvokePattern>)
        }
        fn as_toggle(&self) -> Option<Rc<dyn ITogglePattern>> {
            self.enable_toggle.then(|| Rc::new(MockToggle(self.this.upgrade().unwrap())) as Rc<dyn ITogglePattern>)
        }
        fn as_value(&self) -> Option<Rc<dyn IValuePattern>> {
            self.enable_value.then(|| Rc::new(MockValue(self.this.upgrade().unwrap())) as Rc<dyn IValuePattern>)
        }
        fn as_range_value(&self) -> Option<Rc<dyn IRangeValuePattern>> {
            self.range.map(|_| Rc::new(MockRange(self.this.upgrade().unwrap())) as Rc<dyn IRangeValuePattern>)
        }
        fn as_embedded_root(&self) -> Option<Rc<dyn IEmbeddedRootAccessibilityNode>> {
            self.is_root
                .then(|| Rc::new(MockEmbeddedRoot(self.this.upgrade().unwrap())) as Rc<dyn IEmbeddedRootAccessibilityNode>)
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    #[test]
    fn populates_nodes_roles_patterns_and_actions_without_controls() {
        let root = Rc::new_cyclic(|this| MockNode {
            id: AccessibilityNodeId(1),
            role: AccessibilityRole::Pane,
            class_name: "Root".into(),
            class_override: None,
            name: RefCell::new(Some("Root".into())),
            help_text: RefCell::new(None),
            bounds: Rect::new(0.0, 0.0, 400.0, 800.0),
            focused: Cell::new(false),
            children: RefCell::new(Vec::new()),
            parent: RefCell::new(None),
            invoked: Cell::new(0),
            toggled: Cell::new(ToggleState::Off),
            value: RefCell::new(None),
            range: None,
            enable_invoke: false,
            enable_toggle: false,
            enable_value: false,
            is_root: true,
            focus_node: RefCell::new(None),
            prop_handlers: RefCell::new(Vec::new()),
            detach_handlers: RefCell::new(Vec::new()),
            this: this.clone(),
        });

        let button = Rc::new_cyclic(|this| MockNode {
            id: AccessibilityNodeId(2),
            role: AccessibilityRole::Button,
            class_name: "Button".into(),
            class_override: None,
            name: RefCell::new(Some("Submit".into())),
            help_text: RefCell::new(Some("Submits form".into())),
            bounds: Rect::new(10.0, 20.0, 100.0, 40.0),
            focused: Cell::new(false),
            children: RefCell::new(Vec::new()),
            parent: RefCell::new(Some(Rc::downgrade(&root))),
            invoked: Cell::new(0),
            toggled: Cell::new(ToggleState::Off),
            value: RefCell::new(None),
            range: None,
            enable_invoke: true,
            enable_toggle: false,
            enable_value: false,
            is_root: false,
            focus_node: RefCell::new(None),
            prop_handlers: RefCell::new(Vec::new()),
            detach_handlers: RefCell::new(Vec::new()),
            this: this.clone(),
        });

        let switch = Rc::new_cyclic(|this| MockNode {
            id: AccessibilityNodeId(3),
            role: AccessibilityRole::Button,
            class_name: "ToggleSwitch".into(),
            class_override: None,
            name: RefCell::new(Some("Wi-Fi".into())),
            help_text: RefCell::new(None),
            bounds: Rect::new(10.0, 80.0, 100.0, 40.0),
            focused: Cell::new(false),
            children: RefCell::new(Vec::new()),
            parent: RefCell::new(Some(Rc::downgrade(&root))),
            invoked: Cell::new(0),
            toggled: Cell::new(ToggleState::Off),
            value: RefCell::new(None),
            range: None,
            enable_invoke: false,
            enable_toggle: true,
            enable_value: false,
            is_root: false,
            focus_node: RefCell::new(None),
            prop_handlers: RefCell::new(Vec::new()),
            detach_handlers: RefCell::new(Vec::new()),
            this: this.clone(),
        });

        root.children.borrow_mut().push(button.clone());
        root.children.borrow_mut().push(switch.clone());

        let host = Rc::new(TestHost::default());
        let helper = FerroAccessHelper::new(Rc::new(TestView), host.clone(), Some(root.clone()));

        let root_node = helper.create_node_for_virtual_view(0);
        assert_eq!(root_node.children.len(), 2);

        let button_id = root_node.children[0];
        let switch_id = root_node.children[1];

        let btn_info = helper.create_node_for_virtual_view(button_id);
        assert_eq!(btn_info.class_name.as_deref(), Some("android.widget.Button"));
        assert_eq!(btn_info.text.as_deref(), Some("Submit"));
        assert_eq!(btn_info.content_description.as_deref(), Some("Submits form"));
        assert_eq!(btn_info.bounds_in_screen, Some((10, 20, 110, 60)));
        assert!(btn_info.clickable);

        assert!(helper.perform_action(button_id, ACTION_CLICK, None));
        assert_eq!(button.invoked.get(), 1);

        let sw_info = helper.create_node_for_virtual_view(switch_id);
        assert_eq!(sw_info.class_name.as_deref(), Some("android.widget.Switch"));
        assert!(sw_info.checkable);
        assert_eq!(sw_info.checked, CHECKED_STATE_FALSE);
        assert!(helper.perform_action(switch_id, ACTION_CLICK, None));
        assert_eq!(switch.toggled.get(), ToggleState::On);

        // Detaching prunes registrations without breaking root.
        let ev = AccessibilityPropertyChangedEventArgs::new(
            AutomationElementIdentifiers::name_property(),
            AccessibilityPropertyValue::None,
            AccessibilityPropertyValue::String("Updated".into()),
        );
        for h in button.prop_handlers.borrow().clone() {
            h(&ev);
        }
        assert!(host.content_changes.borrow().contains(&(button_id, CONTENT_CHANGE_TYPE_TEXT)));

        button.detach();
        assert!(!helper.nodes.borrow().contains_key(&button_id));
        assert!(helper.nodes.borrow().contains_key(&0));
    }

    #[test]
    fn focus_and_clear_focus_route_through_node() {
        let root = MockNode::new(10, AccessibilityRole::Pane, "Root", "Root");
        let child = MockNode::new(11, AccessibilityRole::Edit, "TextBox", "Input");
        root.children.borrow_mut().push(child.clone());
        let host = Rc::new(TestHost::default());
        let helper = FerroAccessHelper::new(Rc::new(TestView), host, Some(root));
        let child_id = helper.get_or_create_node_info_providers_from_node(&(child.clone() as Rc<dyn IAccessibilityNode>));
        assert!(helper.perform_input_focus_action(child_id, ACTION_FOCUS));
        assert!(child.has_keyboard_focus());
        assert!(helper.perform_input_focus_action(child_id, ACTION_CLEAR_FOCUS));
        assert!(!child.has_keyboard_focus());
    }
}
