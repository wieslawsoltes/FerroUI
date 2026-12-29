// Members of the class of the reference that nothing of the port calls yet are kept with it.
#![allow(dead_code)]

use super::i_node_info_provider::NodeActionError;
use crate::explore_by_touch_helper::IVirtualViewOwner;
use ferroui_accessibility_contracts::{AccessibilityPropertyChangedEventArgs, IAccessibilityNode};
use ferroui_platform_core::IDisposable;
use std::rc::{Rc, Weak};

/// What the node info provider of a pattern `T` of a node shares: the helper that
/// owns the virtual view, the node, the pattern accessor, and the virtual view ID.
pub(crate) struct NodeInfoProvider<T: ?Sized + 'static> {
    owner: Weak<dyn IVirtualViewOwner>,
    node: Rc<dyn IAccessibilityNode>,
    virtual_view_id: i32,
    /// The handler on the property changes of the node.
    subscription: Rc<dyn IDisposable>,
    get_pattern: fn(&dyn IAccessibilityNode) -> Option<Rc<T>>,
}

/// What a provider does when a property of its node changed: the override
/// of `PeerPropertyChanged` of the reference.
pub(crate) type PeerPropertyChanged = fn(&dyn IVirtualViewOwner, i32, &AccessibilityPropertyChangedEventArgs);

impl<T: ?Sized + 'static> NodeInfoProvider<T> {
    /// `peer_property_changed` is `None` for a provider that does not
    /// follow the properties of its node.
    pub(crate) fn new(
        owner: Weak<dyn IVirtualViewOwner>,
        node: Rc<dyn IAccessibilityNode>,
        virtual_view_id: i32,
        get_pattern: fn(&dyn IAccessibilityNode) -> Option<Rc<T>>,
        peer_property_changed: Option<PeerPropertyChanged>,
    ) -> Self {
        let handler_owner = owner.clone();
        let subscription = node.on_property_changed(Rc::new(move |e| {
            if let (Some(peer_property_changed), Some(owner)) = (peer_property_changed, handler_owner.upgrade()) {
                peer_property_changed(&*owner, virtual_view_id, e);
            }
        }));
        Self { owner, node, virtual_view_id, subscription, get_pattern }
    }

    pub(crate) fn virtual_view_id(&self) -> i32 {
        self.virtual_view_id
    }

    pub(crate) fn invalidate_self(&self) {
        if let Some(owner) = self.owner.upgrade() {
            owner.invalidate_virtual_view(self.virtual_view_id);
        }
    }

    pub(crate) fn invalidate_self_with(&self, change_types: i32) {
        if let Some(owner) = self.owner.upgrade() {
            owner.invalidate_virtual_view_with(self.virtual_view_id, change_types);
        }
    }

    /// The pattern implementation of the node.
    pub(crate) fn get_provider(&self) -> Result<Rc<T>, NodeActionError> {
        (self.get_pattern)(self.node.as_ref()).ok_or_else(|| {
            NodeActionError::InvalidOperation(format!(
                "Accessibility node does not implement {}.",
                std::any::type_name::<T>()
            ))
        })
    }
}

impl<T: ?Sized + 'static> Drop for NodeInfoProvider<T> {
    fn drop(&mut self) {
        self.subscription.dispose();
    }
}
