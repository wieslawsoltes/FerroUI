//! The automation peers of the toolkit exposed to native code: the wrapper
//! the accessibility elements of the native side read and drive.

use crate::helpers::*;
use crate::interop::*;
use crate::top_level_impl::MacOSTopLevelHandle;
use ferroui_accessibility_contracts::{
    AccessibilityNodeId, AccessibilityPropertyChangedEventArgs, AutomationElementIdentifiers, AutomationError,
    AutomationProperty, ExpandCollapsePatternIdentifiers, ExpandCollapseState, IAccessibilityNode,
    RangeValuePatternIdentifiers, SelectionItemPatternIdentifiers, SelectionPatternIdentifiers,
    TogglePatternIdentifiers, ValuePatternIdentifiers,
};
#[cfg(feature = "text-editor")]
use ferroui_accessibility_contracts::{IAccessibilityTextSpanOps, ITextPattern, TextStyleSpan, TextUnit};
#[cfg(feature = "text-editor")]
use ferroui_geometry::Point;
#[cfg(feature = "text-editor")]
use ferroui_graphics_contracts::Color;
#[cfg(feature = "text-editor")]
use ferroui_rendering_contracts::media::FontWeight;
use ferroui_microcom::{ComPtr, HResult};
use ferroui_platform_core::IDisposable;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ops::Range;
use std::rc::{Rc, Weak};

/// The automation properties whose changes native code is told about, with
/// the identifier native code knows them by.
fn property_map() -> [(&'static AutomationProperty, FrnAutomationProperty); 10] {
    [
        (
            AutomationElementIdentifiers::automation_id_property(),
            FrnAutomationProperty::AutomationPeer_AutomationId,
        ),
        (
            AutomationElementIdentifiers::bounding_rectangle_property(),
            FrnAutomationProperty::AutomationPeer_BoundingRectangle,
        ),
        (
            AutomationElementIdentifiers::class_name_property(),
            FrnAutomationProperty::AutomationPeer_ClassName,
        ),
        (
            AutomationElementIdentifiers::name_property(),
            FrnAutomationProperty::AutomationPeer_Name,
        ),
        (
            RangeValuePatternIdentifiers::value_property(),
            FrnAutomationProperty::RangeValueProvider_Value,
        ),
        (
            ValuePatternIdentifiers::value_property(),
            FrnAutomationProperty::ValueProvider_Value,
        ),
        (
            TogglePatternIdentifiers::toggle_state_property(),
            FrnAutomationProperty::ToggleProvider_ToggleState,
        ),
        (
            ExpandCollapsePatternIdentifiers::expand_collapse_state_property(),
            FrnAutomationProperty::ExpandCollapseProvider_ExpandCollapseState,
        ),
        (
            SelectionItemPatternIdentifiers::is_selected_property(),
            FrnAutomationProperty::SelectionItemProvider_IsSelected,
        ),
        (
            SelectionPatternIdentifiers::selection_property(),
            FrnAutomationProperty::SelectionProvider_Selection,
        ),
    ]
}

ferroui_platform_core::ferro_thread_local! {
    /// The wrapper of each wrapped accessibility node, by its stable node ID.
    ///
    /// The reference keeps the wrapper for as long as the peer lives (a
    /// conditional weak table); here the table holds the wrapper weakly and
    /// the wrapper lives as long as native code or the toolkit holds it. A
    /// native accessibility element holds the wrapper of its peer for its
    /// whole life, so a peer that has a node always maps to the same
    /// wrapper, and with it to the same node.
    ///
    /// The native notification node holds its ARC element weakly. The element
    /// owns a counted node reference and clears the wrapper's cache when it is
    /// released. Neither the node nor this weak table creates an ownership
    /// cycle; external accessibility references may outlive the control, which
    /// callbacks handle as an unavailable element.
    static WRAPPERS: RefCell<HashMap<AccessibilityNodeId, Weak<FrnAutomationPeer>>> = RefCell::new(HashMap::new());
}

fn node_key(node: &dyn IAccessibilityNode) -> AccessibilityNodeId {
    node.node_id()
}

/// Wraps an [`IAccessibilityNode`] for native code.
pub(crate) struct FrnAutomationPeer {
    inner: Rc<dyn IAccessibilityNode>,
    node: RefCell<Option<ComPtr<IFrnAutomationNode>>>,
    #[cfg(feature = "text-editor")]
    has_text_spans: bool,
    /// The handlers on the events of the node, removed with the wrapper.
    subscriptions: Vec<Rc<dyn IDisposable>>,
}

impl FrnAutomationPeer {
    fn new(inner: Rc<dyn IAccessibilityNode>) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let mut subscriptions = Vec::new();

            subscriptions.push(
                inner.on_children_changed(Rc::new(Self::notify_node(this.clone(), |node| node.children_changed()))),
            );

            let weak = this.clone();
            subscriptions.push(inner.on_property_changed(Rc::new(move |e| {
                if let Some(this) = weak.upgrade() {
                    this.on_peer_property_changed(e);
                }
            })));

            if let Some(root) = inner.as_root() {
                let focus_changed = Self::notify_node(this.clone(), |node| node.focus_changed());
                subscriptions.push(root.on_focus_changed(Rc::new(focus_changed)));
            }

            // The caret moves of a text control reach VoiceOver (#430): the selection changes of
            // an editor's text provider through its span operations (the `text-editor` feature),
            // and of any other text provider through the caret part of the text pattern.
            let selection_changed = || -> Rc<dyn Fn()> {
                Rc::new(Self::notify_node(this.clone(), |node| {
                    node.property_changed(FrnAutomationProperty::TextProvider_Selection)
                }))
            };
            let caret_selection = || inner.on_text_caret_selection_changed(selection_changed());
            #[cfg(feature = "text-editor")]
            let span_text = inner
                .as_text()
                .filter(|text| text.text_span_ops().is_some_and(|ops| ops.supports_spans(text.as_ref())));
            #[cfg(feature = "text-editor")]
            let selection = match span_text.as_ref() {
                Some(text) => text.text_selection_changed(selection_changed()).ok(),
                None => caret_selection(),
            };
            #[cfg(not(feature = "text-editor"))]
            let selection = caret_selection();
            if let Some(selection) = selection {
                subscriptions.push(selection);
            }

            Self {
                inner,
                node: RefCell::new(None),
                #[cfg(feature = "text-editor")]
                has_text_spans: span_text.is_some(),
                subscriptions,
            }
        })
    }

    /// The node native code set on the wrapper, if any.
    pub(crate) fn node(&self) -> Option<ComPtr<IFrnAutomationNode>> {
        self.node.borrow().clone()
    }

    /// A handler that tells the node of the wrapper, if it has one, of a change of the peer: one
    /// closure for every notification the wrapper subscribes to, so they share one body.
    fn notify_node(this: Weak<Self>, notify: fn(&IFrnAutomationNode)) -> impl Fn() + 'static {
        move || {
            if let Some(node) = this.upgrade().and_then(|this| this.node()) {
                notify(&node);
            }
        }
    }

    /// The wrapper of `peer`: the same wrapper for the same node for as long
    /// as the wrapper is alive.
    pub(crate) fn wrap(peer: Option<Rc<dyn IAccessibilityNode>>) -> Option<Rc<FrnAutomationPeer>> {
        let peer = peer?;
        let key = node_key(&*peer);
        if let Some(wrapper) = WRAPPERS.with(|wrappers| wrappers.borrow().get(&key).and_then(Weak::upgrade)) {
            return Some(wrapper);
        }
        // Created outside the borrow: the constructor subscribes to the
        // events of the peer.
        let wrapper = FrnAutomationPeer::new(peer);
        WRAPPERS.with(|wrappers| wrappers.borrow_mut().insert(key, Rc::downgrade(&wrapper)));
        Some(wrapper)
    }

    /// [`wrap`](Self::wrap) as the interface pointer native code receives.
    pub(crate) fn wrap_native(peer: Option<Rc<dyn IAccessibilityNode>>) -> Option<ComPtr<IFrnAutomationPeer>> {
        Self::wrap(peer).map(IFrnAutomationPeer::from_impl)
    }

    fn require_pattern<T>(&self, pattern: Option<T>, name: &str) -> T {
        pattern.unwrap_or_else(|| {
            panic!("The accessibility node {} does not implement {}.", self.inner.class_name(), name)
        })
    }

    /// AppKit can retain an accessibility element after its control has gone.
    /// Such a node is unavailable, not an exception in the dispatcher's loop.
    /// A live owner is retained only for this callback, including reentrant
    /// user code; keeping it in the wrapper would form a control/peer cycle.
    ///
    /// The liveness check, the retained owner and the panic boundary are the same for every
    /// callback, so they run once in [`run_live`](Self::run_live) and each callback carries only
    /// its body.
    #[inline]
    fn guard_live<R>(&self, unavailable: R, body: impl FnOnce() -> R) -> R {
        let mut body = Some(body);
        let mut result = None;
        self.run_live(&mut || result = body.take().map(|body| body()));
        result.unwrap_or(unavailable)
    }

    /// Runs `body` while the owner of the peer is alive, inside the panic boundary of native
    /// callbacks; `body` does not run for a released control.
    #[inline(never)]
    fn run_live(&self, body: &mut dyn FnMut()) {
        let Some(owner) = self.inner.try_retain_live() else {
            return;
        };
        crate::callback_base::guard((), move || {
            let _owner = owner;
            body()
        })
    }

    /// A text the peer reads, as the string native code receives, `None` for a released
    /// control: one body for every text query, each of which names only its reading.
    #[inline(never)]
    fn live_text(&self, read: fn(&dyn IAccessibilityNode) -> Option<String>) -> Option<ComPtr<IFrnString>> {
        self.guard_live(None, || to_frn_string(read(&*self.inner).as_deref()))
    }

    /// A yes-or-no query of the peer, `false` for a released control: one body for every such
    /// query, each of which names only its reading, as for the texts.
    #[inline(never)]
    fn live_bool(&self, read: fn(&Self) -> bool) -> bool {
        self.guard_live(false, || read(self))
    }

    /// A span of the text through the caret part of the text pattern (#430), in every
    /// application.
    #[inline(never)]
    fn caret_span(&self, read: fn(&dyn IAccessibilityNode) -> Option<Range<usize>>) -> FrnTextSpan {
        self.guard_live(None, || read(&*self.inner))
            .and_then(text_span_from_offsets)
            .unwrap_or(UNAVAILABLE_TEXT_SPAN)
    }

    /// The text of a UTF-16 span through the caret part of the text pattern (#430).
    fn caret_string(&self, span: FrnTextSpan) -> Option<ComPtr<IFrnString>> {
        let span = text_offsets(span)?;
        self.guard_live(None, || to_frn_string(Some(&self.inner.text_caret_string(span)?)))
    }

    #[cfg(feature = "text-editor")]
    /// Reads the text provider through its span operations, which only some providers offer.
    fn with_text_ops<T>(
        &self,
        read: impl FnOnce(&dyn ITextPattern, &'static dyn IAccessibilityTextSpanOps) -> Option<T>,
    ) -> Option<T> {
        if !self.has_text_spans {
            return None;
        }
        self.guard_live(None, || {
            let text = self.inner.as_text()?;
            let ops = text.text_span_ops()?;
            read(text.as_ref(), ops)
        })
    }

    #[cfg(feature = "text-editor")]
    fn text_caret_offsets(&self) -> Option<Range<usize>> {
        let provider = self.inner.as_text2()?;
        provider.get_caret_range().ok()?.range?.text_offsets().ok()?
    }

    #[cfg(feature = "text-editor")]
    fn text_span_for_unit(&self, offset: i64, unit: TextUnit) -> FrnTextSpan {
        self.with_text_ops(|text, ops| ops.unit_span(text, usize::try_from(offset).ok()?, unit))
            .and_then(text_span_from_offsets)
            .unwrap_or(UNAVAILABLE_TEXT_SPAN)
    }

    fn on_peer_property_changed(&self, e: &AccessibilityPropertyChangedEventArgs) {
        let property = property_map()
            .into_iter()
            .find(|(key, _)| *key == e.property())
            .map(|(_, value)| value);
        if let Some(property) = property {
            if let Some(node) = self.node() {
                node.property_changed(property);
            }
        }
    }
}

impl Drop for FrnAutomationPeer {
    fn drop(&mut self) {
        for sub in std::mem::take(&mut self.subscriptions) {
            sub.dispose();
        }
        let key = node_key(&*self.inner);
        let _ = WRAPPERS.try_with(|wrappers| {
            if let Ok(mut wrappers) = wrappers.try_borrow_mut() {
                if wrappers.get(&key).is_some_and(|wrapper| wrapper.strong_count() == 0) {
                    wrappers.remove(&key);
                }
            }
        });
        // Normally the native element clears this cache before releasing its
        // wrapper. Also dispose nodes supplied by other platform clients.
        if let Some(node) = self.node.get_mut().take() {
            node.dispose();
        }
    }
}

/// Hands the error of a provider member (an `ElementNotEnabledError`, or the
/// `AutomationError` of a call the state of the element refuses, #567) to the
/// dispatcher, as an exception thrown by a callback is in the reference.
fn raise_on_error(result: Result<(), AutomationError>) {
    if let Err(e) = result {
        match e {
            AutomationError::ElementNotEnabled(e) => crate::callback_base::raise_exception(Box::new(e)),
            other => crate::callback_base::raise_exception(Box::new(other)),
        }
    }
}

/// The peer native code expects from a hit test: the nearest control
/// element at or above `result`.
fn control_element_for_hit_test(result: Option<Rc<dyn IAccessibilityNode>>) -> Option<Rc<dyn IAccessibilityNode>> {
    let mut result = result?;

    // The OSX accessibility APIs expect non-ignored elements when hit-testing.
    while !result.is_control_element() {
        match result.parent() {
            Some(parent) => result = parent,
            None => break,
        }
    }

    Some(result)
}

/// The native window of a window or popup implementation of this backend.
fn window_base_native(handle: &dyn ferroui_platform_core::IPlatformHandle) -> Option<ComPtr<IFrnWindowBase>> {
    handle
        .as_any()
        .downcast_ref::<MacOSTopLevelHandle>()
        .and_then(|h| h.window_base().cloned())
}

impl IFrnAutomationPeerImpl for FrnAutomationPeer {
    fn get_node(&self) -> Option<ComPtr<IFrnAutomationNode>> {
        crate::callback_base::guard(None, || self.node())
    }

    fn set_node(&self, node: Option<&IFrnAutomationNode>) {
        crate::callback_base::guard((), || {
            if node.is_some() && self.node.borrow().is_some() {
                panic!("The FrnAutomationPeer already has a node.");
            }
            // The native element releases counted references rather than
            // deleting a node retained by another client. Clearing on element
            // release allows an externally retained live peer to be acquired
            // again, without replacing a still-active platform node.
            let previous = self.node.replace(node.map(ComPtr::from_ref));
            drop(previous);
        })
    }

    fn get_accelerator_key(&self) -> Option<ComPtr<IFrnString>> {
        self.live_text(IAccessibilityNode::accelerator_key)
    }

    fn get_access_key(&self) -> Option<ComPtr<IFrnString>> {
        self.live_text(IAccessibilityNode::access_key)
    }

    fn get_automation_control_type(&self) -> FrnAutomationControlType {
        self.guard_live(FrnAutomationControlType::default(), || {
            FrnAutomationControlType(self.inner.role() as i32)
        })
    }

    fn get_automation_id(&self) -> Option<ComPtr<IFrnString>> {
        self.live_text(IAccessibilityNode::automation_id)
    }

    fn get_bounding_rectangle(&self) -> FrnRect {
        self.guard_live(FrnRect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 }, || {
            to_frn_rect(self.inner.bounding_rectangle())
        })
    }

    fn get_children(&self) -> Option<ComPtr<IFrnAutomationPeerArray>> {
        self.guard_live(None, || {
            Some(IFrnAutomationPeerArray::from_impl(FrnAutomationPeerArray::new(&self.inner.children())))
        })
    }

    fn get_class_name(&self) -> Option<ComPtr<IFrnString>> {
        self.live_text(|node| Some(node.class_name()))
    }

    fn get_labeled_by(&self) -> Option<ComPtr<IFrnAutomationPeer>> {
        self.guard_live(None, || Self::wrap_native(self.inner.labeled_by()))
    }

    fn get_name(&self) -> Option<ComPtr<IFrnString>> {
        self.live_text(|node| Some(node.name().unwrap_or_default()))
    }

    fn get_parent(&self) -> Option<ComPtr<IFrnAutomationPeer>> {
        self.guard_live(None, || Self::wrap_native(self.inner.parent()))
    }

    fn get_templated_parent(&self) -> Option<ComPtr<IFrnAutomationPeer>> {
        self.guard_live(None, || Self::wrap_native(self.inner.templated_parent()))
    }

    fn get_visual_root(&self) -> Option<ComPtr<IFrnAutomationPeer>> {
        self.guard_live(None, || Self::wrap_native(self.inner.automation_root()))
    }

    fn has_keyboard_focus(&self) -> bool {
        self.live_bool(|this| this.inner.has_keyboard_focus())
    }

    fn is_content_element(&self) -> bool {
        self.live_bool(|this| this.inner.is_content_element())
    }

    fn is_control_element(&self) -> bool {
        self.live_bool(|this| this.inner.is_control_element())
    }

    fn is_enabled(&self) -> bool {
        self.live_bool(|this| this.inner.is_enabled())
    }

    fn is_keyboard_focusable(&self) -> bool {
        self.live_bool(|this| this.inner.is_keyboard_focusable())
    }

    fn set_focus(&self) {
        self.guard_live((), || self.inner.set_focus())
    }

    fn show_context_menu(&self) -> bool {
        self.live_bool(|this| this.inner.show_context_menu())
    }

    fn bring_into_view(&self) {
        self.guard_live((), || self.inner.bring_into_view())
    }

    fn get_root_peer(&self) -> Option<ComPtr<IFrnAutomationPeer>> {
        self.guard_live(None, || {
            let mut node = self.inner.clone();
            let mut parent = node.parent();

            while node.as_root().is_none() {
                let Some(p) = parent else { break };
                node = p;
                parent = node.parent();
            }

            Self::wrap_native(Some(node))
        })
    }

    fn is_interop_peer(&self) -> bool {
        self.live_bool(|this| this.inner.is_interop())
    }

    fn interop_peer_get_native_control_handle(&self) -> *mut c_void {
        self.guard_live(std::ptr::null_mut(), || {
            let handle = self
                .inner
                .interop_native_handle()
                .unwrap_or_else(|| panic!("The accessibility node {} is not an interop peer.", self.inner.class_name()));
            handle as *mut c_void
        })
    }

    fn is_root_provider(&self) -> bool {
        self.live_bool(|this| this.inner.as_root().is_some())
    }

    fn root_provider_get_window(&self) -> Option<ComPtr<IFrnWindowBase>> {
        self.guard_live(None, || {
            let root = self.require_pattern(self.inner.as_root(), "IRootAccessibilityNode");
            let handle = root.platform_handle()?;
            window_base_native(&*handle)
        })
    }

    fn root_provider_get_focus(&self) -> Option<ComPtr<IFrnAutomationPeer>> {
        self.guard_live(None, || {
            let root = self.require_pattern(self.inner.as_root(), "IRootAccessibilityNode");
            Self::wrap_native(root.get_focus())
        })
    }

    fn root_provider_get_peer_from_point(&self, point: FrnPoint) -> Option<ComPtr<IFrnAutomationPeer>> {
        self.guard_live(None, || {
            let root = self.require_pattern(self.inner.as_root(), "IRootAccessibilityNode");
            let result = root.get_node_from_point(to_ferro_point(point));
            Self::wrap_native(control_element_for_hit_test(result))
        })
    }

    fn is_embedded_root_provider(&self) -> bool {
        self.live_bool(|this| this.inner.as_embedded_root().is_some())
    }

    fn embedded_root_provider_get_focus(&self) -> Option<ComPtr<IFrnAutomationPeer>> {
        self.guard_live(None, || {
            let root = self.require_pattern(self.inner.as_embedded_root(), "IEmbeddedRootAccessibilityNode");
            Self::wrap_native(root.get_focus())
        })
    }

    fn embedded_root_provider_get_peer_from_point(&self, point: FrnPoint) -> Option<ComPtr<IFrnAutomationPeer>> {
        self.guard_live(None, || {
            let root = self.require_pattern(self.inner.as_embedded_root(), "IEmbeddedRootAccessibilityNode");
            let result = root.get_node_from_point(to_ferro_point(point));
            Self::wrap_native(control_element_for_hit_test(result))
        })
    }

    fn is_expand_collapse_provider(&self) -> bool {
        // A leaf has nothing to expand, and macOS must not report it as expandable.
        self.live_bool(|this| {
            this.inner
                .as_expand_collapse()
                .is_some_and(|provider| provider.expand_collapse_state() != ExpandCollapseState::LeafNode)
        })
    }

    fn expand_collapse_provider_get_is_expanded(&self) -> bool {
        self.live_bool(|this| {
            let provider = this.require_pattern(this.inner.as_expand_collapse(), "IExpandCollapsePattern");
            matches!(
                provider.expand_collapse_state(),
                ExpandCollapseState::Expanded | ExpandCollapseState::PartiallyExpanded
            )
        })
    }

    fn expand_collapse_provider_get_shows_menu(&self) -> bool {
        self.live_bool(|this| {
            this.require_pattern(this.inner.as_expand_collapse(), "IExpandCollapsePattern")
                .shows_menu()
        })
    }

    fn expand_collapse_provider_expand(&self) {
        self.guard_live((), || {
            raise_on_error(
                self.require_pattern(self.inner.as_expand_collapse(), "IExpandCollapsePattern")
                    .expand(),
            )
        })
    }

    fn expand_collapse_provider_collapse(&self) {
        self.guard_live((), || {
            raise_on_error(
                self.require_pattern(self.inner.as_expand_collapse(), "IExpandCollapsePattern")
                    .collapse(),
            )
        })
    }

    fn is_invoke_provider(&self) -> bool {
        self.live_bool(|this| this.inner.as_invoke().is_some())
    }

    fn invoke_provider_invoke(&self) {
        self.guard_live((), || {
            raise_on_error(self.require_pattern(self.inner.as_invoke(), "IInvokePattern").invoke())
        })
    }

    fn is_range_value_provider(&self) -> bool {
        self.live_bool(|this| this.inner.as_range_value().is_some())
    }

    fn range_value_provider_get_value(&self) -> f64 {
        self.guard_live(0.0, || {
            self.require_pattern(self.inner.as_range_value(), "IRangeValuePattern")
                .value()
        })
    }

    fn range_value_provider_get_minimum(&self) -> f64 {
        self.guard_live(0.0, || {
            self.require_pattern(self.inner.as_range_value(), "IRangeValuePattern")
                .minimum()
        })
    }

    fn range_value_provider_get_maximum(&self) -> f64 {
        self.guard_live(0.0, || {
            self.require_pattern(self.inner.as_range_value(), "IRangeValuePattern")
                .maximum()
        })
    }

    fn range_value_provider_get_small_change(&self) -> f64 {
        self.guard_live(0.0, || {
            self.require_pattern(self.inner.as_range_value(), "IRangeValuePattern")
                .small_change()
        })
    }

    fn range_value_provider_get_large_change(&self) -> f64 {
        self.guard_live(0.0, || {
            self.require_pattern(self.inner.as_range_value(), "IRangeValuePattern")
                .large_change()
        })
    }

    fn range_value_provider_set_value(&self, value: f64) {
        self.guard_live((), || {
            raise_on_error(
                self.require_pattern(self.inner.as_range_value(), "IRangeValuePattern")
                    .set_value(value),
            )
        })
    }

    fn range_value_provider_is_read_only(&self) -> bool {
        self.live_bool(|this| {
            this.require_pattern(this.inner.as_range_value(), "IRangeValuePattern")
                .is_read_only()
        })
    }

    fn is_selection_item_provider(&self) -> bool {
        self.live_bool(|this| this.inner.as_selection_item().is_some())
    }

    fn selection_item_provider_is_selected(&self) -> bool {
        self.live_bool(|this| {
            this.require_pattern(this.inner.as_selection_item(), "ISelectionItemPattern")
                .is_selected()
        })
    }

    fn selection_item_provider_select(&self) {
        self.guard_live((), || {
            raise_on_error(
                self.require_pattern(self.inner.as_selection_item(), "ISelectionItemPattern")
                    .select(),
            )
        })
    }

    fn selection_item_provider_add_to_selection(&self) {
        self.guard_live((), || {
            raise_on_error(
                self.require_pattern(self.inner.as_selection_item(), "ISelectionItemPattern")
                    .add_to_selection(),
            )
        })
    }

    fn selection_item_provider_remove_from_selection(&self) {
        self.guard_live((), || {
            raise_on_error(
                self.require_pattern(self.inner.as_selection_item(), "ISelectionItemPattern")
                    .remove_from_selection(),
            )
        })
    }

    fn scroll_provider_get_horizontal_scroll_bar(&self) -> Option<ComPtr<IFrnAutomationPeer>> {
        self.guard_live(None, || {
            let scroll = self.inner.as_scroll()?;
            Self::wrap_native(scroll.horizontal_scroll_bar())
        })
    }

    fn scroll_provider_get_vertical_scroll_bar(&self) -> Option<ComPtr<IFrnAutomationPeer>> {
        self.guard_live(None, || {
            let scroll = self.inner.as_scroll()?;
            Self::wrap_native(scroll.vertical_scroll_bar())
        })
    }

    fn is_toggle_provider(&self) -> bool {
        self.live_bool(|this| this.inner.as_toggle().is_some())
    }

    fn toggle_provider_get_toggle_state(&self) -> i32 {
        self.guard_live(0, || {
            self.require_pattern(self.inner.as_toggle(), "ITogglePattern")
                .toggle_state() as i32
        })
    }

    fn toggle_provider_toggle(&self) {
        self.guard_live((), || {
            raise_on_error(self.require_pattern(self.inner.as_toggle(), "ITogglePattern").toggle())
        })
    }

    fn is_value_provider(&self) -> bool {
        self.live_bool(|this| this.inner.as_value().is_some())
    }

    fn value_provider_get_value(&self) -> Option<ComPtr<IFrnString>> {
        self.guard_live(None, || {
            to_frn_string(
                self.require_pattern(self.inner.as_value(), "IValuePattern")
                    .value()
                    .as_deref(),
            )
        })
    }

    fn value_provider_set_value(&self, value: *const c_void, length: u64) {
        self.guard_live((), || {
            let value = if value.is_null() {
                if length != 0 {
                    return;
                }
                None
            } else {
                let Ok(length) = isize::try_from(length) else { return };
                // SAFETY: AppKit supplies a UTF-8 buffer with this byte count
                // and holds its storage for the duration of this call.
                let bytes = unsafe { std::slice::from_raw_parts(value.cast::<u8>(), length as usize) };
                let Ok(value) = std::str::from_utf8(bytes) else { return };
                Some(value)
            };
            if let Err(e) = self.require_pattern(self.inner.as_value(), "IValuePattern").set_value(value) {
                // The value provider reports any error its setter throws in the reference.
                crate::callback_base::raise_exception(Box::new(e));
            }
        })
    }

    fn value_provider_is_read_only(&self) -> bool {
        self.live_bool(|this| {
            this.require_pattern(this.inner.as_value(), "IValuePattern")
                .is_read_only()
        })
    }

    // NSAccessibility has one help text: the help text, then the full description
    // (AutomationProperties.FullDescription), each when the element has it. Composed here rather
    // than by a query of its own, which every application would carry.
    fn get_help_text(&self) -> Option<ComPtr<IFrnString>> {
        self.live_text(|node| {
            let mut help = node.help_text().unwrap_or_default();
            if let Some(description) = node.full_description() {
                if !help.is_empty() {
                    help.push('\n');
                }
                help.push_str(&description);
            }
            Some(help)
        })
    }

    fn get_placeholder_text(&self) -> Option<ComPtr<IFrnString>> {
        self.live_text(|node| Some(node.placeholder_text().unwrap_or_default()))
    }

    fn get_landmark_type(&self) -> FrnLandmarkType {
        self.guard_live(FrnLandmarkType::LandmarkNone, || {
            self.inner.landmark_type().map_or(FrnLandmarkType::LandmarkNone, |t| FrnLandmarkType(t as i32))
        })
    }

    fn get_heading_level(&self) -> i32 {
        self.guard_live(0, || self.inner.heading_level())
    }

    fn get_live_setting(&self) -> FrnLiveSetting {
        self.guard_live(FrnLiveSetting::default(), || FrnLiveSetting(self.inner.live_setting() as i32))
    }

    fn get_localized_landmark_type(&self) -> Option<ComPtr<IFrnString>> {
        self.live_text(IAccessibilityNode::localized_landmark_type)
    }

    fn text_provider_has_ranges(&self) -> bool {
        TextRanges::text_provider_has_ranges(self)
    }

    fn text_provider_is_multiline(&self) -> bool {
        TextRanges::text_provider_is_multiline(self)
    }

    fn text_provider_can_select(&self) -> bool {
        TextRanges::text_provider_can_select(self)
    }

    fn text_provider_get_document_span(&self) -> FrnTextSpan {
        TextRanges::text_provider_get_document_span(self)
    }

    fn text_provider_get_selection(&self) -> Option<ComPtr<IFrnTextSpanArray>> {
        TextRanges::text_provider_get_selection(self)
    }

    fn text_provider_get_selection_span(&self) -> FrnTextSpan {
        TextRanges::text_provider_get_selection_span(self)
    }

    fn text_provider_get_visible_span(&self) -> FrnTextSpan {
        TextRanges::text_provider_get_visible_span(self)
    }

    fn text_provider_get_string(&self, span: FrnTextSpan) -> Option<ComPtr<IFrnString>> {
        TextRanges::text_provider_get_string(self, span)
    }

    fn text_provider_get_bounds(&self, span: FrnTextSpan) -> FrnRect {
        TextRanges::text_provider_get_bounds(self, span)
    }

    fn text_provider_get_character_span(&self, offset: i64) -> FrnTextSpan {
        TextRanges::text_provider_get_character_span(self, offset)
    }

    fn text_provider_get_span_from_point(&self, point: FrnPoint) -> FrnTextSpan {
        TextRanges::text_provider_get_span_from_point(self, point)
    }

    fn text_provider_select(&self, span: FrnTextSpan) {
        TextRanges::text_provider_select(self, span)
    }

    fn text_provider_has_logical_lines(&self) -> bool {
        TextRanges::text_provider_has_logical_lines(self)
    }

    fn text_provider_get_line_for_index(&self, offset: i64) -> i64 {
        TextRanges::text_provider_get_line_for_index(self, offset)
    }

    fn text_provider_get_range_for_line(&self, index: i64) -> FrnTextSpan {
        TextRanges::text_provider_get_range_for_line(self, index)
    }

    fn text_provider_get_insertion_point_line(&self) -> i64 {
        TextRanges::text_provider_get_insertion_point_line(self)
    }

    fn text_provider_has_styles(&self) -> bool {
        TextRanges::text_provider_has_styles(self)
    }

    fn text_provider_get_style_span(&self, offset: i64) -> FrnTextSpan {
        TextRanges::text_provider_get_style_span(self, offset)
    }

    fn text_provider_get_styled_text(&self, span: FrnTextSpan) -> Option<ComPtr<IFrnStyledText>> {
        TextRanges::text_provider_get_styled_text(self, span)
    }
}

/// The text ranges of a text provider with span operations (an editor's), for native
/// accessibility. The caret part (the document span, the selected span and the text of a span,
/// #430) is in every application: through the span operations for an editor's provider, else
/// through the caret part of the text pattern (`caret_span`, `caret_string`). With the
/// `text-editor` feature off, the rest is compiled out of the Objective-C side and answers with
/// nothing.
trait TextRanges {
    fn text_provider_has_ranges(&self) -> bool;
    fn text_provider_is_multiline(&self) -> bool;
    fn text_provider_can_select(&self) -> bool;
    fn text_provider_get_document_span(&self) -> FrnTextSpan;
    fn text_provider_get_selection(&self) -> Option<ComPtr<IFrnTextSpanArray>>;
    fn text_provider_get_selection_span(&self) -> FrnTextSpan;
    fn text_provider_get_visible_span(&self) -> FrnTextSpan;
    fn text_provider_get_string(&self, span: FrnTextSpan) -> Option<ComPtr<IFrnString>>;
    fn text_provider_get_bounds(&self, span: FrnTextSpan) -> FrnRect;
    fn text_provider_get_character_span(&self, offset: i64) -> FrnTextSpan;
    fn text_provider_get_span_from_point(&self, point: FrnPoint) -> FrnTextSpan;
    fn text_provider_select(&self, span: FrnTextSpan);
    fn text_provider_has_logical_lines(&self) -> bool;
    fn text_provider_get_line_for_index(&self, offset: i64) -> i64;
    fn text_provider_get_range_for_line(&self, index: i64) -> FrnTextSpan;
    fn text_provider_get_insertion_point_line(&self) -> i64;
    fn text_provider_has_styles(&self) -> bool;
    fn text_provider_get_style_span(&self, offset: i64) -> FrnTextSpan;
    fn text_provider_get_styled_text(&self, span: FrnTextSpan) -> Option<ComPtr<IFrnStyledText>>;
}

#[cfg(feature = "text-editor")]
impl TextRanges for FrnAutomationPeer {
    fn text_provider_has_ranges(&self) -> bool {
        self.live_bool(|this| this.has_text_spans)
    }

    fn text_provider_is_multiline(&self) -> bool {
        self.with_text_ops(|text, _| Some(text.is_multiline())).unwrap_or(false)
    }

    fn text_provider_can_select(&self) -> bool {
        self.with_text_ops(|text, ops| Some(ops.can_select(text))).unwrap_or(false)
    }

    fn text_provider_get_document_span(&self) -> FrnTextSpan {
        if !self.has_text_spans {
            return self.caret_span(IAccessibilityNode::text_caret_document_span);
        }
        self.with_text_ops(|text, ops| ops.document_span(text))
            .and_then(text_span_from_offsets)
            .unwrap_or(UNAVAILABLE_TEXT_SPAN)
    }

    fn text_provider_get_selection(&self) -> Option<ComPtr<IFrnTextSpanArray>> {
        self.with_text_ops(|text, ops| {
            let selection = ops.selection(text, self.text_caret_offsets())?;
            let spans = selection.spans.into_iter().filter_map(text_span_from_offsets).collect();
            let primary = selection.primary.and_then(text_span_from_offsets);
            Some(IFrnTextSpanArray::from_impl(TextSpanArray { spans, primary }))
        })
    }

    fn text_provider_get_selection_span(&self) -> FrnTextSpan {
        if !self.has_text_spans {
            return self.caret_span(IAccessibilityNode::text_caret_selection_span);
        }
        self.with_text_ops(|text, ops| ops.selection(text, self.text_caret_offsets())?.primary)
            .and_then(text_span_from_offsets)
            .unwrap_or(UNAVAILABLE_TEXT_SPAN)
    }

    fn text_provider_get_visible_span(&self) -> FrnTextSpan {
        self.with_text_ops(|text, ops| ops.visible_span(text))
            .and_then(text_span_from_offsets)
            .unwrap_or(UNAVAILABLE_TEXT_SPAN)
    }

    fn text_provider_get_string(&self, span: FrnTextSpan) -> Option<ComPtr<IFrnString>> {
        if !self.has_text_spans {
            return self.caret_string(span);
        }
        self.with_text_ops(|text, ops| to_frn_string(Some(&ops.string(text, text_offsets(span)?)?)))
    }

    fn text_provider_get_bounds(&self, span: FrnTextSpan) -> FrnRect {
        let bounds = self.with_text_ops(|text, ops| ops.bounds(text, text_offsets(span)?));
        to_frn_rect(bounds.unwrap_or_default())
    }

    fn text_provider_get_character_span(&self, offset: i64) -> FrnTextSpan {
        self.text_span_for_unit(offset, TextUnit::Character)
    }

    fn text_provider_get_span_from_point(&self, point: FrnPoint) -> FrnTextSpan {
        self.with_text_ops(|text, ops| ops.span_from_point(text, Point::new(point.x, point.y)))
            .and_then(text_span_from_offsets)
            .unwrap_or(UNAVAILABLE_TEXT_SPAN)
    }

    fn text_provider_select(&self, span: FrnTextSpan) {
        let _ = self.with_text_ops(|text, ops| {
            ops.select(text, text_offsets(span)?);
            Some(())
        });
    }

    fn text_provider_has_logical_lines(&self) -> bool {
        self.with_text_ops(|text, ops| Some(ops.has_logical_lines(text))).unwrap_or(false)
    }

    fn text_provider_get_line_for_index(&self, offset: i64) -> i64 {
        self.with_text_ops(|text, ops| {
            i64::try_from(ops.line_for_index(text, usize::try_from(offset).ok()?)?).ok()
        })
        .unwrap_or(-1)
    }

    fn text_provider_get_range_for_line(&self, index: i64) -> FrnTextSpan {
        self.with_text_ops(|text, ops| ops.range_for_line(text, usize::try_from(index).ok()?))
            .and_then(text_span_from_offsets)
            .unwrap_or(UNAVAILABLE_TEXT_SPAN)
    }

    fn text_provider_get_insertion_point_line(&self) -> i64 {
        self.with_text_ops(|text, ops| {
            i64::try_from(ops.line_for_index(text, self.text_caret_offsets()?.start)?).ok()
        })
        .unwrap_or(-1)
    }

    fn text_provider_has_styles(&self) -> bool {
        self.with_text_ops(|text, ops| Some(ops.has_styles(text))).unwrap_or(false)
    }

    fn text_provider_get_style_span(&self, offset: i64) -> FrnTextSpan {
        self.text_span_for_unit(offset, TextUnit::Format)
    }

    fn text_provider_get_styled_text(&self, span: FrnTextSpan) -> Option<ComPtr<IFrnStyledText>> {
        self.with_text_ops(|text, ops| {
            let (string, runs) = ops.styled_text(text, text_offsets(span)?)?;
            let runs = runs.into_iter().map(StyledTextRun::new).collect::<Option<Vec<_>>>()?;
            Some(IFrnStyledText::from_impl(StyledText { text: string, runs }))
        })
    }
}

#[cfg(not(feature = "text-editor"))]
impl TextRanges for FrnAutomationPeer {
    fn text_provider_has_ranges(&self) -> bool {
        false
    }
    fn text_provider_is_multiline(&self) -> bool {
        false
    }
    fn text_provider_can_select(&self) -> bool {
        false
    }
    fn text_provider_get_document_span(&self) -> FrnTextSpan {
        self.caret_span(IAccessibilityNode::text_caret_document_span)
    }
    fn text_provider_get_selection(&self) -> Option<ComPtr<IFrnTextSpanArray>> {
        None
    }
    fn text_provider_get_selection_span(&self) -> FrnTextSpan {
        self.caret_span(IAccessibilityNode::text_caret_selection_span)
    }
    fn text_provider_get_visible_span(&self) -> FrnTextSpan {
        UNAVAILABLE_TEXT_SPAN
    }
    fn text_provider_get_string(&self, span: FrnTextSpan) -> Option<ComPtr<IFrnString>> {
        self.caret_string(span)
    }
    fn text_provider_get_bounds(&self, span: FrnTextSpan) -> FrnRect {
        let _ = (span,);
        to_frn_rect(Default::default())
    }
    fn text_provider_get_character_span(&self, offset: i64) -> FrnTextSpan {
        let _ = (offset,);
        UNAVAILABLE_TEXT_SPAN
    }
    fn text_provider_get_span_from_point(&self, point: FrnPoint) -> FrnTextSpan {
        let _ = (point,);
        UNAVAILABLE_TEXT_SPAN
    }
    fn text_provider_select(&self, span: FrnTextSpan) {
        let _ = (span,);
        ()
    }
    fn text_provider_has_logical_lines(&self) -> bool {
        false
    }
    fn text_provider_get_line_for_index(&self, offset: i64) -> i64 {
        let _ = (offset,);
        -1
    }
    fn text_provider_get_range_for_line(&self, index: i64) -> FrnTextSpan {
        let _ = (index,);
        UNAVAILABLE_TEXT_SPAN
    }
    fn text_provider_get_insertion_point_line(&self) -> i64 {
        -1
    }
    fn text_provider_has_styles(&self) -> bool {
        false
    }
    fn text_provider_get_style_span(&self, offset: i64) -> FrnTextSpan {
        let _ = (offset,);
        UNAVAILABLE_TEXT_SPAN
    }
    fn text_provider_get_styled_text(&self, span: FrnTextSpan) -> Option<ComPtr<IFrnStyledText>> {
        let _ = (span,);
        None
    }
}

const UNAVAILABLE_TEXT_SPAN: FrnTextSpan = FrnTextSpan { start: -1, end: -1 };

fn text_offsets(span: FrnTextSpan) -> Option<Range<usize>> {
    let start = usize::try_from(span.start).ok()?;
    let end = usize::try_from(span.end).ok()?;
    (start <= end).then_some(start..end)
}

fn text_span_from_offsets(offsets: Range<usize>) -> Option<FrnTextSpan> {
    Some(FrnTextSpan {
        start: i64::try_from(offsets.start).ok()?,
        end: i64::try_from(offsets.end).ok()?,
    })
}

#[cfg(feature = "text-editor")]
struct TextSpanArray {
    spans: Vec<FrnTextSpan>,
    primary: Option<FrnTextSpan>,
}

#[cfg(feature = "text-editor")]
impl IFrnTextSpanArrayImpl for TextSpanArray {
    fn get_count(&self) -> u32 {
        self.spans.len().min(u32::MAX as usize) as u32
    }

    fn get(&self, index: u32) -> FrnTextSpan {
        self.spans.get(index as usize).copied().unwrap_or(UNAVAILABLE_TEXT_SPAN)
    }

    fn get_primary(&self) -> FrnTextSpan {
        self.primary.unwrap_or(UNAVAILABLE_TEXT_SPAN)
    }
}

#[cfg(feature = "text-editor")]
const fn frn_text_color(color: Color) -> FrnColor {
    FrnColor { alpha: color.a, red: color.r, green: color.g, blue: color.b }
}

#[cfg(feature = "text-editor")]
const UNAVAILABLE_TEXT_STYLE: FrnTextStyle = FrnTextStyle {
    span: UNAVAILABLE_TEXT_SPAN,
    font_size: 0.0,
    font_weight: FontWeight::Normal.0,
    script: 0,
    italic: false,
    underline: false,
    strikethrough: false,
    has_foreground: false,
    has_background: false,
    foreground: frn_text_color(Color::from_argb(0, 0, 0, 0)),
    background: frn_text_color(Color::from_argb(0, 0, 0, 0)),
};

#[cfg(feature = "text-editor")]
struct StyledTextRun {
    style: FrnTextStyle,
    font_name: Option<String>,
}

#[cfg(feature = "text-editor")]
impl StyledTextRun {
    fn new(run: TextStyleSpan) -> Option<Self> {
        let style = FrnTextStyle {
            span: text_span_from_offsets(run.span)?,
            font_size: run.font_size,
            font_weight: run.font_weight,
            script: run.script,
            italic: run.italic,
            underline: run.underline,
            strikethrough: run.strikethrough,
            has_foreground: run.foreground.is_some(),
            has_background: run.background.is_some(),
            foreground: run.foreground.map_or(UNAVAILABLE_TEXT_STYLE.foreground, frn_text_color),
            background: run.background.map_or(UNAVAILABLE_TEXT_STYLE.background, frn_text_color),
        };
        Some(Self { style, font_name: run.font_name })
    }
}

#[cfg(feature = "text-editor")]
struct StyledText {
    text: String,
    runs: Vec<StyledTextRun>,
}

#[cfg(feature = "text-editor")]
impl IFrnStyledTextImpl for StyledText {
    fn get_text(&self) -> Option<ComPtr<IFrnString>> {
        to_frn_string(Some(&self.text))
    }

    fn get_run_count(&self) -> u32 {
        self.runs.len().min(u32::MAX as usize) as u32
    }

    fn get_style(&self, index: u32) -> FrnTextStyle {
        self.runs.get(index as usize).map_or(UNAVAILABLE_TEXT_STYLE, |run| run.style)
    }

    fn get_font_name(&self, index: u32) -> Option<ComPtr<IFrnString>> {
        to_frn_string(self.runs.get(index as usize)?.font_name.as_deref())
    }
}

/// A list of automation peers exposed to native code.
pub(crate) struct FrnAutomationPeerArray {
    items: Vec<Rc<FrnAutomationPeer>>,
}

impl FrnAutomationPeerArray {
    pub(crate) fn new(items: &[Rc<dyn IAccessibilityNode>]) -> Self {
        Self {
            items: items
                .iter()
                .filter_map(|x| FrnAutomationPeer::wrap(Some(x.clone())))
                .collect(),
        }
    }
}

impl IFrnAutomationPeerArrayImpl for FrnAutomationPeerArray {
    fn get_count(&self) -> u32 {
        self.items.len() as u32
    }

    fn get(&self, index: u32) -> Result<Option<ComPtr<IFrnAutomationPeer>>, HResult> {
        match self.items.get(index as usize) {
            Some(item) => Ok(Some(IFrnAutomationPeer::from_impl(item.clone()))),
            None => Err(HResult::INVALIDARG),
        }
    }
}

// Not from upstream: the reference has no tests of its native automation
// wrapper. These drive the wrapper through its interface pointers, as native
// code does, with a recording node in place of an accessibility element.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::frn_string::frn_string_to_string;
    use ferroui_base::threading::Dispatcher;
    use ferroui_base::Ref;
    use ferroui_controls::automation::accessibility_node_for_peer;
    use ferroui_controls::automation::peers::{AutomationPeer, ControlAutomationPeer};
    use ferroui_controls::automation::{AutomationProperties, ElementNotEnabledError};
    use ferroui_controls::{Border, Button, CheckBox, Control, Expander, Panel, TextBlock};
    use std::cell::Cell;

    #[test]
    fn released_control_peers_are_unavailable_without_running_callbacks() {
        let button = Button::new();
        let weak = button.downgrade();
        let peer = FrnAutomationPeer::wrap(Some(node_of(&button))).expect("native wrapper");
        assert!(peer.guard_live(false, || true));
        drop(button);
        assert!(weak.upgrade().is_none(), "the native wrapper must not retain a removed control");
        let called = std::cell::Cell::new(false);
        assert!(!peer.guard_live(false, || { called.set(true); true }));
        assert!(!called.get());
        assert!(peer.get_name().is_none());
        assert!(peer.get_children().is_none());
        assert!(peer.get_parent().is_none());
        assert!(!peer.is_control_element());
        assert!(!peer.is_enabled());
        assert!(!peer.is_invoke_provider());
        peer.set_focus();
        peer.bring_into_view();
    }

    #[test]
    fn a_masked_text_box_is_no_value_provider_for_the_native_layer() {
        let text_box = ferroui_controls::TextBox::new();
        text_box.set_text(Some("synthetic fixture"));
        let peer = FrnAutomationPeer::wrap(Some(node_of(&text_box))).expect("native wrapper");
        assert!(peer.is_value_provider());

        text_box.set_password_char('*');
        assert!(!peer.is_value_provider());
        assert!(peer.value_provider_get_value().is_none());
    }

    struct TestScope {
        _dispatcher: ferroui_base::threading::UnitTestDispatcherScope,
    }

    fn test_scope() -> TestScope {
        Control::reset_loaded_queue_for_unit_tests();
        TestScope {
            _dispatcher: Dispatcher::unit_test_scope(),
        }
    }

    impl Drop for TestScope {
        fn drop(&mut self) {
            Control::reset_loaded_queue_for_unit_tests();
        }
    }

    #[derive(Default)]
    struct NodeEvents {
        disposed: Cell<u32>,
        children_changed: Cell<u32>,
        focus_changed: Cell<u32>,
        properties: RefCell<Vec<FrnAutomationProperty>>,
    }

    struct RecordingNode(Rc<NodeEvents>);

    impl IFrnAutomationNodeImpl for RecordingNode {
        fn dispose(&self) {
            self.0.disposed.set(self.0.disposed.get() + 1);
        }

        fn children_changed(&self) {
            self.0.children_changed.set(self.0.children_changed.get() + 1);
        }

        fn property_changed(&self, property: FrnAutomationProperty) {
            self.0.properties.borrow_mut().push(property);
        }

        fn focus_changed(&self) {
            self.0.focus_changed.set(self.0.focus_changed.get() + 1);
        }
    }

    fn peer_of(control: &Control) -> Ref<AutomationPeer> {
        ControlAutomationPeer::create_peer_for_element(control)
    }

    fn node_of(control: &Control) -> Rc<dyn IAccessibilityNode> {
        accessibility_node_for_peer(&peer_of(control))
    }

    fn native(control: &Control) -> ComPtr<IFrnAutomationPeer> {
        FrnAutomationPeer::wrap_native(Some(node_of(control))).expect("a wrapper")
    }

    fn text(s: Option<ComPtr<IFrnString>>) -> Option<String> {
        s.and_then(|s| frn_string_to_string(&s))
    }

    /// A single native callback inside the real dispatcher's managed frame.
    /// No window server or Ribbon library is involved in this regression.
    struct QueryThreading(Box<dyn Fn()>);

    impl IFrnPlatformThreadingInterfaceImpl for QueryThreading {
        fn get_current_thread_is_loop_thread(&self) -> bool {
            true
        }
        fn set_events(&self, _: Option<&IFrnPlatformThreadingInterfaceEvents>) {}
        fn create_loop_cancellation(&self) -> Option<ComPtr<IFrnLoopCancellation>> {
            None
        }
        fn run_loop(&self, _: Option<&IFrnLoopCancellation>) {
            (self.0)();
        }
        fn signal(&self) {}
        fn update_timer(&self, _: i32) {}
        fn request_background_processing(&self) {}
    }

    #[test]
    fn released_control_is_unavailable_to_native_queries_without_dispatcher_panic() {
        use crate::dispatcher_impl::DispatcherImpl;
        use ferroui_base::threading::{CancellationToken, IControlledDispatcherImpl};
        let _scope = test_scope();
        let control = TextBlock::new();
        control.set_text(Some("temporary tab label"));
        let owner = control.downgrade();
        let bridge = native(&control);
        assert_eq!(text(bridge.get_name()).as_deref(), Some("temporary tab label"));
        drop(control);
        assert!(
            owner.upgrade().is_none(),
            "the native bridge must not keep the control alive"
        );
        let threading = IFrnPlatformThreadingInterface::from_impl(QueryThreading(Box::new(move || {
            assert_eq!(bridge.get_automation_control_type().0, 0);
            assert!(bridge.get_name().is_none());
            assert!(!bridge.is_control_element());
            assert!(!bridge.is_enabled());
            assert!(bridge.get_parent().is_none());
        })));
        let dispatcher = DispatcherImpl::new(threading);
        // Before the correction, each query appears to return an unavailable
        // value but queues the expired-owner panic. The real dispatcher then
        // rethrows it here, just as it ended the native application's run loop.
        dispatcher.run_loop(CancellationToken::none());
    }

    #[test]
    fn live_provider_errors_still_reach_the_dispatcher() {
        use crate::dispatcher_impl::DispatcherImpl;
        use ferroui_base::threading::{CancellationToken, IControlledDispatcherImpl};
        let _scope = test_scope();
        let button = Button::new();
        button.set_is_enabled(false);
        let bridge = native(&button);
        assert!(bridge.is_invoke_provider());
        let threading = IFrnPlatformThreadingInterface::from_impl(QueryThreading(Box::new(move || {
            bridge.invoke_provider_invoke();
        })));
        let dispatcher = DispatcherImpl::new(threading);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            dispatcher.run_loop(CancellationToken::none());
        }));
        assert!(result.unwrap_err().is::<ElementNotEnabledError>());
    }

    struct NativePool(*mut c_void);

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const std::ffi::c_char) -> *mut c_void;
        fn sel_registerName(name: *const std::ffi::c_char) -> *mut c_void;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
    }

    impl NativePool {
        fn new() -> Self {
            // SAFETY: this thread creates and pops its own nested ARC pool.
            Self(unsafe { objc_autoreleasePoolPush() })
        }
    }

    impl Drop for NativePool {
        fn drop(&mut self) {
            // SAFETY: this pool is popped exactly once, on its creating thread.
            unsafe { objc_autoreleasePoolPop(self.0) }
        }
    }

    fn acquire_native_element(peer: &IFrnAutomationPeer) -> *mut c_void {
        // SAFETY: the linked native backend defines this class and selector.
        // `+acquire:` takes `const ComPtr<IFrnAutomationPeer>&`, whose layout
        // is a single `IFrnAutomationPeer*` pointer (`comimpl.h`); the borrowed
        // COM peer lives throughout the synchronous call.
        unsafe {
            let class = objc_getClass(c"FrnAccessibilityElement".as_ptr());
            assert!(!class.is_null());
            let selector = sel_registerName(c"acquire:".as_ptr());
            let raw: *const IFrnAutomationPeer = peer;
            let send: unsafe extern "C" fn(*mut c_void, *mut c_void, *const *const IFrnAutomationPeer) -> *mut c_void =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            send(class, selector, &raw)
        }
    }

    #[test]
    fn native_title_query_is_safe_after_control_release() {
        use crate::dispatcher_impl::DispatcherImpl;
        use ferroui_base::threading::{CancellationToken, IControlledDispatcherImpl};
        let _scope = test_scope();
        let _pool = NativePool::new();
        let control = TextBlock::new();
        let owner = control.downgrade();
        let bridge = native(&control);
        let element = acquire_native_element(&bridge);
        assert!(!element.is_null());
        drop(control);
        assert!(owner.upgrade().is_none());
        let threading = IFrnPlatformThreadingInterface::from_impl(QueryThreading(Box::new(move || {
            // SAFETY: this live, pool-owned element implements both selectors.
            // These signatures match AppKit's pointer and BOOL return values.
            unsafe {
                let send_id: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let send_bool: unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                assert!(send_id(element, sel_registerName(c"accessibilityTitle".as_ptr())).is_null());
                assert!(!send_bool(
                    element,
                    sel_registerName(c"isAccessibilityElement".as_ptr())
                ));
                assert!(!send_bool(
                    element,
                    sel_registerName(c"isAccessibilityEnabled".as_ptr())
                ));
            }
        })));
        let dispatcher = DispatcherImpl::new(threading);
        dispatcher.run_loop(CancellationToken::none());
    }

    #[test]
    fn native_element_releases_its_bridge_after_the_last_native_reference() {
        let _scope = test_scope();
        let control = TextBlock::new();
        let wrapper = FrnAutomationPeer::wrap(Some(node_of(&control))).unwrap();
        let weak = Rc::downgrade(&wrapper);
        let bridge = IFrnAutomationPeer::from_impl(wrapper.clone());
        {
            let _pool = NativePool::new();
            assert!(!acquire_native_element(&bridge).is_null());
            drop(bridge);
            drop(wrapper);
            assert!(
                weak.upgrade().is_some(),
                "the native element retains its bridge while alive"
            );
        }
        assert!(
            weak.upgrade().is_none(),
            "the platform node must not form a permanent ARC/COM/Rust cycle"
        );
    }

    #[test]
    fn released_native_element_clears_its_node_and_can_be_recreated() {
        let _scope = test_scope();
        let control = TextBlock::new();
        let wrapper = FrnAutomationPeer::wrap(Some(node_of(&control))).unwrap();
        let bridge = IFrnAutomationPeer::from_impl(wrapper.clone());
        for _ in 0..2 {
            let pool = NativePool::new();
            assert!(!acquire_native_element(&bridge).is_null());
            let node = bridge.get_node().expect("an active native element has a node");
            drop(pool);
            assert!(
                bridge.get_node().is_none(),
                "the released element must clear the wrapper cache"
            );
            // A retained COM node is safe after its former ARC owner dies.
            node.children_changed();
            node.property_changed(FrnAutomationProperty::AutomationPeer_Name);
            node.focus_changed();
        }
    }

    /// A text attribute of a native element (a selector without arguments), `None` for nil.
    #[cfg(target_os = "macos")]
    fn native_text(element: *mut c_void, selector: &std::ffi::CStr) -> Option<String> {
        // SAFETY: the element is alive in the caller's pool and answers the selector with an
        // `NSString*` or nil, which is retained before it is read.
        unsafe {
            let send: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let text = send(element, sel_registerName(selector.as_ptr()));
            objc2::rc::Retained::<objc2_foundation::NSString>::retain(text.cast())
                .map(|text| text.to_string())
        }
    }

    /// Clearing a live region (a status text with the live setting Polite or Assertive) changes
    /// the name of its peer to an empty string, which native code receives without a buffer. The
    /// element announced it with a nil text, and the dictionary literal of the announcement raised
    /// NSInvalidArgumentException through the callback of the toolkit, which ended the process.
    /// Now the element posts the live region change and announces only a text (patch `0022` of
    /// `native/FerroUI.Native`).
    #[cfg(target_os = "macos")]
    #[test]
    fn clearing_a_live_region_posts_the_change_without_an_announcement() {
        use ferroui_controls::automation::AutomationLiveSetting;
        let _scope = test_scope();
        let _pool = NativePool::new();
        let status = TextBlock::new();
        status.set_text(Some("Saved"));
        AutomationProperties::set_live_setting(&status, AutomationLiveSetting::Polite);
        let bridge = native(&status);
        let element = acquire_native_element(&bridge);
        assert!(!element.is_null());
        assert!(
            bridge.get_node().is_some(),
            "the element is the node of the peer"
        );
        assert_eq!(bridge.get_live_setting(), FrnLiveSetting::LiveSettingPolite);

        // The text change reaches the element as AutomationPeer_Name, whose live setting makes
        // it raise the live region change with the new, empty name.
        status.set_text(Some(""));
        let name = bridge.get_name().expect("a name");
        assert_eq!(name.length(), Ok(0));
        assert!(
            name.pointer().unwrap().is_null(),
            "an empty name has no buffer"
        );
        assert_eq!(
            native_text(element, c"accessibilityValue"),
            Some(String::new())
        );

        AutomationProperties::set_live_setting(&status, AutomationLiveSetting::Assertive);
        status.set_text(Some("Saved again"));
        status.set_text(Some(""));

        // The method itself, as the node calls it.
        // SAFETY: the element is alive in the pool and implements the selector, which takes no
        // arguments and returns nothing.
        unsafe {
            let send: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            send(
                element,
                sel_registerName(c"raiseLiveRegionChanged".as_ptr()),
            );
        }
    }

    /// The native string helpers give `@""` for an existing empty string and nil only for no
    /// string: the title of an unnamed button is empty, and a released control, whose peer reports
    /// no name at all, has none. An empty help text or placeholder stays nil, as for AppKit's own
    /// views.
    #[cfg(target_os = "macos")]
    #[test]
    fn native_strings_are_empty_for_an_empty_string_and_nil_for_none() {
        let _scope = test_scope();
        let _pool = NativePool::new();
        let button = Button::new();
        let owner = button.downgrade();
        let bridge = native(&button);
        let element = acquire_native_element(&bridge);
        assert!(!element.is_null());

        let name = bridge.get_name().expect("a name");
        assert_eq!(name.length(), Ok(0));
        assert!(
            name.pointer().unwrap().is_null(),
            "an empty name has no buffer"
        );
        assert_eq!(
            native_text(element, c"accessibilityTitle"),
            Some(String::new())
        );
        assert_eq!(native_text(element, c"accessibilityHelp"), None);
        assert_eq!(native_text(element, c"accessibilityPlaceholderValue"), None);
        assert!(bridge.get_automation_id().is_none());
        assert_eq!(native_text(element, c"accessibilityIdentifier"), None);

        AutomationProperties::set_name(&button, Some("OK"));
        AutomationProperties::set_help_text(&button, Some("Confirms"));
        assert_eq!(
            native_text(element, c"accessibilityTitle").as_deref(),
            Some("OK")
        );
        assert_eq!(
            native_text(element, c"accessibilityHelp").as_deref(),
            Some("Confirms")
        );

        drop(button);
        assert!(owner.upgrade().is_none());
        assert!(bridge.get_name().is_none());
        assert_eq!(native_text(element, c"accessibilityTitle"), None);
    }

    /// Native code finds the accessibility element of a peer through the
    /// node of its wrapper, so every wrapping of a peer must lead to it.
    #[test]
    fn wrap_returns_the_same_wrapper_for_the_same_peer() {
        let _scope = test_scope();
        let button = Button::new();
        let peer = node_of(&button);

        let first = FrnAutomationPeer::wrap(Some(peer.clone())).unwrap();
        let second = FrnAutomationPeer::wrap(Some(peer.clone())).unwrap();
        assert!(Rc::ptr_eq(&first, &second));

        let other = FrnAutomationPeer::wrap(Some(node_of(&Border::new()))).unwrap();
        assert!(!Rc::ptr_eq(&first, &other));

        assert!(FrnAutomationPeer::wrap(None).is_none());
    }

    #[test]
    fn node_set_through_one_wrapping_is_seen_through_another() {
        let _scope = test_scope();
        let button = Button::new();
        let events = Rc::new(NodeEvents::default());
        let node = IFrnAutomationNode::from_impl(RecordingNode(events.clone()));

        let first = native(&button);
        assert!(first.get_node().is_none());
        first.set_node(Some(&node));

        let second = native(&button);
        let found = second.get_node().expect("the node");
        assert_eq!(found.as_ptr(), node.as_ptr());
    }

    #[test]
    fn a_second_node_is_refused() {
        let _scope = test_scope();
        let button = Button::new();
        let first_node = IFrnAutomationNode::from_impl(RecordingNode(Rc::default()));
        let second_node = IFrnAutomationNode::from_impl(RecordingNode(Rc::default()));
        let peer = native(&button);
        peer.set_node(Some(&first_node));

        // The refusal is handed to the dispatcher implementation (there is
        // none on a test thread); the first node stays.
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        peer.set_node(Some(&second_node));
        std::panic::set_hook(hook);

        assert_eq!(peer.get_node().unwrap().as_ptr(), first_node.as_ptr());
    }

    #[test]
    fn mapped_property_changes_reach_the_node() {
        let _scope = test_scope();
        let button = Button::new();
        let events = Rc::new(NodeEvents::default());
        let peer = native(&button);
        peer.set_node(Some(&IFrnAutomationNode::from_impl(RecordingNode(events.clone()))));

        AutomationProperties::set_automation_id(&button, Some("ok-button"));
        peer_of(&button).raise_property_changed_event(AutomationElementIdentifiers::name_property(), None, None);

        assert_eq!(
            *events.properties.borrow(),
            vec![
                FrnAutomationProperty::AutomationPeer_AutomationId,
                FrnAutomationProperty::AutomationPeer_Name
            ]
        );
    }

    #[test]
    fn unmapped_property_changes_do_not_reach_the_node() {
        let _scope = test_scope();
        let button = Button::new();
        let events = Rc::new(NodeEvents::default());
        let peer = native(&button);
        peer.set_node(Some(&IFrnAutomationNode::from_impl(RecordingNode(events.clone()))));

        peer_of(&button).raise_property_changed_event(AutomationElementIdentifiers::help_text_property(), None, None);

        assert!(events.properties.borrow().is_empty());
    }

    #[test]
    fn caret_moves_of_a_text_box_reach_the_node_and_its_caret_is_read() {
        let _scope = test_scope();
        let text_box = ferroui_controls::TextBox::new();
        text_box.set_text(Some("a😀b plain"));
        let events = Rc::new(NodeEvents::default());
        let peer = native(&text_box);
        peer.set_node(Some(&IFrnAutomationNode::from_impl(RecordingNode(events.clone()))));

        text_box.set_caret_index(4);
        assert!(events.properties.borrow().contains(&FrnAutomationProperty::TextProvider_Selection));
        let document = peer.text_provider_get_document_span();
        assert_eq!((document.start, document.end), (0, 10));
        let caret = peer.text_provider_get_selection_span();
        assert_eq!((caret.start, caret.end), (4, 4));
        text_box.set_selection_start(5);
        text_box.set_selection_end(10);
        let selection = peer.text_provider_get_selection_span();
        assert_eq!((selection.start, selection.end), (5, 10));
        assert_eq!(text(peer.text_provider_get_string(selection)).as_deref(), Some("plain"));
        assert!(peer.text_provider_get_string(FrnTextSpan { start: 1, end: 2 }).is_none());

        // An element without a text provider has no caret.
        let button = native(&Button::new());
        assert_eq!(button.text_provider_get_document_span().start, -1);
        assert_eq!(button.text_provider_get_selection_span().start, -1);
    }

    #[test]
    fn children_changes_reach_the_node() {
        let _scope = test_scope();
        let panel = Panel::new();
        let events = Rc::new(NodeEvents::default());
        let peer = native(&panel);
        peer.set_node(Some(&IFrnAutomationNode::from_impl(RecordingNode(events.clone()))));

        peer_of(&panel).raise_children_changed_event();

        assert_eq!(events.children_changed.get(), 1);
    }

    #[test]
    fn handlers_are_removed_with_the_wrapper() {
        let _scope = test_scope();
        let panel = Panel::new();
        let peer = peer_of(&panel);
        let events = Rc::new(NodeEvents::default());
        let node = IFrnAutomationNode::from_impl(RecordingNode(events.clone()));
        let wrapper = FrnAutomationPeer::wrap_native(Some(accessibility_node_for_peer(&peer))).unwrap();
        wrapper.set_node(Some(&node));

        drop(wrapper);
        // The last reference took the wrapper and released its node, as the
        // finalizer of the reference does.
        assert_eq!(events.disposed.get(), 1);

        peer.raise_children_changed_event();
        assert_eq!(events.children_changed.get(), 0);
        assert!(native(&panel).get_node().is_none());
    }

    #[test]
    fn children_are_wrapped_in_order() {
        let _scope = test_scope();
        let panel = Panel::new();
        let first = Button::new();
        AutomationProperties::set_name(&first, Some("first"));
        let second = Button::new();
        AutomationProperties::set_name(&second, Some("second"));
        panel.children().add(first.clone());
        panel.children().add(second.clone());

        let children = native(&panel).get_children().expect("children");

        assert_eq!(children.get_count(), 2);
        let names: Vec<_> = (0..2)
            .map(|i| text(children.get(i).unwrap().unwrap().get_name()).unwrap_or_default())
            .collect();
        assert_eq!(names, ["first", "second"]);
        assert_eq!(children.get(2).err(), Some(HResult::INVALIDARG));

        let parent = children.get(0).unwrap().unwrap().get_parent().expect("a parent");
        assert_eq!(text(parent.get_class_name()), Some("Panel".to_string()));
    }

    #[test]
    fn element_members_come_from_the_peer() {
        let _scope = test_scope();
        let button = Button::new();
        AutomationProperties::set_automation_id(&button, Some("ok-button"));
        AutomationProperties::set_name(&button, Some("OK"));
        AutomationProperties::set_help_text(&button, Some("Confirms"));
        let peer = native(&button);

        assert_eq!(
            peer.get_automation_control_type(),
            FrnAutomationControlType::AutomationButton
        );
        assert_eq!(text(peer.get_automation_id()), Some("ok-button".to_string()));
        assert_eq!(text(peer.get_name()), Some("OK".to_string()));
        assert_eq!(text(peer.get_help_text()), Some("Confirms".to_string()));
        assert_eq!(text(peer.get_class_name()), Some("Button".to_string()));
        assert!(text(peer.get_accelerator_key()).is_none());
        assert_eq!(peer.get_landmark_type(), FrnLandmarkType::LandmarkNone);
        assert_eq!(peer.get_live_setting(), FrnLiveSetting::LiveSettingOff);
        assert!(peer.is_control_element());
        assert!(peer.is_enabled());
        assert!(!peer.is_interop_peer());
        assert!(peer.get_templated_parent().is_none());
        assert!(peer.get_parent().is_none());

        // Without a root provider above it, the peer is its own root.
        let root = peer.get_root_peer().expect("a root");
        assert_eq!(text(root.get_name()), Some("OK".to_string()));
    }

    #[test]
    fn invoke_provider_clicks_the_button() {
        let _scope = test_scope();
        let button = Button::new();
        let clicks = Rc::new(Cell::new(0));
        let count = clicks.clone();
        button.click(move |_, _| count.set(count.get() + 1));
        let peer = native(&button);

        assert!(peer.is_invoke_provider());
        assert!(!peer.is_toggle_provider());
        assert!(!peer.is_range_value_provider());
        assert!(!peer.is_root_provider());
        peer.invoke_provider_invoke();

        assert_eq!(clicks.get(), 1);
    }

    #[test]
    fn invoking_a_disabled_button_does_nothing() {
        let _scope = test_scope();
        let button = Button::new();
        button.set_is_enabled(false);
        let clicks = Rc::new(Cell::new(0));
        let count = clicks.clone();
        button.click(move |_, _| count.set(count.get() + 1));

        native(&button).invoke_provider_invoke();

        assert_eq!(clicks.get(), 0);
    }

    #[test]
    fn toggle_provider_reports_and_changes_the_state() {
        let _scope = test_scope();
        let check_box = CheckBox::new();
        let events = Rc::new(NodeEvents::default());
        let peer = native(&check_box);
        peer.set_node(Some(&IFrnAutomationNode::from_impl(RecordingNode(events.clone()))));

        assert!(peer.is_toggle_provider());
        assert_eq!(peer.toggle_provider_get_toggle_state(), 0);
        peer.toggle_provider_toggle();

        assert_eq!(check_box.is_checked(), Some(true));
        assert_eq!(peer.toggle_provider_get_toggle_state(), 1);
        assert!(events
            .properties
            .borrow()
            .contains(&FrnAutomationProperty::ToggleProvider_ToggleState));
    }

    #[test]
    fn expand_collapse_provider_drives_the_expander() {
        let _scope = test_scope();
        let expander = Expander::new();
        let peer = native(&expander);

        assert!(peer.is_expand_collapse_provider());
        assert!(!peer.expand_collapse_provider_get_is_expanded());
        peer.expand_collapse_provider_expand();
        assert!(expander.is_expanded());
        assert!(peer.expand_collapse_provider_get_is_expanded());
        peer.expand_collapse_provider_collapse();
        assert!(!expander.is_expanded());
    }

    #[test]
    fn a_missing_provider_answers_with_the_default() {
        let _scope = test_scope();
        let peer = native(&Border::new());

        // The reference throws; the failure is handed to the dispatcher
        // implementation and native code gets the default value.
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let value = peer.range_value_provider_get_value();
        std::panic::set_hook(hook);

        assert_eq!(value, 0.0);
    }

    #[test]
    fn hit_test_result_moves_up_to_a_control_element() {
        let _scope = test_scope();
        let panel = Panel::new();
        let decorator = Border::new();
        let inner = Border::new();
        decorator.set_child(inner.clone());
        panel.children().add(decorator.clone());
        AutomationProperties::set_is_control_element_override(&inner, Some(false));
        AutomationProperties::set_is_control_element_override(&decorator, Some(false));

        let panel_node = node_of(&panel);

        // Neither border is a control element: the walk passes both and stops
        // at the panel.
        let result = control_element_for_hit_test(Some(node_of(&inner)));
        assert!(result.as_deref() == Some(&*panel_node));

        // A control element is the answer itself.
        let result = control_element_for_hit_test(Some(node_of(&panel)));
        assert!(result.as_deref() == Some(&*panel_node));

        // Without a control element above it, the walk ends at the top.
        AutomationProperties::set_is_control_element_override(&panel, Some(false));
        let result = control_element_for_hit_test(Some(node_of(&inner)));
        assert!(result.as_deref() == Some(&*panel_node));

        assert!(control_element_for_hit_test(None).is_none());
    }
}
