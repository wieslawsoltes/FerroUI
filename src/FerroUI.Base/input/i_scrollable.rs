use super::ScrollPhysics;
use crate::{Size, Vector};
use std::rc::Rc;

/// Interface implemented by scrollable controls.
///
/// Upstream this contract lives with the control primitives; it is defined
/// here because directional navigation is its only consumer in the base
/// library so far. An input element exposes it through the
/// `as_scrollable` virtual member of `InputElement`.
pub trait IScrollable {
    /// The extent of the scrollable content, in logical units.
    fn extent(&self) -> Size;

    /// The current scroll offset, in logical units.
    fn offset(&self) -> Vector;

    /// Sets the current scroll offset, in logical units.
    fn set_offset(&self, value: Vector);

    /// The size of the viewport, in logical units.
    fn viewport(&self) -> Size;

    /// Whether the content can be scrolled horizontally.
    fn can_horizontally_scroll(&self) -> bool;

    /// Whether the content can be scrolled vertically.
    fn can_vertically_scroll(&self) -> bool;

    /// The physics of the touch scrolling of this scrollable: the fling of a released scroll
    /// gesture and the overscroll at its edges. `None`, the default, is the standard inertia
    /// ([`StandardScrollPhysics`](super::StandardScrollPhysics)). Asked once per fling. A FerroUI
    /// addition (#1840).
    fn scroll_physics(&self) -> Option<Rc<dyn ScrollPhysics>> {
        None
    }

    /// Whether a touch drag that starts at an edge of this scrollable and pulls past it starts a
    /// scroll gesture (the scrollable shows an overscroll effect) rather than leaving the drag to
    /// a scrollable around it. `false` by default. Asked only for a drag at an edge. A FerroUI
    /// addition (#1840).
    fn can_overscroll(&self) -> bool {
        false
    }
}
