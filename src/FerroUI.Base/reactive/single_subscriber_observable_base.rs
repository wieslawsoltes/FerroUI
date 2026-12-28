use super::{IObserver, ObservableError};
use crate::utilities::OptionCell;
use std::cell::Cell;
use std::rc::Rc;

/// The base of observables that accept exactly one subscriber and hand
/// themselves out as the subscription.
///
/// The observable embeds this state, implements `IObservable` by calling
/// [`subscribe`](Self::subscribe) and `IDisposable` by calling
/// [`dispose`](Self::dispose), passing what has to happen when the
/// subscription starts and ends.
pub struct SingleSubscriberObservableBase<T> {
    error: OptionCell<ObservableError>,
    observer: OptionCell<Rc<dyn IObserver<T>>>,
    completed: Cell<bool>,
}

impl<T> Default for SingleSubscriberObservableBase<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> SingleSubscriberObservableBase<T> {
    pub fn new() -> Self {
        Self { error: OptionCell::new(), observer: OptionCell::new(), completed: Cell::new(false) }
    }

    /// Registers the observer. `subscribed` runs once it is registered,
    /// unless the observable has already failed or completed, in which case
    /// the observer is told so instead.
    ///
    /// Panics when there already is a subscriber.
    pub fn subscribe(&self, observer: Rc<dyn IObserver<T>>, subscribed: impl FnOnce()) {
        if self.has_observer() {
            crate::refuse!(State, return, "The observable can only be subscribed once.");
        }
        if let Some(error) = self.error.get() {
            observer.on_error(error);
        } else if self.completed.get() {
            observer.on_completed();
        } else {
            self.observer.set(Some(observer));
            subscribed();
        }
    }

    /// Ends the subscription: runs `unsubscribed` and forgets the observer.
    pub fn dispose(&self, unsubscribed: impl FnOnce()) {
        unsubscribed();
        drop(self.observer.take());
    }

    /// Whether an observer is currently subscribed.
    #[inline]
    pub fn has_observer(&self) -> bool {
        self.observer.is_some()
    }

    #[inline]
    pub fn publish_next(&self, value: T) {
        if let Some(observer) = self.observer.get() {
            observer.on_next(value);
        }
    }

    pub fn publish_completed(&self, unsubscribed: impl FnOnce()) {
        self.completed.set(true);
        if let Some(observer) = self.observer.get() {
            observer.on_completed();
            unsubscribed();
            drop(self.observer.take());
        }
    }

    pub fn publish_error(&self, error: ObservableError, unsubscribed: impl FnOnce()) {
        self.error.set(Some(error.clone()));
        if let Some(observer) = self.observer.get() {
            observer.on_error(error);
            unsubscribed();
            drop(self.observer.take());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Weak;

    /// Every transition has one of these, and every value of it goes through here.
    #[test]
    fn the_base_is_an_error_an_observer_and_a_flag() {
        assert_eq!(std::mem::size_of::<SingleSubscriberObservableBase<f64>>(), 5 * std::mem::size_of::<usize>());
    }

    /// The observer ends the subscription while it is told the first value: it hears that one to the end, and no other.
    #[test]
    fn an_observer_may_leave_while_it_is_told() {
        struct Leaves {
            of: Weak<SingleSubscriberObservableBase<i32>>,
            told: Rc<Cell<i32>>,
        }
        impl IObserver<i32> for Leaves {
            fn on_next(&self, value: i32) {
                self.of.upgrade().unwrap().dispose(|| ());
                self.told.set(self.told.get() + value);
            }
            fn on_completed(&self) {
                self.told.set(100);
            }
        }
        let (source, told) = (Rc::new(SingleSubscriberObservableBase::new()), Rc::new(Cell::new(0)));
        source.subscribe(Rc::new(Leaves { of: Rc::downgrade(&source), told: told.clone() }), || ());
        source.publish_next(1);
        assert!(!source.has_observer() && Rc::strong_count(&told) == 1, "the observer went after it was told");
        source.publish_next(2);
        source.publish_completed(|| ());
        assert_eq!(told.get(), 1);
        // Who comes after the end is told of it.
        source.subscribe(Rc::new(Leaves { of: Rc::downgrade(&source), told: told.clone() }), || unreachable!());
        assert_eq!(told.get(), 100);
    }
}
