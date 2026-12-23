use super::{Disposable, IDisposable, IObservable, IObserver, ObservableError};
use crate::utilities::HandlerList;
use std::cell::Cell;
use std::rc::{Rc, Weak};

struct Inner<T> {
    observers: HandlerList<dyn IObserver<T>>,
    completed: Cell<bool>,
}

/// A subject: both an observable and an observer that forwards everything it
/// receives to its current subscribers.
///
/// Subscribers may subscribe or unsubscribe from within a notification; the
/// change takes effect for the next notification.
pub struct LightweightSubject<T> {
    inner: Rc<Inner<T>>,
}

impl<T> Default for LightweightSubject<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Clone for LightweightSubject<T> {
    fn clone(&self) -> Self {
        Self { inner: self.inner.clone() }
    }
}

impl<T> LightweightSubject<T> {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(Inner {
                observers: HandlerList::new(),
                completed: Cell::new(false),
            }),
        }
    }

    pub fn has_observers(&self) -> bool {
        !self.inner.observers.is_empty()
    }

    /// Ends the subject: takes the observers off it and gives each to `tell`.
    fn end(&self, tell: impl Fn(&dyn IObserver<T>)) {
        self.inner.completed.set(true);
        let observers = self.inner.observers.snapshot();
        observers.iter().for_each(|(token, _)| {
            self.inner.observers.remove(*token);
        });
        observers.iter().for_each(|(_, observer)| tell(&**observer));
    }
}

impl<T: 'static> LightweightSubject<T> {
    fn subscribe_core(&self, observer: Rc<dyn IObserver<T>>) -> Rc<dyn IDisposable> {
        if self.inner.completed.get() {
            observer.on_completed();
            return Disposable::empty();
        }
        let token = self.inner.observers.add(observer);
        let weak: Weak<Inner<T>> = Rc::downgrade(&self.inner);
        Disposable::create(move || {
            if let Some(inner) = weak.upgrade() {
                inner.observers.remove(token);
            }
        })
    }
}

impl<T: Clone> IObserver<T> for LightweightSubject<T> {
    fn on_next(&self, value: T) {
        // The observers are shared with the list and not copied: every raw input event comes through here.
        let observers = self.inner.observers.snapshot();
        let mut observers = observers.iter();
        let Some((_, last)) = observers.next_back() else { return };
        observers.for_each(|(_, observer)| observer.on_next(value.clone()));
        last.on_next(value);
    }

    fn on_error(&self, error: ObservableError) {
        self.end(|observer| observer.on_error(error.clone()));
    }

    fn on_completed(&self) {
        self.end(|observer| observer.on_completed());
    }
}

impl<T: 'static> IObservable<T> for LightweightSubject<T> {
    fn subscribe(&self, observer: Rc<dyn IObserver<T>>) -> Rc<dyn IDisposable> {
        self.subscribe_core(observer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn a_value_reaches_the_observers_without_a_copy_of_their_list() {
        let subject = LightweightSubject::new();
        let second: Rc<dyn IObserver<i32>> = Rc::new(Hears(Rc::default(), 1, Cell::new(None)));
        let owners = Rc::new(Cell::new(0));
        let (seen, weak) = (owners.clone(), Rc::downgrade(&second));
        subject.subscribe(Rc::new(super::super::AnonymousObserver::new(move |_: i32| seen.set(weak.strong_count()))));
        subject.subscribe(second);
        subject.on_next(1);
        assert_eq!(owners.get(), 1, "the list alone owns the second observer while the first is told");
    }

    struct Hears(Rc<RefCell<Vec<(usize, i32)>>>, usize, Cell<Option<Rc<dyn IDisposable>>>);

    impl IObserver<i32> for Hears {
        fn on_next(&self, value: i32) {
            self.0.borrow_mut().push((self.1, value));
        }
        fn on_error(&self, _error: ObservableError) {}
        fn on_completed(&self) {}
    }

    impl Drop for Hears {
        fn drop(&mut self) {
            if let Some(other) = self.2.take() {
                other.dispose();
            }
        }
    }

    #[test]
    fn an_observer_that_leaves_takes_the_subscription_it_holds_with_it() {
        let (subject, told) = (LightweightSubject::new(), Rc::<RefCell<Vec<(usize, i32)>>>::default());
        let mut subscriptions: Vec<Rc<dyn IDisposable>> = Vec::new();
        let last = subject.subscribe(Rc::new(Hears(told.clone(), 9, Cell::new(None))));
        for number in 0..4 {
            let holds = (number == 2).then(|| last.clone());
            subscriptions.push(subject.subscribe(Rc::new(Hears(told.clone(), number, Cell::new(holds)))));
        }
        subject.on_next(1);
        assert_eq!(told.take(), [(9, 1), (0, 1), (1, 1), (2, 1), (3, 1)]);
        subscriptions[2].dispose();
        subject.on_next(2);
        assert_eq!(told.take(), [(0, 2), (1, 2), (3, 2)]);
        subscriptions[0].dispose();
        subscriptions[0].dispose();
        subject.on_next(3);
        assert_eq!(told.take(), [(1, 3), (3, 3)]);
    }
}
