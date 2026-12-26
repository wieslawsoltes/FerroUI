use crate::input::{PlatformWheelDelta, PointerWheelGesture};
use super::raw_input_event_args::raw_input_event_args;
use super::{RawPointerEventArgs, RawPointerEventType};
use crate::input::{IInputDevice, IInputRoot, RawInputModifiers};
use crate::{Point, Vector};
use std::rc::Rc;

/// A raw mouse wheel event.
pub struct RawMouseWheelEventArgs {
    base: RawPointerEventArgs,
    delta: Vector,
    platform_delta: Option<PlatformWheelDelta>,
    /// The scroll gesture of a trackpad the event belongs to (not upstream, #1842); the
    /// `trackpad-scroll` feature, so that the wheel events of an application without it carry
    /// nothing more than on main.
    #[cfg(feature = "trackpad-scroll")]
    gesture: Option<PointerWheelGesture>,
}

raw_input_event_args!(RawMouseWheelEventArgs: RawPointerEventArgs);

impl RawMouseWheelEventArgs {
    /// Creates raw mouse wheel event args.
    pub fn new(
        device: Rc<dyn IInputDevice>,
        timestamp: u64,
        root: Rc<dyn IInputRoot>,
        position: Point,
        delta: Vector,
        input_modifiers: RawInputModifiers,
    ) -> Self {
        Self {
            base: RawPointerEventArgs::new(device, timestamp, root, RawPointerEventType::Wheel, position, input_modifiers),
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

    /// Copies the optional trackpad scroll gesture from a [`PlatformRawWheelEvent`](super::PlatformRawWheelEvent)
    /// when `trackpad-scroll` is enabled; no-op otherwise.
    #[inline]
    pub fn with_platform_wheel_gesture(self, wheel: &super::PlatformRawWheelEvent) -> Self {
        #[cfg(feature = "trackpad-scroll")]
        {
            let mut this = self;
            if let Some(gesture) = wheel.gesture {
                this.gesture = Some(gesture);
            }
            this
        }
        #[cfg(not(feature = "trackpad-scroll"))]
        {
            let _ = wheel;
            self
        }
    }
}
