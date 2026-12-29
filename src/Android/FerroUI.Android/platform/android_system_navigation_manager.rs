//! The system navigation manager of a top-level: the back request of the
//! activity as the back request of the framework, and the predictive back
//! gesture (#1825): its start, progress and cancellation as the back gesture
//! of the framework, and the registration of the back callback of the
//! activity only while the application takes a back, so the system shows its
//! own back to home otherwise.

use crate::i_android_navigation_service::{
    AndroidBackEvent, AndroidBackGesturePhase, AndroidBackRequestedEventArgs, IActivityNavigationService,
};
use ferroui_windowing_contracts::platform::{
    BackGestureEdge, BackGestureTransition, ISystemNavigationManagerImpl, PlatformBackGestureEvent,
    PlatformBackGestureHandler, PlatformBackRequestedEvent,
};
use ferroui_platform_core::{Disposable, IDisposable, Subscription};
use ferroui_platform_core::utilities::HandlerList;
use ferroui_geometry::Point;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type BackRequestedHandlers = Rc<HandlerList<dyn Fn(&Rc<PlatformBackRequestedEvent>)>>;
type GestureHandlers = Rc<HandlerList<dyn Fn(&Rc<PlatformBackGestureEvent>)>>;

/// The handlers of the back gesture, and its last sample.
#[derive(Default)]
struct BackGesture {
    started: GestureHandlers,
    progressed: GestureHandlers,
    cancelled: GestureHandlers,
    /// The last sample of the running gesture, which a cancellation repeats.
    last: Cell<Option<AndroidBackEvent>>,
}

impl BackGesture {
    fn on_event(&self, phase: AndroidBackGesturePhase, event: &AndroidBackEvent) {
        let (handlers, sample) = match phase {
            AndroidBackGesturePhase::Started => {
                self.last.set(Some(*event));
                (&self.started, *event)
            }
            AndroidBackGesturePhase::Progressed => {
                self.last.set(Some(*event));
                (&self.progressed, *event)
            }
            AndroidBackGesturePhase::Cancelled => (&self.cancelled, self.last.take().unwrap_or(*event)),
        };
        let e = Rc::new(back_gesture_event_args(&sample));
        for (_, handler) in handlers.snapshot().iter() {
            handler(&e);
        }
    }
}

/// The arguments of the framework for a sample of the predictive back gesture: the touch is
/// already in device-independent pixels of the window; a back button (no touch) is at the origin
/// with no edge.
pub(crate) fn back_gesture_event_args(event: &AndroidBackEvent) -> PlatformBackGestureEvent {
    let has_touch = event.touch_x.is_finite() && event.touch_y.is_finite();
    let position = if has_touch {
        Point::new(f64::from(event.touch_x), f64::from(event.touch_y))
    } else {
        Point::default()
    };
    let edge = match event.swipe_edge {
        AndroidBackEvent::EDGE_LEFT if has_touch => BackGestureEdge::Left,
        AndroidBackEvent::EDGE_RIGHT if has_touch => BackGestureEdge::Right,
        _ => BackGestureEdge::None,
    };
    PlatformBackGestureEvent::new(f64::from(event.progress), position, edge)
}

fn subscribe(handlers: &GestureHandlers, handler: PlatformBackGestureHandler) -> Rc<dyn IDisposable> {
    let token = handlers.add(handler);
    let handlers = handlers.clone();
    Disposable::create(move || {
        handlers.remove(token);
    })
}

pub struct AndroidSystemNavigationManagerImpl {
    back_requested: BackRequestedHandlers,
    gesture: Rc<BackGesture>,
    navigation_service: Option<Rc<dyn IActivityNavigationService>>,
    /// The subscriptions to the navigation service (`BackRequested +=`, the back gesture).
    subscription: RefCell<Option<Subscription>>,
    gesture_subscription: RefCell<Option<Subscription>>,
}

impl AndroidSystemNavigationManagerImpl {
    pub fn new(navigation_service: Option<Rc<dyn IActivityNavigationService>>) -> Rc<Self> {
        let back_requested: BackRequestedHandlers = Rc::new(HandlerList::new());
        let gesture = Rc::new(BackGesture::default());
        let subscription = navigation_service.as_ref().map(|navigation_service| {
            let back_requested = back_requested.clone();
            navigation_service.back_requested(Rc::new(move |e: &AndroidBackRequestedEventArgs| {
                Self::on_back_requested(&back_requested, e);
            }))
        });
        let gesture_subscription = navigation_service.as_ref().map(|navigation_service| {
            let gesture = gesture.clone();
            navigation_service.back_gesture(Rc::new(move |phase: AndroidBackGesturePhase, event: &AndroidBackEvent| {
                gesture.on_event(phase, event)
            }))
        });
        Rc::new(Self {
            back_requested,
            gesture,
            navigation_service,
            subscription: RefCell::new(subscription.map(Subscription::new)),
            gesture_subscription: RefCell::new(gesture_subscription.map(Subscription::new)),
        })
    }

    fn on_back_requested(back_requested: &BackRequestedHandlers, e: &AndroidBackRequestedEventArgs) {
        let event = Rc::new(PlatformBackRequestedEvent::new());

        for (_, handler) in back_requested.snapshot().iter() {
            handler(&event);
        }

        e.set_handled(event.handled());
    }
}

impl ISystemNavigationManagerImpl for AndroidSystemNavigationManagerImpl {
    fn back_requested(&self, handler: Rc<dyn Fn(&Rc<PlatformBackRequestedEvent>)>) -> Rc<dyn IDisposable> {
        let token = self.back_requested.add(handler);
        let back_requested = self.back_requested.clone();
        Disposable::create(move || {
            back_requested.remove(token);
        })
    }

    fn back_gesture_started(&self, handler: PlatformBackGestureHandler) -> Rc<dyn IDisposable> {
        subscribe(&self.gesture.started, handler)
    }

    fn back_gesture_progressed(&self, handler: PlatformBackGestureHandler) -> Rc<dyn IDisposable> {
        subscribe(&self.gesture.progressed, handler)
    }

    fn back_gesture_cancelled(&self, handler: PlatformBackGestureHandler) -> Rc<dyn IDisposable> {
        subscribe(&self.gesture.cancelled, handler)
    }

    /// With `true` the activity registers an `OnBackAnimationCallback` (API 34), which reports the
    /// gesture; with `false` an `OnBackInvokedCallback`, which reports the completion only.
    fn set_is_back_gesture_enabled(&self, enabled: bool) {
        if let Some(navigation_service) = &self.navigation_service {
            navigation_service.set_follows_back_gesture(enabled);
        }
    }

    /// The predictive back of Android: the page shrinks and moves toward the far edge.
    fn back_gesture_transition(&self) -> BackGestureTransition {
        BackGestureTransition::ScaleAndSlide
    }

    /// An activity registers its back callback only while the application takes a back.
    fn needs_can_go_back(&self) -> bool {
        self.navigation_service.is_some()
    }

    fn set_can_go_back(&self, can_go_back: bool) {
        if let Some(navigation_service) = &self.navigation_service {
            navigation_service.set_takes_back(can_go_back);
        }
    }
}

impl IDisposable for AndroidSystemNavigationManagerImpl {
    fn dispose(&self) {
        let subscription = self.subscription.borrow_mut().take();
        if let Some(subscription) = subscription {
            subscription.dispose();
        }
        let subscription = self.gesture_subscription.borrow_mut().take();
        if let Some(subscription) = subscription {
            subscription.dispose();
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no tests of the manager.
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct Service {
        handlers: Rc<HandlerList<dyn Fn(&AndroidBackRequestedEventArgs)>>,
        gesture: Rc<HandlerList<dyn Fn(AndroidBackGesturePhase, &AndroidBackEvent)>>,
        takes_back: Cell<Option<bool>>,
        follows: Cell<Option<bool>>,
    }

    impl Service {
        /// The back button: whether the request was handled.
        fn back(&self) -> bool {
            let e = AndroidBackRequestedEventArgs::new();
            for (_, handler) in self.handlers.snapshot().iter() {
                handler(&e);
            }
            e.handled()
        }

        fn gesture(&self, phase: AndroidBackGesturePhase, event: AndroidBackEvent) {
            for (_, handler) in self.gesture.snapshot().iter() {
                handler(phase, &event);
            }
        }
    }

    impl IActivityNavigationService for Service {
        fn back_requested(&self, handler: Rc<dyn Fn(&AndroidBackRequestedEventArgs)>) -> Rc<dyn IDisposable> {
            let token = self.handlers.add(handler);
            let handlers = self.handlers.clone();
            Disposable::create(move || {
                handlers.remove(token);
            })
        }

        fn back_gesture(
            &self,
            handler: Rc<dyn Fn(AndroidBackGesturePhase, &AndroidBackEvent)>,
        ) -> Rc<dyn IDisposable> {
            let token = self.gesture.add(handler);
            let gesture = self.gesture.clone();
            Disposable::create(move || {
                gesture.remove(token);
            })
        }

        fn set_takes_back(&self, takes_back: bool) {
            self.takes_back.set(Some(takes_back));
        }

        fn set_follows_back_gesture(&self, follows: bool) {
            self.follows.set(Some(follows));
        }
    }

    fn sample(progress: f32, x: f32, edge: i32) -> AndroidBackEvent {
        AndroidBackEvent { progress, touch_x: x, touch_y: 300.0, swipe_edge: edge }
    }

    /// Records the samples a handler of the framework receives.
    fn record(samples: &Rc<RefCell<Vec<(f64, Point, BackGestureEdge)>>>) -> PlatformBackGestureHandler {
        let samples = samples.clone();
        Rc::new(move |e: &Rc<PlatformBackGestureEvent>| samples.borrow_mut().push((e.progress(), e.position(), e.edge())))
    }

    #[test]
    fn a_back_request_of_the_activity_is_handled_when_a_handler_of_the_framework_handles_it() {
        let service = Rc::new(Service::default());
        let manager = AndroidSystemNavigationManagerImpl::new(Some(service.clone()));

        // Nobody listens: not handled.
        assert!(!service.back());

        let (seen, handle) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(true)));
        let subscription = manager.back_requested(Rc::new({
            let (seen, handle) = (seen.clone(), handle.clone());
            move |e: &Rc<PlatformBackRequestedEvent>| {
                seen.set(seen.get() + 1);
                e.set_handled(handle.get());
            }
        }));
        assert!(service.back());
        handle.set(false);
        assert!(!service.back());
        assert_eq!(seen.get(), 2);

        subscription.dispose();
        service.back();
        assert_eq!(seen.get(), 2);
    }

    #[test]
    fn a_disposed_manager_no_longer_listens_and_one_without_a_service_never_does() {
        let service = Rc::new(Service::default());
        let manager = AndroidSystemNavigationManagerImpl::new(Some(service.clone()));
        let seen = Rc::new(Cell::new(0));
        let _subscription = manager.back_requested(Rc::new({
            let seen = seen.clone();
            move |_: &Rc<PlatformBackRequestedEvent>| seen.set(seen.get() + 1)
        }));
        manager.dispose();
        manager.dispose();
        service.back();
        assert_eq!(seen.get(), 0);
        assert!(service.handlers.is_empty());

        let without = AndroidSystemNavigationManagerImpl::new(None);
        let _subscription = without.back_requested(Rc::new(|_: &Rc<PlatformBackRequestedEvent>| {}));
        without.dispose();
    }

    #[test]
    fn the_predictive_back_gesture_reaches_the_framework() {
        let service = Rc::new(Service::default());
        let manager = AndroidSystemNavigationManagerImpl::new(Some(service.clone()));
        let (started, progressed, cancelled) =
            (Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(Vec::new())));
        let _started = manager.back_gesture_started(record(&started));
        let _progressed = manager.back_gesture_progressed(record(&progressed));
        let _cancelled = manager.back_gesture_cancelled(record(&cancelled));

        service.gesture(AndroidBackGesturePhase::Started, sample(0.0, 4.0, AndroidBackEvent::EDGE_LEFT));
        service.gesture(AndroidBackGesturePhase::Progressed, sample(0.25, 60.0, AndroidBackEvent::EDGE_LEFT));
        service.gesture(AndroidBackGesturePhase::Progressed, sample(0.5, 120.0, AndroidBackEvent::EDGE_LEFT));
        service.gesture(AndroidBackGesturePhase::Cancelled, AndroidBackEvent::default());

        assert_eq!(*started.borrow(), [(0.0, Point::new(4.0, 300.0), BackGestureEdge::Left)]);
        assert_eq!(
            *progressed.borrow(),
            [
                (0.25, Point::new(60.0, 300.0), BackGestureEdge::Left),
                (0.5, Point::new(120.0, 300.0), BackGestureEdge::Left),
            ]
        );
        // The cancellation repeats the last sample.
        assert_eq!(*cancelled.borrow(), [(0.5, Point::new(120.0, 300.0), BackGestureEdge::Left)]);

        // From the right edge; a cancellation without a sample before it is at the origin.
        service.gesture(AndroidBackGesturePhase::Started, sample(0.0, 400.0, AndroidBackEvent::EDGE_RIGHT));
        assert_eq!(started.borrow()[1].2, BackGestureEdge::Right);
        service.gesture(AndroidBackGesturePhase::Cancelled, AndroidBackEvent::default());
        service.gesture(AndroidBackGesturePhase::Cancelled, AndroidBackEvent::default());
        assert_eq!(cancelled.borrow()[2], (0.0, Point::default(), BackGestureEdge::Left));

        manager.dispose();
        service.gesture(AndroidBackGesturePhase::Started, sample(0.0, 4.0, AndroidBackEvent::EDGE_LEFT));
        assert_eq!(started.borrow().len(), 2);
        assert!(service.gesture.is_empty());
    }

    #[test]
    fn a_back_button_has_no_position_and_no_edge() {
        let button = AndroidBackEvent {
            progress: 0.3,
            touch_x: f32::NAN,
            touch_y: f32::NAN,
            swipe_edge: AndroidBackEvent::EDGE_NONE,
        };
        let e = back_gesture_event_args(&button);
        let expected = (f64::from(0.3f32), Point::default(), BackGestureEdge::None);
        assert_eq!((e.progress(), e.position(), e.edge()), expected);

        // A touch without a known edge, and a progress past the end.
        let e = back_gesture_event_args(&AndroidBackEvent { progress: 1.5, touch_x: 1.0, touch_y: 2.0, swipe_edge: 7 });
        assert_eq!((e.progress(), e.position(), e.edge()), (1.0, Point::new(1.0, 2.0), BackGestureEdge::None));
    }

    #[test]
    fn the_activity_hears_whether_the_application_takes_a_back_and_follows_the_gesture() {
        let service = Rc::new(Service::default());
        let manager = AndroidSystemNavigationManagerImpl::new(Some(service.clone()));
        assert!(manager.needs_can_go_back());
        assert_eq!(manager.back_gesture_transition(), BackGestureTransition::ScaleAndSlide);

        manager.set_can_go_back(true);
        assert_eq!(service.takes_back.get(), Some(true));
        manager.set_can_go_back(false);
        assert_eq!(service.takes_back.get(), Some(false));

        manager.set_is_back_gesture_enabled(false);
        assert_eq!(service.follows.get(), Some(false));
        manager.set_is_back_gesture_enabled(true);
        assert_eq!(service.follows.get(), Some(true));

        // A top level that is not an activity has nothing to register.
        let without = AndroidSystemNavigationManagerImpl::new(None);
        assert!(!without.needs_can_go_back());
        without.set_can_go_back(true);
        without.set_is_back_gesture_enabled(true);
    }
}
