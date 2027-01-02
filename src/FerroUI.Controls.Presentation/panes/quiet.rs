//! Work that waits until nothing changes any more.

use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// How long nothing has to change.
const DELAY: Duration = Duration::from_millis(600);

/// Runs something that looks at all slides a moment after the last change.
pub(super) struct WhenQuiet {
    timer: RefCell<Option<Subscription>>,
    /// Something changed since the timer began.
    is_changed: Cell<bool>,
    run: Box<dyn Fn()>,
    weak: Weak<Self>,
}

impl WhenQuiet {
    pub fn new(run: impl Fn() + 'static) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            timer: RefCell::default(),
            is_changed: Cell::new(false),
            run: Box::new(run),
            weak: weak.clone(),
        })
    }

    pub fn changed(&self) {
        self.is_changed.set(true);
        if self.timer.borrow().is_some() {
            return;
        }
        let weak = self.weak.clone();
        let look = move || {
            let Some(quiet) = weak.upgrade() else { return false };
            if quiet.is_changed.take() {
                return true;
            }
            *quiet.timer.borrow_mut() = None;
            (quiet.run)();
            false
        };
        *self.timer.borrow_mut() = Some(DispatcherTimer::run(look, DELAY, DispatcherPriority::BACKGROUND));
    }

    /// Forgets what changed.
    pub fn stop(&self) {
        drop(self.timer.take());
    }
}
