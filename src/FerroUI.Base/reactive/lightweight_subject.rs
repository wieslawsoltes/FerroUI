use super::{Disposable, IDisposable, IObservable, IObserver, ObservableError};
use ferroui_system::cell::RefCell;
use std::cell::Cell;
use std::rc::{Rc, Weak};

struct Inner<T> {
    observers: RefCell<Vec<(u64, Rc<dyn IObserver<T>>)>>,
    next_id: Cell<u64>,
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
                observers: RefCell::new(Vec::new()),
                next_id: Cell::new(0),
                completed: Cell::new(false),
            }),
        }
    }

    pub fn has_observers(&self) -> bool {
        !self.inner.observers.borrow().is_empty()
    }

    fn snapshot(&self) -> Vec<Rc<dyn IObserver<T>>> {
        self.inner.observers.borrow().iter().map(|(_, o)| o.clone()).collect()
    }
}

impl<T: 'static> LightweightSubject<T> {
    fn subscribe_core(&self, observer: Rc<dyn IObserver<T>>) -> Rc<dyn IDisposable> {
        if self.inner.completed.get() {
            observer.on_completed();
            return Disposable::empty();
        }
        let id = self.inner.next_id.get();
        self.inner.next_id.set(id + 1);
        self.inner.observers.borrow_mut().push((id, observer));
        let weak: Weak<Inner<T>> = Rc::downgrade(&self.inner);
        Disposable::create(move || {
            let Some(inner) = weak.upgrade() else { return };
            // They are in the order of their numbers. The observer goes when the list is free again: it may be the last to
            // hold another subscription to the subject.
            let _observer = {
                let mut observers = inner.observers.borrow_mut();
                observers.binary_search_by_key(&id, |(id, _)| *id).ok().map(|at| observers.remove(at))
            };
        })
    }
}

impl<T: Clone> IObserver<T> for LightweightSubject<T> {
    fn on_next(&self, value: T) {
        let count = self.inner.observers.borrow().len();
        match count {
            0 => {}
            1 => {
                let observer = self.inner.observers.borrow()[0].1.clone();
                observer.on_next(value);
            }
            _ => {
                for observer in self.snapshot() {
                    observer.on_next(value.clone());
                }
            }
        }
    }

    fn on_error(&self, error: ObservableError) {
        self.inner.completed.set(true);
        let observers = std::mem::take(&mut *self.inner.observers.borrow_mut());
        for (_, observer) in observers {
            observer.on_error(error.clone());
        }
    }

    fn on_completed(&self) {
        self.inner.completed.set(true);
        let observers = std::mem::take(&mut *self.inner.observers.borrow_mut());
        for (_, observer) in observers {
            observer.on_completed();
        }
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
