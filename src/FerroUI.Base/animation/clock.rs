use crate::animation::{ClockBase, IClock, IGlobalClock, PlayState, SignedDuration};
use crate::reactive::{IDisposable, IObservable, IObserver, ObservableError, Subscription};
use crate::{FerroLocator, LocatorExtensions};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// A clock that runs on another clock: its time starts at zero on the first
/// tick of the parent after it was created, and stands still while it is
/// paused.
///
/// The clock subscribes to its parent when it is created, whether or not
/// anything is subscribed to it, and unsubscribes on the first tick after
/// its play state was set to [`PlayState::Stop`].
pub struct Clock {
    base: ClockBase,
    parent: Weak<dyn IClock>,
    parent_subscription: RefCell<Option<Subscription>>,
}

struct ParentObserver(Rc<Clock>);

impl IObserver<SignedDuration> for ParentObserver {
    fn on_next(&self, value: SignedDuration) {
        let clock = &self.0;
        clock.base.pulse(value, || clock.stop());
    }

    fn on_error(&self, _error: ObservableError) {}

    fn on_completed(&self) {}
}

impl Clock {
    /// The global clock: the `dyn IGlobalClock` service.
    ///
    /// Panics when no global clock is registered.
    pub fn global_clock() -> Rc<dyn IClock> {
        FerroLocator::current().get_required_service::<dyn IGlobalClock>()
    }

    /// Creates a clock that runs on the global clock.
    pub fn new() -> Rc<Clock> {
        Self::with_parent(&Self::global_clock())
    }

    /// Creates a clock that runs on `parent`.
    pub fn with_parent(parent: &Rc<dyn IClock>) -> Rc<Clock> {
        let clock = Rc::new(Clock {
            base: ClockBase::new(),
            parent: Rc::downgrade(parent),
            parent_subscription: RefCell::new(None),
        });
        let subscription = parent.subscribe(Rc::new(ParentObserver(clock.clone())));
        *clock.parent_subscription.borrow_mut() = Some(Subscription::new(subscription));
        clock
    }

    fn stop(&self) {
        let subscription = self.parent_subscription.borrow_mut().take();
        if let Some(subscription) = subscription {
            subscription.dispose();
        }
    }
}

impl IObservable<SignedDuration> for Clock {
    fn subscribe(&self, observer: Rc<dyn IObserver<SignedDuration>>) -> Rc<dyn IDisposable> {
        self.base.subscribe(observer)
    }
}

impl IClock for Clock {
    fn play_state(&self) -> PlayState {
        self.base.play_state()
    }

    fn set_play_state(&self, value: PlayState) {
        let was_paused = self.base.play_state() == PlayState::Pause;
        self.base.set_play_state(value);
        let is_paused = value == PlayState::Pause;
        // A clock that stopped left its parent: there is nothing to say about it any more.
        if is_paused == was_paused || self.parent_subscription.borrow().is_none() {
            return;
        }
        let Some(parent) = self.parent.upgrade() else { return };
        if is_paused {
            parent.subscriber_rests();
        } else if let Some(time) = parent.subscriber_goes_on() {
            self.base.leave_out_up_to(time);
        }
    }
}
