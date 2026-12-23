use crate::input::{PlatformWheelDelta, PointerWheelGesture};
use super::{IPointer, InputElement, KeyModifiers, PointerEventArgs, PointerPointProperties};
use crate::{ferro_routed_event_args, FerroObject, Nullable, Point, Vector, Visual};
use std::rc::Rc;

/// Provides data for the pointer wheel changed event.
#[derive(Clone)]
pub struct PointerWheelEventArgs {
    base: PointerEventArgs,
    delta: Vector,
    platform_delta: Option<PlatformWheelDelta>,
    /// The scroll gesture of a trackpad the event belongs to (not upstream, #1842); the
    /// `trackpad-scroll` feature, so that the wheel events of an application without it carry
    /// nothing more than on main.
    #[cfg(feature = "trackpad-scroll")]
    gesture: Option<PointerWheelGesture>,
}

ferro_routed_event_args!(PointerWheelEventArgs: PointerEventArgs);

impl PointerWheelEventArgs {
    /// Creates pointer wheel event args.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        source: impl Into<Nullable<FerroObject>>,
        pointer: Rc<dyn IPointer>,
        root_visual: &Visual,
        root_visual_position: Point,
        timestamp: u64,
        properties: PointerPointProperties,
        modifiers: KeyModifiers,
        delta: Vector,
    ) -> Self {
        Self {
            base: PointerEventArgs::new(
                Some(InputElement::pointer_wheel_changed_event()),
                source,
                pointer,
                Some(root_visual),
                root_visual_position,
                timestamp,
                properties,
                modifiers,
            ),
            delta,
            platform_delta: None,
            #[cfg(feature = "trackpad-scroll")]
            gesture: None,
        }
    }

    /// The amount the wheel was scrolled by.
    #[inline]
    pub fn delta(&self) -> Vector {
        self.delta
    }

    /// Original platform wheel data, when the backend supplies it.
    pub fn platform_delta(&self) -> Option<PlatformWheelDelta> {
        self.platform_delta
    }

    /// Adds original platform wheel data without changing the normalized delta.
    pub fn with_platform_delta(mut self, delta: PlatformWheelDelta) -> Self {
        self.platform_delta = Some(delta);
        self
    }

    /// The scroll gesture of a trackpad the event belongs to, when the backend reports its
    /// phases (macOS, with the `trackpad-scroll` feature); `None` for the wheel of a mouse, and
    /// always `None` without the feature, so that the code that reads it is left out. Not
    /// upstream (#1842).
    #[inline]
    pub fn gesture(&self) -> Option<PointerWheelGesture> {
        #[cfg(feature = "trackpad-scroll")]
        return self.gesture;
        #[cfg(not(feature = "trackpad-scroll"))]
        None
    }

    /// Adds the scroll gesture of a trackpad the event belongs to (the `trackpad-scroll`
    /// feature). Not upstream (#1842).
    #[cfg(feature = "trackpad-scroll")]
    pub fn with_gesture(mut self, gesture: PointerWheelGesture) -> Self {
        self.gesture = Some(gesture);
        self
    }

}
