use crate::animation::clock_rows::{ClockRow, RowPlace, Tick};
use crate::animation::transition_row::TransitionRow;
use crate::animation::{IClock, SignedDuration};
use crate::reactive::{SingleSubscriberObservableBase, IDisposable, IObservable, IObserver, ObservableError};
use crate::utilities::MathUtilities;
use std::rc::{Rc, Weak};

/// Handles the timing and lifetime of a transition: an observable of the
/// progress of the transition, from 0 to 1.
///
/// While it runs it is a row of the table of its clock (`clock_rows.rs`).
pub struct TransitionInstance {
    this: Weak<TransitionInstance>,
    core: SingleSubscriberObservableBase<f64>,
    course: Course,
    base_clock: Rc<dyn IClock>,
    place: RowPlace,
    /// The transition whose progress this is, where that is a row itself: this one has no time of its own then.
    of_row: Weak<TransitionRow>,
}

/// The time a transition takes, with what each tick needs of it.
///
/// ```text
/// [<------------- total ------------------>]
/// [<---- delay ---->][<----- duration ---->]
///                    [<----  progress  --->]
/// ```
#[derive(Clone, Copy)]
pub(crate) struct Course {
    delay: SignedDuration,
    duration: f64,
    is_instant: bool,
    delay_seconds: f64,
    total: f64,
    /// The part of the whole that is the delay.
    delay_end: f64,
}

impl Course {
    pub(crate) fn new(delay: SignedDuration, duration: SignedDuration) -> Self {
        let (seconds, delay_seconds) = (duration.total_seconds(), delay.total_seconds());
        let is_instant = MathUtilities::are_close(seconds, 0.0);
        let total = if is_instant { delay_seconds } else { (delay + duration).total_seconds() };
        Self { delay, duration: seconds, is_instant, delay_seconds, total, delay_end: delay_seconds / total }
    }

    /// The progress `elapsed` after the first tick, and whether that is the end.
    #[inline]
    pub(crate) fn progress_at(&self, elapsed: SignedDuration) -> (f64, bool) {
        let progress = if elapsed < self.delay {
            0.0
        } else if self.is_instant {
            1.0
        } else {
            let elapsed = elapsed.total_seconds();
            let presentation_time = elapsed / self.total;
            if presentation_time < self.delay_end || MathUtilities::are_close(presentation_time, self.delay_end) {
                0.0
            } else {
                (elapsed - self.delay_seconds) / self.duration
            }
        };
        if progress >= 1.0 || progress < 0.0 { (1.0, true) } else { (progress, false) }
    }
}

impl TransitionInstance {
    /// Creates the progress of a transition that runs on `clock`, starts
    /// after `delay` and takes `duration`.
    pub fn new(clock: Rc<dyn IClock>, delay: SignedDuration, duration: SignedDuration) -> Rc<Self> {
        Self::with_row(clock, Course::new(delay, duration), Weak::new())
    }

    /// The progress of a transition that is a row of its clock itself, for who holds it: the row has its one subscriber.
    pub(crate) fn of_row(row: Weak<TransitionRow>, clock: Rc<dyn IClock>, course: Course) -> Rc<Self> {
        struct Row;
        impl IObserver<f64> for Row {
            fn on_next(&self, _: f64) {}
            fn on_error(&self, _: ObservableError) {}
            fn on_completed(&self) {}
        }
        let instance = Self::with_row(clock, course, row);
        instance.core.subscribe(Rc::new(Row), || {});
        instance
    }

    fn with_row(base_clock: Rc<dyn IClock>, course: Course, of_row: Weak<TransitionRow>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            core: SingleSubscriberObservableBase::new(),
            course,
            base_clock,
            place: RowPlace::default(),
            of_row,
        })
    }

    fn subscribed(&self) {
        let Some(this) = self.this.upgrade() else { return };
        self.place.begin(this, &self.base_clock);
        self.core.publish_next(0.0);
    }

    fn unsubscribed(&self) {
        self.place.leave();
        if let Some(row) = self.of_row.upgrade() {
            row.stand_still(self);
        }
    }
}

impl ClockRow for TransitionInstance {
    fn tick(&self, tick: &Tick) {
        let Some(elapsed) = self.place.elapsed(tick) else { return };
        let (progress, is_over) = self.course.progress_at(elapsed);
        self.core.publish_next(progress);
        if is_over {
            self.core.publish_completed(|| self.unsubscribed());
        }
    }

    fn clock_ended(&self, error: Option<ObservableError>) {
        match error {
            Some(error) => self.core.publish_error(error, || self.unsubscribed()),
            None => self.core.publish_completed(|| self.unsubscribed()),
        }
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
