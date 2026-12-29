use crate::animation::{PlayState, SignedDuration};
use crate::reactive::{IDisposable, IObservable, IObserver, LightweightSubject};
use std::cell::Cell;
use std::rc::Rc;

/// The time of a clock on another time source: what elapsed since the first pulse, without the time spent paused.
#[derive(Default)]
pub(crate) struct ClockTime {
    previous_time: Cell<Option<SignedDuration>>,
    internal_time: Cell<SignedDuration>,
    play_state: Cell<PlayState>,
}

impl ClockTime {
    #[inline]
    pub(crate) fn play_state(&self) -> PlayState {
        self.play_state.get()
    }

    #[inline]
    pub(crate) fn set_play_state(&self, value: PlayState) {
        self.play_state.set(value)
    }

    /// The time runs, and the next pulse is the first.
    pub(crate) fn begin(&self) {
        self.previous_time.set(None);
        self.internal_time.set(SignedDuration::ZERO);
        self.play_state.set(PlayState::Run);
    }

    /// The source had no pulses for a while: what passed up to `system_time` does not count.
    pub(crate) fn leave_out_up_to(&self, system_time: SignedDuration) {
        if let Some(previous_time) = self.previous_time.get() {
            self.previous_time.set(Some(previous_time.max(system_time)));
        }
    }

    /// Goes on to `system_time` of the source; the time of the clock then, `None` while it is paused.
    #[inline]
    pub(crate) fn advance(&self, system_time: SignedDuration) -> Option<SignedDuration> {
        match self.previous_time.replace(Some(system_time)) {
            None => self.internal_time.set(SignedDuration::ZERO),
            Some(_) if self.play_state.get() == PlayState::Pause => return None,
            Some(previous_time) => self.internal_time.set(self.internal_time.get() + (system_time - previous_time)),
        }
        Some(self.internal_time.get())
    }
}

/// The shared implementation of clocks that are driven by another time
/// source: converts the source's time to the time elapsed since this clock's
/// first pulse, not counting the time spent paused.
///
/// The owning clock forwards its source's ticks to [`pulse`](Self::pulse)
/// and supplies what to do when the clock stops.
pub struct ClockBase {
    observable: LightweightSubject<SignedDuration>,
    time: ClockTime,
}

impl Default for ClockBase {
    fn default() -> Self {
        Self::new()
    }
}

impl ClockBase {
    pub fn new() -> Self {
        Self { observable: LightweightSubject::new(), time: ClockTime::default() }
    }

    /// Whether anything is subscribed to the clock.
    pub fn has_subscriptions(&self) -> bool {
        self.observable.has_observers()
    }

    /// The playback state of the clock.
    #[inline]
    pub fn play_state(&self) -> PlayState {
        self.time.play_state()
    }

    /// Sets the playback state of the clock.
    #[inline]
    pub fn set_play_state(&self, value: PlayState) {
        self.time.set_play_state(value)
    }

    /// See [`ClockTime::leave_out_up_to`].
    pub(crate) fn leave_out_up_to(&self, system_time: SignedDuration) {
        self.time.leave_out_up_to(system_time)
    }

    /// Advances the clock to `system_time` and notifies the subscribers.
    /// `stop` runs afterwards if the clock has been stopped.
    pub fn pulse(&self, system_time: SignedDuration, stop: impl FnOnce()) {
        let Some(time) = self.time.advance(system_time) else { return };

        self.observable.on_next(time);

        if self.time.play_state() == PlayState::Stop {
            stop();
        }
    }

    /// Subscribes to the clock's time.
    pub fn subscribe(&self, observer: Rc<dyn IObserver<SignedDuration>>) -> Rc<dyn IDisposable> {
        self.observable.subscribe(observer)
    }
}
