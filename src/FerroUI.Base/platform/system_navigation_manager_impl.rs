use crate::interactivity::RoutedEventArgs;
use crate::{ferro_routed_event_args, Point};
use std::rc::Rc;

pub use ferroui_windowing_contracts::platform::{
    BackGestureEdge, BackGestureTransition, ISystemNavigationManagerImpl, PlatformBackGestureEvent,
    PlatformBackGestureHandler, PlatformBackRequestedEvent,
};

/// The arguments of the progress of a back gesture of the platform (`BackGestureStarted`,
/// `BackGestureProgressed` and `BackGestureCancelled` of a top level; Android's
/// `BackEventCompat`). The completion of the gesture is `BackRequested`.
#[derive(Clone)]
pub struct BackGestureEventArgs {
    base: RoutedEventArgs,
    progress: f64,
    position: Point,
    edge: BackGestureEdge,
}

ferro_routed_event_args!(BackGestureEventArgs: RoutedEventArgs);

impl std::fmt::Debug for BackGestureEventArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BackGestureEventArgs")
            .field("progress", &self.progress)
            .field("position", &self.position)
            .field("edge", &self.edge)
            .field("handled", &self.handled())
            .finish()
    }
}

impl BackGestureEventArgs {
    /// Creates the arguments of a sample of a back gesture; `progress` is clamped to `0..=1`.
    pub fn new(progress: f64, position: Point, edge: BackGestureEdge) -> Self {
        let progress = if progress.is_nan() { 0.0 } else { progress.clamp(0.0, 1.0) };
        Self { base: RoutedEventArgs::new(), progress, position, edge }
    }

    /// How far the gesture went, from 0 (it started) to 1 (as far as it goes).
    pub fn progress(&self) -> f64 {
        self.progress
    }

    /// The position of the touch, in device-independent pixels of the top level.
    pub fn position(&self) -> Point {
        self.position
    }

    /// The edge the gesture started from.
    pub fn edge(&self) -> BackGestureEdge {
        self.edge
    }
}

/// A handler of the routed UI events of a back gesture.
pub type BackGestureHandler = Rc<dyn Fn(&Rc<BackGestureEventArgs>)>;
