use super::{Disposable, IDisposable, IObservable, IObserver, ObservableError};
use crate::utilities::{HandlerList, OptionCell};
use std::cell::Cell;
use std::rc::{Rc, Weak};

struct Inner<T> {
    /// The observer of a subject that has no other one. Nearly every subject has one at a time, which needs no list.
    only: OptionCell<Rc<dyn IObserver<T>>>,
    /// All observers in the order of their coming, from the second one on until the last of them leaves.
    list: HandlerList<dyn IObserver<T>>,
    completed: Cell<bool>,
}

impl<T> Inner<T> {
    fn has_observers(&self) -> bool {
        self.only.is_some() || !self.list.is_empty()
    }

    /// Adds an observer and gives its token: that of the list, which are above 0, and 0 for one that comes while there is none.
    #[inline(never)]
    fn add(&self, observer: Rc<dyn IObserver<T>>) -> u64 {
        if !self.has_observers() {
            self.only.set(Some(observer));
            return 0;
        }
        if let Some(only) = self.only.take() {
            self.list.add(only);
        }
        self.list.add(observer)
    }

    /// Lets an observer go, once for each time it was added. It is dropped with the subject whole again: what it owns may
    /// leave the subject as it goes.
    fn remove(&self, mut token: u64) {
        if token == 0 {
            if let Some(only) = self.only.take() {
                return drop(only);
            }
            // It came while there was none: in the list it is the first as long as it is there.
            token = self.list.snapshot().first().map_or(0, |first| first.0);
        }
        self.list.remove(token);
    }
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
                only: OptionCell::new(),
                list: HandlerList::new(),
                completed: Cell::new(false),
            }),
        }
    }

    pub fn has_observers(&self) -> bool {
        self.inner.has_observers()
    }

    /// Ends the subject, with an error or without: takes the observers off it and tells each.
    #[inline(never)]
    fn end(&self, error: Option<&ObservableError>) {
        let tell = |observer: &dyn IObserver<T>| match error {
            Some(error) => observer.on_error(error.clone()),
            None => observer.on_completed(),
        };
        self.inner.completed.set(true);
        if let Some(only) = self.inner.only.take() {
            return tell(&*only);
        }
        let observers = self.inner.list.snapshot();
        observers.iter().for_each(|(token, _)| {
            self.inner.list.remove(*token);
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
        let token = self.inner.add(observer);
        let weak: Weak<Inner<T>> = Rc::downgrade(&self.inner);
        Disposable::create(move || {
            if let Some(inner) = weak.upgrade() {
                inner.remove(token);
            }
        })
    }
}

impl<T: Clone> IObserver<T> for LightweightSubject<T> {
    fn on_next(&self, value: T) {
        // SAFETY: the handle is cloned, and nothing runs meanwhile that could write the cell.
        if let Some(only) = unsafe { self.inner.only.peek() }.cloned() {
            return only.on_next(value);
        }
        // The observers are shared with the list and not copied: every raw input event comes through here.
        let observers = self.inner.list.snapshot();
        let mut observers = observers.iter();
        let Some((_, last)) = observers.next_back() else { return };
        observers.for_each(|(_, observer)| observer.on_next(value.clone()));
        last.on_next(value);
    }

    fn on_error(&self, error: ObservableError) {
        self.end(Some(&error));
    }

    fn on_completed(&self) {
        self.end(None);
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

    /// One observer at a time is told without a list, and the order is that of their coming whoever left before.
    #[test]
    fn a_list_is_made_for_the_second_observer_and_not_for_the_first() {
        let (subject, told) = (LightweightSubject::new(), Rc::<RefCell<Vec<(usize, i32)>>>::default());
        let hears = |number| subject.subscribe(Rc::new(Hears(told.clone(), number, Cell::new(None))));
        for round in 0..3 {
            let alone = hears(round);
            subject.on_next(7);
            assert!(subject.has_observers() && subject.inner.list.is_empty(), "one observer needs no list");
            alone.dispose();
            assert!(!subject.has_observers());
            subject.on_next(8);
        }
        assert_eq!(told.take(), [(0, 7), (1, 7), (2, 7)]);

        let [one, two] = [1, 2].map(hears);
        subject.on_next(1);
        one.dispose();
        let three = hears(3);
        subject.on_next(2);
        assert_eq!(told.take(), [(1, 1), (2, 1), (2, 2), (3, 2)], "the first alone left, and the third does not come before the second");
        two.dispose();
        three.dispose();
        one.dispose();
        let four = hears(4);
        subject.on_next(3);
        // What was given up long ago does not take the place of another.
        one.dispose();
        subject.on_completed();
        subject.on_next(4);
        four.dispose();
        assert_eq!(told.take(), [(4, 3)]);
        assert!(!subject.has_observers());
    }

    /// Who comes while a value is told hears the next one, and who leaves while it is told still hears it.
    #[test]
    fn a_change_of_the_observers_counts_from_the_next_value_on() {
        for others in [0, 1, 2] {
            let (subject, told) = (Rc::new(LightweightSubject::new()), Rc::<RefCell<Vec<(usize, i32)>>>::default());
            let late: Rc<RefCell<Vec<Rc<dyn IDisposable>>>> = Rc::default();
            let (of, heard, left) = (Rc::downgrade(&subject), told.clone(), late.clone());
            subject.subscribe(Rc::new(super::super::AnonymousObserver::new(move |value: i32| {
                heard.borrow_mut().push((0, value));
                if value == 1 {
                    left.take().iter().for_each(|other| other.dispose());
                    of.upgrade().unwrap().subscribe(Rc::new(Hears(heard.clone(), 9, Cell::new(None))));
                }
            })));
            for number in 1..=others {
                let other = subject.subscribe(Rc::new(Hears(told.clone(), number, Cell::new(None))));
                late.borrow_mut().push(other);
            }
            subject.on_next(1);
            let first: Vec<(usize, i32)> = (0..=others).map(|number| (number, 1)).collect();
            assert_eq!(told.take(), first);
            subject.on_next(2);
            assert_eq!(told.take(), [(0, 2), (9, 2)]);
        }
    }

    /// The only observer leaves while it is told, and in one round another comes in its place: it hears the value to the end, and
    /// the other hears the next one.
    #[test]
    fn the_only_observer_may_leave_while_it_is_told() {
        for another in [false, true] {
            let (subject, told) = (Rc::new(LightweightSubject::new()), Rc::<RefCell<Vec<(usize, i32)>>>::default());
            let own: Rc<RefCell<Option<Rc<dyn IDisposable>>>> = Rc::default();
            let owned = Rc::new(());
            let (of, heard, leaves, held) = (Rc::downgrade(&subject), told.clone(), own.clone(), owned.clone());
            let subscription = subject.subscribe(Rc::new(super::super::AnonymousObserver::new(move |value: i32| {
                leaves.take().expect("told once").dispose();
                let subject = of.upgrade().unwrap();
                assert!(!subject.has_observers());
                if another {
                    subject.subscribe(Rc::new(Hears(heard.clone(), 9, Cell::new(None))));
                }
                assert_eq!(Rc::strong_count(&held), 2, "the observer is there as long as it is told");
                heard.borrow_mut().push((0, value));
            })));
            *own.borrow_mut() = Some(subscription);
            subject.on_next(1);
            assert_eq!(Rc::strong_count(&owned), 1, "the observer went after it was told");
            assert!(subject.has_observers() == another && subject.inner.list.is_empty());
            subject.on_next(2);
            assert_eq!(told.take(), if another { vec![(0, 1), (9, 2)] } else { vec![(0, 1)] });
        }
    }

    /// Notes each end with whether it came with an error, and that the subject has let go of all by then.
    struct Ends(Weak<Inner<i32>>, Rc<RefCell<Vec<(usize, bool)>>>, usize);

    impl Ends {
        fn told(&self, has_failed: bool) {
            assert!(!self.0.upgrade().unwrap().has_observers());
            self.1.borrow_mut().push((self.2, has_failed));
        }
    }

    impl IObserver<i32> for Ends {
        fn on_next(&self, _value: i32) {}
        fn on_error(&self, _error: ObservableError) {
            self.told(true);
        }
        fn on_completed(&self) {
            self.told(false);
        }
    }

    /// The observers hear of the end in the order of their coming, each once; who comes later hears of it at once.
    #[test]
    fn the_end_is_told_to_every_observer_once() {
        for has_failed in [false, true] {
            for observers in 0..4 {
                let (subject, told) = (LightweightSubject::<i32>::new(), Rc::default());
                let observer = |number| Rc::new(Ends(Rc::downgrade(&subject.inner), Rc::clone(&told), number));
                let subscriptions: Vec<_> = (0..observers).map(|number| subject.subscribe(observer(number))).collect();
                for _ in 0..2 {
                    if has_failed {
                        subject.on_error(Rc::new(std::fmt::Error));
                    } else {
                        subject.on_completed();
                    }
                }
                assert_eq!(told.take(), (0..observers).map(|number| (number, has_failed)).collect::<Vec<_>>());
                subscriptions.iter().for_each(|subscription| subscription.dispose());
                subject.subscribe(observer(9));
                assert_eq!(told.take(), [(9, false)]);
                assert!(!subject.has_observers());
            }
        }
    }

    /// Many objects have a subject: a pointer for the list, two for the first observer and the end.
    #[test]
    fn a_subject_is_four_words() {
        assert_eq!(std::mem::size_of::<Inner<f64>>(), 4 * std::mem::size_of::<usize>());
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
