//! State that another thread may wait for, which costs nothing to make and to drop: that of the operations of the dispatcher and of the
//! batches of the compositor, some of which are made for every frame, and next to none of which is waited for (not from upstream,
//! docs/porting/desktop-performance.md, section 9.192).
//!
//! Where a `Mutex` and a `Condvar` are objects of the system (macOS), each is an allocation and two calls to make it and two more to drop it. An
//! `RwLock` is a word of its own on every system. The threads that wait do so at one place of the process: one that is woken for
//! another state looks at its own and goes on waiting.

use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::sync::{Condvar, Mutex, PoisonError, RwLock, RwLockWriteGuard};
use std::time::{Duration, Instant};

/// Where threads wait, and what wakes them. Who waits holds the lock until it sleeps.
static WAITING: Mutex<()> = Mutex::new(());
static CHANGED: Condvar = Condvar::new();

/// A state that one thread at a time has, and that others can wait for.
#[doc(hidden)]
#[derive(Default)]
pub struct Awaited<T>(RwLock<State<T>>);

#[derive(Default)]
struct State<T> {
    value: T,
    /// A thread waits for a change.
    is_awaited: bool,
}

// SAFETY: the lock is only taken for writing, so what refers to the state is the one `Held`, which stays on the thread that has the lock and
// cannot be shared with another one: as for a `Mutex`, the state goes from thread to thread, and `T` need not be `Sync`.
unsafe impl<T: Send> Sync for State<T> {}

/// The state, for as long as the thread has it.
///
/// It is not `Sync`, whatever `T` is, which the marker says: the guard in it would be, since `State` is, and two threads with a reference to
/// it would have one to a `T` that may not be shared.
#[doc(hidden)]
pub struct Held<'a, T>(RwLockWriteGuard<'a, State<T>>, PhantomData<*const T>);

impl<T> Awaited<T> {
    #[doc(hidden)]
    pub const fn new(value: T) -> Self {
        Self(RwLock::new(State { value, is_awaited: false }))
    }

    #[doc(hidden)]
    #[inline]
    pub fn lock(&self) -> Held<'_, T> {
        Held(self.0.write().unwrap_or_else(PoisonError::into_inner), PhantomData)
    }

    /// Blocks the thread until the state is as `is_done` says, or, with a limit, that time is over. Whether it is done.
    ///
    /// What changes so that it is done is changed before [`Held::tell`], by the thread that calls that.
    #[doc(hidden)]
    pub fn wait(&self, limit: Option<Duration>, is_done: impl Fn(&T) -> bool) -> bool {
        // One so far ahead that no clock has it is none.
        let end = limit.and_then(|limit| Instant::now().checked_add(limit));
        let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            {
                let mut state = self.lock();
                if is_done(&state.0.value) {
                    return true;
                }
                state.0.is_awaited = true;
            }
            waiting = match end {
                None => CHANGED.wait(waiting).unwrap_or_else(PoisonError::into_inner),
                Some(end) => {
                    let left = end.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return false;
                    }
                    CHANGED.wait_timeout(waiting, left).unwrap_or_else(PoisonError::into_inner).0
                }
            };
        }
    }
}

impl<T> Held<'_, T> {
    /// Gives the state back and has the threads that wait for it look at it.
    #[doc(hidden)]
    pub fn tell(mut self) {
        let is_awaited = std::mem::take(&mut self.0.is_awaited);
        drop(self);
        if is_awaited {
            // One that has seen the state as it was sleeps when this lock is free.
            drop(WAITING.lock().unwrap_or_else(PoisonError::into_inner));
            CHANGED.notify_all();
        }
    }
}

impl<T> Deref for Held<'_, T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        &self.0.value
    }
}

impl<T> DerefMut for Held<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::sync::Arc;

    /// Does not compile if threads could share the state that one of them holds: with `Sync` there would be two traits to choose from.
    const _: fn() = || {
        trait NotSync<Marker> {
            fn is() {}
        }
        impl<T: ?Sized> NotSync<()> for T {}
        impl<T: ?Sized + Sync> NotSync<u8> for T {}
        <Held<'static, Cell<u8>> as NotSync<_>>::is();
    };

    #[test]
    fn who_waits_is_woken_for_the_state_it_waits_for() {
        let states: Vec<_> = (0..3).map(|_| Arc::new(Awaited::new(0))).collect();
        let waiting: Vec<_> = (0..6)
            .map(|index: usize| {
                let state = states[index % 3].clone();
                std::thread::spawn(move || {
                    assert!(state.wait(None, |value| *value == 2));
                    index % 3
                })
            })
            .collect();
        for (index, state) in states.iter().enumerate() {
            // Not yet what is waited for, and then it is.
            for value in [1, 2] {
                std::thread::sleep(Duration::from_millis(1));
                let mut state = state.lock();
                *state = value;
                state.tell();
            }
            for ended in waiting.iter().skip(index).step_by(3) {
                while !ended.is_finished() {
                    std::thread::yield_now();
                }
            }
            assert!(waiting.iter().enumerate().all(|(waits, thread)| thread.is_finished() == (waits % 3 <= index)));
        }
        waiting.into_iter().for_each(|thread| assert!(thread.join().is_ok()));
    }

    #[test]
    fn a_wait_ends_with_its_limit() {
        let state = Awaited::new(false);
        let start = Instant::now();
        assert!(!state.wait(Some(Duration::from_millis(5)), |done| *done));
        assert!(start.elapsed() >= Duration::from_millis(5));
        assert!(!state.wait(Some(Duration::ZERO), |done| *done));
        *state.lock() = true;
        assert!(state.wait(Some(Duration::ZERO), |done| *done));
        assert!(state.wait(None, |done| *done));
    }

    /// It is told while threads come to wait: none of them sleeps through it.
    #[test]
    fn nobody_sleeps_through_what_is_told() {
        for _ in 0..200 {
            let state = Arc::new(Awaited::new(false));
            let waits = std::thread::spawn({
                let state = state.clone();
                move || state.wait(Some(Duration::from_secs(20)), |done| *done)
            });
            let mut held = state.lock();
            *held = true;
            held.tell();
            assert!(waits.join().unwrap());
        }
    }
}
