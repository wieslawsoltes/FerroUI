//! The back button of an activity, as a service: who raises the request,
//! and the arguments of it.

use ferroui_base::reactive::{Disposable, IDisposable};
use std::cell::Cell;
use std::rc::Rc;

pub trait IActivityNavigationService {
    /// Raised when the user asks to go back.
    ///
    /// Disposing the returned value removes the handler.
    fn back_requested(&self, handler: Rc<dyn Fn(&AndroidBackRequestedEventArgs)>) -> Rc<dyn IDisposable>;

    /// Raised while a predictive back gesture runs (API 34): it starts, moves or is cancelled; the
    /// completion is [`back_requested`](Self::back_requested). Not from the reference (#1825).
    ///
    /// Disposing the returned value removes the handler.
    fn back_gesture(&self, handler: Rc<dyn Fn(AndroidBackGesturePhase, &AndroidBackEvent)>) -> Rc<dyn IDisposable> {
        let _ = handler;
        Disposable::empty()
    }

    /// Whether the application takes a back now. While it takes none the activity registers no
    /// back callback, so the system shows its own back to home (API 33). Not from the reference
    /// (#1825).
    fn set_takes_back(&self, takes_back: bool) {
        let _ = takes_back;
    }

    /// Whether the application follows the predictive back gesture (its start, progress and
    /// cancellation, API 34) or takes only the completed back. Not from the reference (#1825).
    fn set_follows_back_gesture(&self, follows: bool) {
        let _ = follows;
    }
}

#[derive(Default)]
pub struct AndroidBackRequestedEventArgs {
    handled: Cell<bool>,
}

impl AndroidBackRequestedEventArgs {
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

/// The moment of a predictive back gesture (`OnBackAnimationCallback`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AndroidBackGesturePhase {
    /// `onBackStarted`.
    Started,
    /// `onBackProgressed`.
    Progressed,
    /// `onBackCancelled`.
    Cancelled,
}

/// A sample of a predictive back gesture (`BackEvent`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AndroidBackEvent {
    /// `getProgress()`: 0 to 1.
    pub progress: f32,
    /// `getTouchX()` and `getTouchY()` in device-independent pixels of the window; not a number
    /// for a back button.
    pub touch_x: f32,
    pub touch_y: f32,
    /// `getSwipeEdge()`: [`EDGE_LEFT`](Self::EDGE_LEFT), [`EDGE_RIGHT`](Self::EDGE_RIGHT) or
    /// [`EDGE_NONE`](Self::EDGE_NONE).
    pub swipe_edge: i32,
}

impl AndroidBackEvent {
    /// `BackEvent.EDGE_LEFT`.
    pub const EDGE_LEFT: i32 = 0;
    /// `BackEvent.EDGE_RIGHT`.
    pub const EDGE_RIGHT: i32 = 1;
    /// `BackEvent.EDGE_NONE` (API 36): a back button that reports its progress.
    pub const EDGE_NONE: i32 = 2;
}

/// The back callback an activity registers with its window (`FerroActivity.setBackCallback` of
/// the Java layer; #1825). The numbers are the constants of the Java activity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub(crate) enum BackCallbackKind {
    /// None: the system takes the back and shows its own animation (back to home, the previous
    /// activity).
    #[default]
    None = 0,
    /// An `OnBackInvokedCallback`: the application takes the completed back.
    Invoked = 1,
    /// An `OnBackAnimationCallback`: the application also follows the gesture while it runs.
    Animated = 2,
}

/// The registration rule of the back callback: an activity of API 33 and later registers one only
/// while it is started and the application takes a back (a `BackRequested` handler, or a
/// navigation control that can go back); from API 34 the callback follows the gesture when the
/// application does (`SystemNavigationManager.IsBackGestureEnabled`). Below API 33 the back
/// arrives through `onBackPressed` and nothing is registered.
pub(crate) fn back_callback_kind(
    api_level: i32,
    started: bool,
    takes_back: bool,
    follows_gesture: bool,
) -> BackCallbackKind {
    if api_level < 33 || !started || !takes_back {
        BackCallbackKind::None
    } else if api_level >= 34 && follows_gesture {
        BackCallbackKind::Animated
    } else {
        BackCallbackKind::Invoked
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which registers its callback for as long as the activity is started.
    use super::*;

    #[test]
    fn nothing_is_registered_below_api_33() {
        for level in [26, 30, 32] {
            assert_eq!(back_callback_kind(level, true, true, true), BackCallbackKind::None);
        }
    }

    #[test]
    fn nothing_is_registered_while_the_application_takes_no_back() {
        for level in [33, 34, 35, 36] {
            assert_eq!(back_callback_kind(level, true, false, true), BackCallbackKind::None);
            assert_eq!(back_callback_kind(level, true, false, false), BackCallbackKind::None);
        }
    }

    #[test]
    fn nothing_is_registered_while_the_activity_is_stopped() {
        assert_eq!(back_callback_kind(36, false, true, true), BackCallbackKind::None);
        assert_eq!(back_callback_kind(33, false, true, false), BackCallbackKind::None);
    }

    #[test]
    fn api_33_takes_the_completed_back_only() {
        assert_eq!(back_callback_kind(33, true, true, true), BackCallbackKind::Invoked);
        assert_eq!(back_callback_kind(33, true, true, false), BackCallbackKind::Invoked);
    }

    #[test]
    fn from_api_34_the_callback_follows_the_gesture_when_the_application_does() {
        for level in [34, 35, 36] {
            assert_eq!(back_callback_kind(level, true, true, true), BackCallbackKind::Animated);
            assert_eq!(back_callback_kind(level, true, true, false), BackCallbackKind::Invoked);
        }
    }
}
