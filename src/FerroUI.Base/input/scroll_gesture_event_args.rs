use super::InputElement;
use crate::interactivity::RoutedEventArgs;
use crate::{ferro_routed_event_args, Vector};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};

static NEXT_ID: AtomicI32 = AtomicI32::new(1);

/// Provides data for the scroll gesture event.
#[derive(Clone)]
pub struct ScrollGestureEventArgs {
    base: RoutedEventArgs,
    id: i32,
    delta: Vector,
    /// The velocity of the inertia this event is a frame of (not upstream, #1840).
    inertia_velocity: Option<Vector>,
    should_end_scroll_gesture: Rc<Cell<bool>>,
}

ferro_routed_event_args!(ScrollGestureEventArgs: RoutedEventArgs);

impl ScrollGestureEventArgs {
    /// Creates scroll gesture event args.
    pub fn new(id: i32, delta: Vector) -> Self {
        Self {
            base: RoutedEventArgs::with_event(InputElement::scroll_gesture_event()),
            id,
            delta,
            inertia_velocity: None,
            should_end_scroll_gesture: Rc::new(Cell::new(false)),
        }
    }

    /// Creates the event of a frame of the inertia of a scroll gesture: `delta` is the distance
    /// of the frame, `velocity` the velocity of the inertia at its end, in pixels per second.
    pub fn new_inertial(id: i32, delta: Vector, velocity: Vector) -> Self {
        Self { inertia_velocity: Some(velocity), ..Self::new(id, delta) }
    }

    /// Returns a new gesture identifier.
    pub fn get_next_free_id() -> i32 {
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    }

    /// The identifier of the gesture.
    #[inline]
    pub fn id(&self) -> i32 {
        self.id
    }

    /// The distance scrolled since the previous event.
    #[inline]
    pub fn delta(&self) -> Vector {
        self.delta
    }

    /// Whether the event is a frame of the inertia after the contact was released (WinUI's
    /// `ManipulationDeltaRoutedEventArgs.IsInertial`; not upstream, #1840).
    #[inline]
    pub fn is_inertial(&self) -> bool {
        self.inertia_velocity.is_some()
    }

    /// The velocity of the inertia at the end of this frame, in pixels per second; `None` for an
    /// event of the contact (not upstream, #1840). A scroll viewer that reaches an edge with it
    /// starts its overscroll at this velocity.
    #[inline]
    pub fn inertia_velocity(&self) -> Option<Vector> {
        self.inertia_velocity
    }

    /// When set, the scroll gesture recognizer should stop its current
    /// active scroll gesture.
    #[inline]
    pub fn should_end_scroll_gesture(&self) -> bool {
        self.should_end_scroll_gesture.get()
    }

    #[inline]
    pub fn set_should_end_scroll_gesture(&self, value: bool) {
        self.should_end_scroll_gesture.set(value)
    }
}

/// Provides data for the scroll gesture ended event.
#[derive(Clone)]
pub struct ScrollGestureEndedEventArgs {
    base: RoutedEventArgs,
    id: i32,
}

ferro_routed_event_args!(ScrollGestureEndedEventArgs: RoutedEventArgs);

impl ScrollGestureEndedEventArgs {
    /// Creates scroll gesture ended event args.
    pub fn new(id: i32) -> Self {
        Self { base: RoutedEventArgs::with_event(InputElement::scroll_gesture_ended_event()), id }
    }

    /// The identifier of the gesture.
    #[inline]
    pub fn id(&self) -> i32 {
        self.id
    }
}

/// Provides data for the scroll gesture inertia starting event.
#[derive(Clone)]
pub struct ScrollGestureInertiaStartingEventArgs {
    base: RoutedEventArgs,
    id: i32,
    inertia: Vector,
}

ferro_routed_event_args!(ScrollGestureInertiaStartingEventArgs: RoutedEventArgs);

impl ScrollGestureInertiaStartingEventArgs {
    /// Creates scroll gesture inertia starting event args.
    pub fn new(id: i32, inertia: Vector) -> Self {
        Self {
            base: RoutedEventArgs::with_event(InputElement::scroll_gesture_inertia_starting_event()),
            id,
            inertia,
        }
    }

    /// The identifier of the gesture.
    #[inline]
    pub fn id(&self) -> i32 {
        self.id
    }

    /// The velocity the inertia starts with.
    #[inline]
    pub fn inertia(&self) -> Vector {
        self.inertia
    }
}
