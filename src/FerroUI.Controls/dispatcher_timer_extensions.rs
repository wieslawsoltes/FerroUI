//! Timers tied to the life of a control (#1912): a started `DispatcherTimer` is owned by the
//! dispatcher until it is stopped, so a timer a view starts keeps running, with everything its
//! tick handler captures, after the view unloads unless it is stopped. These helpers stop it when
//! the control unloads and start it again when the control loads.

use crate::Control;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use std::cell::Cell;
use std::rc::{Rc, Weak};
use std::time::Duration;

impl Control {
    /// Runs `action` every `interval` while the control is loaded (#1912): the timer starts now
    /// when the control is loaded, else when it loads, stops when it unloads, and starts again
    /// when it loads again. It ends for good when `action` returns `false`, or when the returned
    /// guard is dropped; [`Subscription::detach`] keeps it for the life of the control's handlers.
    /// The timer holds the control only through what `action` captures: capture it weakly.
    pub fn run_timer_while_loaded(
        &self,
        action: impl Fn() -> bool + 'static,
        interval: Duration,
        priority: DispatcherPriority,
    ) -> Subscription {
        let timer = DispatcherTimer::with_priority(priority);
        timer.set_interval(interval);
        let finished = Rc::new(Cell::new(false));
        let done = finished.clone();
        let tick = timer.tick(move |timer| {
            if !action() {
                done.set(true);
                timer.stop();
            }
        });
        let tie = tie_to_loaded(self, &timer, finished);
        Subscription::new(Disposable::create(move || {
            drop(tie);
            timer.stop();
            drop(tick);
        }))
    }

    /// Stops `timer` when the control unloads (#1912), for a timer the control starts itself (a
    /// caret that blinks while focused): starting it again stays the caller's. Dropping the
    /// returned guard ends the tie; [`Subscription::detach`] keeps it for the life of the
    /// control's handlers. The control and the timer hold each other weakly.
    pub fn stop_timer_when_unloaded(&self, timer: &Rc<DispatcherTimer>) -> Subscription {
        let weak = Rc::downgrade(timer);
        self.add_disposable_handler(Control::unloaded_event(), move |_, _| {
            if let Some(timer) = weak.upgrade() {
                timer.stop();
            }
        })
    }
}

/// Starts `timer` now when `control` is loaded and whenever it loads, stops it when it unloads,
/// until `finished` is set.
fn tie_to_loaded(control: &Control, timer: &Rc<DispatcherTimer>, finished: Rc<Cell<bool>>) -> Subscription {
    if control.is_loaded() {
        timer.start();
    }
    let weak: Weak<DispatcherTimer> = Rc::downgrade(timer);
    let loaded = control.add_disposable_handler(Control::loaded_event(), move |_, _| {
        if let Some(timer) = weak.upgrade().filter(|_| !finished.get()) {
            timer.start();
        }
    });
    let weak = Rc::downgrade(timer);
    let unloaded = control.add_disposable_handler(Control::unloaded_event(), move |_, _| {
        if let Some(timer) = weak.upgrade() {
            timer.stop();
        }
    });
    Subscription::new(Disposable::create(move || {
        drop(loaded);
        drop(unloaded);
    }))
}

/// [`DispatcherTimer::run`] tied to a control (#1912), as an associated function of the timer:
/// `DispatcherTimer::run_while_loaded(&control, action, interval, priority)` with this trait in
/// scope.
pub trait DispatcherTimerExtensions {
    /// See [`Control::run_timer_while_loaded`].
    fn run_while_loaded(
        control: &Control,
        action: impl Fn() -> bool + 'static,
        interval: Duration,
        priority: DispatcherPriority,
    ) -> Subscription;
}

impl DispatcherTimerExtensions for DispatcherTimer {
    fn run_while_loaded(
        control: &Control,
        action: impl Fn() -> bool + 'static,
        interval: Duration,
        priority: DispatcherPriority,
    ) -> Subscription {
        control.run_timer_while_loaded(action, interval, priority)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{test_scope, TestRoot};
    use ferroui_base::threading::Dispatcher;

    fn run_loaded_jobs() {
        Dispatcher::ui_thread().run_jobs(Some(DispatcherPriority::LOADED));
    }

    #[test]
    fn a_tied_timer_runs_only_while_the_control_is_loaded() {
        let _scope = test_scope();
        let root = TestRoot::new();
        let target = Control::new();
        let timer = DispatcherTimer::with_priority(DispatcherPriority::BACKGROUND);
        timer.set_interval(Duration::from_secs(60));
        let finished = Rc::new(Cell::new(false));
        let tie = tie_to_loaded(&target, &timer, finished.clone());
        // Not loaded yet: not started.
        assert!(!timer.is_enabled());

        root.set_child(&target);
        run_loaded_jobs();
        assert!(target.is_loaded());
        assert!(timer.is_enabled());

        root.set_child(None);
        assert!(!timer.is_enabled());

        root.set_child(&target);
        run_loaded_jobs();
        assert!(timer.is_enabled());

        // Finished: loading again does not start it.
        finished.set(true);
        timer.stop();
        root.set_child(None);
        root.set_child(&target);
        run_loaded_jobs();
        assert!(!timer.is_enabled());

        // The tie ended: nothing more.
        finished.set(false);
        drop(tie);
        root.set_child(None);
        root.set_child(&target);
        run_loaded_jobs();
        assert!(!timer.is_enabled());
    }

    #[test]
    fn a_timer_already_loaded_starts_at_once_and_the_guard_stops_it() {
        let _scope = test_scope();
        let root = TestRoot::new();
        let target = Control::new();
        root.set_child(&target);
        run_loaded_jobs();
        let timer = DispatcherTimer::with_priority(DispatcherPriority::BACKGROUND);
        timer.set_interval(Duration::from_secs(60));
        let tie = tie_to_loaded(&target, &timer, Rc::new(Cell::new(false)));
        assert!(timer.is_enabled());
        drop(tie);
        timer.stop();

        // The guard of `run_timer_while_loaded` stops its timer and ends its handlers.
        let guard = target.run_timer_while_loaded(|| true, Duration::from_secs(60), DispatcherPriority::BACKGROUND);
        drop(guard);
        root.set_child(None);
        root.set_child(&target);
        run_loaded_jobs();
        let through_trait = DispatcherTimer::run_while_loaded(&target, || true, Duration::from_secs(60), DispatcherPriority::BACKGROUND);
        drop(through_trait);
    }

    #[test]
    fn stop_timer_when_unloaded_stops_a_running_timer() {
        let _scope = test_scope();
        let root = TestRoot::new();
        let target = Control::new();
        root.set_child(&target);
        run_loaded_jobs();

        let timer = DispatcherTimer::with_priority(DispatcherPriority::BACKGROUND);
        timer.set_interval(Duration::from_secs(60));
        let tie = target.stop_timer_when_unloaded(&timer);
        timer.start();
        root.set_child(None);
        assert!(!timer.is_enabled());
        // Loading again leaves starting it to its owner.
        root.set_child(&target);
        run_loaded_jobs();
        assert!(!timer.is_enabled());

        // The tie ended: unloading leaves the timer running.
        drop(tie);
        timer.start();
        root.set_child(None);
        assert!(timer.is_enabled());
        timer.stop();
    }
}
