//! The node of the root of the tree of a window (the port of
//! `RootAutomationNode.cs`).
//!
//! The class of the reference derives from the node and adds the
//! interface of a fragment root. Here a node of the kind
//! [`NodeKind::Root`](super::automation_node::NodeKind) is made with that
//! interface, and what the class overrides and adds is in this file.

use super::automation_node::{AutomationNode, SendProvider};
use super::interop::{
    IRawElementProviderFragment, IRawElementProviderFragmentRoot, IRawElementProviderSimple, UiaCoreProviderApi,
};
use ferroui_accessibility_contracts::{IAccessibilityNode, IRootAccessibilityNode};
use ferroui_geometry::PixelPoint;
use ferroui_microcom::{ComPtr, HResult};
use ferroui_platform_core::IDisposable;
use std::rc::Rc;

/// What a node of a window does beyond a node.
pub(crate) struct RootAutomationNode;

impl RootAutomationNode {
    /// The constructor of the reference: the subscription to the focus of
    /// the root, for the node with the number `id`.
    ///
    /// # Panics
    /// Panics when the peer does not provide the root contract (the
    /// internal exception of the reference).
    pub fn new(peer: &Rc<dyn IAccessibilityNode>, id: i32) -> Vec<Rc<dyn IDisposable>> {
        let root = peer
            .as_root()
            .expect("Attempt to create RootAutomationNode from node which does not implement IRootAccessibilityNode.");
        vec![root.on_focus_changed(Rc::new(move || Self::on_root_focus_changed(id)))]
    }

    /// The node itself.
    pub fn get_fragment_root(node: &AutomationNode) -> Option<ComPtr<IRawElementProviderFragmentRoot>> {
        node.this().cast::<IRawElementProviderFragmentRoot>().ok()
    }

    /// `Peer`: the root contract of the peer, on the UI thread.
    pub fn peer(peer: &Rc<dyn IAccessibilityNode>) -> Option<Rc<dyn IRootAccessibilityNode>> {
        peer.as_root()
    }

    /// The node at a point of the screen.
    ///
    /// The reference converts the point and makes the node on the thread
    /// of the caller; both touch objects of the UI thread, and run there
    /// here with the rest.
    pub fn element_provider_from_point(
        node: &AutomationNode,
        x: f64,
        y: f64,
    ) -> Result<Option<ComPtr<IRawElementProviderFragment>>, HResult> {
        let result = node.invoke_sync(move |peer| {
            let root = Self::peer(peer)?;
            let p = root.point_to_client(PixelPoint::new(x as i32, y as i32))?;
            let found = root.get_node_from_point(p);
            AutomationNode::get_or_create(found.as_ref()).map(SendProvider)
        })?;
        Ok(result.and_then(|found| found.into_inner().cast::<IRawElementProviderFragment>().ok()))
    }

    /// The node of the element that has the focus.
    pub fn get_focus(node: &AutomationNode) -> Result<Option<ComPtr<IRawElementProviderFragment>>, HResult> {
        let result = node.invoke_sync(|peer| {
            let focus = Self::peer(peer)?.get_focus();
            AutomationNode::get_or_create(focus.as_ref()).map(SendProvider)
        })?;
        Ok(result.and_then(|focus| focus.into_inner().cast::<IRawElementProviderFragment>().ok()))
    }

    /// The provider of the system for the window of the root: the node
    /// overrides what it answers of the window.
    pub fn get_host_raw_element_provider(
        node: &AutomationNode,
    ) -> Result<Option<ComPtr<IRawElementProviderSimple>>, HResult> {
        let handle = node.invoke_sync(|peer| {
            Self::peer(peer)
                .and_then(|root| root.platform_handle())
                .map_or(0, |handle| handle.handle())
        })?;
        if handle == 0 {
            return Ok(None);
        }
        UiaCoreProviderApi::uia_host_provider_from_hwnd(handle)
    }

    fn on_root_focus_changed(id: i32) {
        let Some(peer) = AutomationNode::peer_of(id) else {
            return;
        };
        let Some(root) = Self::peer(&peer) else { return };
        let focus = match root.get_focus_with_root() {
            Some((focus_root, focus)) if focus_root.node_id() != peer.node_id() => {
                if AutomationNode::existing(&focus_root).is_some() {
                    // The owned popup's own focus tracker reports the change.
                    return;
                }
                // Follow later changes inside the popup as well. Its tracker
                // starts with the current focus before the node subscribes.
                AutomationNode::get_or_create(Some(&focus_root));
                Some(focus)
            }
            Some((_, focus)) => Some(focus),
            None => None,
        };
        AutomationNode::raise_focus_changed(AutomationNode::get_or_create(focus.as_ref()).as_ref());
    }
}
