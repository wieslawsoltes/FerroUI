//! The port of `RootAtSpiNode.cs`: what the node of a window has beyond
//! a node. The reference derives a class; here it is a part of the node
//! (`AtSpiNode::as_root`).

use super::application_at_spi_node::ApplicationAtSpiNode;
use super::at_spi_node::AtSpiNode;
use ferroui_accessibility_contracts::IRootAccessibilityNode;
use ferroui_geometry::{PixelPoint, Point, Rect};
use ferroui_platform_core::Subscription;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

pub(crate) struct RootAtSpiNode {
    root_provider: Rc<dyn IRootAccessibilityNode>,
    app_root: RefCell<Option<Rc<ApplicationAtSpiNode>>>,
    focus_subscription: RefCell<Option<Subscription>>,
    activation_subscription: RefCell<Option<Subscription>>,
}

impl RootAtSpiNode {
    pub(crate) fn new(root_provider: Rc<dyn IRootAccessibilityNode>, node: Weak<AtSpiNode>) -> Self {
        let weak = node.clone();
        let focus_subscription = root_provider.on_focus_changed(Rc::new(move || {
            if let Some(node) = weak.upgrade() {
                if let Some(root) = node.as_root() {
                    root.on_root_focus_changed(&node);
                }
            }
        }));

        let weak = node.clone();
        let activation_subscription = root_provider.on_activation_changed(Rc::new(move |active| {
            if let Some(node) = weak.upgrade() {
                if let Some(server) = node.server() {
                    server.emit_window_activation_change(&node, active);
                }
            }
        }));

        Self {
            root_provider,
            app_root: RefCell::new(None),
            focus_subscription: RefCell::new(Some(Subscription::new(focus_subscription))),
            activation_subscription: RefCell::new(Some(Subscription::new(activation_subscription))),
        }
    }

    #[allow(dead_code)] // A member of the reference that nothing of it reads.
    pub(crate) fn root_provider(&self) -> &Rc<dyn IRootAccessibilityNode> {
        &self.root_provider
    }

    /// The X11 window of the root, for a client that matches a node to its window.
    pub(crate) fn x11_window_id(&self) -> Option<isize> {
        let handle = self.root_provider.platform_handle()?;
        (handle.handle_descriptor() == Some("XID")).then(|| handle.handle())
    }

    pub(crate) fn app_root(&self) -> Option<Rc<ApplicationAtSpiNode>> {
        self.app_root.borrow().clone()
    }

    pub(crate) fn set_app_root(&self, app_root: Option<Rc<ApplicationAtSpiNode>>) {
        *self.app_root.borrow_mut() = app_root;
    }

    pub(crate) fn to_screen(&self, rect: Rect) -> Rect {
        let (Some(top_left), Some(bottom_right)) = (
            self.root_provider.point_to_screen(rect.top_left()),
            self.root_provider.point_to_screen(rect.bottom_right()),
        ) else {
            return Rect::default();
        };
        Rect::new(
            f64::from(top_left.x),
            f64::from(top_left.y),
            f64::from(bottom_right.x - top_left.x),
            f64::from(bottom_right.y - top_left.y),
        )
    }

    pub(crate) fn point_to_client(&self, point: PixelPoint) -> Option<Point> {
        self.root_provider.point_to_client(point)
    }

    #[allow(dead_code)]
    pub(crate) fn move_window(&self, point: PixelPoint) -> bool {
        self.root_provider.move_window(point)
    }

    fn on_root_focus_changed(&self, node: &Rc<AtSpiNode>) {
        let Some(server) = node.server() else { return };
        let focused = self.root_provider.get_focus();
        let mut focused_node = server.try_get_attached_node(focused.as_deref());
        if focused_node.is_none() {
            // Focus can shift before children are queried;
            // refresh visible root children lazily.
            node.ensure_children();
            focused_node = server.try_get_attached_node(focused.as_deref());
        }

        server.emit_focus_change(focused_node.as_ref());
    }

    /// The part of `Detach` that belongs to the root.
    pub(crate) fn detach(&self) {
        if let Some(subscription) = self.focus_subscription.borrow_mut().take() {
            subscription.dispose();
        }
        if let Some(subscription) = self.activation_subscription.borrow_mut().take() {
            subscription.dispose();
        }
    }
}
