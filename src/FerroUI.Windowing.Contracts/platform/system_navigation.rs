//! UI-agnostic system navigation (back button / predictive back gesture) contracts.

use ferroui_geometry::Point;
use ferroui_platform_core::{Disposable, IDisposable};
use std::cell::Cell;
use std::rc::Rc;

/// The edge of the window a back gesture started from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BackGestureEdge {
    #[default]
    Left,
    Right,
    None,
}

/// How the platform shows the way back while a back gesture runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BackGestureTransition {
    #[default]
    Slide,
    ScaleAndSlide,
}

/// UI-agnostic event payload for a system back navigation request.
#[derive(Clone, Debug, Default)]
pub struct PlatformBackRequestedEvent {
    handled: Cell<bool>,
}

impl PlatformBackRequestedEvent {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn handled(&self) -> bool {
        self.handled.get()
    }

    pub fn set_handled(&self, value: bool) {
        self.handled.set(value);
    }
}

/// UI-agnostic event payload for an interactive system back gesture sample.
#[derive(Clone, Debug)]
pub struct PlatformBackGestureEvent {
    handled: Cell<bool>,
    progress: f64,
    position: Point,
    edge: BackGestureEdge,
}

impl PlatformBackGestureEvent {
    pub fn new(progress: f64, position: Point, edge: BackGestureEdge) -> Self {
        let progress = if progress.is_nan() { 0.0 } else { progress.clamp(0.0, 1.0) };
        Self { handled: Cell::new(false), progress, position, edge }
    }

    pub fn handled(&self) -> bool {
        self.handled.get()
    }

    pub fn set_handled(&self, value: bool) {
        self.handled.set(value);
    }

    pub fn progress(&self) -> f64 {
        self.progress
    }

    pub fn position(&self) -> Point {
        self.position
    }

    pub fn edge(&self) -> BackGestureEdge {
        self.edge
    }
}

/// A handler of UI-agnostic back gesture samples.
pub type PlatformBackGestureHandler = Rc<dyn Fn(&Rc<PlatformBackGestureEvent>)>;

/// The system navigation of a platform: tells when the user asks to go back.
pub trait ISystemNavigationManagerImpl {
    fn back_requested(&self, handler: Rc<dyn Fn(&Rc<PlatformBackRequestedEvent>)>) -> Rc<dyn IDisposable>;

    fn back_gesture_started(&self, handler: PlatformBackGestureHandler) -> Rc<dyn IDisposable> {
        let _ = handler;
        Disposable::empty()
    }

    fn back_gesture_progressed(&self, handler: PlatformBackGestureHandler) -> Rc<dyn IDisposable> {
        let _ = handler;
        Disposable::empty()
    }

    fn back_gesture_cancelled(&self, handler: PlatformBackGestureHandler) -> Rc<dyn IDisposable> {
        let _ = handler;
        Disposable::empty()
    }

    fn set_is_back_gesture_enabled(&self, enabled: bool) {
        let _ = enabled;
    }

    fn back_gesture_transition(&self) -> BackGestureTransition {
        BackGestureTransition::Slide
    }

    fn needs_can_go_back(&self) -> bool {
        false
    }

    fn set_can_go_back(&self, can_go_back: bool) {
        let _ = can_go_back;
    }
}
