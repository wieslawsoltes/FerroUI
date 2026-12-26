//! Synchronous task-wake helpers for language-binding schedulers (`go_on`, `start_at_once`, `woken`).

#![cfg(feature = "language-binding")]

use ferroui_system::task::{self, FirstPoll, JoinHandle};
use std::cell::RefCell;
use std::future::Future;
use std::sync::Arc;

type Turn = Box<dyn FnOnce() + Send>;

ferroui_system::ferro_thread_local! {
    /// The polls of the tasks of the dispatcher of this thread that were woken inside [`go_on`].
    static WOKEN: RefCell<Option<Vec<Turn>>> = const { RefCell::new(None) };
}

/// Runs `wake`, and then within this call the tasks of the dispatcher of this thread it woke. A binding calls it where its own scheduler
/// has given the turn to what goes on after a task of its own (a `TaskScheduler` of .NET): a job of the dispatcher would be a second turn,
/// after what that scheduler does next. What these tasks wake themselves has jobs, as ever.
pub fn go_on(wake: impl FnOnce()) {
    /// Has the wakes from before this call their place again, also when `wake` panics.
    struct Above(Option<Vec<Turn>>);
    impl Drop for Above {
        fn drop(&mut self) {
            WOKEN.with(|woken| woken.replace(self.0.take()));
        }
    }
    let above = Above(WOKEN.with(|woken| woken.replace(Some(Vec::new()))));
    wake();
    let woken = WOKEN.with(RefCell::take);
    drop(above);
    woken.into_iter().flatten().for_each(|poll| poll());
}

/// Starts a task that goes on inside the call that wakes it: one that has no more to do then than to end, so that who waits for it is woken
/// there ([`go_on`]). UI thread only.
pub fn start_at_once<F: Future<Output: 'static> + 'static>(future: F) -> JoinHandle<F::Output> {
    task::spawn_local_on(future, Arc::new(|poll: Turn| poll()), FirstPoll::Now)
}

/// Takes the poll of a task of this thread that is woken in a call of [`go_on`], or gives it back.
pub(crate) fn woken(poll: Turn) -> Option<Turn> {
    WOKEN.with(|woken| match &mut *woken.borrow_mut() {
        Some(woken) => {
            woken.push(poll);
            None
        }
        None => Some(poll),
    })
}
