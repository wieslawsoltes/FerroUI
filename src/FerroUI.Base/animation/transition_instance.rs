use crate::animation::{IClock, SignedDuration};
use crate::reactive::{SingleSubscriberObservableBase, IDisposable, IObservable, IObserver, ObservableError, Subscription};
use crate::utilities::{HandlerList, MathUtilities};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// Handles the timing and lifetime of a transition: an observable of the
/// progress of the transition, from 0 to 1.
///
/// An addition to the reference, which gives each transition a clock of its own on the clock of the element: the
/// running transitions of a thread are rows of one table for each such clock (`ClockRows`), which the clock ticks
/// once. The time of a row starts at zero on the first tick after it came, as that of a clock of its own would.
pub struct TransitionInstance {
    this: Weak<TransitionInstance>,
    core: SingleSubscriberObservableBase<f64>,
    delay: SignedDuration,
    duration: SignedDuration,
    base_clock: Rc<dyn IClock>,
    /// The time of the clock at the first tick after the transition began.
    first_tick: Cell<Option<SignedDuration>>,
    /// The number of its row while it runs, 0 while it does not.
    row: Cell<u64>,
}

/// The running transitions on one clock: one subscription to the clock for all of them. Each row holds its instance
/// strongly: a running transition stays alive until it completes or is disposed, whether or not its subscription is
/// kept.
struct ClockRows {
    clock: Rc<dyn IClock>,
    rows: HandlerList<TransitionInstance>,
    subscription: RefCell<Option<Subscription>>,
    /// The last row went: the subscription ends with the tick it went in, or with the next one where it was disposed of between two.
    is_ending: Cell<bool>,
}

crate::ferro_thread_local! {
    static TABLE: RefCell<Vec<Rc<ClockRows>>> = const { RefCell::new(Vec::new()) };
}

struct RowsObserver(Weak<ClockRows>);

impl IObserver<SignedDuration> for RowsObserver {
    fn on_next(&self, value: SignedDuration) {
        if let Some(rows) = self.0.upgrade() {
            rows.tick(value);
        }
    }

    fn on_error(&self, error: ObservableError) {
        let Some(rows) = self.0.upgrade() else { return };
        for (_, instance) in rows.rows.snapshot().iter() {
            instance.core.publish_error(error.clone(), || instance.unsubscribed());
        }
    }

    fn on_completed(&self) {
        let Some(rows) = self.0.upgrade() else { return };
        for (_, instance) in rows.rows.snapshot().iter() {
            instance.core.publish_completed(|| instance.unsubscribed());
        }
    }
}

impl ClockRows {
    /// The rows of `clock`, made with their subscription on the first transition.
    fn of(clock: &Rc<dyn IClock>) -> Rc<ClockRows> {
        let known = TABLE.with(|table| table.borrow().iter().find(|rows| Rc::ptr_eq(&rows.clock, clock)).cloned());
        if let Some(rows) = known {
            rows.is_ending.set(false);
            return rows;
        }
        let rows = Rc::new(ClockRows {
            clock: clock.clone(),
            rows: HandlerList::default(),
            subscription: RefCell::new(None),
            is_ending: Cell::new(false),
        });
        TABLE.with(|table| table.borrow_mut().push(rows.clone()));
        let subscription = clock.subscribe(Rc::new(RowsObserver(Rc::downgrade(&rows))));
        *rows.subscription.borrow_mut() = Some(Subscription::new(subscription));
        rows
    }

    /// A tick of the clock: each row that was there when it began goes on, in the order the rows came.
    fn tick(self: &Rc<Self>, time: SignedDuration) {
        for (_, instance) in self.rows.snapshot().iter() {
            if instance.row.get() == 0 {
                continue;
            }
            let elapsed = match instance.first_tick.get() {
                Some(first) => time - first,
                None => {
                    instance.first_tick.set(Some(time));
                    SignedDuration::ZERO
                }
            };
            instance.timer_tick(elapsed);
        }
        if self.rows.is_empty() && self.is_ending.get() {
            let subscription = self.subscription.borrow_mut().take();
            TABLE.with(|table| table.borrow_mut().retain(|rows| !Rc::ptr_eq(rows, self)));
            if let Some(subscription) = subscription {
                subscription.dispose();
            }
        }
    }

    fn remove(&self, row: u64) {
        self.rows.remove(row);
        if self.rows.is_empty() {
            self.is_ending.set(true);
        }
    }
}

impl TransitionInstance {
    /// Creates the progress of a transition that runs on `clock`, starts
    /// after `delay` and takes `duration`.
    pub fn new(clock: Rc<dyn IClock>, delay: SignedDuration, duration: SignedDuration) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            core: SingleSubscriberObservableBase::new(),
            delay,
            duration,
            base_clock: clock,
            first_tick: Cell::new(None),
            row: Cell::new(0),
        })
    }

    fn timer_tick(&self, t: SignedDuration) {
        // [<------------- normalizedTotalDur ------------------>]
        // [<---- Delay ---->][<---------- Duration ------------>]
        //                   ^- normalizedDelayEnd
        //                    [<----   normalizedInterpVal   --->]

        let normalized_interp_val;

        if t < self.delay {
            normalized_interp_val = 0.0;
        } else if MathUtilities::are_close(self.duration.total_seconds(), 0.0) {
            normalized_interp_val = 1.0;
        } else {
            let normalized_total_dur = self.delay + self.duration;
            let normalized_delay_end = self.delay.total_seconds() / normalized_total_dur.total_seconds();
            let normalized_presentation_time = t.total_seconds() / normalized_total_dur.total_seconds();

            if normalized_presentation_time < normalized_delay_end
                || MathUtilities::are_close(normalized_presentation_time, normalized_delay_end)
            {
                normalized_interp_val = 0.0;
            } else {
                normalized_interp_val =
                    (t.total_seconds() - self.delay.total_seconds()) / self.duration.total_seconds();
            }
        }

        // Clamp interpolation value.
        if normalized_interp_val >= 1.0 || normalized_interp_val < 0.0 {
            self.core.publish_next(1.0);
            self.core.publish_completed(|| self.unsubscribed());
        } else {
            self.core.publish_next(normalized_interp_val);
        }
    }

    fn unsubscribed(&self) {
        let row = self.row.replace(0);
        if row == 0 {
            return;
        }
        let rows = TABLE.with(|table| table.borrow().iter().find(|rows| Rc::ptr_eq(&rows.clock, &self.base_clock)).cloned());
        if let Some(rows) = rows {
            rows.remove(row);
        }
    }

    fn subscribed(&self) {
        let Some(this) = self.this.upgrade() else { return };
        let rows = ClockRows::of(&self.base_clock);
        self.first_tick.set(None);
        self.row.set(rows.rows.add(this));
        self.core.publish_next(0.0);
    }
}

impl IObservable<f64> for TransitionInstance {
    fn subscribe(&self, observer: Rc<dyn IObserver<f64>>) -> Rc<dyn IDisposable> {
        self.core.subscribe(observer, || self.subscribed());
        self.this.upgrade().expect("the instance is alive while it is being subscribed to")
    }
}

impl IDisposable for TransitionInstance {
    fn dispose(&self) {
        self.core.dispose(|| self.unsubscribed());
    }
}
