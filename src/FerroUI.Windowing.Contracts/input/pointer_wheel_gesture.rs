use ferroui_geometry::Vector;

/// Where a wheel event is in the scroll gesture of a trackpad (not upstream, #1842): the phases
/// of the contact and of the momentum the system scrolls on with after the fingers lift (macOS
/// `NSEvent.phase` and `momentumPhase`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PointerWheelPhase {
    /// Not part of a gesture: the wheel of a mouse, and the wheel events of every platform that
    /// reports no phases.
    #[default]
    None,
    /// The fingers began to scroll: the first event of the contact.
    Began,
    /// The fingers scroll.
    Changed,
    /// The fingers lifted: the contact ended, and momentum may follow.
    Ended,
    /// The system cancelled the contact.
    Cancelled,
    /// The first event of the momentum after the fingers lifted.
    MomentumBegan,
    /// The momentum scrolls on.
    MomentumChanged,
    /// The momentum ended, or was stopped by a new contact.
    MomentumEnded,
}

impl PointerWheelPhase {
    /// Whether the fingers are on the trackpad: `Began` or `Changed`.
    #[inline]
    pub fn is_contact(self) -> bool {
        matches!(self, Self::Began | Self::Changed)
    }

    /// Whether the system scrolls on by its own momentum: `MomentumBegan` or `MomentumChanged`.
    #[inline]
    pub fn is_momentum(self) -> bool {
        matches!(self, Self::MomentumBegan | Self::MomentumChanged)
    }

    /// Whether the event ends the contact or the momentum.
    #[inline]
    pub fn is_end(self) -> bool {
        matches!(self, Self::Ended | Self::Cancelled | Self::MomentumEnded)
    }
}

/// The scroll gesture of a trackpad that a wheel event belongs to (not upstream, #1842): the
/// platform reports the contact and the momentum of the system, and the scroll viewer scrolls by
/// the deltas of the events (it adds no inertia of its own) and rubber-bands past its edges where
/// an edge effect is chosen. The mouse device raises `ScrollGestureEnded` with the `id` when the
/// contact or the momentum ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerWheelGesture {
    /// The identifier of the gesture, from `ScrollGestureEventArgs::get_next_free_id`: one for
    /// the contact, another for the momentum that follows it.
    pub id: i32,
    /// Where the event is in the gesture.
    pub phase: PointerWheelPhase,
    /// The velocity of the scroll at this event, in device-independent pixels per second, in the
    /// direction of the delta of the wheel event (a positive vertical velocity moves the content
    /// down, as a positive vertical delta does); zero when it is not known.
    pub velocity: Vector,
}

/// Allocates a new process-unique scroll gesture identifier shared between
/// platform backends and `ScrollGestureEventArgs::get_next_free_id`.
pub fn next_scroll_gesture_id() -> i32 {
    use std::sync::atomic::{AtomicI32, Ordering};
    static NEXT_ID: AtomicI32 = AtomicI32::new(1);
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

impl PointerWheelGesture {
    /// Returns a new gesture identifier.
    pub fn next_id() -> i32 {
        next_scroll_gesture_id()
    }
}
