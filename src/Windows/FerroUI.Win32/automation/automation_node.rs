//! The provider of an automation peer: what a client of UI Automation
//! holds of an element (the port of `AutomationNode.cs`).
//!
//! # Threads
//!
//! A client calls a provider on a thread of the automation core, and the
//! peers are objects of the UI thread. The reference runs every call on the
//! UI thread (`InvokeSync`) and holds the peer in the provider. Here the two
//! halves are apart, so that the compiler holds the rule:
//!
//! - [`AutomationNode`] is the COM object. It holds nothing of the UI
//!   thread: its number, its kind and the dispatcher of the thread it was
//!   made on. It is `Send` and `Sync`, and may be called and released on
//!   any thread.
//! - the table of the UI thread has, for every number, the peer and the
//!   provider. `invoke_sync` runs a function on the UI thread with the peer
//!   of the node, directly when the call is on that thread already and
//!   through the dispatcher (waiting for the result) otherwise; only values
//!   that are `Send` come back.
//!
//! # Lifetimes
//!
//! The reference keeps its nodes in a table with weak keys: a node lives as
//! long as its peer, and a provider a client holds keeps the peer alive.
//! Here the table holds a peer weakly and the provider strongly; an entry
//! goes when its peer is gone (the table is swept as it grows). A provider
//! a client still holds then answers `UIA_E_ELEMENTNOTAVAILABLE`, where the
//! reference would keep the peer, and with it the control, alive for the
//! client (docs/porting/DEVIATIONS.md).

use super::interop::{
    IExpandCollapseProvider, IInvokeProvider, IInvokeProviderImpl, IRangeValueProvider, IRawElementProviderFragment,
    IRawElementProviderFragmentImpl, IRawElementProviderFragmentRoot, IRawElementProviderFragmentRootImpl,
    IRawElementProviderSimple, IRawElementProviderSimple2, IRawElementProviderSimple2Impl, IRawElementProviderSimpleImpl,
    IScrollItemProvider, IScrollProvider, ISelectionItemProvider, ISelectionProvider, ITextChildProvider,
    ITextEditProvider, ITextProvider2, IToggleProvider, IValueProvider, IWindowProvider, NavigateDirection,
    ProviderOptions, StructureChangeType, UiaControlTypeId, UiaCoreProviderApi, UiaCoreTypesApi, UiaEventId,
    UiaHeadingLevel, UiaLandmarkType, UiaLiveSetting, UiaPatternId, UiaPropertyId, UiaRect,
};
use super::interop_automation_node::InteropAutomationNode;
use super::marshalling::{ComVariant, ComVariantMarshaller, SafeArrayMarshaller, SafeArrayRef, VariantArray, VariantValue};
use super::root_automation_node::RootAutomationNode;
use super::trace::{self, traced, Node};
use ferroui_accessibility_contracts::{
    AccessibilityNodeId, AccessibilityPropertyChangedEventArgs, AccessibilityPropertyValue, AutomationControlType,
    AutomationElementIdentifiers, AutomationError, AutomationLandmarkType, AutomationLiveSetting, AutomationProperty,
    ExpandCollapsePatternIdentifiers, IAccessibilityNode, IExpandCollapsePattern, IInvokePattern,
    IRangeValuePattern, IScrollPattern, ISelectionItemPattern, ISelectionPattern, ITextChildPattern, ITextEditPattern,
    ITextPattern, ITextPattern2, ITogglePattern, IValuePattern, IWeakAccessibilityNode, IWindowPattern,
    RangeValuePatternIdentifiers, ScrollPatternIdentifiers, SelectionItemPatternIdentifiers,
    SelectionPatternIdentifiers, TogglePatternIdentifiers,
};
use ferroui_geometry::Rect;
use ferroui_microcom::{
    make_com_with, ComPtr, HResult, IUnknown, InterfaceEntry, COR_E_INVALIDOPERATION, E_ABORT, E_FAIL, E_INVALIDARG,
};
use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority};
use ferroui_platform_core::utilities::{current_locale, CultureInfo};
use ferroui_platform_core::IDisposable;
use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, OnceLock};

/// Helper trait extracting a UI-agnostic accessibility pattern from an [`IAccessibilityNode`].
pub(crate) trait AccessibilityPattern {
    fn from_node(node: &dyn IAccessibilityNode) -> Option<Rc<Self>>;
}

impl AccessibilityPattern for dyn IExpandCollapsePattern {
    fn from_node(node: &dyn IAccessibilityNode) -> Option<Rc<Self>> { node.as_expand_collapse() }
}
impl AccessibilityPattern for dyn IInvokePattern {
    fn from_node(node: &dyn IAccessibilityNode) -> Option<Rc<Self>> { node.as_invoke() }
}
impl AccessibilityPattern for dyn IRangeValuePattern {
    fn from_node(node: &dyn IAccessibilityNode) -> Option<Rc<Self>> { node.as_range_value() }
}
impl AccessibilityPattern for dyn IScrollPattern {
    fn from_node(node: &dyn IAccessibilityNode) -> Option<Rc<Self>> { node.as_scroll() }
}
impl AccessibilityPattern for dyn ISelectionPattern {
    fn from_node(node: &dyn IAccessibilityNode) -> Option<Rc<Self>> { node.as_selection() }
}
impl AccessibilityPattern for dyn ISelectionItemPattern {
    fn from_node(node: &dyn IAccessibilityNode) -> Option<Rc<Self>> { node.as_selection_item() }
}
impl AccessibilityPattern for dyn ITextPattern {
    fn from_node(node: &dyn IAccessibilityNode) -> Option<Rc<Self>> { node.as_text() }
}
impl AccessibilityPattern for dyn ITextPattern2 {
    fn from_node(node: &dyn IAccessibilityNode) -> Option<Rc<Self>> { node.as_text2() }
}
impl AccessibilityPattern for dyn ITextChildPattern {
    fn from_node(node: &dyn IAccessibilityNode) -> Option<Rc<Self>> { node.as_text_child() }
}
impl AccessibilityPattern for dyn ITextEditPattern {
    fn from_node(node: &dyn IAccessibilityNode) -> Option<Rc<Self>> { node.as_text_edit() }
}
impl AccessibilityPattern for dyn ITogglePattern {
    fn from_node(node: &dyn IAccessibilityNode) -> Option<Rc<Self>> { node.as_toggle() }
}
impl AccessibilityPattern for dyn IValuePattern {
    fn from_node(node: &dyn IAccessibilityNode) -> Option<Rc<Self>> { node.as_value() }
}
impl AccessibilityPattern for dyn IWindowPattern {
    fn from_node(node: &dyn IAccessibilityNode) -> Option<Rc<Self>> { node.as_window() }
}

/// The element of the provider is gone (`UIA_E_ELEMENTNOTAVAILABLE`).
pub(crate) const ELEMENT_NOT_AVAILABLE: HResult = HResult(UiaCoreTypesApi::UIA_E_ELEMENTNOTAVAILABLE as u32);
/// The element is not enabled (`UIA_E_ELEMENTNOTENABLED`).
pub(crate) const ELEMENT_NOT_ENABLED: HResult = HResult(UiaCoreProviderApi::UIA_E_ELEMENTNOTENABLED as u32);
/// The peer has no provider of the pattern (the result code of the
/// `NotSupportedException` of the reference).
pub(crate) const NOT_SUPPORTED: HResult = HResult(0x8013_1515);
/// An argument is out of the range of its valid values (the result code of
/// the `ArgumentOutOfRangeException` of the reference,
/// `COR_E_ARGUMENTOUTOFRANGE`).
pub(crate) const ARGUMENT_OUT_OF_RANGE: HResult = HResult(0x8013_1502);

/// The result code of a provider call that the state of its element refuses
/// (#567): the result code the runtime of the reference returns for the
/// exception the provider throws there. `InvalidOperationException` is
/// `COR_E_INVALIDOPERATION`, the value of `UIA_E_INVALIDOPERATION`.
pub(crate) fn automation_error_code(error: &AutomationError) -> HResult {
    match error {
        AutomationError::ElementNotEnabled(_) => ELEMENT_NOT_ENABLED,
        AutomationError::InvalidOperation(_) => HResult(COR_E_INVALIDOPERATION),
        AutomationError::ArgumentOutOfRange(_) => ARGUMENT_OUT_OF_RANGE,
        AutomationError::NotSupported(_) => NOT_SUPPORTED,
        _ => HResult(E_FAIL),
    }
}

/// What a node is: the classes of the reference that derive from the node
/// are kinds of the one COM class here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NodeKind {
    /// `AutomationNode`.
    Node,
    /// `RootAutomationNode`: the root of the tree of a window.
    Root,
    /// `InteropAutomationNode`: the root of the tree of an embedded native
    /// control, with the handle of its window.
    Interop { handle: isize },
}

/// A COM pointer of a node that travels between threads.
pub(crate) struct SendProvider(pub(crate) ComPtr<IRawElementProviderSimple>);

// SAFETY: the pointer is one of an `AutomationNode`, which is `Send` and
// `Sync` (see the assertion below) behind the atomic reference count of
// the COM runtime of the port: it may be called and released on any thread.
unsafe impl Send for SendProvider {}

impl SendProvider {
    /// The pointer, in place.
    #[allow(dead_code)] // For tests.
    pub(crate) fn get(&self) -> &ComPtr<IRawElementProviderSimple> {
        &self.0
    }

    pub(crate) fn into_inner(self) -> ComPtr<IRawElementProviderSimple> {
        self.0
    }
}

/// Weak handle to a node on the UI thread that does not retain the element.
enum WeakNode {
    Custom(Box<dyn IWeakAccessibilityNode>),
    Rc(Weak<dyn IAccessibilityNode>),
}

impl WeakNode {
    fn from_node(node: &Rc<dyn IAccessibilityNode>) -> Self {
        match node.downgrade() {
            Some(weak) => Self::Custom(weak),
            None => Self::Rc(Rc::downgrade(node)),
        }
    }

    fn upgrade(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        match self {
            Self::Custom(weak) => weak.upgrade(),
            Self::Rc(weak) => weak.upgrade(),
        }
    }
}

/// The half of a node that lives on the UI thread.
struct NodeEntry {
    peer: WeakNode,
    kind: NodeKind,
    provider: ComPtr<IRawElementProviderSimple>,
    subscriptions: RefCell<Vec<Rc<dyn IDisposable>>>,
}

#[derive(Default)]
struct NodeTable {
    /// The number of the node of a peer, by its stable [`AccessibilityNodeId`].
    by_peer: HashMap<AccessibilityNodeId, i32>,
    by_id: HashMap<i32, Rc<NodeEntry>>,
    /// The number of the node of a provider, by the address of its canonical
    /// `IUnknown` (the table holds the provider, so the address stays its own).
    by_identity: HashMap<usize, i32>,
    /// The size at which the entries of peers that are gone are removed.
    sweep_at: usize,
}

ferroui_platform_core::ferro_thread_local! {
    static S_NODES: RefCell<NodeTable> = RefCell::new(NodeTable::default());
}

static S_NEXT_ID: AtomicI32 = AtomicI32::new(1);

fn peer_key(peer: &Rc<dyn IAccessibilityNode>) -> AccessibilityNodeId {
    peer.node_id()
}

/// The provider of an automation peer. One COM object with the interfaces
/// of the class of the reference: the element itself, a fragment, and the
/// patterns, of which a client gets the ones the peer provides.
pub(crate) struct AutomationNode {
    id: i32,
    runtime_id: [i32; 2],
    kind: NodeKind,
    dispatcher: Arc<Dispatcher>,
    /// The object itself, not counted: it is read while a method of the
    /// object runs, when the object is alive.
    this: OnceLock<usize>,
}

const _: () = {
    const fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<AutomationNode>();
};

impl AutomationNode {
    /// The map of the reference from the properties of the peers to the
    /// property identifiers of the system (`s_propertyMap`).
    fn property_map(property: &'static AutomationProperty) -> Option<UiaPropertyId> {
        ferroui_platform_core::ferro_thread_local! {
            static MAP: Vec<(&'static AutomationProperty, UiaPropertyId)> = vec![
                (AutomationElementIdentifiers::automation_id_property(), UiaPropertyId::AutomationId),
                (AutomationElementIdentifiers::bounding_rectangle_property(), UiaPropertyId::BoundingRectangle),
                (AutomationElementIdentifiers::class_name_property(), UiaPropertyId::ClassName),
                (AutomationElementIdentifiers::name_property(), UiaPropertyId::Name),
                (AutomationElementIdentifiers::help_text_property(), UiaPropertyId::HelpText),
                (AutomationElementIdentifiers::landmark_type_property(), UiaPropertyId::LandmarkType),
                (AutomationElementIdentifiers::localized_landmark_type_property(), UiaPropertyId::LocalizedLandmarkType),
                (AutomationElementIdentifiers::full_description_property(), UiaPropertyId::FullDescription),
                (AutomationElementIdentifiers::heading_level_property(), UiaPropertyId::HeadingLevel),
                (AutomationElementIdentifiers::item_status_property(), UiaPropertyId::ItemStatus),
                // Not in the map of the reference: control peers raise the enabled state when the
                // effective enabled state of their control changes.
                (AutomationElementIdentifiers::is_enabled_property(), UiaPropertyId::IsEnabled),
                (ExpandCollapsePatternIdentifiers::expand_collapse_state_property(), UiaPropertyId::ExpandCollapseExpandCollapseState),
                (RangeValuePatternIdentifiers::is_read_only_property(), UiaPropertyId::RangeValueIsReadOnly),
                (RangeValuePatternIdentifiers::maximum_property(), UiaPropertyId::RangeValueMaximum),
                (RangeValuePatternIdentifiers::minimum_property(), UiaPropertyId::RangeValueMinimum),
                // Deviation (DEVIATIONS.md, Windows platform backend): the two identifiers
                // FerroUI adds after WinUI; the map of the reference has neither.
                (RangeValuePatternIdentifiers::small_change_property(), UiaPropertyId::RangeValueSmallChange),
                (RangeValuePatternIdentifiers::large_change_property(), UiaPropertyId::RangeValueLargeChange),
                (RangeValuePatternIdentifiers::value_property(), UiaPropertyId::RangeValueValue),
                (ScrollPatternIdentifiers::horizontally_scrollable_property(), UiaPropertyId::ScrollHorizontallyScrollable),
                (ScrollPatternIdentifiers::horizontal_scroll_percent_property(), UiaPropertyId::ScrollHorizontalScrollPercent),
                (ScrollPatternIdentifiers::horizontal_view_size_property(), UiaPropertyId::ScrollHorizontalViewSize),
                (ScrollPatternIdentifiers::vertically_scrollable_property(), UiaPropertyId::ScrollVerticallyScrollable),
                (ScrollPatternIdentifiers::vertical_scroll_percent_property(), UiaPropertyId::ScrollVerticalScrollPercent),
                (ScrollPatternIdentifiers::vertical_view_size_property(), UiaPropertyId::ScrollVerticalViewSize),
                (SelectionPatternIdentifiers::can_select_multiple_property(), UiaPropertyId::SelectionCanSelectMultiple),
                (SelectionPatternIdentifiers::is_selection_required_property(), UiaPropertyId::SelectionIsSelectionRequired),
                (SelectionPatternIdentifiers::selection_property(), UiaPropertyId::SelectionSelection),
                (SelectionItemPatternIdentifiers::is_selected_property(), UiaPropertyId::SelectionItemIsSelected),
                (SelectionItemPatternIdentifiers::selection_container_property(), UiaPropertyId::SelectionItemSelectionContainer),
                (TogglePatternIdentifiers::toggle_state_property(), UiaPropertyId::ToggleToggleState),
            ];
        }
        MAP.with(|map| map.iter().find(|(key, _)| *key == property).map(|(_, id)| *id))
    }

    /// The constructor of the reference: the node of `peer` with its place
    /// in the table and its subscriptions to the events of the peer.
    fn new(peer: &Rc<dyn IAccessibilityNode>, kind: NodeKind) -> Rc<NodeEntry> {
        let id = S_NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let node = AutomationNode {
            id,
            // The reference: `{ 3, GetHashCode() }`; the first number is
            // the one that tells the core to append the rest to the
            // identifier of the window (`UiaAppendRuntimeId`).
            runtime_id: [3, id],
            kind,
            dispatcher: Dispatcher::ui_thread(),
            this: OnceLock::new(),
        };

        macro_rules! patterns {
            ($($extra:expr),*) => {
                [
                    InterfaceEntry::of::<IRawElementProviderFragment>(),
                    InterfaceEntry::of::<IInvokeProvider>(),
                    InterfaceEntry::of::<IExpandCollapseProvider>(),
                    InterfaceEntry::of::<IRangeValueProvider>(),
                    InterfaceEntry::of::<IScrollProvider>(),
                    InterfaceEntry::of::<IScrollItemProvider>(),
                    InterfaceEntry::of::<ISelectionProvider>(),
                    InterfaceEntry::of::<ISelectionItemProvider>(),
                    InterfaceEntry::of::<IToggleProvider>(),
                    InterfaceEntry::of::<IValueProvider>(),
                    InterfaceEntry::of::<ITextProvider2>(),
                    InterfaceEntry::of::<ITextChildProvider>(),
                    InterfaceEntry::of::<ITextEditProvider>(),
                    InterfaceEntry::of::<IWindowProvider>(),
                    $($extra),*
                ]
            };
        }
        // The first interface is the identity of the object, and answers
        // for the simple provider it derives from.
        let provider: ComPtr<IRawElementProviderSimple2> = match kind {
            NodeKind::Node => make_com_with(node, patterns!()),
            NodeKind::Root | NodeKind::Interop { .. } => {
                make_com_with(node, patterns!(InterfaceEntry::of::<IRawElementProviderFragmentRoot>()))
            }
        };
        let provider = provider.cast::<IRawElementProviderSimple>().expect("a node is a simple provider");
        // SAFETY: the object that was just made, whose value is the node.
        let value = unsafe { ferroui_microcom::ComObject::<AutomationNode>::value(provider.as_ptr().cast()) };
        let _ = value.this.set(provider.as_ptr() as usize);

        let entry = Rc::new(NodeEntry {
            peer: WeakNode::from_node(peer),
            kind,
            provider,
            subscriptions: RefCell::new(Vec::new()),
        });
        S_NODES.with(|nodes| {
            let mut nodes = nodes.borrow_mut();
            nodes.sweep();
            nodes.by_peer.insert(peer_key(peer), id);
            nodes.by_identity.insert(entry.provider.as_ptr() as usize, id);
            nodes.by_id.insert(id, entry.clone());
        });

        let mut subscriptions = vec![
            peer.on_children_changed(Rc::new(move || Self::on_peer_children_changed(id))),
            peer.on_property_changed(Rc::new(move |e| Self::on_peer_property_changed(id, e))),
        ];
        subscriptions.extend(Self::text_subscriptions(peer, id));
        if let Some(embedded_root) = peer.as_embedded_root() {
            subscriptions.push(embedded_root.on_focus_changed(Rc::new(move || Self::on_embedded_root_focus_changed(id))));
        }
        if kind == NodeKind::Root {
            subscriptions.extend(RootAutomationNode::new(peer, id));
        }
        *entry.subscriptions.borrow_mut() = subscriptions;
        entry
    }

    fn entry(id: i32) -> Option<Rc<NodeEntry>> {
        S_NODES.with(|nodes| nodes.borrow().by_id.get(&id).cloned())
    }

    /// The peer of the node with the number `id`, on the UI thread; `None`
    /// when the peer is gone.
    pub(crate) fn peer_of(id: i32) -> Option<Rc<dyn IAccessibilityNode>> {
        // A peer whose control is gone is not an element any more: every call of the node
        // answers `UIA_E_ELEMENTNOTAVAILABLE` (`invoke_sync`), as for a peer that is gone,
        // instead of reaching the control (DEVIATIONS.md, Automation peers).
        Self::entry(id)?.peer.upgrade().filter(|peer| peer.is_element_available())
    }

    /// Resolves the actual text container's node for a range returned by a
    /// TextChild provider. The range must outlive removal of that child.
    pub(crate) fn id_for_peer(peer: &Rc<dyn IAccessibilityNode>) -> Option<i32> {
        Self::get_or_create(Some(peer))?;
        S_NODES.with(|nodes| nodes.borrow().by_peer.get(&peer_key(peer)).copied())
    }

    /// The provider of the node with the number `id`, on the UI thread.
    pub(crate) fn provider_of(id: i32) -> Option<ComPtr<IRawElementProviderSimple>> {
        Self::entry(id).map(|entry| entry.provider.clone())
    }

    /// Resolves a canonical native identity without dereferencing an arbitrary
    /// client's COM object as a Rust node. Every entry's first interface is its
    /// canonical IUnknown, including its inherited simple-provider interface.
    /// The lookup is indexed: it does not scan the table.
    pub(crate) fn peer_from_identity(identity: usize) -> Option<Rc<dyn IAccessibilityNode>> {
        S_NODES.with(|nodes| {
            let nodes = nodes.borrow();
            nodes.by_id.get(nodes.by_identity.get(&identity)?)?.peer.upgrade()
        })
    }

    /// The number of nodes the table of the calling thread holds.
    #[allow(dead_code)] // For tests.
    pub(crate) fn count() -> usize {
        S_NODES.with(|nodes| nodes.borrow().by_id.len())
    }

    /// `Peer`: the peer of the node. On the UI thread only: `None` on any
    /// other thread, and when the peer is gone.
    #[allow(dead_code)] // The reference reads it from outside the node in its tests only, as here.
    pub fn peer(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        if !self.dispatcher.check_access() {
            return None;
        }
        Self::peer_of(self.id)
    }

    #[allow(dead_code)]
    pub(crate) fn id(&self) -> i32 {
        self.id
    }

    #[allow(dead_code)] // For tests.
    pub(crate) fn kind(&self) -> NodeKind {
        self.kind
    }

    /// The object itself as its first interface.
    pub(crate) fn this(&self) -> ComPtr<IRawElementProviderSimple> {
        let this = *self.this.get().expect("the node knows itself from its creation") as *mut IRawElementProviderSimple;
        // SAFETY: the pointer of the object this value belongs to, which
        // is alive while a method of it runs.
        unsafe { ComPtr::from_raw_add_ref(this) }.expect("the pointer of the object is not null")
    }

    pub fn get_bounding_rectangle(&self) -> Result<Rect, HResult> {
        if let NodeKind::Interop { .. } = self.kind {
            return Ok(InteropAutomationNode::get_bounding_rectangle());
        }
        self.invoke_sync(|peer| peer.to_screen(peer.bounding_rectangle()).unwrap_or_default())
    }

    pub fn get_fragment_root(&self) -> Result<Option<ComPtr<IRawElementProviderFragmentRoot>>, HResult> {
        match self.kind {
            NodeKind::Root => Ok(RootAutomationNode::get_fragment_root(self)),
            NodeKind::Interop { .. } => Ok(InteropAutomationNode::get_fragment_root()),
            NodeKind::Node => {
                let root = self.invoke_sync(|peer| Self::get_root(peer).map(SendProvider))?;
                Ok(root.and_then(|root| root.into_inner().cast::<IRawElementProviderFragmentRoot>().ok()))
            }
        }
    }

    pub fn get_host_raw_element_provider(&self) -> Result<Option<ComPtr<IRawElementProviderSimple>>, HResult> {
        match self.kind {
            NodeKind::Node => Ok(None),
            NodeKind::Root => RootAutomationNode::get_host_raw_element_provider(self),
            NodeKind::Interop { handle } => InteropAutomationNode::get_host_raw_element_provider(handle),
        }
    }

    pub fn get_provider_options(&self) -> ProviderOptions {
        match self.kind {
            NodeKind::Interop { .. } => InteropAutomationNode::get_provider_options(),
            // Server-side UIA providers with cross-thread COM marshaling (`UseComThreading`)
            // allow screen readers such as Narrator to query providers and subscribe to events
            // cleanly without bypassing apartment marshaling (#430).
            _ => ProviderOptions::ServerSideProvider | ProviderOptions::UseComThreading,
        }
    }

    /// The node itself where the peer provides the pattern; the reference
    /// answers its object, of which the client asks the interface.
    pub fn get_pattern_provider(&self, pattern_id: i32) -> Result<Option<ComPtr<IUnknown>>, HResult> {
        if let NodeKind::Interop { .. } = self.kind {
            return Ok(InteropAutomationNode::get_pattern_provider(pattern_id));
        }

        fn has<P: AccessibilityPattern + ?Sized + 'static>(node: &AutomationNode) -> Result<bool, HResult> {
            node.invoke_sync(|peer| P::from_node(&**peer).is_some())
        }
        let this_if_peer_implements_provider = match UiaPatternId(pattern_id) {
            UiaPatternId::ExpandCollapse => has::<dyn IExpandCollapsePattern>(self)?,
            UiaPatternId::Invoke => has::<dyn IInvokePattern>(self)?,
            UiaPatternId::RangeValue => has::<dyn IRangeValuePattern>(self)?,
            UiaPatternId::Scroll => has::<dyn IScrollPattern>(self)?,
            UiaPatternId::ScrollItem => true,
            UiaPatternId::Selection => has::<dyn ISelectionPattern>(self)?,
            UiaPatternId::SelectionItem => has::<dyn ISelectionItemPattern>(self)?,
            UiaPatternId::Text => has::<dyn ITextPattern>(self)?,
            UiaPatternId::Text2 => has::<dyn ITextPattern2>(self)?,
            UiaPatternId::TextChild => has::<dyn ITextChildPattern>(self)?,
            UiaPatternId::TextEdit => has::<dyn ITextEditPattern>(self)?,
            UiaPatternId::Toggle => has::<dyn ITogglePattern>(self)?,
            UiaPatternId::Value => has::<dyn IValuePattern>(self)?,
            UiaPatternId::Window => has::<dyn IWindowPattern>(self)?,
            _ => false,
        };
        Ok(if this_if_peer_implements_provider { self.this().cast::<IUnknown>().ok() } else { None })
    }

    pub fn get_property_value(&self, property_id: i32) -> Result<Option<VariantValue>, HResult> {
        if let NodeKind::Interop { .. } = self.kind {
            return Ok(InteropAutomationNode::get_property_value(property_id));
        }

        /// A value of a peer on its way from the UI thread: a variant
        /// value may hold a COM object, which does not travel.
        enum Plain {
            None,
            Text(Option<String>),
            I4(i32),
            Bool(bool),
        }
        let property_id = UiaPropertyId(property_id);
        match property_id {
            UiaPropertyId::ClickablePoint => {
                let center = self.get_bounding_rectangle()?.center();
                return Ok(Some(VariantValue::Array(VariantArray::R8(vec![center.x, center.y]))));
            }
            UiaPropertyId::Culture => {
                let lcid = CultureInfo::from(&current_locale()).lcid();
                return Ok((lcid != 0).then_some(VariantValue::I4(lcid)));
            }
            // The reference answers the name of its framework.
            UiaPropertyId::FrameworkId => return Ok(Some(VariantValue::Bstr("FerroUI".to_owned()))),
            UiaPropertyId::ProcessId => return Ok(Some(VariantValue::I4(Self::get_process_id()))),
            // Per UI Automation specification, RuntimeId is synthesized by UIA from the host HWND
            // and `IRawElementProviderFragment::GetRuntimeId`; GetPropertyValue must leave it unset.
            UiaPropertyId::LabeledBy => {
                let labeled_by =
                    self.invoke_sync(|peer| Self::get_or_create(peer.labeled_by().as_ref()).map(SendProvider))?;
                let labeled_by = labeled_by.and_then(|node| node.into_inner().cast::<IUnknown>().ok());
                return Ok(labeled_by.map(VariantValue::Unknown));
            }
            _ => {}
        }
        // An enumeration is its number (`Convert.ToInt32`).
        let value = self.invoke_sync(move |peer| match property_id {
            UiaPropertyId::AcceleratorKey => Plain::Text(peer.accelerator_key()),
            UiaPropertyId::AccessKey => Plain::Text(peer.access_key()),
            UiaPropertyId::AutomationId => Plain::Text(peer.automation_id()),
            UiaPropertyId::ClassName => Plain::Text(Some(peer.class_name())),
            UiaPropertyId::ControlType => Plain::I4(Self::to_uia_control_type(peer.role()).0),
            UiaPropertyId::HasKeyboardFocus => Plain::Bool(peer.has_keyboard_focus()),
            UiaPropertyId::IsContentElement => Plain::Bool(peer.is_content_element()),
            UiaPropertyId::IsControlElement => Plain::Bool(peer.is_control_element()),
            UiaPropertyId::IsDialog => Plain::Bool(peer.is_dialog()),
            UiaPropertyId::IsEnabled => Plain::Bool(peer.is_enabled()),
            UiaPropertyId::IsKeyboardFocusable => Plain::Bool(peer.is_keyboard_focusable()),
            UiaPropertyId::IsOffscreen => Plain::Bool(peer.is_offscreen()),
            UiaPropertyId::IsPassword => Plain::Bool(peer.is_password()),
            UiaPropertyId::IsWindowPatternAvailable if peer.as_window().is_some() => Plain::Bool(true),
            UiaPropertyId::IsTextPatternAvailable => Plain::Bool(peer.as_text().is_some()),
            UiaPropertyId::IsTextPattern2Available => Plain::Bool(peer.as_text2().is_some()),
            UiaPropertyId::IsTextEditPatternAvailable => Plain::Bool(peer.as_text_edit().is_some()),
            UiaPropertyId::IsTextChildPatternAvailable => Plain::Bool(peer.as_text_child().is_some()),
            UiaPropertyId::ItemType => Plain::Text(peer.item_type()),
            UiaPropertyId::ItemStatus => Plain::Text(peer.item_status()),
            UiaPropertyId::LocalizedControlType => Plain::Text(Some(peer.localized_control_type())),
            UiaPropertyId::Name => Plain::Text(Some(peer.name().unwrap_or_default())),
            UiaPropertyId::HelpText => Plain::Text(Some(peer.help_text().unwrap_or_default())),
            UiaPropertyId::LandmarkType => match Self::to_uia_landmark_type(peer.landmark_type()) {
                Some(landmark) => Plain::I4(landmark.0),
                None => Plain::None,
            },
            // The application's name of the landmark, else the name of a landmark type the system
            // has no identifier for.
            UiaPropertyId::LocalizedLandmarkType => Plain::Text(peer.localized_landmark_type().or_else(|| {
                Self::to_uia_localized_landmark_type(peer.landmark_type()).map(str::to_owned)
            })),
            UiaPropertyId::FullDescription => Plain::Text(peer.full_description()),
            UiaPropertyId::HeadingLevel => Plain::I4(Self::to_uia_heading_level(peer.heading_level()).0),
            UiaPropertyId::LiveSetting => Plain::I4(Self::to_uia_live_setting(peer.live_setting()).0),
            _ => Plain::None,
        })?;
        Ok(match value {
            Plain::None | Plain::Text(None) => None,
            Plain::Text(Some(text)) => Some(VariantValue::Bstr(text)),
            Plain::I4(value) => Some(VariantValue::I4(value)),
            Plain::Bool(value) => Some(VariantValue::Bool(value)),
        })
    }

    pub fn get_runtime_id(&self) -> [i32; 2] {
        self.runtime_id
    }

    pub fn navigate(&self, direction: NavigateDirection) -> Result<Option<ComPtr<IRawElementProviderFragment>>, HResult> {
        if let NodeKind::Interop { .. } = self.kind {
            if !InteropAutomationNode::navigates(direction) {
                return Ok(None);
            }
        }

        fn is_uia_exposed(peer: &Rc<dyn IAccessibilityNode>) -> bool {
            peer.as_root().is_some()
                || peer.is_control_element()
                || peer.is_content_element()
                || peer.has_keyboard_focus()
                || peer.interop_native_handle().is_some()
        }

        fn uia_parent(peer: &Rc<dyn IAccessibilityNode>) -> Option<Rc<dyn IAccessibilityNode>> {
            let mut cur = peer.parent();
            while let Some(parent) = cur {
                if is_uia_exposed(&parent) {
                    return Some(parent);
                }
                cur = parent.parent();
            }
            None
        }

        fn collect_uia_children(peer: &Rc<dyn IAccessibilityNode>, out: &mut Vec<Rc<dyn IAccessibilityNode>>) {
            for child in peer.children() {
                if is_uia_exposed(&child) {
                    out.push(child);
                } else {
                    collect_uia_children(&child, out);
                }
            }
        }

        fn get_sibling(peer: &Rc<dyn IAccessibilityNode>, direction: isize) -> Option<ComPtr<IRawElementProviderSimple>> {
            let parent = uia_parent(peer)?;
            let mut children = Vec::new();
            collect_uia_children(&parent, &mut children);
            let i = children.iter().position(|child| child.node_id() == peer.node_id())?;
            let j = i.checked_add_signed(direction)?;
            AutomationNode::get_or_create(children.get(j))
        }

        let result = self.invoke_sync(move |peer| {
            match direction {
                NavigateDirection::Parent => Self::get_or_create(uia_parent(peer).as_ref()),
                NavigateDirection::NextSibling => get_sibling(peer, 1),
                NavigateDirection::PreviousSibling => get_sibling(peer, -1),
                NavigateDirection::FirstChild => {
                    let mut children = Vec::new();
                    collect_uia_children(peer, &mut children);
                    Self::get_or_create(children.first())
                }
                NavigateDirection::LastChild => {
                    let mut children = Vec::new();
                    collect_uia_children(peer, &mut children);
                    Self::get_or_create(children.last())
                }
                _ => None,
            }
            .map(SendProvider)
        })?;
        Ok(result.and_then(|node| node.into_inner().cast::<IRawElementProviderFragment>().ok()))
    }

    pub fn set_focus(&self) -> Result<(), HResult> {
        self.invoke_sync(|peer| peer.set_focus())
    }

    /// `GetOrCreate`: the node of a peer, on the UI thread: the one the
    /// table has for it, or a new one.
    pub fn get_or_create(peer: Option<&Rc<dyn IAccessibilityNode>>) -> Option<ComPtr<IRawElementProviderSimple>> {
        let peer = peer?;
        Some(Self::existing(peer).unwrap_or_else(|| Self::create(peer).provider.clone()))
    }

    pub(super) fn existing(peer: &Rc<dyn IAccessibilityNode>) -> Option<ComPtr<IRawElementProviderSimple>> {
        S_NODES.with(|nodes| {
            let nodes = nodes.borrow();
            let entry = nodes.by_id.get(nodes.by_peer.get(&peer_key(peer))?)?;
            // The address of a peer that is gone may be the one of a new
            // peer: the entry has to be the one of this peer.
            entry
                .peer
                .upgrade()
                .filter(|known| known.node_id() == peer.node_id())
                .map(|_| entry.provider.clone())
        })
    }

    /// `Release`: forgets the node of a peer.
    #[allow(dead_code)] // The reference declares it and does not call it either.
    pub fn release(peer: &Rc<dyn IAccessibilityNode>) {
        let entry = S_NODES.with(|nodes| {
            let mut nodes = nodes.borrow_mut();
            let id = nodes.by_peer.remove(&peer_key(peer))?;
            let entry = nodes.by_id.remove(&id)?;
            nodes.by_identity.remove(&(entry.provider.as_ptr() as usize));
            Some(entry)
        });
        if let Some(entry) = entry {
            for subscription in entry.subscriptions.take() {
                subscription.dispose();
            }
        }
    }

    pub fn show_context_menu(&self) -> Result<(), HResult> {
        self.invoke_sync(|peer| {
            peer.show_context_menu();
        })
    }

    /// `InvokeSync`: runs `func` on the UI thread with the peer of the
    /// node and waits for its value.
    ///
    /// A call the state of the control refuses is an error of the provider
    /// (`AutomationError`), which the callers map to its result code
    /// ([`AutomationNode::enabled`]). A panic of `func` is a bug (or a
    /// panicking application handler that `invoke` runs, a button's click):
    /// under unwinding it is the failure of the call, `E_FAIL`, so that a
    /// call of a client does not end the thread that serves it; with
    /// `panic = "abort"` it ends the process.
    pub(crate) fn invoke_sync<R: Send + 'static>(
        &self,
        func: impl FnOnce(&Rc<dyn IAccessibilityNode>) -> R + Send + 'static,
    ) -> Result<R, HResult> {
        let id = self.id;
        let run = move || -> Result<R, HResult> {
            let peer = Self::peer_of(id).ok_or(ELEMENT_NOT_AVAILABLE)?;
            // Boundary (#567): unexpected panics only; refused calls are
            // errors of the providers, mapped without a panic.
            catch_unwind(AssertUnwindSafe(|| func(&peer))).map_err(|_| HResult(E_FAIL))
        };
        if self.dispatcher.check_access() {
            run()
        } else {
            self.dispatcher.invoke_async(run).result().map_err(|_| HResult(E_ABORT))?
        }
    }

    /// `InvokeSync<TInterface>`: runs `func` on the UI thread with the
    /// provider `P` of the peer; the peer not having it is the failure of
    /// the call.
    pub(crate) fn invoke_sync_provider<P: AccessibilityPattern + ?Sized + 'static, R: Send + 'static>(
        &self,
        func: impl FnOnce(&Rc<P>) -> Result<R, HResult> + Send + 'static,
    ) -> Result<R, HResult> {
        self.invoke_sync(move |peer| match P::from_node(&**peer) {
            Some(provider) => func(&provider),
            None => Err(NOT_SUPPORTED),
        })?
    }

    /// The error of a provider as the result code of the system: an element
    /// that is not enabled is `UIA_E_ELEMENTNOTENABLED`, the other refusals
    /// of [`AutomationError`] the codes of [`automation_error_code`].
    pub(crate) fn enabled<T, E: Into<AutomationError>>(result: Result<T, E>) -> Result<T, HResult> {
        result.map_err(|error| automation_error_code(&error.into()))
    }

    fn raise(id: i32, raise: impl FnOnce(Option<&IRawElementProviderSimple>)) {
        if let Some(provider) = Self::provider_of(id) {
            raise(Some(&provider));
        }
    }

    pub(crate) fn raise_children_changed(id: i32) {
        Self::raise(id, |provider| {
            let status = UiaCoreProviderApi::uia_raise_structure_changed_event(
                provider,
                StructureChangeType::ChildrenInvalidated,
                None,
            );
            trace::event(Node(id), "StructureChanged ChildrenInvalidated", status);
        });
    }

    pub(crate) fn raise_focus_changed(focused: Option<&ComPtr<IRawElementProviderSimple>>) {
        let status = UiaCoreProviderApi::uia_raise_automation_event(
            focused.map(|focused| &**focused),
            UiaEventId::AutomationFocusChanged.0,
        );
        if cfg!(feature = "uia-trace") {
            let id = focused.and_then(|focused| {
                S_NODES.with(|nodes| nodes.borrow().by_identity.get(&(focused.as_ptr() as usize)).copied())
            });
            trace::event(Node(id.unwrap_or(0)), "AutomationFocusChanged", status);
        }
    }

    pub(crate) fn raise_live_region_changed(id: i32) {
        Self::raise(id, |provider| {
            let status = UiaCoreProviderApi::uia_raise_automation_event(provider, UiaEventId::LiveRegionChanged.0);
            trace::event(Node(id), "LiveRegionChanged", status);
        });
    }

    /// `GetRoot`: the node of the root of the tree of `peer`, when it is
    /// the node of a window.
    pub(super) fn get_root(peer: &Rc<dyn IAccessibilityNode>) -> Option<ComPtr<IRawElementProviderSimple>> {
        Dispatcher::ui_thread().verify_access();
        let root = peer.automation_root()?;
        let node = Self::get_or_create(Some(&root))?;
        let is_root = S_NODES.with(|nodes| {
            let nodes = nodes.borrow();
            nodes.by_peer.get(&peer_key(&root)).and_then(|id| nodes.by_id.get(id)).is_some_and(|entry| entry.kind == NodeKind::Root)
        });
        is_root.then_some(node)
    }

    fn on_peer_children_changed(id: i32) {
        Self::raise_children_changed(id);
    }

    fn on_peer_property_changed(id: i32, e: &AccessibilityPropertyChangedEventArgs) {
        // The states of expanding have other numbers in the system; any
        // other value is passed when it is one the variant carries
        // (`IConvertible` in the reference).
        fn value(value: &AccessibilityPropertyValue) -> Option<VariantValue> {
            match value {
                AccessibilityPropertyValue::None => None,
                AccessibilityPropertyValue::Bool(v) => Some(VariantValue::Bool(*v)),
                AccessibilityPropertyValue::Int(v) => Some(VariantValue::I4(*v)),
                AccessibilityPropertyValue::Float(v) => Some(VariantValue::R8(*v)),
                AccessibilityPropertyValue::String(v) => Some(VariantValue::Bstr(v.clone())),
                AccessibilityPropertyValue::ToggleState(v) => Some(VariantValue::I4(*v as i32)),
                AccessibilityPropertyValue::ExpandCollapseState(state) => {
                    Some(VariantValue::I4(AutomationNode::to_uia_expand_collapse_state(*state)))
                }
                AccessibilityPropertyValue::LiveSetting(v) => Some(VariantValue::I4(*v as i32)),
                AccessibilityPropertyValue::Landmark(landmark) => {
                    AutomationNode::to_uia_landmark_type(Some(*landmark)).map(|landmark| VariantValue::I4(landmark.0))
                }
                AccessibilityPropertyValue::WindowVisualState(v) => Some(VariantValue::I4(*v as i32)),
                AccessibilityPropertyValue::WindowInteractionState(v) => Some(VariantValue::I4(*v as i32)),
                AccessibilityPropertyValue::Rect(_)
                | AccessibilityPropertyValue::Node(_)
                | AccessibilityPropertyValue::Nodes(_) => None,
            }
        }

        let property_id = Self::property_map(e.property());
        if let Some(property_id) = property_id {
            let (old_value, new_value) = (value(e.old_value()), value(e.new_value()));
            Self::raise(id, |provider| {
                let status = UiaCoreProviderApi::uia_raise_automation_property_changed_event(
                    provider,
                    property_id.0,
                    old_value.as_ref(),
                    new_value.as_ref(),
                );
                trace::event(Node(id), format_args!("AutomationPropertyChanged {}", property_id.0), status);
            });
        }

        if property_id == Some(UiaPropertyId::Name)
            && Self::peer_of(id).is_some_and(|peer| peer.live_setting() != AutomationLiveSetting::Off)
        {
            Self::raise_live_region_changed(id);
        }
    }

    fn on_embedded_root_focus_changed(id: i32) {
        let Some(peer) = Self::peer_of(id) else { return };
        if let Some(embedded_root) = peer.as_embedded_root() {
            Self::raise_focus_changed(Self::get_or_create(embedded_root.get_focus().as_ref()).as_ref());
        }
    }

    /// `Create`: the node of the kind of the peer.
    fn create(peer: &Rc<dyn IAccessibilityNode>) -> Rc<NodeEntry> {
        if let Some(native_handle) = peer.interop_native_handle() {
            Self::new(peer, NodeKind::Interop { handle: InteropAutomationNode::new(native_handle) })
        } else if peer.as_root().is_some() {
            Self::new(peer, NodeKind::Root)
        } else {
            Self::new(peer, NodeKind::Node)
        }
    }

    pub(crate) fn to_uia_control_type(role: AutomationControlType) -> UiaControlTypeId {
        match role {
            AutomationControlType::None => UiaControlTypeId::Group,
            AutomationControlType::Button => UiaControlTypeId::Button,
            AutomationControlType::Calendar => UiaControlTypeId::Calendar,
            AutomationControlType::CheckBox => UiaControlTypeId::CheckBox,
            AutomationControlType::ComboBox => UiaControlTypeId::ComboBox,
            AutomationControlType::ComboBoxItem => UiaControlTypeId::ListItem,
            AutomationControlType::Edit => UiaControlTypeId::Edit,
            AutomationControlType::Hyperlink => UiaControlTypeId::Hyperlink,
            AutomationControlType::Image => UiaControlTypeId::Image,
            AutomationControlType::ListItem => UiaControlTypeId::ListItem,
            AutomationControlType::List => UiaControlTypeId::List,
            AutomationControlType::Menu => UiaControlTypeId::Menu,
            AutomationControlType::MenuBar => UiaControlTypeId::MenuBar,
            AutomationControlType::MenuItem => UiaControlTypeId::MenuItem,
            AutomationControlType::ProgressBar => UiaControlTypeId::ProgressBar,
            AutomationControlType::RadioButton => UiaControlTypeId::RadioButton,
            AutomationControlType::ScrollBar => UiaControlTypeId::ScrollBar,
            AutomationControlType::Slider => UiaControlTypeId::Slider,
            AutomationControlType::Spinner => UiaControlTypeId::Spinner,
            AutomationControlType::StatusBar => UiaControlTypeId::StatusBar,
            AutomationControlType::Tab => UiaControlTypeId::Tab,
            AutomationControlType::TabItem => UiaControlTypeId::TabItem,
            AutomationControlType::Text => UiaControlTypeId::Text,
            AutomationControlType::ToolBar => UiaControlTypeId::ToolBar,
            AutomationControlType::ToolTip => UiaControlTypeId::ToolTip,
            AutomationControlType::Tree => UiaControlTypeId::Tree,
            AutomationControlType::TreeItem => UiaControlTypeId::TreeItem,
            AutomationControlType::Custom => UiaControlTypeId::Custom,
            AutomationControlType::Group => UiaControlTypeId::Group,
            AutomationControlType::Thumb => UiaControlTypeId::Thumb,
            AutomationControlType::DataGrid => UiaControlTypeId::DataGrid,
            AutomationControlType::DataItem => UiaControlTypeId::DataItem,
            AutomationControlType::Document => UiaControlTypeId::Document,
            AutomationControlType::SplitButton => UiaControlTypeId::SplitButton,
            AutomationControlType::Window => UiaControlTypeId::Window,
            AutomationControlType::Pane => UiaControlTypeId::Pane,
            AutomationControlType::Header => UiaControlTypeId::Header,
            AutomationControlType::HeaderItem => UiaControlTypeId::HeaderItem,
            AutomationControlType::Table => UiaControlTypeId::Table,
            AutomationControlType::TitleBar => UiaControlTypeId::TitleBar,
            AutomationControlType::Separator => UiaControlTypeId::Separator,
            AutomationControlType::Expander => UiaControlTypeId::Group,
            AutomationControlType::ScrollViewer => UiaControlTypeId::Pane,
        }
    }

    pub(crate) fn to_uia_landmark_type(landmark_type: Option<AutomationLandmarkType>) -> Option<UiaLandmarkType> {
        Some(match landmark_type? {
            AutomationLandmarkType::Banner
            | AutomationLandmarkType::Complementary
            | AutomationLandmarkType::ContentInfo
            | AutomationLandmarkType::Region
            | AutomationLandmarkType::Custom => UiaLandmarkType::Custom,
            AutomationLandmarkType::Form => UiaLandmarkType::Form,
            AutomationLandmarkType::Main => UiaLandmarkType::Main,
            AutomationLandmarkType::Navigation => UiaLandmarkType::Navigation,
            AutomationLandmarkType::Search => UiaLandmarkType::Search,
        })
    }

    pub(crate) fn to_uia_localized_landmark_type(landmark_type: Option<AutomationLandmarkType>) -> Option<&'static str> {
        Some(match landmark_type? {
            AutomationLandmarkType::Banner => "banner",
            AutomationLandmarkType::Complementary => "complementary",
            AutomationLandmarkType::ContentInfo => "content information",
            AutomationLandmarkType::Region => "region",
            _ => return None,
        })
    }

    pub(crate) fn to_uia_heading_level(level: i32) -> UiaHeadingLevel {
        match level {
            1 => UiaHeadingLevel::Level1,
            2 => UiaHeadingLevel::Level2,
            3 => UiaHeadingLevel::Level3,
            4 => UiaHeadingLevel::Level4,
            5 => UiaHeadingLevel::Level5,
            6 => UiaHeadingLevel::Level6,
            7 => UiaHeadingLevel::Level7,
            8 => UiaHeadingLevel::Level8,
            9 => UiaHeadingLevel::Level9,
            _ => UiaHeadingLevel::None,
        }
    }

    pub(crate) fn to_uia_live_setting(live_setting: AutomationLiveSetting) -> UiaLiveSetting {
        UiaLiveSetting(live_setting as i32)
    }

    fn get_process_id() -> i32 {
        std::process::id() as i32
    }
}

impl NodeTable {
    /// Removes the entries of peers that are gone, once the table has
    /// grown to twice what the last removal left.
    fn sweep(&mut self) {
        if self.by_id.len() < self.sweep_at.max(64) {
            return;
        }
        self.by_id.retain(|_, entry| entry.peer.upgrade().is_some());
        let by_id = &self.by_id;
        self.by_peer.retain(|_, id| by_id.contains_key(id));
        self.by_identity.retain(|_, id| by_id.contains_key(id));
        self.sweep_at = self.by_id.len() * 2;
    }
}

// The interfaces of the element and of the fragment: the values of the
// methods above as the system passes them.

// Each call is traced with the feature `uia-trace` (`trace.rs`, #430).

impl IRawElementProviderSimpleImpl for AutomationNode {
    fn get_provider_options(&self) -> Result<ProviderOptions, HResult> {
        traced(Node(self.id()), "GetProviderOptions", || Ok(AutomationNode::get_provider_options(self)))
    }

    fn get_pattern_provider(&self, pattern_id: i32) -> Result<Option<ComPtr<IUnknown>>, HResult> {
        traced(Node(self.id()), format_args!("GetPatternProvider {pattern_id}"), || {
            AutomationNode::get_pattern_provider(self, pattern_id)
        })
    }

    fn get_property_value(&self, property_id: i32) -> Result<ComVariant, HResult> {
        traced(Node(self.id()), format_args!("GetPropertyValue {property_id}"), || {
            let value = AutomationNode::get_property_value(self, property_id)?;
            // Per UIA `IRawElementProviderSimple::GetPropertyValue`, unsupported properties
            // must return `VT_EMPTY` rather than `VT_NULL`.
            match value {
                Some(ref v) => ComVariantMarshaller::convert_to_unmanaged(Some(v)).map_err(|_| HResult(E_INVALIDARG)),
                None => Ok(ComVariant::default()),
            }
        })
    }

    fn get_host_raw_element_provider(&self) -> Result<Option<ComPtr<IRawElementProviderSimple>>, HResult> {
        traced(Node(self.id()), "GetHostRawElementProvider", || AutomationNode::get_host_raw_element_provider(self))
    }
}

impl IRawElementProviderSimple2Impl for AutomationNode {
    fn show_context_menu(&self) -> Result<(), HResult> {
        traced(Node(self.id()), "ShowContextMenu", || AutomationNode::show_context_menu(self))
    }
}

impl IRawElementProviderFragmentImpl for AutomationNode {
    fn navigate(&self, direction: NavigateDirection) -> Result<Option<ComPtr<IRawElementProviderFragment>>, HResult> {
        traced(Node(self.id()), format_args!("Navigate {}", direction.0), || AutomationNode::navigate(self, direction))
    }

    fn get_runtime_id(&self) -> Result<SafeArrayRef, HResult> {
        traced(Node(self.id()), "GetRuntimeId", || {
            // A fragment root hosted by an HWND returns `NULL` so UIA assigns the host window's
            // `[42, hwnd]` runtime ID; descendants return `[UiaAppendRuntimeId, id]`.
            let rid = match self.kind {
                NodeKind::Root => None,
                _ => Some(AutomationNode::get_runtime_id(self)),
            };
            SafeArrayMarshaller::<i32>::convert_to_unmanaged(rid.as_ref().map(|r| r.as_slice()))
                .map_err(|_| HResult(E_FAIL))
        })
    }

    fn get_bounding_rectangle(&self) -> Result<UiaRect, HResult> {
        traced(Node(self.id()), "BoundingRectangle", || {
            let rect = AutomationNode::get_bounding_rectangle(self)?;
            Ok(UiaRect { left: rect.x, top: rect.y, width: rect.width, height: rect.height })
        })
    }

    fn get_embedded_fragment_roots(&self) -> Result<SafeArrayRef, HResult> {
        traced(Node(self.id()), "GetEmbeddedFragmentRoots", || {
            // No node has embedded roots: the reference answers no array.
            let roots = match self.kind {
                NodeKind::Interop { .. } => InteropAutomationNode::get_embedded_fragment_roots(),
                _ => None,
            };
            SafeArrayMarshaller::convert_to_unmanaged(roots.as_deref()).map_err(|_| HResult(E_FAIL))
        })
    }

    fn set_focus(&self) -> Result<(), HResult> {
        traced(Node(self.id()), "SetFocus", || AutomationNode::set_focus(self))
    }

    fn get_fragment_root(&self) -> Result<Option<ComPtr<IRawElementProviderFragmentRoot>>, HResult> {
        traced(Node(self.id()), "FragmentRoot", || AutomationNode::get_fragment_root(self))
    }
}

impl IRawElementProviderFragmentRootImpl for AutomationNode {
    fn element_provider_from_point(&self, x: f64, y: f64) -> Result<Option<ComPtr<IRawElementProviderFragment>>, HResult> {
        traced(Node(self.id()), format_args!("ElementProviderFromPoint {x} {y}"), || match self.kind {
            NodeKind::Root => RootAutomationNode::element_provider_from_point(self, x, y),
            _ => Ok(InteropAutomationNode::element_provider_from_point(x, y)),
        })
    }

    fn get_focus(&self) -> Result<Option<ComPtr<IRawElementProviderFragment>>, HResult> {
        traced(Node(self.id()), "GetFocus", || match self.kind {
            NodeKind::Root => RootAutomationNode::get_focus(self),
            _ => Ok(InteropAutomationNode::get_focus()),
        })
    }
}

impl IInvokeProviderImpl for AutomationNode {
    fn invoke(&self) -> Result<(), HResult> {
        let enabled = self.invoke_sync(|peer| peer.as_invoke().map(|_| peer.is_enabled()))?;
        match enabled {
            None => return Err(NOT_SUPPORTED),
            Some(false) => return Err(ELEMENT_NOT_ENABLED),
            Some(true) => {}
        }

        // `IInvokeProvider::Invoke` must return immediately: a control that opens a modal dialog
        // would keep the client that called it blocked until the dialog closes.
        let id = self.id;
        self.dispatcher.post(
            move || {
                let provider = Self::peer_of(id).and_then(|peer| peer.as_invoke());
                if let Some(provider) = provider {
                    // The state can have changed since the call: a refusal has no one to go to.
                    let _ = provider.invoke();
                }
            },
            DispatcherPriority::INPUT,
        );
        Ok(())
    }
}
