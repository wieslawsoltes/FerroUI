use super::{IStyleActivator, IStyleActivatorSink};
use crate::utilities::OptionCell;
use std::cell::Cell;
use std::rc::Weak;

/// The state shared by all style activators.
#[derive(Default)]
pub(crate) struct StyleActivatorBase {
    sink: OptionCell<Weak<dyn IStyleActivatorSink>>,
    value: Cell<Option<bool>>,
    /// What the last look at the values of the element saw.
    seen: Cell<Option<bool>>,
}

impl StyleActivatorBase {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn is_subscribed(&self) -> bool {
        self.sink.is_some()
    }

    /// The first value it had is the last known one.
    #[inline]
    fn record(&self, value: bool) {
        if self.value.get().is_none() {
            self.value.set(Some(value));
        }
    }
}

/// Base class for implementations of [`IStyleActivator`].
pub(crate) trait StyleActivator: 'static {
    fn base(&self) -> &StyleActivatorBase;

    /// Evaluates the activation state.
    ///
    /// This method should read directly from its inputs and not rely on any
    /// subscriptions to fire in order to be up-to-date.
    fn evaluate_is_active(&self) -> bool;

    /// Has the activators this one is made of know what a look sees ([`IStyleActivator::look`]), and gives what they
    /// make this one: an evaluation would read them again and find the same. `None` for one made of no activators.
    fn look_at_sources(&self) -> Option<bool> {
        None
    }

    /// Whether the activator is told of each change of what it depends on, so that what it saw last holds until then.
    fn hears_every_change(&self) -> bool {
        false
    }

    /// Called in response to a subscription to allow the activator to
    /// subscribe to its inputs.
    fn initialize(&self);

    /// Called in response to an unsubscription to allow the activator to
    /// unsubscribe from its inputs.
    fn deinitialize(&self);

    /// Evaluates the activation state, recording it as the last known value
    /// if there is none yet.
    fn evaluate_and_record(&self) -> bool {
        let value = self.evaluate_is_active();
        self.base().record(value);
        value
    }

    /// Called from a derived class when the activation state should be
    /// re-evaluated and the subscriber notified of any change. Returns the
    /// evaluated active state.
    fn reevaluate_is_active(&self) -> bool {
        let value = self.evaluate_is_active();
        self.is_active_now(value);
        value
    }

    /// [`reevaluate_is_active`](Self::reevaluate_is_active) for whoever knows what an evaluation gives now.
    fn is_active_now(&self, value: bool) {
        let base = self.base();
        base.record(value);
        // Deviation (DEVIATIONS.md, Styling): also when a look saw another value since.
        if Some(value) != base.value.get() || base.seen.get().is_some_and(|seen| seen != value) {
            base.value.set(Some(value));
            base.seen.set(base.seen.get().map(|_| value));
            let sink = base.sink.get();
            if let Some(sink) = sink.and_then(|s| s.upgrade()) {
                sink.on_next(value);
            }
        }
    }
}

impl<T: StyleActivator> IStyleActivator for T {
    #[inline]
    fn is_subscribed(&self) -> bool {
        self.base().is_subscribed()
    }

    fn get_is_active(&self) -> bool {
        self.evaluate_and_record()
    }

    fn look(&self) -> bool {
        let value = match self.look_at_sources() {
            // `evaluate_and_record` with the value of the sources just looked at.
            Some(value) => {
                self.base().record(value);
                value
            }
            None => self.evaluate_and_record(),
        };
        self.base().seen.set(Some(value));
        value
    }

    #[inline]
    fn kept(&self) -> Option<bool> {
        self.base().seen.get().filter(|_| self.hears_every_change())
    }

    fn subscribe(&self, sink: Weak<dyn IStyleActivatorSink>) {
        if self.base().is_subscribed() {
            panic!("StyleActivator is already subscribed.");
        }
        self.initialize();
        self.base().sink.set(Some(sink));
    }

    fn unsubscribe(&self, sink: &Weak<dyn IStyleActivatorSink>) {
        // `None` without a sink, and otherwise whether the sink is the one given.
        let is_subscribed = self.base().sink.with(|current| {
            current.map(|current| std::ptr::addr_eq(current.as_ptr(), sink.as_ptr()))
        });
        match is_subscribed {
            None => return,
            Some(false) => panic!("StyleActivatorSink is not subscribed."),
            Some(true) => {}
        }
        self.base().sink.set(None);
        self.deinitialize();
    }

    fn dispose(&self) {
        self.base().sink.set(None);
        self.deinitialize();
    }
}
