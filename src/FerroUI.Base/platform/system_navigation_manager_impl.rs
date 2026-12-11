use crate::interactivity::RoutedEventArgs;
use crate::reactive::{Disposable, IDisposable};
use crate::{ferro_routed_event_args, Point};
use std::rc::Rc;

/// The edge of the window a back gesture started from (`BackEventCompat.EDGE_LEFT`,
/// `EDGE_RIGHT` and `EDGE_NONE` of Android).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BackGestureEdge {
    /// The gesture started at the left edge: the page moves to the right.
    #[default]
    Left,
    /// The gesture started at the right edge: the page moves to the left.
    Right,
    /// The gesture has no edge (a back button that reports its progress).
    None,
}

/// How the platform shows the way back while a back gesture runs; the `Frame` of the controls
/// draws it with composition transforms of its pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BackGestureTransition {
    /// The page follows the finger and the previous page moves in from a third of the width
    /// behind it (the interactive pop of a navigation controller on iOS).
    #[default]
    Slide,
    /// The page shrinks to 90 % and moves toward the far edge over the previous page (the
    /// predictive back of Android).
    ScaleAndSlide,
}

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

/// A handler of the events of a back gesture.
pub type BackGestureHandler = Rc<dyn Fn(&Rc<BackGestureEventArgs>)>;

/// The system navigation of a platform: tells when the user asks to go back
/// (a hardware or system back button, a back gesture).
///
/// A platform with an interactive back gesture (predictive back on Android, the edge swipe on
/// iOS) also reports the gesture while it runs: it starts, progresses and is cancelled, or it
/// completes with [`back_requested`](Self::back_requested). The methods of the gesture have
/// defaults for a platform without one.
pub trait ISystemNavigationManagerImpl {
    /// Occurs when a back navigation has been requested. The handler
    /// receives the event arguments of the request; marking them as handled
    /// tells the platform that the request has been dealt with.
    ///
    /// The arguments are shared so that a handler can pass them on to a
    /// routed event raised through the dispatcher.
    ///
    /// Disposing the returned value removes the handler.
    fn back_requested(&self, handler: Rc<dyn Fn(&Rc<RoutedEventArgs>)>) -> Rc<dyn IDisposable>;

    /// Occurs when a back gesture starts (`onBackStarted`). Marking the arguments as handled
    /// tells the platform that the application shows the way back itself.
    ///
    /// Disposing the returned value removes the handler.
    fn back_gesture_started(&self, handler: BackGestureHandler) -> Rc<dyn IDisposable> {
        let _ = handler;
        Disposable::empty()
    }

    /// Occurs when a running back gesture moves (`onBackProgressed`).
    ///
    /// Disposing the returned value removes the handler.
    fn back_gesture_progressed(&self, handler: BackGestureHandler) -> Rc<dyn IDisposable> {
        let _ = handler;
        Disposable::empty()
    }

    /// Occurs when a running back gesture is cancelled (`onBackCancelled`): the user let go
    /// before going back. The arguments repeat the last sample.
    ///
    /// Disposing the returned value removes the handler.
    fn back_gesture_cancelled(&self, handler: BackGestureHandler) -> Rc<dyn IDisposable> {
        let _ = handler;
        Disposable::empty()
    }

    /// Whether the application follows the back gesture of the platform interactively
    /// (`SystemNavigationManager.IsBackGestureEnabled` of its top level). With `false` the
    /// platform reports only the completion, as before; a platform without a back gesture
    /// ignores it.
    fn set_is_back_gesture_enabled(&self, enabled: bool) {
        let _ = enabled;
    }

    /// How the platform shows the way back while a back gesture runs.
    fn back_gesture_transition(&self) -> BackGestureTransition {
        BackGestureTransition::Slide
    }

    /// Whether the platform needs to know when the application can take a back (Android, where
    /// the system shows its own back to home only while the application takes none). With
    /// `true` the top level reports it with [`set_can_go_back`](Self::set_can_go_back) after
    /// each layout pass; `false`, the default, costs nothing. A FerroUI addition (#1825).
    fn needs_can_go_back(&self) -> bool {
        false
    }

    /// Whether the application can take a back now: the top level has a `BackRequested` handler,
    /// or a navigation control of it that follows the back of the platform can go back. Called
    /// once when the top level connects and then for each change, on the UI thread.
    fn set_can_go_back(&self, can_go_back: bool) {
        let _ = can_go_back;
    }
}
