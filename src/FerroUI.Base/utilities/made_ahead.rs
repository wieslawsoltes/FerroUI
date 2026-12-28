//! A value that one thread makes while the thread that needs it still does something else.
//!
//! Not from upstream: what the first window is drawn with (the device, the context of the renderer) needs nothing of the view, so it is made
//! while the application is still starting (docs/porting/desktop-performance.md, section 9.120).

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

enum State<T> {
    /// Nobody makes it.
    Free,
    /// A thread promised it ([`Promise`]).
    Promised,
    /// It is there, for the first who asks.
    Made(T),
    /// It was given away, or the promise was broken.
    Over,
}

/// A place for one value that is made ahead: promised once, given once.
///
/// - [`promise`](Self::promise) is answered once, before the thread that makes the value is started: from then on who asks waits for it.
/// - [`take`](Self::take) gives the value to the first who asks. It gives nothing, and does not wait, where nobody promised it or somebody has
///   it already; and nothing when the thread that promised it ends without it. Whoever gets nothing makes the value itself.
/// - [`take_if`](Self::take_if) leaves a value that is not the one who asks can use to the one who can.
///
/// So nobody waits for a value that no thread is making, and no value is given twice.
pub struct MadeAhead<T> {
    state: Mutex<State<T>>,
    changed: Condvar,
}

impl<T> Default for MadeAhead<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> MadeAhead<T> {
    /// A place nobody promised anything for.
    pub const fn new() -> Self {
        Self { state: Mutex::new(State::Free), changed: Condvar::new() }
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The right to make the value, for the first who asks before anybody took one.
    pub fn promise(&'static self) -> Option<Promise<T>> {
        let mut state = self.lock();
        if !matches!(*state, State::Free) {
            return None;
        }
        *state = State::Promised;
        Some(Promise { place: self })
    }

    /// The value, waited for while a thread makes it; `None` for who has to make it itself.
    pub fn take(&self) -> Option<T> {
        self.take_if(|_| true)
    }

    /// The value if it is the one that is meant, waited for while a thread makes it. Another one stays where it is.
    pub fn take_if(&self, is_meant: impl Fn(&T) -> bool) -> Option<T> {
        let mut state = self.lock();
        loop {
            match std::mem::replace(&mut *state, State::Over) {
                State::Made(value) if is_meant(&value) => return Some(value),
                State::Made(value) => {
                    *state = State::Made(value);
                    return None;
                }
                // Whoever asks before it was promised makes it, and nobody makes it ahead any more.
                State::Free | State::Over => return None,
                State::Promised => {
                    *state = State::Promised;
                    state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
                }
            }
        }
    }

    /// Whether the value is being made or there for the first who asks.
    pub fn is_coming(&self) -> bool {
        matches!(*self.lock(), State::Promised | State::Made(_))
    }

    fn settle(&self, value: State<T>) {
        *self.lock() = value;
        self.changed.notify_all();
    }
}

/// The right to make the value of a [`MadeAhead`], and the duty: dropped without it, nobody waits for it any longer.
#[must_use]
pub struct Promise<T: 'static> {
    place: &'static MadeAhead<T>,
}

impl<T: Send> Promise<T> {
    /// The value is made.
    pub fn keep(self, value: T) {
        let place = self.place;
        std::mem::forget(self);
        place.settle(State::Made(value));
    }
}

impl<T> Drop for Promise<T> {
    fn drop(&mut self) {
        self.place.settle(State::Over);
    }
}

#[cfg(test)]
mod tests {
    use super::MadeAhead;
    use std::time::Duration;

    fn place<T>() -> &'static MadeAhead<T> {
        Box::leak(Box::new(MadeAhead::new()))
    }

    #[test]
    fn nobody_waits_for_what_was_not_promised() {
        let place = place::<i32>();
        assert_eq!(place.take(), None);
        // Who asked makes it itself: it is not made a second time.
        assert!(place.promise().is_none());
        assert!(!place.is_coming());
    }

    #[test]
    fn the_first_who_asks_waits_for_it_and_has_it_alone() {
        let place = place();
        let promise = place.promise().expect("nobody has it");
        assert!(place.promise().is_none(), "it is promised once");
        assert!(place.is_coming());
        let maker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            promise.keep(7);
        });
        assert_eq!(place.take(), Some(7));
        assert_eq!(place.take(), None);
        maker.join().unwrap();
    }

    #[test]
    fn a_value_for_another_one_stays_for_them() {
        let place = place();
        place.promise().unwrap().keep(7);
        assert_eq!(place.take_if(|value| *value == 8), None);
        assert_eq!(place.take_if(|value| *value == 7), Some(7));
    }

    #[test]
    fn who_waits_goes_on_when_the_thread_ends_without_it() {
        let place = place::<i32>();
        let promise = place.promise().unwrap();
        let maker = std::thread::spawn(move || {
            let _promise = promise;
            std::thread::sleep(Duration::from_millis(20));
        });
        assert_eq!(place.take(), None);
        maker.join().unwrap();
    }

    /// Eight ask at once: one has it, the others make their own, and none of them waits for ever.
    #[test]
    fn of_many_who_ask_one_has_it() {
        for _ in 0..200 {
            let place = place();
            let promise = place.promise().unwrap();
            let asking: Vec<_> = (0..8).map(|_| std::thread::spawn(move || place.take())).collect();
            promise.keep(1);
            assert_eq!(asking.into_iter().filter_map(|one| one.join().unwrap()).sum::<i32>(), 1);
        }
    }
}
