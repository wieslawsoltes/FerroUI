//! Adapter exposing FerroUI's [`AutomationPeer`] hierarchy through the UI-agnostic
//! [`IAccessibilityNode`] contract from `ferroui-accessibility-contracts`.

use super::peers::{AutomationPeer, ControlAutomationPeer, InteropAutomationPeer};
use super::provider::{
    IEmbeddedRootProvider, IExpandCollapseProvider, IInvokeProvider, IRangeValueProvider, IRootProvider,
    IScrollProvider, ISelectionItemProvider, ISelectionProvider, ITextChildProvider, ITextEditProvider, ITextProvider,
    ITextProvider2, ITextRangeProvider, IToggleProvider, IValueProvider, IWindowProvider, TextSpanOps,
};
use super::{AutomationProperties, AutomationPropertyChangedEventArgs};
use crate::{Control, TopLevel};
use std::sync::OnceLock;

/// Lazy accessibility hook registered by `PopupRoot` when constructed so apps that
/// never instantiate popups dead-code-eliminate `PopupRoot` and `Popup`.
pub(crate) struct PopupRootAccessibilityHooks {
    pub is_popup_root: fn(&Control) -> bool,
    pub owned_popup_focus: fn(&Ref<AutomationPeer>) -> Option<(Ref<Control>, Ref<AutomationPeer>)>,
}

static PASSWORD_CONTROL_CHECK: OnceLock<fn(&Control) -> bool> = OnceLock::new();
static POPUP_ROOT_HOOKS: OnceLock<PopupRootAccessibilityHooks> = OnceLock::new();
static SCROLL_BAR_PEER_HOOK: OnceLock<fn(&Ref<AutomationPeer>, bool) -> Option<Ref<AutomationPeer>>> = OnceLock::new();

pub(crate) fn register_password_control_check(check: fn(&Control) -> bool) {
    let _ = PASSWORD_CONTROL_CHECK.set(check);
}

pub(crate) fn register_popup_root_hooks(hooks: PopupRootAccessibilityHooks) {
    let _ = POPUP_ROOT_HOOKS.set(hooks);
}

pub(crate) fn register_scroll_bar_peer_hook(hook: fn(&Ref<AutomationPeer>, bool) -> Option<Ref<AutomationPeer>>) {
    let _ = SCROLL_BAR_PEER_HOOK.set(hook);
}
use ferroui_accessibility_contracts::{
    AccessibilityBoxFuture, AccessibilityLandmark, AccessibilityLiveSetting, AccessibilityNodeId,
    AccessibilityPropertyChangedEventArgs, AccessibilityPropertyValue, AccessibilityRole, AccessibilityState,
    AccessibilityTextCaretRange, AutomationError, ExpandCollapseState, IAccessibilityNode, IAccessibilityTextSpanOps,
    IEmbeddedRootAccessibilityNode, IExpandCollapsePattern, IInvokePattern, IRangeValuePattern, IRootAccessibilityNode,
    IScrollPattern, ISelectionItemPattern, ISelectionPattern, ITextChildPattern, ITextEditPattern, ITextPattern,
    ITextPattern2, ITextRangePattern, ITogglePattern, IValuePattern, IWeakAccessibilityNode, IWindowPattern,
    ProviderError, ScrollAmount, SupportedTextSelection, TextAttribute, TextAttributeRun, TextAttributeSet,
    TextAttributeValue, TextEditChangeType, TextEditDelta, TextEditTextChangedEventArgs, TextPatternRangeEndpoint,
    TextScrollPlacement, TextSelectionSpans, TextStyleSpan, TextUnit, ToggleState, WindowInteractionState,
    WindowVisualState,
};
use ferroui_base::platform::IPlatformHandle;
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::{AnyValue, BoxedValue, PixelPoint, PixelRect, Point, Rect, Ref, WeakRef};
use std::any::Any;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

/// Wraps a FerroUI [`AutomationPeer`] as a UI-agnostic [`IAccessibilityNode`].
#[derive(Clone)]
pub struct AutomationPeerAccessibilityNode(pub Ref<AutomationPeer>);

struct WeakAutomationPeerAccessibilityNode(WeakRef<AutomationPeer>);

impl IWeakAccessibilityNode for WeakAutomationPeerAccessibilityNode {
    fn upgrade(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        self.0.upgrade().map(|peer| accessibility_node_for_peer(&peer))
    }
}

/// Wraps `peer` as an [`IAccessibilityNode`].
pub fn accessibility_node_for_peer(peer: &Ref<AutomationPeer>) -> Rc<dyn IAccessibilityNode> {
    Rc::new(AutomationPeerAccessibilityNode(peer.clone()))
}

/// Extracts the underlying [`AutomationPeer`] from an [`IAccessibilityNode`] if it was
/// created by [`accessibility_node_for_peer`].
pub fn peer_from_accessibility_node(node: &dyn IAccessibilityNode) -> Option<Ref<AutomationPeer>> {
    node.as_any()
        .downcast_ref::<AutomationPeerAccessibilityNode>()
        .map(|adapter| adapter.0.clone())
}

fn node_id_of(peer: &AutomationPeer) -> AccessibilityNodeId {
    AccessibilityNodeId(peer as *const AutomationPeer as usize as u64)
}

fn boxed_to_accessibility_value(value: Option<&BoxedValue>) -> AccessibilityPropertyValue {
    let Some(boxed) = value else {
        return AccessibilityPropertyValue::None;
    };
    let any: &dyn AnyValue = &**boxed;
    if let Some(&v) = any.downcast_ref::<bool>() {
        return AccessibilityPropertyValue::Bool(v);
    }
    if let Some(&v) = any.downcast_ref::<i32>() {
        return AccessibilityPropertyValue::Int(v);
    }
    if let Some(&v) = any.downcast_ref::<f64>() {
        return AccessibilityPropertyValue::Float(v);
    }
    if let Some(v) = any.downcast_ref::<String>() {
        return AccessibilityPropertyValue::String(v.clone());
    }
    if let Some(v) = any.downcast_ref::<Option<String>>() {
        return match v {
            Some(s) => AccessibilityPropertyValue::String(s.clone()),
            None => AccessibilityPropertyValue::None,
        };
    }
    if let Some(&v) = any.downcast_ref::<&'static str>() {
        return AccessibilityPropertyValue::String(v.to_string());
    }
    if let Some(&v) = any.downcast_ref::<Rect>() {
        return AccessibilityPropertyValue::Rect(v);
    }
    if let Some(&v) = any.downcast_ref::<ToggleState>() {
        return AccessibilityPropertyValue::ToggleState(v);
    }
    if let Some(&v) = any.downcast_ref::<ExpandCollapseState>() {
        return AccessibilityPropertyValue::ExpandCollapseState(v);
    }
    if let Some(&v) = any.downcast_ref::<AccessibilityLiveSetting>() {
        return AccessibilityPropertyValue::LiveSetting(v);
    }
    if let Some(&v) = any.downcast_ref::<AccessibilityLandmark>() {
        return AccessibilityPropertyValue::Landmark(v);
    }
    if let Some(&v) = any.downcast_ref::<WindowVisualState>() {
        return AccessibilityPropertyValue::WindowVisualState(v);
    }
    if let Some(&v) = any.downcast_ref::<WindowInteractionState>() {
        return AccessibilityPropertyValue::WindowInteractionState(v);
    }
    if let Some(peer) = any.downcast_ref::<Ref<AutomationPeer>>() {
        return AccessibilityPropertyValue::Node(accessibility_node_for_peer(peer));
    }
    if let Some(peers) = any.downcast_ref::<Vec<Ref<AutomationPeer>>>() {
        return AccessibilityPropertyValue::Nodes(peers.iter().map(accessibility_node_for_peer).collect());
    }
    AccessibilityPropertyValue::None
}

fn convert_property_changed(e: &AutomationPropertyChangedEventArgs) -> AccessibilityPropertyChangedEventArgs {
    AccessibilityPropertyChangedEventArgs::new(
        e.property(),
        boxed_to_accessibility_value(e.old_value()),
        boxed_to_accessibility_value(e.new_value()),
    )
}

impl AutomationPeerAccessibilityNode {
    fn owner_control(&self) -> Option<Ref<Control>> {
        self.0
            .downcast_ref::<ControlAutomationPeer>()
            .and_then(|peer| peer.try_owner())
    }

    #[inline(never)]
    fn is_interop(&self) -> bool {
        self.0.downcast_ref::<InteropAutomationPeer>().is_some()
    }

    #[inline(never)]
    fn get_provider_boxed(&self, provider_type: ferroui_base::data::core::ValueType) -> Option<BoxedValue> {
        if self.is_interop() || !self.0.is_element_available() {
            return None;
        }
        self.0.get_provider_core(provider_type)
    }

    fn get_provider<I: ?Sized + 'static>(&self) -> Option<Rc<I>> {
        let provider = self.get_provider_boxed(ferroui_base::data::core::ValueType::of::<Rc<I>>())?;
        let provider: &dyn AnyValue = &*provider;
        provider.downcast_ref::<Rc<I>>().cloned()
    }
}

impl IAccessibilityNode for AutomationPeerAccessibilityNode {
    fn node_id(&self) -> AccessibilityNodeId {
        node_id_of(&self.0)
    }

    fn parent(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        self.0.get_parent().map(|p| accessibility_node_for_peer(&p))
    }

    fn children(&self) -> Vec<Rc<dyn IAccessibilityNode>> {
        if self.is_interop() {
            return Vec::new();
        }
        self.0.get_children().iter().map(accessibility_node_for_peer).collect()
    }

    fn automation_root(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        self.0.get_automation_root().map(|p| accessibility_node_for_peer(&p))
    }

    fn visual_root(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        self.0.get_visual_root().map(|p| accessibility_node_for_peer(&p))
    }

    fn labeled_by(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        if self.is_interop() {
            return None;
        }
        self.0.get_labeled_by().map(|p| accessibility_node_for_peer(&p))
    }

    fn events_source(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        self.0.events_source().map(|p| accessibility_node_for_peer(&p))
    }

    fn templated_parent(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        let owner = self.owner_control()?;
        let parent = owner.templated_parent()?.cast::<Control>()?;
        let peer = ControlAutomationPeer::create_peer_for_element(&parent);
        Some(accessibility_node_for_peer(&peer))
    }

    fn role(&self) -> AccessibilityRole {
        if self.is_interop() {
            return AccessibilityRole::Custom;
        }
        self.0.get_automation_control_type()
    }

    fn localized_control_type(&self) -> String {
        if self.is_interop() {
            return String::new();
        }
        self.0.get_localized_control_type()
    }

    fn class_name(&self) -> String {
        if self.is_interop() {
            return String::new();
        }
        self.0.get_class_name()
    }

    fn class_name_override(&self) -> Option<String> {
        if self.is_interop() {
            return None;
        }
        let control_peer = self.0.clone().cast::<ControlAutomationPeer>()?;
        let owner = control_peer.try_owner()?;
        AutomationProperties::get_class_name_override(&owner)
    }

    fn name(&self) -> Option<String> {
        if self.is_interop() {
            return None;
        }
        let s = self.0.get_name();
        if s.is_empty() { None } else { Some(s) }
    }

    fn automation_id(&self) -> Option<String> {
        if self.is_interop() {
            return None;
        }
        self.0.get_automation_id()
    }

    fn help_text(&self) -> Option<String> {
        if self.is_interop() {
            return None;
        }
        let s = self.0.get_help_text();
        if s.is_empty() { None } else { Some(s) }
    }

    fn placeholder_text(&self) -> Option<String> {
        if self.is_interop() {
            return None;
        }
        let s = self.0.get_placeholder_text();
        if s.is_empty() { None } else { Some(s) }
    }

    fn full_description(&self) -> Option<String> {
        if self.is_interop() {
            return None;
        }
        self.0.get_full_description()
    }

    fn landmark_type(&self) -> Option<AccessibilityLandmark> {
        if self.is_interop() {
            return None;
        }
        self.0.get_landmark_type()
    }

    fn localized_landmark_type(&self) -> Option<String> {
        if self.is_interop() {
            return None;
        }
        self.0.get_localized_landmark_type()
    }

    fn heading_level(&self) -> i32 {
        if self.is_interop() {
            return 0;
        }
        self.0.get_heading_level()
    }

    fn item_type(&self) -> Option<String> {
        if self.is_interop() {
            return None;
        }
        self.0.get_item_type()
    }

    fn item_status(&self) -> Option<String> {
        if self.is_interop() {
            return None;
        }
        self.0.get_item_status()
    }

    fn accelerator_key(&self) -> Option<String> {
        if self.is_interop() {
            return None;
        }
        self.0.get_accelerator_key()
    }

    fn access_key(&self) -> Option<String> {
        if self.is_interop() {
            return None;
        }
        self.0.get_access_key()
    }

    fn live_setting(&self) -> AccessibilityLiveSetting {
        if self.is_interop() {
            return AccessibilityLiveSetting::Off;
        }
        self.0.get_live_setting()
    }

    fn position_in_set(&self) -> Option<i32> {
        let owner = self.owner_control()?;
        let pos = AutomationProperties::get_position_in_set(&owner);
        (pos > 0).then_some(pos)
    }

    fn size_of_set(&self) -> Option<i32> {
        let owner = self.owner_control()?;
        let size = AutomationProperties::get_size_of_set(&owner);
        (size > 0).then_some(size)
    }

    fn bounding_rectangle(&self) -> Rect {
        if self.is_interop() {
            return Rect::default();
        }
        self.0.get_bounding_rectangle()
    }

    fn to_screen(&self, rect: Rect) -> Option<Rect> {
        if self.is_interop() {
            return None;
        }
        if let Some(control_peer) = self.0.cast::<ControlAutomationPeer>() {
            let owner = control_peer.try_owner()?;
            let source = owner.presentation_source()?;
            source.root_visual()?;
            if let (Some(first), Some(last)) = (
                source.point_to_screen(rect.top_left()),
                source.point_to_screen(rect.bottom_right()),
            ) {
                return Some(PixelRect::from_points(first, last).to_rect(1.0));
            }
        }
        self.0.to_screen(rect)
    }

    fn from_screen(&self, point: PixelPoint) -> Option<Point> {
        if self.is_interop() {
            return None;
        }
        if let Some(control_peer) = self.0.cast::<ControlAutomationPeer>() {
            let owner = control_peer.try_owner()?;
            let source = owner.presentation_source()?;
            source.root_visual()?;
            return source.point_to_client(point);
        }
        self.visual_root()?.as_root()?.point_to_client(point)
    }

    fn presentation_root_handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        let owner = self.owner_control()?;
        TopLevel::get_top_level(Some(&owner))?.try_get_platform_handle()
    }

    fn is_interop(&self) -> bool {
        AutomationPeerAccessibilityNode::is_interop(self)
    }

    fn interop_platform_handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        self.0
            .downcast_ref::<InteropAutomationPeer>()
            .map(|peer| peer.native_control_handle())
    }

    fn interop_native_handle(&self) -> Option<isize> {
        self.0
            .downcast_ref::<InteropAutomationPeer>()
            .map(|peer| peer.native_control_handle().handle())
    }

    fn downgrade(&self) -> Option<Box<dyn IWeakAccessibilityNode>> {
        Some(Box::new(WeakAutomationPeerAccessibilityNode(self.0.downgrade())))
    }

    fn try_retain_live(&self) -> Option<Rc<dyn Any>> {
        if let Some(peer) = self.0.cast::<ControlAutomationPeer>() {
            return peer.try_owner().map(|owner| Rc::new(owner) as Rc<dyn Any>);
        }
        self.0.is_element_available().then(|| Rc::new(()) as Rc<dyn Any>)
    }

    fn text_caret_document_span(&self) -> Option<Range<usize>> {
        super::provider::text_caret_ops()?.document_span(&self.0)
    }

    fn text_caret_selection_span(&self) -> Option<Range<usize>> {
        super::provider::text_caret_ops()?.selection_span(&self.0)
    }

    fn text_caret_string(&self, span: Range<usize>) -> Option<String> {
        super::provider::text_caret_ops()?.string(&self.0, span)
    }

    fn on_text_caret_selection_changed(&self, handler: Rc<dyn Fn()>) -> Option<Rc<dyn IDisposable>> {
        super::provider::text_caret_ops()?.selection_changed(&self.0, handler)
    }

    fn state(&self) -> AccessibilityState {
        if self.is_interop() {
            return AccessibilityState::ELEMENT_AVAILABLE;
        }
        let mut s = AccessibilityState::empty();
        if self.0.is_element_available() {
            s |= AccessibilityState::ELEMENT_AVAILABLE;
        }
        if self.0.is_enabled() {
            s |= AccessibilityState::ENABLED;
        }
        if self.0.is_offscreen() {
            s |= AccessibilityState::OFFSCREEN;
        }
        if self.0.is_keyboard_focusable() {
            s |= AccessibilityState::KEYBOARD_FOCUSABLE;
        }
        if self.0.has_keyboard_focus() {
            s |= AccessibilityState::HAS_KEYBOARD_FOCUS;
        }
        if self.0.is_control_element() {
            s |= AccessibilityState::CONTROL_ELEMENT;
        }
        if self.0.is_content_element() {
            s |= AccessibilityState::CONTENT_ELEMENT;
        }
        if self.0.is_dialog() {
            s |= AccessibilityState::DIALOG;
        }
        if let Some(owner) = self.owner_control() {
            if PASSWORD_CONTROL_CHECK.get().is_some_and(|check| check(&owner)) {
                s |= AccessibilityState::PASSWORD;
            }
            if AutomationProperties::get_is_required_for_form(&owner) {
                s |= AccessibilityState::REQUIRED_FOR_FORM;
            }
            if POPUP_ROOT_HOOKS.get().is_some_and(|hooks| (hooks.is_popup_root)(&owner)) {
                s |= AccessibilityState::POPUP;
            }
            if owner.cast::<crate::WindowBase>().is_some_and(|w| w.is_active()) {
                s |= AccessibilityState::ACTIVE;
            }
        }
        s
    }

    fn bring_into_view(&self) {
        if !self.is_interop() {
            self.0.bring_into_view();
        }
    }

    fn set_focus(&self) {
        if !self.is_interop() {
            self.0.set_focus();
        }
    }

    fn clear_focus(&self) -> bool {
        if self.is_interop() {
            return false;
        }
        let Some(owner) = self.0.clone().cast::<ControlAutomationPeer>().and_then(|peer| peer.try_owner()) else {
            return false;
        };
        let Some(manager) = ferroui_base::input::FocusManager::get_focus_manager(&owner) else {
            return false;
        };
        manager.focus(None, ferroui_base::input::NavigationMethod::Unspecified, ferroui_base::input::KeyModifiers::NONE);
        true
    }

    fn show_context_menu(&self) -> bool {
        if self.is_interop() {
            return false;
        }
        self.0.show_context_menu()
    }

    fn raise_text_edit_text_changed_event(&self, change_type: TextEditChangeType, changed_data: Vec<String>) {
        if !self.is_interop() {
            self.0.raise_text_edit_text_changed_event(change_type, changed_data);
        }
    }

    fn on_children_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let sub = self.0.children_changed(move || handler());
        Disposable::create(move || sub.dispose())
    }

    fn on_property_changed(
        &self,
        handler: Rc<dyn Fn(&AccessibilityPropertyChangedEventArgs)>,
    ) -> Rc<dyn IDisposable> {
        let sub = self.0.property_changed(move |e| {
            let converted = convert_property_changed(e);
            handler(&converted);
        });
        Disposable::create(move || sub.dispose())
    }

    fn on_text_edit_text_changed(&self, handler: Rc<dyn Fn(&TextEditTextChangedEventArgs)>) -> Rc<dyn IDisposable> {
        let sub = self.0.text_edit_text_changed(move |e| handler(e));
        Disposable::create(move || sub.dispose())
    }

    fn on_detached(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        if let Some(owner) = self.0.clone().cast::<ControlAutomationPeer>().and_then(|peer| peer.try_owner()) {
            let sub = owner.detached_from_visual_tree(move |_| handler());
            Disposable::create(move || sub.dispose())
        } else {
            Disposable::empty()
        }
    }

    fn as_invoke(&self) -> Option<Rc<dyn IInvokePattern>> {
        let p = self.get_provider::<dyn IInvokeProvider>()?;
        Some(p.to_accessibility_invoke_pattern(p.clone()))
    }

    fn as_toggle(&self) -> Option<Rc<dyn ITogglePattern>> {
        let p = self.get_provider::<dyn IToggleProvider>()?;
        Some(p.to_accessibility_toggle_pattern(p.clone()))
    }

    fn as_value(&self) -> Option<Rc<dyn IValuePattern>> {
        let p = self.get_provider::<dyn IValueProvider>()?;
        Some(p.to_accessibility_value_pattern(p.clone()))
    }

    fn as_range_value(&self) -> Option<Rc<dyn IRangeValuePattern>> {
        let p = self.get_provider::<dyn IRangeValueProvider>()?;
        Some(p.to_accessibility_range_value_pattern(p.clone()))
    }

    fn as_selection(&self) -> Option<Rc<dyn ISelectionPattern>> {
        let p = self.get_provider::<dyn ISelectionProvider>()?;
        Some(p.to_accessibility_selection_pattern(p.clone()))
    }

    fn as_selection_item(&self) -> Option<Rc<dyn ISelectionItemPattern>> {
        let p = self.get_provider::<dyn ISelectionItemProvider>()?;
        Some(p.to_accessibility_selection_item_pattern(p.clone()))
    }

    fn as_expand_collapse(&self) -> Option<Rc<dyn IExpandCollapsePattern>> {
        let p = self.get_provider::<dyn IExpandCollapseProvider>()?;
        Some(p.to_accessibility_expand_collapse_pattern(p.clone()))
    }

    fn as_scroll(&self) -> Option<Rc<dyn IScrollPattern>> {
        let p = self.get_provider::<dyn IScrollProvider>()?;
        Some(p.to_accessibility_scroll_pattern(p.clone()))
    }

    fn as_window(&self) -> Option<Rc<dyn IWindowPattern>> {
        self.get_provider::<dyn IWindowProvider>()
            .map(|p| Rc::new(WindowPatternAdapter(p)) as Rc<dyn IWindowPattern>)
    }

    fn as_text(&self) -> Option<Rc<dyn ITextPattern>> {
        let p = self.get_provider::<dyn ITextProvider>()?;
        Some(p.to_accessibility_text_pattern(p.clone()))
    }

    fn as_text2(&self) -> Option<Rc<dyn ITextPattern2>> {
        let p = self.get_provider::<dyn ITextProvider2>()?;
        Some(p.to_accessibility_text2_pattern(p.clone()))
    }

    fn as_text_edit(&self) -> Option<Rc<dyn ITextEditPattern>> {
        let p = self.get_provider::<dyn ITextEditProvider>()?;
        Some(p.to_accessibility_text_edit_pattern(p.clone()))
    }

    fn as_text_child(&self) -> Option<Rc<dyn ITextChildPattern>> {
        let p = self.get_provider::<dyn ITextChildProvider>()?;
        Some(p.to_accessibility_text_child_pattern(p.clone()))
    }

    fn as_root(&self) -> Option<Rc<dyn IRootAccessibilityNode>> {
        self.get_provider::<dyn IRootProvider>()
            .map(|p| Rc::new(RootAccessibilityAdapter(p)) as Rc<dyn IRootAccessibilityNode>)
    }

    fn as_embedded_root(&self) -> Option<Rc<dyn IEmbeddedRootAccessibilityNode>> {
        let p = self.get_provider::<dyn IEmbeddedRootProvider>()?;
        Some(p.to_accessibility_embedded_root_pattern(p.clone()))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

// --- Pattern adapters -----------------------------------------------------------

pub(crate) fn wrap_invoke_provider(p: Rc<dyn IInvokeProvider>) -> Rc<dyn IInvokePattern> {
    Rc::new(InvokePatternAdapter(p))
}
pub(crate) fn wrap_toggle_provider(p: Rc<dyn IToggleProvider>) -> Rc<dyn ITogglePattern> {
    Rc::new(TogglePatternAdapter(p))
}
pub(crate) fn wrap_value_provider(p: Rc<dyn IValueProvider>) -> Rc<dyn IValuePattern> {
    Rc::new(ValuePatternAdapter(p))
}
pub(crate) fn wrap_range_value_provider(p: Rc<dyn IRangeValueProvider>) -> Rc<dyn IRangeValuePattern> {
    Rc::new(RangeValuePatternAdapter(p))
}
pub(crate) fn wrap_selection_provider(p: Rc<dyn ISelectionProvider>) -> Rc<dyn ISelectionPattern> {
    Rc::new(SelectionPatternAdapter(p))
}
pub(crate) fn wrap_selection_item_provider(p: Rc<dyn ISelectionItemProvider>) -> Rc<dyn ISelectionItemPattern> {
    Rc::new(SelectionItemPatternAdapter(p))
}
pub(crate) fn wrap_expand_collapse_provider(p: Rc<dyn IExpandCollapseProvider>) -> Rc<dyn IExpandCollapsePattern> {
    Rc::new(ExpandCollapsePatternAdapter(p))
}
pub(crate) fn wrap_scroll_provider(p: Rc<dyn IScrollProvider>) -> Rc<dyn IScrollPattern> {
    Rc::new(ScrollPatternAdapter(p))
}
pub(crate) fn wrap_text_provider(p: Rc<dyn ITextProvider>) -> Rc<dyn ITextPattern> {
    Rc::new(TextPatternAdapter(p))
}
pub(crate) fn wrap_text2_provider(p: Rc<dyn ITextProvider2>) -> Rc<dyn ITextPattern2> {
    Rc::new(TextPattern2Adapter(p))
}
pub(crate) fn wrap_text_edit_provider(p: Rc<dyn ITextEditProvider>) -> Rc<dyn ITextEditPattern> {
    Rc::new(TextEditPatternAdapter(p))
}
pub(crate) fn wrap_text_child_provider(p: Rc<dyn ITextChildProvider>) -> Rc<dyn ITextChildPattern> {
    Rc::new(TextChildPatternAdapter(p))
}
pub(crate) fn wrap_embedded_root_provider(p: Rc<dyn IEmbeddedRootProvider>) -> Rc<dyn IEmbeddedRootAccessibilityNode> {
    Rc::new(EmbeddedRootAccessibilityAdapter(p))
}

struct InvokePatternAdapter(Rc<dyn IInvokeProvider>);
impl IInvokePattern for InvokePatternAdapter {
    fn node(&self) -> Rc<dyn IAccessibilityNode> {
        accessibility_node_for_peer(&self.0.peer())
    }
    fn invoke(&self) -> Result<(), AutomationError> {
        self.0.invoke().map_err(AutomationError::ElementNotEnabled)
    }
}

struct TogglePatternAdapter(Rc<dyn IToggleProvider>);
impl ITogglePattern for TogglePatternAdapter {
    fn node(&self) -> Rc<dyn IAccessibilityNode> {
        accessibility_node_for_peer(&self.0.peer())
    }
    fn toggle_state(&self) -> ToggleState {
        self.0.toggle_state()
    }
    fn toggle(&self) -> Result<(), AutomationError> {
        self.0.toggle()
    }
}

struct ValuePatternAdapter(Rc<dyn IValueProvider>);
impl IValuePattern for ValuePatternAdapter {
    fn node(&self) -> Rc<dyn IAccessibilityNode> {
        accessibility_node_for_peer(&self.0.peer())
    }
    fn is_read_only(&self) -> bool {
        self.0.is_read_only()
    }
    fn value(&self) -> Option<String> {
        self.0.value()
    }
    fn set_value(&self, value: Option<&str>) -> Result<(), ProviderError> {
        self.0.set_value(value)
    }
}

struct RangeValuePatternAdapter(Rc<dyn IRangeValueProvider>);
impl IRangeValuePattern for RangeValuePatternAdapter {
    fn node(&self) -> Rc<dyn IAccessibilityNode> {
        accessibility_node_for_peer(&self.0.peer())
    }
    fn is_read_only(&self) -> bool {
        self.0.is_read_only()
    }
    fn minimum(&self) -> f64 {
        self.0.minimum()
    }
    fn maximum(&self) -> f64 {
        self.0.maximum()
    }
    fn value(&self) -> f64 {
        self.0.value()
    }
    fn large_change(&self) -> f64 {
        self.0.large_change()
    }
    fn small_change(&self) -> f64 {
        self.0.small_change()
    }
    fn set_value(&self, value: f64) -> Result<(), AutomationError> {
        self.0.set_value(value)
    }
}

struct SelectionPatternAdapter(Rc<dyn ISelectionProvider>);
impl ISelectionPattern for SelectionPatternAdapter {
    fn node(&self) -> Rc<dyn IAccessibilityNode> {
        accessibility_node_for_peer(&self.0.peer())
    }
    fn can_select_multiple(&self) -> bool {
        self.0.can_select_multiple()
    }
    fn is_selection_required(&self) -> bool {
        self.0.is_selection_required()
    }
    fn get_selection(&self) -> Vec<Rc<dyn IAccessibilityNode>> {
        self.0.get_selection().iter().map(accessibility_node_for_peer).collect()
    }
}

struct SelectionItemPatternAdapter(Rc<dyn ISelectionItemProvider>);
impl ISelectionItemPattern for SelectionItemPatternAdapter {
    fn node(&self) -> Rc<dyn IAccessibilityNode> {
        accessibility_node_for_peer(&self.0.peer())
    }
    fn is_selected(&self) -> bool {
        self.0.is_selected()
    }
    fn selection_container(&self) -> Option<Rc<dyn ISelectionPattern>> {
        self.0
            .selection_container()
            .map(|c| c.to_accessibility_selection_pattern(c.clone()))
    }
    fn selection_container_node(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        self.0.selection_container_peer().map(|p| accessibility_node_for_peer(&p))
    }
    fn add_to_selection(&self) -> Result<(), AutomationError> {
        self.0.add_to_selection()
    }
    fn remove_from_selection(&self) -> Result<(), AutomationError> {
        self.0.remove_from_selection()
    }
    fn select(&self) -> Result<(), AutomationError> {
        self.0.select()
    }
}

struct ExpandCollapsePatternAdapter(Rc<dyn IExpandCollapseProvider>);
impl IExpandCollapsePattern for ExpandCollapsePatternAdapter {
    fn node(&self) -> Rc<dyn IAccessibilityNode> {
        accessibility_node_for_peer(&self.0.peer())
    }
    fn expand_collapse_state(&self) -> ExpandCollapseState {
        self.0.expand_collapse_state()
    }
    fn shows_menu(&self) -> bool {
        self.0.shows_menu()
    }
    fn expand(&self) -> Result<(), AutomationError> {
        self.0.expand()
    }
    fn collapse(&self) -> Result<(), AutomationError> {
        self.0.collapse()
    }
}

struct ScrollPatternAdapter(Rc<dyn IScrollProvider>);
impl IScrollPattern for ScrollPatternAdapter {
    fn node(&self) -> Rc<dyn IAccessibilityNode> {
        accessibility_node_for_peer(&self.0.peer())
    }
    fn horizontally_scrollable(&self) -> bool {
        self.0.horizontally_scrollable()
    }
    fn horizontal_scroll_percent(&self) -> f64 {
        self.0.horizontal_scroll_percent()
    }
    fn horizontal_view_size(&self) -> f64 {
        self.0.horizontal_view_size()
    }
    fn vertically_scrollable(&self) -> bool {
        self.0.vertically_scrollable()
    }
    fn vertical_scroll_percent(&self) -> f64 {
        self.0.vertical_scroll_percent()
    }
    fn vertical_view_size(&self) -> f64 {
        self.0.vertical_view_size()
    }
    fn scroll(&self, horizontal_amount: ScrollAmount, vertical_amount: ScrollAmount) -> Result<(), AutomationError> {
        self.0.scroll(horizontal_amount, vertical_amount)
    }
    fn set_scroll_percent(&self, horizontal_percent: f64, vertical_percent: f64) -> Result<(), AutomationError> {
        self.0.set_scroll_percent(horizontal_percent, vertical_percent)
    }
    fn horizontal_scroll_bar(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        let hook = SCROLL_BAR_PEER_HOOK.get()?;
        hook(&self.0.peer(), true).map(|p| accessibility_node_for_peer(&p))
    }
    fn vertical_scroll_bar(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        let hook = SCROLL_BAR_PEER_HOOK.get()?;
        hook(&self.0.peer(), false).map(|p| accessibility_node_for_peer(&p))
    }
}

struct WindowPatternAdapter(Rc<dyn IWindowProvider>);
impl IWindowPattern for WindowPatternAdapter {
    fn node(&self) -> Rc<dyn IAccessibilityNode> {
        accessibility_node_for_peer(&self.0.peer())
    }
    fn close(&self) -> Result<(), AutomationError> {
        self.0.close()
    }
    fn set_visual_state(&self, state: WindowVisualState) -> Result<bool, AutomationError> {
        self.0.set_visual_state(state)
    }
    fn wait_for_input_idle(&self, timeout_milliseconds: i32) -> bool {
        self.0.wait_for_input_idle(timeout_milliseconds)
    }
    fn maximizable(&self) -> bool {
        self.0.maximizable()
    }
    fn minimizable(&self) -> bool {
        self.0.minimizable()
    }
    fn is_modal(&self) -> Result<bool, AutomationError> {
        self.0.is_modal()
    }
    fn is_topmost(&self) -> Result<bool, AutomationError> {
        self.0.is_topmost()
    }
    fn visual_state(&self) -> WindowVisualState {
        self.0.visual_state()
    }
    fn interaction_state(&self) -> Result<WindowInteractionState, AutomationError> {
        self.0.interaction_state()
    }
}

struct TextRangePatternAdapter(Rc<dyn ITextRangeProvider>);

fn unwrap_text_range(range: &dyn ITextRangePattern) -> Result<&dyn ITextRangeProvider, ProviderError> {
    range
        .as_any()
        .downcast_ref::<TextRangePatternAdapter>()
        .map(|adapter| &*adapter.0)
        .ok_or_else(|| Box::new(ferroui_accessibility_contracts::TextProviderError::InvalidArgument) as ProviderError)
}

fn wrap_text_range(range: Rc<dyn ITextRangeProvider>) -> Rc<dyn ITextRangePattern> {
    Rc::new(TextRangePatternAdapter(range))
}

impl ITextRangePattern for TextRangePatternAdapter {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn node(&self) -> Result<Rc<dyn IAccessibilityNode>, ProviderError> {
        Ok(accessibility_node_for_peer(&self.0.peer()?))
    }
    fn clone_range(&self) -> Result<Rc<dyn ITextRangePattern>, ProviderError> {
        Ok(wrap_text_range(self.0.clone_range()?))
    }
    fn compare(&self, range: &dyn ITextRangePattern) -> Result<bool, ProviderError> {
        self.0.compare(unwrap_text_range(range)?)
    }
    fn compare_endpoints(
        &self,
        endpoint: TextPatternRangeEndpoint,
        range: &dyn ITextRangePattern,
        target_endpoint: TextPatternRangeEndpoint,
    ) -> Result<i32, ProviderError> {
        self.0.compare_endpoints(endpoint, unwrap_text_range(range)?, target_endpoint)
    }
    fn expand_to_enclosing_unit(&self, unit: TextUnit) -> Result<(), ProviderError> {
        self.0.expand_to_enclosing_unit(unit)
    }
    fn find_attribute(
        &self,
        attribute: TextAttribute,
        value: &TextAttributeValue,
        backwards: bool,
    ) -> Result<Option<Rc<dyn ITextRangePattern>>, ProviderError> {
        Ok(self.0.find_attribute(attribute, value, backwards)?.map(wrap_text_range))
    }
    fn find_text(
        &self,
        text: &str,
        backwards: bool,
        ignore_case: bool,
    ) -> Result<Option<Rc<dyn ITextRangePattern>>, ProviderError> {
        Ok(self.0.find_text(text, backwards, ignore_case)?.map(wrap_text_range))
    }
    fn get_attribute_value(&self, attribute: TextAttribute) -> Result<TextAttributeValue, ProviderError> {
        self.0.get_attribute_value(attribute)
    }
    fn get_bounding_rectangles(&self) -> Result<Vec<Rect>, ProviderError> {
        self.0.get_bounding_rectangles()
    }
    fn text_offsets(&self) -> Result<Option<Range<usize>>, ProviderError> {
        self.0.text_offsets()
    }
    fn get_enclosing_element(&self) -> Result<Rc<dyn IAccessibilityNode>, ProviderError> {
        Ok(accessibility_node_for_peer(&self.0.get_enclosing_element()?))
    }
    fn get_text(&self, max_length: Option<usize>) -> Result<String, ProviderError> {
        self.0.get_text(max_length)
    }
    fn move_by(&self, unit: TextUnit, count: i32) -> Result<i32, ProviderError> {
        self.0.move_by(unit, count)
    }
    fn move_endpoint_by_unit(
        &self,
        endpoint: TextPatternRangeEndpoint,
        unit: TextUnit,
        count: i32,
    ) -> Result<i32, ProviderError> {
        self.0.move_endpoint_by_unit(endpoint, unit, count)
    }
    fn move_endpoint_by_range(
        &self,
        endpoint: TextPatternRangeEndpoint,
        range: &dyn ITextRangePattern,
        target_endpoint: TextPatternRangeEndpoint,
    ) -> Result<(), ProviderError> {
        self.0.move_endpoint_by_range(endpoint, unwrap_text_range(range)?, target_endpoint)
    }
    fn select(&self) -> Result<(), ProviderError> {
        self.0.select()
    }
    fn add_to_selection(&self) -> Result<(), ProviderError> {
        self.0.add_to_selection()
    }
    fn remove_from_selection(&self) -> Result<(), ProviderError> {
        self.0.remove_from_selection()
    }
    fn replace_in_selection(&self, replacement: &dyn ITextRangePattern) -> Result<bool, ProviderError> {
        self.0.replace_in_selection(unwrap_text_range(replacement)?)
    }
    fn scroll_into_view(&self, align_to_top: bool) -> Result<(), ProviderError> {
        self.0.scroll_into_view(align_to_top)
    }
    fn scroll_to(&self, placement: TextScrollPlacement) -> Result<bool, ProviderError> {
        self.0.scroll_to(placement)
    }
    fn get_children(&self) -> Result<Vec<Rc<dyn IAccessibilityNode>>, ProviderError> {
        Ok(self.0.get_children()?.iter().map(accessibility_node_for_peer).collect())
    }
}

struct BridgedTextSpanOps;

impl BridgedTextSpanOps {
    fn extract_provider(text: &dyn ITextPattern) -> Option<(&dyn ITextProvider, &'static dyn TextSpanOps)> {
        let provider: &dyn ITextProvider = if let Some(a) = text.as_any().downcast_ref::<TextPatternAdapter>() {
            &*a.0
        } else if let Some(a) = text.as_any().downcast_ref::<TextPattern2Adapter>() {
            &*a.0
        } else if let Some(a) = text.as_any().downcast_ref::<TextEditPatternAdapter>() {
            &*a.0
        } else {
            return None;
        };
        Some((provider, provider.text_span_ops()?))
    }
}

impl IAccessibilityTextSpanOps for BridgedTextSpanOps {
    fn supports_spans(&self, text: &dyn ITextPattern) -> bool {
        Self::extract_provider(text).is_some_and(|(p, ops)| ops.supports_spans(p))
    }
    fn can_select(&self, text: &dyn ITextPattern) -> bool {
        Self::extract_provider(text).is_some_and(|(p, ops)| ops.can_select(p))
    }
    fn document_span(&self, text: &dyn ITextPattern) -> Option<Range<usize>> {
        let (p, ops) = Self::extract_provider(text)?;
        ops.document_span(p)
    }
    fn selection(&self, text: &dyn ITextPattern, caret: Option<Range<usize>>) -> Option<TextSelectionSpans> {
        let (p, ops) = Self::extract_provider(text)?;
        ops.selection(p, caret)
    }
    fn visible_span(&self, text: &dyn ITextPattern) -> Option<Range<usize>> {
        let (p, ops) = Self::extract_provider(text)?;
        ops.visible_span(p)
    }
    fn string(&self, text: &dyn ITextPattern, span: Range<usize>) -> Option<String> {
        let (p, ops) = Self::extract_provider(text)?;
        ops.string(p, span)
    }
    fn bounds(&self, text: &dyn ITextPattern, span: Range<usize>) -> Option<Rect> {
        let (p, ops) = Self::extract_provider(text)?;
        ops.bounds(p, span)
    }
    fn unit_span(&self, text: &dyn ITextPattern, offset: usize, unit: TextUnit) -> Option<Range<usize>> {
        let (p, ops) = Self::extract_provider(text)?;
        ops.unit_span(p, offset, unit)
    }
    fn span_from_point(&self, text: &dyn ITextPattern, point: Point) -> Option<Range<usize>> {
        let (p, ops) = Self::extract_provider(text)?;
        ops.span_from_point(p, point)
    }
    fn select(&self, text: &dyn ITextPattern, span: Range<usize>) {
        if let Some((p, ops)) = Self::extract_provider(text) {
            ops.select(p, span);
        }
    }
    fn has_logical_lines(&self, text: &dyn ITextPattern) -> bool {
        Self::extract_provider(text).is_some_and(|(p, ops)| ops.has_logical_lines(p))
    }
    fn line_for_index(&self, text: &dyn ITextPattern, offset: usize) -> Option<usize> {
        let (p, ops) = Self::extract_provider(text)?;
        ops.line_for_index(p, offset)
    }
    fn range_for_line(&self, text: &dyn ITextPattern, index: usize) -> Option<Range<usize>> {
        let (p, ops) = Self::extract_provider(text)?;
        ops.range_for_line(p, index)
    }
    fn has_styles(&self, text: &dyn ITextPattern) -> bool {
        Self::extract_provider(text).is_some_and(|(p, ops)| ops.has_styles(p))
    }
    fn styled_text(&self, text: &dyn ITextPattern, span: Range<usize>) -> Option<(String, Vec<TextStyleSpan>)> {
        let (p, ops) = Self::extract_provider(text)?;
        ops.styled_text(p, span)
    }
}

macro_rules! impl_text_pattern_for {
    ($adapter:ident) => {
        impl ITextPattern for $adapter {
            fn as_any(&self) -> &dyn Any {
                self
            }
            fn node(&self) -> Rc<dyn IAccessibilityNode> {
                accessibility_node_for_peer(&self.0.peer())
            }
            fn text_span_ops(&self) -> Option<&'static dyn IAccessibilityTextSpanOps> {
                self.0.text_span_ops().map(|_| &BridgedTextSpanOps as &'static dyn IAccessibilityTextSpanOps)
            }
            fn is_multiline(&self) -> bool {
                self.0.is_multiline()
            }
            fn document_range(&self) -> Result<Rc<dyn ITextRangePattern>, ProviderError> {
                Ok(wrap_text_range(self.0.document_range()?))
            }
            fn get_selection(&self) -> Result<Vec<Rc<dyn ITextRangePattern>>, ProviderError> {
                Ok(self.0.get_selection()?.into_iter().map(wrap_text_range).collect())
            }
            fn get_visible_ranges(&self) -> Result<Vec<Rc<dyn ITextRangePattern>>, ProviderError> {
                Ok(self.0.get_visible_ranges()?.into_iter().map(wrap_text_range).collect())
            }
            fn range_from_child(
                &self,
                child: &Rc<dyn IAccessibilityNode>,
            ) -> Result<Rc<dyn ITextRangePattern>, ProviderError> {
                let peer = peer_from_accessibility_node(&**child).ok_or_else(|| {
                    Box::new(ferroui_accessibility_contracts::TextProviderError::InvalidArgument) as ProviderError
                })?;
                Ok(wrap_text_range(self.0.range_from_child(&peer)?))
            }
            fn range_from_point(&self, point: Point) -> Result<Rc<dyn ITextRangePattern>, ProviderError> {
                Ok(wrap_text_range(self.0.range_from_point(point)?))
            }
            fn embedded_range_from_point(
                &self,
                point: Point,
            ) -> Result<Option<Rc<dyn ITextRangePattern>>, ProviderError> {
                Ok(self.0.embedded_range_from_point(point)?.map(wrap_text_range))
            }
            fn range_from_offsets(
                &self,
                offsets: Range<usize>,
            ) -> Result<Option<Rc<dyn ITextRangePattern>>, ProviderError> {
                Ok(self.0.range_from_offsets(offsets)?.map(wrap_text_range))
            }
            fn logical_line_index(&self, offset: usize) -> Result<Option<usize>, ProviderError> {
                self.0.logical_line_index(offset)
            }
            fn logical_line_range(&self, index: usize) -> Result<Option<Range<usize>>, ProviderError> {
                self.0.logical_line_range(index)
            }
            fn utf16_offset_from_character(&self, offset: usize) -> Result<Option<usize>, ProviderError> {
                self.0.utf16_offset_from_character(offset)
            }
            fn character_offset_from_utf16(&self, offset: usize) -> Result<Option<usize>, ProviderError> {
                self.0.character_offset_from_utf16(offset)
            }
            fn text_character_count(&self) -> Result<Option<usize>, ProviderError> {
                self.0.text_character_count()
            }
            fn replace_text(&self, offsets: Range<usize>, text: &str) -> Result<bool, ProviderError> {
                self.0.replace_text(offsets, text)
            }
            fn copy_text_to_clipboard(
                &self,
                offsets: Range<usize>,
                cut: bool,
            ) -> AccessibilityBoxFuture<Result<bool, ProviderError>> {
                self.0.copy_text_to_clipboard(offsets, cut)
            }
            fn paste_text_from_clipboard(&self, offset: usize) -> AccessibilityBoxFuture<Result<bool, ProviderError>> {
                self.0.paste_text_from_clipboard(offset)
            }
            fn default_text_attributes(&self) -> Result<TextAttributeSet, ProviderError> {
                self.0.default_text_attributes()
            }
            fn text_attribute_run(&self, offset: usize) -> Result<Option<TextAttributeRun>, ProviderError> {
                self.0.text_attribute_run(offset)
            }
            fn text_style_runs(&self, span: Range<usize>) -> Result<Option<Vec<TextAttributeRun>>, ProviderError> {
                self.0.text_style_runs(span)
            }
            fn supported_text_selection(&self) -> Result<SupportedTextSelection, ProviderError> {
                self.0.supported_text_selection()
            }
            fn text_changed(&self, handler: Rc<dyn Fn()>) -> Result<Rc<dyn IDisposable>, ProviderError> {
                self.0.text_changed(handler)
            }
            fn text_attributes_changed(
                &self,
                handler: Rc<dyn Fn()>,
            ) -> Result<Option<Rc<dyn IDisposable>>, ProviderError> {
                self.0.text_attributes_changed(handler)
            }
            fn text_edited(
                &self,
                handler: Rc<dyn Fn(&TextEditDelta)>,
            ) -> Result<Option<Rc<dyn IDisposable>>, ProviderError> {
                self.0.text_edited(handler)
            }
            fn text_selection_changed(&self, handler: Rc<dyn Fn()>) -> Result<Rc<dyn IDisposable>, ProviderError> {
                self.0.text_selection_changed(handler)
            }
        }
    };
}

struct TextPatternAdapter(Rc<dyn ITextProvider>);
impl_text_pattern_for!(TextPatternAdapter);

struct TextPattern2Adapter(Rc<dyn ITextProvider2>);
impl_text_pattern_for!(TextPattern2Adapter);
impl ITextPattern2 for TextPattern2Adapter {
    fn range_from_annotation(
        &self,
        annotation: &Rc<dyn IAccessibilityNode>,
    ) -> Result<Rc<dyn ITextRangePattern>, ProviderError> {
        let peer = peer_from_accessibility_node(&**annotation).ok_or_else(|| {
            Box::new(ferroui_accessibility_contracts::TextProviderError::InvalidArgument) as ProviderError
        })?;
        Ok(wrap_text_range(self.0.range_from_annotation(&peer)?))
    }
    fn get_caret_range(&self) -> Result<AccessibilityTextCaretRange, ProviderError> {
        let caret = self.0.get_caret_range()?;
        Ok(AccessibilityTextCaretRange {
            is_active: caret.is_active,
            range: caret.range.map(wrap_text_range),
        })
    }
}

struct TextEditPatternAdapter(Rc<dyn ITextEditProvider>);
impl_text_pattern_for!(TextEditPatternAdapter);
impl ITextEditPattern for TextEditPatternAdapter {
    fn raises_text_edit_events_through_node(&self) -> bool {
        self.0.raises_text_edit_events_through_peer()
    }
    fn get_active_composition(&self) -> Result<Option<Rc<dyn ITextRangePattern>>, ProviderError> {
        Ok(self.0.get_active_composition()?.map(wrap_text_range))
    }
    fn get_conversion_target(&self) -> Result<Option<Rc<dyn ITextRangePattern>>, ProviderError> {
        Ok(self.0.get_conversion_target()?.map(wrap_text_range))
    }
    fn text_edit_text_changed(
        &self,
        handler: Rc<dyn Fn(&TextEditTextChangedEventArgs)>,
    ) -> Result<Rc<dyn IDisposable>, ProviderError> {
        self.0.text_edit_text_changed(handler)
    }
}

struct TextChildPatternAdapter(Rc<dyn ITextChildProvider>);
impl ITextChildPattern for TextChildPatternAdapter {
    fn node(&self) -> Rc<dyn IAccessibilityNode> {
        accessibility_node_for_peer(&self.0.peer())
    }
    fn text_container(&self) -> Result<Rc<dyn IAccessibilityNode>, ProviderError> {
        Ok(accessibility_node_for_peer(&self.0.text_container()?))
    }
    fn text_range(&self) -> Result<Rc<dyn ITextRangePattern>, ProviderError> {
        Ok(wrap_text_range(self.0.text_range()?))
    }
}

fn owned_popup_focus(peer: &Ref<AutomationPeer>) -> Option<(Ref<Control>, Ref<AutomationPeer>)> {
    let hooks = POPUP_ROOT_HOOKS.get()?;
    (hooks.owned_popup_focus)(peer)
}

struct RootAccessibilityAdapter(Rc<dyn IRootProvider>);
impl IRootAccessibilityNode for RootAccessibilityAdapter {
    fn node(&self) -> Rc<dyn IAccessibilityNode> {
        accessibility_node_for_peer(&self.0.peer())
    }
    fn platform_handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        self.0.platform_impl().and_then(|impl_| impl_.handle())
    }
    fn top_level_key(&self) -> Option<usize> {
        self.0.platform_impl().map(|impl_| Rc::as_ptr(&impl_) as *const () as usize)
    }
    fn get_focus(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        let peer = self.0.peer();
        self.0
            .get_focus()
            .or_else(|| owned_popup_focus(&peer).map(|(_, focus)| focus))
            .map(|p| accessibility_node_for_peer(&p))
    }
    fn get_focus_with_root(&self) -> Option<(Rc<dyn IAccessibilityNode>, Rc<dyn IAccessibilityNode>)> {
        let peer = self.0.peer();
        if let Some(focus) = self.0.get_focus() {
            return Some((accessibility_node_for_peer(&peer), accessibility_node_for_peer(&focus)));
        }
        let (popup_root, focus) = owned_popup_focus(&peer)?;
        let popup_peer = ControlAutomationPeer::create_peer_for_element(&popup_root);
        Some((accessibility_node_for_peer(&popup_peer), accessibility_node_for_peer(&focus)))
    }
    fn get_node_from_point(&self, point: Point) -> Option<Rc<dyn IAccessibilityNode>> {
        self.0.get_peer_from_point(point).map(|p| accessibility_node_for_peer(&p))
    }
    fn on_focus_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.0.focus_changed(handler)
    }
    fn point_to_screen(&self, point: Point) -> Option<PixelPoint> {
        let platform_impl = self.0.platform_impl()?;
        Some(platform_impl.point_to_screen(point))
    }
    fn point_to_client(&self, point: PixelPoint) -> Option<Point> {
        let platform_impl = self.0.platform_impl()?;
        Some(platform_impl.point_to_client(point))
    }
    fn move_window(&self, point: PixelPoint) -> bool {
        let Some(platform_impl) = self.0.platform_impl() else { return false };
        let Some(window) = platform_impl.as_window_impl() else { return false };
        window.move_(point);
        true
    }
    fn on_activation_changed(&self, handler: Rc<dyn Fn(bool)>) -> Rc<dyn IDisposable> {
        let Some(platform_impl) = self.0.platform_impl() else { return Disposable::empty() };
        let Some(window) = platform_impl.as_window_base_impl() else { return Disposable::empty() };
        let subscribed = Rc::new(Cell::new(true));

        let (prev_act, flag_act, handler_act) = (window.activated(), subscribed.clone(), handler.clone());
        window.set_activated(Some(Rc::new(move || {
            if let Some(previous) = &prev_act {
                previous();
            }
            if flag_act.get() {
                handler_act(true);
            }
        })));

        let (prev_deact, flag_deact, handler_deact) = (window.deactivated(), subscribed.clone(), handler);
        window.set_deactivated(Some(Rc::new(move || {
            if let Some(previous) = &prev_deact {
                previous();
            }
            if flag_deact.get() {
                handler_deact(false);
            }
        })));

        Disposable::create(move || subscribed.set(false))
    }
}

struct EmbeddedRootAccessibilityAdapter(Rc<dyn IEmbeddedRootProvider>);
impl IEmbeddedRootAccessibilityNode for EmbeddedRootAccessibilityAdapter {
    fn node(&self) -> Rc<dyn IAccessibilityNode> {
        accessibility_node_for_peer(&self.0.peer())
    }
    fn get_focus(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        self.0.get_focus().map(|p| accessibility_node_for_peer(&p))
    }
    fn get_node_from_point(&self, point: Point) -> Option<Rc<dyn IAccessibilityNode>> {
        self.0.get_peer_from_point(point).map(|p| accessibility_node_for_peer(&p))
    }
    fn on_focus_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.0.focus_changed(handler)
    }
}
