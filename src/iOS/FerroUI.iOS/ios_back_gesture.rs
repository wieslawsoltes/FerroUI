//! The interactive edge swipe back of iOS (#1827): a swipe from the
//! leading edge of the view goes back in a navigation stack of the
//! framework, following the finger, as the interactive pop of a navigation
//! controller does.
//!
//! The view has a `UIScreenEdgePanGestureRecognizer` for both side edges
//! while its top level follows the back gesture
//! (`SystemNavigationManager.IsBackGestureEnabled`, the default). When the
//! recognizer is about to begin, the swipe is offered to the top level as
//! `BackGestureStarted`: it begins only from the leading edge (the left
//! one, the right one in a right-to-left layout) and only when something
//! shows the way back (a `Frame` that can go back, or the application's
//! own handler); otherwise the touches go on to the content as before. The
//! translation of the swipe is the progress (`BackGestureProgressed`, the
//! translation over the width of the view); the release completes the
//! gesture (`BackRequested`) past half the width or when it is flung toward
//! the far edge, and cancels it (`BackGestureCancelled`) otherwise.

use ferroui_windowing_contracts::platform::{
    BackGestureEdge, BackGestureTransition, ISystemNavigationManagerImpl, PlatformBackGestureEvent,
    PlatformBackGestureHandler, PlatformBackRequestedEvent,
};
use ferroui_platform_core::{Disposable, IDisposable};
use ferroui_platform_core::utilities::HandlerList;
use ferroui_geometry::Point;
use std::cell::Cell;
use std::rc::{Rc, Weak};

/// Over this velocity toward the far edge, in points per second, a released
/// swipe goes back whatever its progress; under its opposite it springs
/// back. A FerroUI choice: UIKit does not publish the threshold of its
/// interactive pop.
pub const COMPLETE_VELOCITY: f64 = 300.0;

/// The edge a swipe that starts at `start_x` of a view `width` wide comes
/// from, when it is the leading edge of the layout: the left edge, or the
/// right edge in a right-to-left layout. Nothing for a swipe from the
/// trailing edge.
pub fn leading_edge(start_x: f64, width: f64, right_to_left: bool) -> Option<BackGestureEdge> {
    let from_left = start_x < width / 2.0;
    match (from_left, right_to_left) {
        (true, false) => Some(BackGestureEdge::Left),
        (false, true) => Some(BackGestureEdge::Right),
        _ => None,
    }
}

/// The translation of a swipe from `edge` toward the far edge: positive
/// while the finger moves away from the edge it started at.
fn toward_far_edge(dx: f64, edge: BackGestureEdge) -> f64 {
    match edge {
        BackGestureEdge::Right => -dx,
        BackGestureEdge::Left | BackGestureEdge::None => dx,
    }
}

/// The progress of a swipe from `edge` translated by `translation_x` over a
/// view `width` wide, from 0 to 1.
pub fn progress(translation_x: f64, width: f64, edge: BackGestureEdge) -> f64 {
    if width.is_nan() || width <= 0.0 {
        return 0.0;
    }
    (toward_far_edge(translation_x, edge) / width).clamp(0.0, 1.0)
}

/// Whether a swipe from `edge` released at `progress` with the horizontal
/// velocity `velocity_x` (points per second) goes back: a fling toward the
/// far edge goes back, a fling toward the edge springs back, and a slow
/// release goes back past half the width.
pub fn completes(progress: f64, velocity_x: f64, edge: BackGestureEdge) -> bool {
    let velocity = toward_far_edge(velocity_x, edge);
    if velocity > COMPLETE_VELOCITY {
        true
    } else if velocity < -COMPLETE_VELOCITY {
        false
    } else {
        progress > 0.5
    }
}

type Handlers<T> = Rc<HandlerList<dyn Fn(&Rc<T>)>>;

/// A sample of the running gesture.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sample {
    progress: f64,
    position: Point,
    edge: BackGestureEdge,
}

/// The system navigation of a view: the edge swipe back.
pub struct IosSystemNavigationManager {
    back_requested: Handlers<PlatformBackRequestedEvent>,
    started: Handlers<PlatformBackGestureEvent>,
    progressed: Handlers<PlatformBackGestureEvent>,
    cancelled: Handlers<PlatformBackGestureEvent>,
    /// Whether the top level follows the back gesture.
    enabled: Cell<bool>,
    /// The last sample of the running gesture, while one runs.
    running: Cell<Option<Sample>>,
    #[cfg(target_os = "ios")]
    edge_swipe: uikit::EdgeSwipe,
    me: Weak<Self>,
}

impl IosSystemNavigationManager {
    /// The system navigation of a view; the recognizer is added when the
    /// top level follows the back gesture.
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|me| Self {
            back_requested: Rc::new(HandlerList::new()),
            started: Rc::new(HandlerList::new()),
            progressed: Rc::new(HandlerList::new()),
            cancelled: Rc::new(HandlerList::new()),
            enabled: Cell::new(false),
            running: Cell::new(None),
            #[cfg(target_os = "ios")]
            edge_swipe: uikit::EdgeSwipe::default(),
            me: me.clone(),
        })
    }

    /// Sets the view the recognizer of the swipe is added to.
    #[cfg(target_os = "ios")]
    pub(crate) fn set_view(&self, view: objc2::rc::Weak<crate::ferro_view::FerroView>) {
        self.edge_swipe.set_view(view);
    }

    /// Whether the top level follows the back gesture.
    pub fn is_enabled(&self) -> bool {
        self.enabled.get()
    }

    /// Whether a gesture runs.
    pub fn is_running(&self) -> bool {
        self.running.get().is_some()
    }

    /// A swipe from `edge` at `position` is about to begin: raises
    /// `BackGestureStarted`, and answers whether the swipe begins, which
    /// it does when something handled the start (shows the way back).
    pub fn begin(&self, position: Point, edge: BackGestureEdge) -> bool {
        self.end(false);
        if !self.enabled.get() {
            return false;
        }
        let e = Rc::new(PlatformBackGestureEvent::new(0.0, position, edge));
        for (_, handler) in self.started.snapshot().iter() {
            handler(&e);
        }
        let begins = e.handled();
        if begins {
            self.running.set(Some(Sample { progress: 0.0, position, edge }));
        }
        begins
    }

    /// The edge of the running gesture.
    pub fn edge(&self) -> Option<BackGestureEdge> {
        self.running.get().map(|sample| sample.edge)
    }

    /// The running gesture moved to `progress` at `position`: raises
    /// `BackGestureProgressed`.
    pub fn update(&self, progress: f64, position: Point) {
        let Some(sample) = self.running.get() else { return };
        let sample = Sample { progress, position, ..sample };
        self.running.set(Some(sample));
        let e = Rc::new(PlatformBackGestureEvent::new(progress, position, sample.edge));
        for (_, handler) in self.progressed.snapshot().iter() {
            handler(&e);
        }
    }

    /// The running gesture ended: it completes with `BackRequested`, or is
    /// cancelled with `BackGestureCancelled` (the last sample). Nothing
    /// while no gesture runs.
    pub fn end(&self, complete: bool) {
        let Some(sample) = self.running.take() else { return };
        if complete {
            let e = Rc::new(PlatformBackRequestedEvent::new());
            for (_, handler) in self.back_requested.snapshot().iter() {
                handler(&e);
            }
        } else {
            let e = Rc::new(PlatformBackGestureEvent::new(sample.progress, sample.position, sample.edge));
            for (_, handler) in self.cancelled.snapshot().iter() {
                handler(&e);
            }
        }
    }

    fn subscribe<T: ?Sized + 'static>(list: &Rc<HandlerList<T>>, handler: Rc<T>) -> Rc<dyn IDisposable> {
        let token = list.add(handler);
        let list = list.clone();
        Disposable::create(move || {
            list.remove(token);
        })
    }
}

impl ISystemNavigationManagerImpl for IosSystemNavigationManager {
    fn back_requested(&self, handler: Rc<dyn Fn(&Rc<PlatformBackRequestedEvent>)>) -> Rc<dyn IDisposable> {
        Self::subscribe(&self.back_requested, handler)
    }

    fn back_gesture_started(&self, handler: PlatformBackGestureHandler) -> Rc<dyn IDisposable> {
        Self::subscribe(&self.started, handler)
    }

    fn back_gesture_progressed(&self, handler: PlatformBackGestureHandler) -> Rc<dyn IDisposable> {
        Self::subscribe(&self.progressed, handler)
    }

    fn back_gesture_cancelled(&self, handler: PlatformBackGestureHandler) -> Rc<dyn IDisposable> {
        Self::subscribe(&self.cancelled, handler)
    }

    fn set_is_back_gesture_enabled(&self, enabled: bool) {
        self.enabled.set(enabled);
        if !enabled {
            self.end(false);
        }
        #[cfg(target_os = "ios")]
        self.edge_swipe.set_enabled(&self.me, enabled);
        #[cfg(not(target_os = "ios"))]
        let _ = &self.me;
    }

    fn back_gesture_transition(&self) -> BackGestureTransition {
        BackGestureTransition::Slide
    }
}

#[cfg(target_os = "ios")]
mod uikit {
    use super::{completes, leading_edge, progress, IosSystemNavigationManager};
    use crate::ferro_view::FerroView;
    use crate::input_handler::gesture_recognizer_state;
    use ferroui_geometry::Point;
    use objc2::rc::{Retained, Weak};
    use objc2::runtime::{NSObject, ProtocolObject};
    use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadOnly};
    use objc2_foundation::NSObjectProtocol;
    use objc2_ui_kit::{UIGestureRecognizer, UIGestureRecognizerDelegate, UIRectEdge, UIScreenEdgePanGestureRecognizer};
    use std::cell::RefCell;

    /// The instance variables of the target of the recognizer.
    pub struct BackSwipeTargetIvars {
        manager: std::rc::Weak<IosSystemNavigationManager>,
        view: Weak<FerroView>,
    }

    define_class!(
        // SAFETY: `NSObject` may be subclassed, and the class does not
        // implement `Drop`.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "FerroBackSwipeTarget"]
        #[ivars = BackSwipeTargetIvars]
        pub struct FerroBackSwipeTarget;

        impl FerroBackSwipeTarget {
            /// The action of the recognizer.
            #[unsafe(method(ferroHandleEdgePan:))]
            fn handle_edge_pan(&self, recognizer: &UIScreenEdgePanGestureRecognizer) {
                let (Some(manager), Some(view)) = (self.ivars().manager.upgrade(), self.ivars().view.load()) else {
                    return;
                };
                let Some(edge) = manager.edge() else { return };
                let width = view.bounds().size.width;
                let translation = recognizer.translationInView(Some(&view)).x;
                let location = recognizer.locationInView(Some(&view));
                let position = Point::new(location.x, location.y);
                let progress = progress(translation, width, edge);
                match recognizer.state().0 {
                    gesture_recognizer_state::BEGAN | gesture_recognizer_state::CHANGED => {
                        manager.update(progress, position);
                    }
                    gesture_recognizer_state::ENDED => {
                        manager.update(progress, position);
                        let velocity = recognizer.velocityInView(Some(&view)).x;
                        manager.end(completes(progress, velocity, edge));
                    }
                    gesture_recognizer_state::CANCELLED | gesture_recognizer_state::FAILED => manager.end(false),
                    _ => {}
                }
            }
        }

        unsafe impl NSObjectProtocol for FerroBackSwipeTarget {}

        unsafe impl UIGestureRecognizerDelegate for FerroBackSwipeTarget {
            /// The swipe begins from the leading edge, when something shows
            /// the way back.
            #[unsafe(method(gestureRecognizerShouldBegin:))]
            fn gesture_recognizer_should_begin(&self, recognizer: &UIGestureRecognizer) -> bool {
                if let (Some(manager), Some(view)) = (self.ivars().manager.upgrade(), self.ivars().view.load()) {
                    let location = recognizer.locationInView(Some(&view));
                    let width = view.bounds().size.width;
                    match leading_edge(location.x, width, view.is_right_to_left()) {
                        Some(edge) => manager.begin(Point::new(location.x, location.y), edge),
                        None => false,
                    }
                } else {
                    false
                }
            }
        }
    );

    /// The recognizer of the view and its target, created when the top
    /// level first follows the back gesture.
    #[derive(Default)]
    pub struct EdgeSwipe {
        view: RefCell<Weak<FerroView>>,
        recognizer: RefCell<Option<(Retained<UIScreenEdgePanGestureRecognizer>, Retained<FerroBackSwipeTarget>)>>,
    }

    impl EdgeSwipe {
        /// Sets the view the recognizer is added to.
        pub fn set_view(&self, view: Weak<FerroView>) {
            *self.view.borrow_mut() = view;
        }

        /// Turns the recognizer on or off; the first time it is turned on,
        /// it is created and added to the view.
        pub fn set_enabled(&self, manager: &std::rc::Weak<IosSystemNavigationManager>, enabled: bool) {
            if let Some((recognizer, _)) = &*self.recognizer.borrow() {
                recognizer.setEnabled(enabled);
                return;
            }
            if !enabled {
                return;
            }
            let Some(view) = self.view.borrow().load() else { return };
            let mtm = view.mtm();
            let target = mtm
                .alloc::<FerroBackSwipeTarget>()
                .set_ivars(BackSwipeTargetIvars { manager: manager.clone(), view: Weak::from_retained(&view) });
            // SAFETY: `init` of `NSObject`, on the object that was just
            // allocated and whose instance variables are set.
            let target: Retained<FerroBackSwipeTarget> = unsafe { msg_send![super(target), init] };
            // SAFETY: the target responds to the selector (its class
            // declares `ferroHandleEdgePan:`, which takes the recognizer,
            // the one argument of an action); a recognizer does not retain
            // its target or its delegate, which this value keeps for as
            // long as the recognizer.
            let recognizer = unsafe {
                UIScreenEdgePanGestureRecognizer::initWithTarget_action(
                    mtm.alloc(),
                    Some(&target),
                    Some(sel!(ferroHandleEdgePan:)),
                )
            };
            recognizer.setEdges(UIRectEdge::Left | UIRectEdge::Right);
            recognizer.setDelegate(Some(ProtocolObject::from_ref(&*target)));
            view.addGestureRecognizer(&recognizer);
            *self.recognizer.borrow_mut() = Some((recognizer, target));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn the_swipe_comes_from_the_leading_edge_only() {
        assert_eq!(Some(BackGestureEdge::Left), leading_edge(3.0, 400.0, false));
        assert_eq!(None, leading_edge(397.0, 400.0, false));
        assert_eq!(Some(BackGestureEdge::Right), leading_edge(397.0, 400.0, true));
        assert_eq!(None, leading_edge(3.0, 400.0, true));
    }

    #[test]
    fn the_progress_is_the_translation_toward_the_far_edge_over_the_width() {
        assert_eq!(0.25, progress(100.0, 400.0, BackGestureEdge::Left));
        assert_eq!(0.25, progress(-100.0, 400.0, BackGestureEdge::Right));
        // Back past the edge, or past the far edge, stays within 0 and 1.
        assert_eq!(0.0, progress(-30.0, 400.0, BackGestureEdge::Left));
        assert_eq!(1.0, progress(900.0, 400.0, BackGestureEdge::Left));
        assert_eq!(0.0, progress(30.0, 400.0, BackGestureEdge::Right));
        // A view of no width has no progress.
        assert_eq!(0.0, progress(30.0, 0.0, BackGestureEdge::Left));
    }

    #[test]
    fn a_release_goes_back_past_half_the_width_or_when_flung() {
        // Slow releases: past half goes back.
        assert!(completes(0.6, 0.0, BackGestureEdge::Left));
        assert!(!completes(0.4, 0.0, BackGestureEdge::Left));
        assert!(!completes(0.5, 100.0, BackGestureEdge::Left));
        // A fling toward the far edge goes back from anywhere.
        assert!(completes(0.1, 800.0, BackGestureEdge::Left));
        assert!(completes(0.1, -800.0, BackGestureEdge::Right));
        // A fling toward the edge springs back from anywhere.
        assert!(!completes(0.9, -800.0, BackGestureEdge::Left));
        assert!(!completes(0.9, 800.0, BackGestureEdge::Right));
    }

    /// The events a manager raised, by name.
    fn recorder(manager: &IosSystemNavigationManager) -> (Rc<RefCell<Vec<String>>>, Vec<Rc<dyn IDisposable>>) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let sink = |name: &'static str, handle: bool| {
            let log = log.clone();
            Rc::new(move |e: &Rc<PlatformBackGestureEvent>| {
                log.borrow_mut().push(format!("{name} {:.2}", e.progress()));
                if handle {
                    e.set_handled(true);
                }
            })
        };
        let requested = {
            let log = log.clone();
            Rc::new(move |_: &Rc<PlatformBackRequestedEvent>| log.borrow_mut().push("back".to_string()))
        };
        let subscriptions = vec![
            manager.back_gesture_started(sink("started", true)),
            manager.back_gesture_progressed(sink("progressed", false)),
            manager.back_gesture_cancelled(sink("cancelled", false)),
            manager.back_requested(requested),
        ];
        (log, subscriptions)
    }

    #[test]
    fn a_swipe_starts_progresses_and_goes_back() {
        let manager = IosSystemNavigationManager::new();
        let (log, _subscriptions) = recorder(&manager);
        manager.set_is_back_gesture_enabled(true);

        assert!(manager.begin(Point::new(2.0, 100.0), BackGestureEdge::Left));
        assert_eq!(Some(BackGestureEdge::Left), manager.edge());
        manager.update(0.3, Point::new(120.0, 100.0));
        manager.update(0.7, Point::new(280.0, 100.0));
        manager.end(true);
        assert!(!manager.is_running());
        assert_eq!(vec!["started 0.00", "progressed 0.30", "progressed 0.70", "back"], *log.borrow());
    }

    #[test]
    fn a_cancelled_swipe_repeats_its_last_sample() {
        let manager = IosSystemNavigationManager::new();
        let (log, _subscriptions) = recorder(&manager);
        manager.set_is_back_gesture_enabled(true);

        assert!(manager.begin(Point::new(2.0, 100.0), BackGestureEdge::Left));
        manager.update(0.2, Point::new(80.0, 100.0));
        manager.end(false);
        // Nothing runs any more.
        manager.end(true);
        manager.update(0.5, Point::new(0.0, 0.0));
        assert_eq!(vec!["started 0.00", "progressed 0.20", "cancelled 0.20"], *log.borrow());
    }

    #[test]
    fn a_swipe_nothing_follows_does_not_begin() {
        let manager = IosSystemNavigationManager::new();
        manager.set_is_back_gesture_enabled(true);
        let started = Rc::new(Cell::new(0));
        let count = started.clone();
        let _subscription = manager.back_gesture_started(Rc::new(move |_: &Rc<PlatformBackGestureEvent>| {
            count.set(count.get() + 1);
        }));
        assert!(!manager.begin(Point::new(2.0, 0.0), BackGestureEdge::Left));
        assert_eq!(1, started.get());
        assert!(!manager.is_running());
    }

    #[test]
    fn turning_the_gesture_off_cancels_it_and_keeps_new_ones_from_beginning() {
        let manager = IosSystemNavigationManager::new();
        let (log, _subscriptions) = recorder(&manager);
        // Off until the top level turns it on.
        assert!(!manager.is_enabled());
        assert!(!manager.begin(Point::new(2.0, 0.0), BackGestureEdge::Left));

        manager.set_is_back_gesture_enabled(true);
        assert!(manager.begin(Point::new(2.0, 0.0), BackGestureEdge::Left));
        manager.set_is_back_gesture_enabled(false);
        assert!(!manager.is_running());
        assert!(!manager.begin(Point::new(2.0, 0.0), BackGestureEdge::Left));
        assert_eq!(vec!["started 0.00", "cancelled 0.00"], *log.borrow());
        assert_eq!(BackGestureTransition::Slide, manager.back_gesture_transition());
    }

    #[test]
    fn a_disposed_handler_is_not_called() {
        let manager = IosSystemNavigationManager::new();
        manager.set_is_back_gesture_enabled(true);
        let (log, subscriptions) = recorder(&manager);
        for subscription in subscriptions {
            subscription.dispose();
        }
        assert!(!manager.begin(Point::new(2.0, 0.0), BackGestureEdge::Left));
        assert!(log.borrow().is_empty());
    }
}
