//! Core UI-agnostic accessibility node contract (`IAccessibilityNode`).

use crate::enums::{
    AccessibilityLandmark, AccessibilityLiveSetting, AccessibilityRole, AccessibilityState, ExpandCollapseState,
    TextEditChangeType, TextEditTextChangedEventArgs, ToggleState, WindowInteractionState, WindowVisualState,
};
use crate::identifiers::AutomationProperty;
use crate::patterns::{
    IEmbeddedRootAccessibilityNode, IExpandCollapsePattern, IInvokePattern, IRangeValuePattern, IRootAccessibilityNode,
    IScrollPattern, ISelectionItemPattern, ISelectionPattern, ITextChildPattern, ITextEditPattern, ITextPattern,
    ITextPattern2, ITogglePattern, IValuePattern, IWindowPattern,
};
use ferroui_geometry::{PixelPoint, Point, Rect};
use ferroui_platform_core::platform::IPlatformHandle;
use ferroui_platform_core::{Disposable, IDisposable};
use std::any::Any;
use std::rc::Rc;

/// Weak reference to an [`IAccessibilityNode`] that does not retain the underlying
/// UI element or automation peer.
pub trait IWeakAccessibilityNode: 'static {
    fn upgrade(&self) -> Option<Rc<dyn IAccessibilityNode>>;
}

/// Stable unique identity of an [`IAccessibilityNode`] instance within a process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AccessibilityNodeId(pub u64);

/// UI-agnostic property value carried by [`AccessibilityPropertyChangedEventArgs`].
#[derive(Clone)]
pub enum AccessibilityPropertyValue {
    None,
    Bool(bool),
    Int(i32),
    Float(f64),
    String(String),
    Rect(Rect),
    ToggleState(ToggleState),
    ExpandCollapseState(ExpandCollapseState),
    LiveSetting(AccessibilityLiveSetting),
    Landmark(AccessibilityLandmark),
    WindowVisualState(WindowVisualState),
    WindowInteractionState(WindowInteractionState),
    Node(Rc<dyn IAccessibilityNode>),
    Nodes(Vec<Rc<dyn IAccessibilityNode>>),
}

impl std::fmt::Debug for AccessibilityPropertyValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::None => write!(f, "None"),
            Self::Bool(v) => f.debug_tuple("Bool").field(v).finish(),
            Self::Int(v) => f.debug_tuple("Int").field(v).finish(),
            Self::Float(v) => f.debug_tuple("Float").field(v).finish(),
            Self::String(v) => f.debug_tuple("String").field(v).finish(),
            Self::Rect(v) => f.debug_tuple("Rect").field(v).finish(),
            Self::ToggleState(v) => f.debug_tuple("ToggleState").field(v).finish(),
            Self::ExpandCollapseState(v) => f.debug_tuple("ExpandCollapseState").field(v).finish(),
            Self::LiveSetting(v) => f.debug_tuple("LiveSetting").field(v).finish(),
            Self::Landmark(v) => f.debug_tuple("Landmark").field(v).finish(),
            Self::WindowVisualState(v) => f.debug_tuple("WindowVisualState").field(v).finish(),
            Self::WindowInteractionState(v) => f.debug_tuple("WindowInteractionState").field(v).finish(),
            Self::Node(n) => f.debug_tuple("Node").field(&n.node_id()).finish(),
            Self::Nodes(ns) => f
                .debug_tuple("Nodes")
                .field(&ns.iter().map(|n| n.node_id()).collect::<Vec<_>>())
                .finish(),
        }
    }
}

/// Property-change event payload emitted by [`IAccessibilityNode::on_property_changed`].
#[derive(Clone, Debug)]
pub struct AccessibilityPropertyChangedEventArgs {
    property: &'static AutomationProperty,
    old_value: AccessibilityPropertyValue,
    new_value: AccessibilityPropertyValue,
}

impl AccessibilityPropertyChangedEventArgs {
    pub fn new(
        property: &'static AutomationProperty,
        old_value: AccessibilityPropertyValue,
        new_value: AccessibilityPropertyValue,
    ) -> Self {
        Self { property, old_value, new_value }
    }

    pub fn property(&self) -> &'static AutomationProperty {
        self.property
    }

    pub fn old_value(&self) -> &AccessibilityPropertyValue {
        &self.old_value
    }

    pub fn new_value(&self) -> &AccessibilityPropertyValue {
        &self.new_value
    }
}

/// UI-agnostic accessibility tree node consumed by platform screen-reader bridges
/// (Windows UIA, macOS NSAccessibility, Linux AT-SPI, iOS UIAccessibility,
/// Android AccessibilityNodeProvider, Browser DOM ARIA).
pub trait IAccessibilityNode: 'static {
    /// Stable identity of this node within the process.
    fn node_id(&self) -> AccessibilityNodeId;

    // -- Tree navigation --

    fn parent(&self) -> Option<Rc<dyn IAccessibilityNode>>;
    fn children(&self) -> Vec<Rc<dyn IAccessibilityNode>>;
    fn automation_root(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        None
    }
    fn visual_root(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        None
    }
    fn labeled_by(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        None
    }
    fn events_source(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        None
    }
    /// Templated parent node, if this node originates from a control template.
    fn templated_parent(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        None
    }

    // -- Core properties --

    fn role(&self) -> AccessibilityRole;
    fn localized_control_type(&self) -> String {
        format!("{:?}", self.role()).to_lowercase()
    }
    fn class_name(&self) -> String {
        String::new()
    }
    /// Explicit application-supplied class name override (e.g. `AutomationProperties.ClassNameOverride`), if set.
    fn class_name_override(&self) -> Option<String> {
        None
    }
    fn name(&self) -> Option<String> {
        None
    }
    fn automation_id(&self) -> Option<String> {
        None
    }
    fn help_text(&self) -> Option<String> {
        None
    }
    fn placeholder_text(&self) -> Option<String> {
        None
    }
    fn full_description(&self) -> Option<String> {
        None
    }
    fn landmark_type(&self) -> Option<AccessibilityLandmark> {
        None
    }
    fn localized_landmark_type(&self) -> Option<String> {
        None
    }
    fn heading_level(&self) -> i32 {
        0
    }
    fn item_type(&self) -> Option<String> {
        None
    }
    fn item_status(&self) -> Option<String> {
        None
    }
    fn accelerator_key(&self) -> Option<String> {
        None
    }
    fn access_key(&self) -> Option<String> {
        None
    }
    fn live_setting(&self) -> AccessibilityLiveSetting {
        AccessibilityLiveSetting::Off
    }
    fn position_in_set(&self) -> Option<i32> {
        None
    }
    fn size_of_set(&self) -> Option<i32> {
        None
    }

    // -- Geometry & coordinates --

    fn bounding_rectangle(&self) -> Rect {
        Rect::default()
    }
    fn to_screen(&self, _rect: Rect) -> Option<Rect> {
        None
    }
    /// Converts a screen-space pixel point into this node's visual-root client coordinates.
    fn from_screen(&self, _point: PixelPoint) -> Option<Point> {
        None
    }
    /// Native window handle of the presentation root hosting this node, if any.
    fn presentation_root_handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        None
    }
    /// Whether this node wraps an embedded native control (interop peer).
    fn is_interop(&self) -> bool {
        self.interop_native_handle().is_some()
    }
    /// Native platform handle for embedded native controls, if any.
    fn interop_platform_handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        None
    }
    /// Native interop provider handle for embedded native controls, if any.
    fn interop_native_handle(&self) -> Option<isize> {
        self.interop_platform_handle().map(|handle| handle.handle())
    }
    /// Returns a weak handle to this node that does not retain the underlying element.
    fn downgrade(&self) -> Option<Box<dyn IWeakAccessibilityNode>> {
        None
    }
    /// Checks whether this node is live and returns an opaque guard retaining
    /// any backing owner for the duration of a single platform callback.
    fn try_retain_live(&self) -> Option<Rc<dyn Any>> {
        self.is_element_available().then(|| Rc::new(()) as Rc<dyn Any>)
    }

    // -- Caret-only text ops (for text controls without full span support) --

    /// The UTF-16 span of the whole text, if caret-only text ops are supported.
    fn text_caret_document_span(&self) -> Option<std::ops::Range<usize>> {
        None
    }
    /// The first selected UTF-16 span, or else the caret span, if caret-only text ops are supported.
    fn text_caret_selection_span(&self) -> Option<std::ops::Range<usize>> {
        None
    }
    /// The text of a UTF-16 span, if caret-only text ops are supported.
    fn text_caret_string(&self, _span: std::ops::Range<usize>) -> Option<String> {
        None
    }
    /// Observes selection and caret changes for caret-only text ops.
    fn on_text_caret_selection_changed(&self, _handler: Rc<dyn Fn()>) -> Option<Rc<dyn IDisposable>> {
        None
    }

    // -- States --

    fn state(&self) -> AccessibilityState {
        AccessibilityState::ENABLED
            | AccessibilityState::CONTROL_ELEMENT
            | AccessibilityState::CONTENT_ELEMENT
            | AccessibilityState::ELEMENT_AVAILABLE
    }

    fn is_enabled(&self) -> bool {
        self.state().contains(AccessibilityState::ENABLED)
    }
    fn is_offscreen(&self) -> bool {
        self.state().contains(AccessibilityState::OFFSCREEN)
    }
    fn is_keyboard_focusable(&self) -> bool {
        self.state().contains(AccessibilityState::KEYBOARD_FOCUSABLE)
    }
    fn has_keyboard_focus(&self) -> bool {
        self.state().contains(AccessibilityState::HAS_KEYBOARD_FOCUS)
    }
    fn is_control_element(&self) -> bool {
        self.state().contains(AccessibilityState::CONTROL_ELEMENT)
    }
    fn is_content_element(&self) -> bool {
        self.state().contains(AccessibilityState::CONTENT_ELEMENT)
    }
    fn is_dialog(&self) -> bool {
        self.state().contains(AccessibilityState::DIALOG)
    }
    fn is_element_available(&self) -> bool {
        self.state().contains(AccessibilityState::ELEMENT_AVAILABLE)
    }
    fn is_password(&self) -> bool {
        self.state().contains(AccessibilityState::PASSWORD)
    }
    fn is_required_for_form(&self) -> bool {
        self.state().contains(AccessibilityState::REQUIRED_FOR_FORM)
    }
    fn is_popup(&self) -> bool {
        self.state().contains(AccessibilityState::POPUP)
    }

    // -- Actions --

    fn bring_into_view(&self) {}
    fn set_focus(&self) {}
    /// Clears keyboard focus from this node's focus manager, returning whether a focus manager handled the clear.
    fn clear_focus(&self) -> bool {
        false
    }
    fn show_context_menu(&self) -> bool {
        false
    }
    /// Raises a text-edit change notification routed through this node's event source.
    fn raise_text_edit_text_changed_event(&self, _change_type: TextEditChangeType, _changed_data: Vec<String>) {}

    // -- Events --

    fn on_children_changed(&self, _handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }
    fn on_property_changed(
        &self,
        _handler: Rc<dyn Fn(&AccessibilityPropertyChangedEventArgs)>,
    ) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }
    fn on_text_edit_text_changed(&self, _handler: Rc<dyn Fn(&TextEditTextChangedEventArgs)>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }
    /// Subscribes to detachment of this node's backing element from the tree so platform bridges can prune caches.
    fn on_detached(&self, _handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }

    // -- Pattern accessors --

    fn as_invoke(&self) -> Option<Rc<dyn IInvokePattern>> {
        None
    }
    fn as_toggle(&self) -> Option<Rc<dyn ITogglePattern>> {
        None
    }
    fn as_value(&self) -> Option<Rc<dyn IValuePattern>> {
        None
    }
    fn as_range_value(&self) -> Option<Rc<dyn IRangeValuePattern>> {
        None
    }
    fn as_selection(&self) -> Option<Rc<dyn ISelectionPattern>> {
        None
    }
    fn as_selection_item(&self) -> Option<Rc<dyn ISelectionItemPattern>> {
        None
    }
    fn as_expand_collapse(&self) -> Option<Rc<dyn IExpandCollapsePattern>> {
        None
    }
    fn as_scroll(&self) -> Option<Rc<dyn IScrollPattern>> {
        None
    }
    fn as_window(&self) -> Option<Rc<dyn IWindowPattern>> {
        None
    }
    fn as_text(&self) -> Option<Rc<dyn ITextPattern>> {
        None
    }
    fn as_text2(&self) -> Option<Rc<dyn ITextPattern2>> {
        None
    }
    fn as_text_edit(&self) -> Option<Rc<dyn ITextEditPattern>> {
        None
    }
    fn as_text_child(&self) -> Option<Rc<dyn ITextChildPattern>> {
        None
    }
    fn as_root(&self) -> Option<Rc<dyn IRootAccessibilityNode>> {
        None
    }
    fn as_embedded_root(&self) -> Option<Rc<dyn IEmbeddedRootAccessibilityNode>> {
        None
    }

    /// Downcast escape hatch for concrete implementations.
    fn as_any(&self) -> &dyn Any;
}

impl PartialEq for dyn IAccessibilityNode {
    fn eq(&self, other: &Self) -> bool {
        self.node_id() == other.node_id()
    }
}

impl Eq for dyn IAccessibilityNode {}
