//! Native `!Send` foreground executor, OS-backed background executor, [`Task`] handle,
//! and bounded async [`SnapshotChannel`] for non-blocking snapshot ping-pong workflows.

use super::executor::spawn_local_on;
use super::join::{JoinError, JoinHandle};
use super::runnable::Runnable;
use super::schedule::{FirstPoll, Schedule};
use std::collections::VecDeque;
use std::fmt;
use std::future::Future;
use std::marker::PhantomData;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Wake, Waker};

// ---------------------------------------------------------------------------
// Background worker / OS dispatch substrate
// ---------------------------------------------------------------------------

#[cfg(target_vendor = "apple")]
mod os_background {
    use super::Runnable;
    use std::ffi::c_void;

    const DISPATCH_QUEUE_PRIORITY_HIGH: isize = 2;

    extern "C" {
        fn dispatch_get_global_queue(identifier: isize, flags: usize) -> *const c_void;
        fn dispatch_async_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
    }

    pub(super) fn schedule(runnable: Runnable) {
        // SAFETY: `dispatch_get_global_queue` returns a process-lifetime concurrent GCD queue;
        // `Runnable::into_raw` transfers single-owner ownership to `Runnable::trampoline`.
        unsafe {
            let queue = dispatch_get_global_queue(DISPATCH_QUEUE_PRIORITY_HIGH, 0);
            dispatch_async_f(queue, runnable.into_raw().cast::<c_void>(), Runnable::trampoline);
        }
    }
}

#[cfg(all(not(target_vendor = "apple"), not(target_family = "wasm")))]
mod os_background {
    use super::Runnable;
    use std::collections::VecDeque;
    use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
    use std::thread;

    struct Pool {
        queue: Mutex<VecDeque<Runnable>>,
        ready: Condvar,
    }

    impl Pool {
        fn global() -> &'static Arc<Self> {
            static POOL: OnceLock<Arc<Pool>> = OnceLock::new();
            POOL.get_or_init(|| {
                let pool = Arc::new(Pool { queue: Mutex::new(VecDeque::new()), ready: Condvar::new() });
                let workers = thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 8));
                for index in 0..workers {
                    let worker_pool = pool.clone();
                    let _ = thread::Builder::new()
                        .name(format!("FerroUI.BgWorker-{index}"))
                        .spawn(move || worker_loop(worker_pool));
                }
                pool
            })
        }
    }

    fn worker_loop(pool: Arc<Pool>) {
        loop {
            let runnable = {
                let mut queue = pool.queue.lock().unwrap_or_else(PoisonError::into_inner);
                while queue.is_empty() {
                    queue = pool.ready.wait(queue).unwrap_or_else(PoisonError::into_inner);
                }
                queue.pop_front()
            };
            if let Some(runnable) = runnable {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| runnable.run()));
            }
        }
    }

    pub(super) fn schedule(runnable: Runnable) {
        let pool = Pool::global();
        pool.queue.lock().unwrap_or_else(PoisonError::into_inner).push_back(runnable);
        pool.ready.notify_one();
    }
}

#[cfg(target_family = "wasm")]
mod os_background {
    use super::Runnable;

    pub(super) fn schedule(runnable: Runnable) {
        if let Some(schedule) = super::super::thread_schedule() {
            schedule.schedule_runnable(runnable);
        } else {
            runnable.run();
        }
    }
}

// ---------------------------------------------------------------------------
// Background async future runner (zero external async runtime)
// ---------------------------------------------------------------------------

const STATE_IDLE: u8 = 0;
const STATE_SCHEDULED: u8 = 1;
const STATE_POLLING: u8 = 2;
const STATE_REPOLL: u8 = 3;
const STATE_DONE: u8 = 4;

struct BackgroundSlot<T> {
    result: Option<Result<T, JoinError>>,
    waker: Option<Waker>,
}

struct BackgroundState<T> {
    slot: Mutex<BackgroundSlot<T>>,
    canceled: AtomicBool,
    finished: AtomicBool,
}

impl<T> BackgroundState<T> {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            slot: Mutex::new(BackgroundSlot { result: None, waker: None }),
            canceled: AtomicBool::new(false),
            finished: AtomicBool::new(false),
        })
    }

    fn complete(&self, value: Result<T, JoinError>) {
        let waker = {
            let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            if slot.result.is_some() {
                return;
            }
            slot.result = Some(value);
            self.finished.store(true, Ordering::Release);
            slot.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

struct BackgroundFutureTask<F, T>
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    future: Mutex<Option<Pin<Box<F>>>>,
    state: Arc<BackgroundState<T>>,
    poll_state: AtomicU8,
}

impl<F, T> BackgroundFutureTask<F, T>
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    fn schedule(self: &Arc<Self>) {
        let mut current = self.poll_state.load(Ordering::Acquire);
        loop {
            match current {
                STATE_IDLE => {
                    match self.poll_state.compare_exchange_weak(
                        STATE_IDLE,
                        STATE_SCHEDULED,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    ) {
                        Ok(_) => {
                            let task = self.clone();
                            os_background::schedule(Runnable::new(move || task.poll_once()));
                            return;
                        }
                        Err(next) => current = next,
                    }
                }
                STATE_POLLING => {
                    match self.poll_state.compare_exchange_weak(
                        STATE_POLLING,
                        STATE_REPOLL,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    ) {
                        Ok(_) => return,
                        Err(next) => current = next,
                    }
                }
                STATE_SCHEDULED | STATE_REPOLL | STATE_DONE => return,
                _ => return,
            }
        }
    }

    fn poll_once(self: &Arc<Self>) {
        loop {
            self.poll_state.store(STATE_POLLING, Ordering::Release);

            if self.state.canceled.load(Ordering::Acquire) {
                *self.future.lock().unwrap_or_else(PoisonError::into_inner) = None;
                self.poll_state.store(STATE_DONE, Ordering::Release);
                self.state.complete(Err(JoinError::Canceled));
                return;
            }

            let mut guard = self.future.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(future) = guard.as_mut() else {
                self.poll_state.store(STATE_DONE, Ordering::Release);
                return;
            };

            let waker = Waker::from(self.clone());
            let mut cx = Context::from_waker(&waker);
            let polled = catch_unwind(AssertUnwindSafe(|| future.as_mut().poll(&mut cx)));

            match polled {
                Ok(Poll::Ready(output)) => {
                    *guard = None;
                    drop(guard);
                    self.poll_state.store(STATE_DONE, Ordering::Release);
                    self.state.complete(Ok(output));
                    return;
                }
                Ok(Poll::Pending) => {
                    drop(guard);
                    if self
                        .poll_state
                        .compare_exchange(STATE_POLLING, STATE_IDLE, Ordering::AcqRel, Ordering::Acquire)
                        .is_ok()
                    {
                        return;
                    }
                    // Transitioned to STATE_REPOLL while polling: poll again immediately.
                }
                Err(payload) => {
                    *guard = None;
                    drop(guard);
                    self.poll_state.store(STATE_DONE, Ordering::Release);
                    self.state.complete(Err(JoinError::Panicked(payload)));
                    return;
                }
            }
        }
    }
}

impl<F, T> Wake for BackgroundFutureTask<F, T>
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    fn wake(self: Arc<Self>) {
        self.schedule();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.schedule();
    }
}

// ---------------------------------------------------------------------------
// Task<T> handle
// ---------------------------------------------------------------------------

enum TaskInner<T> {
    Ready(Option<T>),
    Local(JoinHandle<T>),
    Background {
        state: Arc<BackgroundState<T>>,
        wake_abort: Option<Arc<dyn Fn() + Send + Sync>>,
    },
}

/// An asynchronous task handle returned by [`ForegroundExecutor`] and [`BackgroundExecutor`].
///
/// Awaiting a [`Task`] resolves to `Result<T, JoinError>`. Dropping a [`Task`] detaches it so the
/// underlying work continues to completion; call [`Task::abort`] to cancel it explicitly.
pub struct Task<T> {
    inner: TaskInner<T>,
}

impl<T> Task<T> {
    /// Creates an already-completed [`Task`] without allocating or scheduling work.
    #[inline]
    pub fn ready(value: T) -> Self {
        Self { inner: TaskInner::Ready(Some(value)) }
    }

    /// Wraps a [`JoinHandle`] in a [`Task`].
    #[inline]
    pub fn from_join_handle(handle: JoinHandle<T>) -> Self {
        Self { inner: TaskInner::Local(handle) }
    }

    /// Detaches this task so it keeps running to completion in the background.
    #[inline]
    pub fn detach(self) {
        drop(self);
    }

    /// Cancels the task if it has not yet finished.
    pub fn abort(&self) {
        match &self.inner {
            TaskInner::Ready(_) => {}
            TaskInner::Local(handle) => handle.abort(),
            TaskInner::Background { state, wake_abort } => {
                state.canceled.store(true, Ordering::Release);
                if let Some(wake) = wake_abort {
                    wake();
                } else {
                    state.complete(Err(JoinError::Canceled));
                }
            }
        }
    }

    /// Returns whether the task has finished (completed, canceled, or panicked).
    pub fn is_finished(&self) -> bool {
        match &self.inner {
            TaskInner::Ready(_) => true,
            TaskInner::Local(handle) => handle.is_finished(),
            TaskInner::Background { state, .. } => state.finished.load(Ordering::Acquire),
        }
    }
}

impl<T> From<JoinHandle<T>> for Task<T> {
    #[inline]
    fn from(handle: JoinHandle<T>) -> Self {
        Self::from_join_handle(handle)
    }
}

impl<T> Unpin for Task<T> {}

impl<T> Future for Task<T> {
    type Output = Result<T, JoinError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        match &mut this.inner {
            TaskInner::Ready(slot) => {
                let value = slot.take().expect("Task::ready polled after completion");
                Poll::Ready(Ok(value))
            }
            TaskInner::Local(handle) => Pin::new(handle).poll(cx),
            TaskInner::Background { state, .. } => {
                let mut slot = state.slot.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(result) = slot.result.take() {
                    Poll::Ready(result)
                } else {
                    slot.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        }
    }
}

impl<T> fmt::Debug for Task<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Task").field("finished", &self.is_finished()).finish()
    }
}

// ---------------------------------------------------------------------------
// ForegroundExecutor (!Send) & BackgroundExecutor (Send + Sync)
// ---------------------------------------------------------------------------

/// A single-threaded, `!Send` foreground executor bound to a UI [`Schedule`].
///
/// Compile-time `!Send` ensures futures spawned here can hold `Rc`, `RefCell`, and UI object
/// references across `.await` points without synchronization locks.
#[derive(Clone)]
pub struct ForegroundExecutor {
    schedule: Arc<dyn Schedule>,
    _not_send: PhantomData<*const ()>,
}

impl ForegroundExecutor {
    /// Creates a foreground executor backed by `schedule`.
    pub fn new(schedule: Arc<dyn Schedule>) -> Self {
        Self { schedule, _not_send: PhantomData }
    }

    /// Spawns a `!Send` future onto the foreground thread; its first poll is scheduled on the
    /// underlying [`Schedule`].
    pub fn spawn<F>(&self, future: F) -> Task<F::Output>
    where
        F: Future + 'static,
        F::Output: 'static,
    {
        Task::from_join_handle(spawn_local_on(future, self.schedule.clone(), FirstPoll::Scheduled))
    }

    /// Starts a `!Send` future immediately up to its first pending `.await`, then schedules
    /// subsequent polls on the underlying [`Schedule`].
    pub fn start<F>(&self, future: F) -> Task<F::Output>
    where
        F: Future + 'static,
        F::Output: 'static,
    {
        Task::from_join_handle(spawn_local_on(future, self.schedule.clone(), FirstPoll::Now))
    }

    /// Schedules a raw [`Runnable`] onto the foreground thread.
    pub fn schedule_runnable(&self, runnable: Runnable) {
        self.schedule.schedule_runnable(runnable);
    }
}

impl fmt::Debug for ForegroundExecutor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ForegroundExecutor").finish()
    }
}

/// A thread-safe background executor that runs `Send` compute and I/O work off the UI thread.
///
/// On macOS and iOS, tasks are dispatched directly onto Grand Central Dispatch
/// (`DISPATCH_QUEUE_PRIORITY_HIGH`) via [`Runnable::into_raw`] and [`Runnable::trampoline`].
/// On Linux, Windows, and Android, tasks run on a lazily initialized multi-core worker pool.
#[derive(Clone, Copy, Debug, Default)]
pub struct BackgroundExecutor;

impl BackgroundExecutor {
    /// Creates a handle to the platform background executor.
    #[inline]
    pub const fn new() -> Self {
        Self
    }

    /// Schedules a raw [`Runnable`] onto the OS background queue / worker pool.
    #[inline]
    pub fn schedule_runnable(&self, runnable: Runnable) {
        os_background::schedule(runnable);
    }

    /// Runs a synchronous `Send` closure on a background worker and returns a [`Task`] for its
    /// output.
    pub fn spawn_blocking<F, R>(&self, func: F) -> Task<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        let state = BackgroundState::new();
        let task_state = state.clone();
        os_background::schedule(Runnable::new(move || {
            if task_state.canceled.load(Ordering::Acquire) {
                task_state.complete(Err(JoinError::Canceled));
                return;
            }
            let outcome = match catch_unwind(AssertUnwindSafe(func)) {
                Ok(value) => Ok(value),
                Err(payload) => Err(JoinError::Panicked(payload)),
            };
            task_state.complete(outcome);
        }));
        Task { inner: TaskInner::Background { state, wake_abort: None } }
    }

    /// Spawns a `Send` async future onto the background executor and polls it to completion on
    /// background threads.
    pub fn spawn<F>(&self, future: F) -> Task<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        let state = BackgroundState::new();
        let runner = Arc::new(BackgroundFutureTask {
            future: Mutex::new(Some(Box::pin(future))),
            state: state.clone(),
            poll_state: AtomicU8::new(STATE_IDLE),
        });
        let abort_runner = runner.clone();
        runner.schedule();
        Task {
            inner: TaskInner::Background {
                state,
                wake_abort: Some(Arc::new(move || abort_runner.schedule())),
            },
        }
    }
}

// ---------------------------------------------------------------------------
// Bounded async SnapshotChannel (GPUI snapshot ping-pong pattern)
// ---------------------------------------------------------------------------

/// Error returned by [`SnapshotSender::try_send`].
#[derive(Debug, PartialEq, Eq)]
pub enum TrySendError<T> {
    /// The channel buffer is at capacity.
    Full(T),
    /// All receivers have been dropped or closed.
    Closed(T),
}

/// Error returned by [`SnapshotReceiver::try_recv`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TryRecvError {
    /// No items are currently buffered, but senders remain open.
    Empty,
    /// The channel is closed and all buffered items have been drained.
    Closed,
}

struct ChannelState<T> {
    queue: VecDeque<T>,
    capacity: usize,
    closed: bool,
    sender_count: usize,
    send_wakers: VecDeque<Waker>,
    recv_waker: Option<Waker>,
}

/// Sending half of a bounded async snapshot channel ([`snapshot_channel`]).
pub struct SnapshotSender<T> {
    shared: Arc<Mutex<ChannelState<T>>>,
}

/// Receiving half of a bounded async snapshot channel ([`snapshot_channel`]).
pub struct SnapshotReceiver<T> {
    shared: Arc<Mutex<ChannelState<T>>>,
}

/// Creates a bounded async channel for streaming immutable snapshots from background tasks back
/// to the UI thread with backpressure.
///
/// # Panics
/// Panics if `capacity == 0`.
pub fn snapshot_channel<T>(capacity: usize) -> (SnapshotSender<T>, SnapshotReceiver<T>) {
    assert!(capacity > 0, "snapshot_channel capacity must be greater than zero");
    let shared = Arc::new(Mutex::new(ChannelState {
        queue: VecDeque::with_capacity(capacity.min(64)),
        capacity,
        closed: false,
        sender_count: 1,
        send_wakers: VecDeque::new(),
        recv_waker: None,
    }));
    (SnapshotSender { shared: shared.clone() }, SnapshotReceiver { shared })
}

impl<T> Clone for SnapshotSender<T> {
    fn clone(&self) -> Self {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner).sender_count += 1;
        Self { shared: self.shared.clone() }
    }
}

impl<T> Drop for SnapshotSender<T> {
    fn drop(&mut self) {
        let waker = {
            let mut state = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.sender_count = state.sender_count.saturating_sub(1);
            if state.sender_count == 0 {
                state.closed = true;
                state.recv_waker.take()
            } else {
                None
            }
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl<T> SnapshotSender<T> {
    /// Attempts to push `value` without waiting.
    pub fn try_send(&self, value: T) -> Result<(), TrySendError<T>> {
        let waker = {
            let mut state = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            if state.closed {
                return Err(TrySendError::Closed(value));
            }
            if state.queue.len() >= state.capacity {
                return Err(TrySendError::Full(value));
            }
            state.queue.push_back(value);
            state.recv_waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
        Ok(())
    }

    /// Asynchronously sends `value`, awaiting capacity if the channel is full.
    pub fn send(&self, value: T) -> SnapshotSendFuture<'_, T> {
        SnapshotSendFuture { sender: self, value: Some(value) }
    }

    /// Closes the channel; receivers can still drain buffered items before observing `None`.
    pub fn close(&self) {
        let (recv_waker, send_wakers) = {
            let mut state = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.closed = true;
            (state.recv_waker.take(), std::mem::take(&mut state.send_wakers))
        };
        if let Some(waker) = recv_waker {
            waker.wake();
        }
        for waker in send_wakers {
            waker.wake();
        }
    }

    /// Returns whether the channel has been closed.
    pub fn is_closed(&self) -> bool {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner).closed
    }
}

/// Future returned by [`SnapshotSender::send`].
pub struct SnapshotSendFuture<'a, T> {
    sender: &'a SnapshotSender<T>,
    value: Option<T>,
}

impl<T> Unpin for SnapshotSendFuture<'_, T> {}

impl<T> Future for SnapshotSendFuture<'_, T> {
    type Output = Result<(), T>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let recv_waker = {
            let mut state = this.sender.shared.lock().unwrap_or_else(PoisonError::into_inner);
            if state.closed {
                return Poll::Ready(Err(this.value.take().expect("SnapshotSendFuture polled after completion")));
            }
            if state.queue.len() < state.capacity {
                let value = this.value.take().expect("SnapshotSendFuture polled after completion");
                state.queue.push_back(value);
                state.recv_waker.take()
            } else {
                state.send_wakers.push_back(cx.waker().clone());
                return Poll::Pending;
            }
        };
        if let Some(waker) = recv_waker {
            waker.wake();
        }
        Poll::Ready(Ok(()))
    }
}

impl<T> Drop for SnapshotReceiver<T> {
    fn drop(&mut self) {
        let send_wakers = {
            let mut state = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.closed = true;
            state.queue.clear();
            std::mem::take(&mut state.send_wakers)
        };
        for waker in send_wakers {
            waker.wake();
        }
    }
}

impl<T> SnapshotReceiver<T> {
    /// Attempts to receive the next buffered item without waiting.
    pub fn try_recv(&self) -> Result<T, TryRecvError> {
        let (item, send_waker) = {
            let mut state = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(item) = state.queue.pop_front() {
                (Ok(item), state.send_wakers.pop_front())
            } else if state.closed {
                (Err(TryRecvError::Closed), None)
            } else {
                (Err(TryRecvError::Empty), None)
            }
        };
        if let Some(waker) = send_waker {
            waker.wake();
        }
        item
    }

    /// Asynchronously receives the next item, returning `None` once all senders are closed and
    /// buffered items are drained.
    pub fn recv(&self) -> SnapshotRecvFuture<'_, T> {
        SnapshotRecvFuture { receiver: self }
    }

    /// Closes the channel so senders observe closure.
    pub fn close(&self) {
        let send_wakers = {
            let mut state = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.closed = true;
            std::mem::take(&mut state.send_wakers)
        };
        for waker in send_wakers {
            waker.wake();
        }
    }
}

/// Future returned by [`SnapshotReceiver::recv`].
pub struct SnapshotRecvFuture<'a, T> {
    receiver: &'a SnapshotReceiver<T>,
}

impl<T> Unpin for SnapshotRecvFuture<'_, T> {}

impl<T> Future for SnapshotRecvFuture<'_, T> {
    type Output = Option<T>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let (outcome, send_waker) = {
            let mut state = self.receiver.shared.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(item) = state.queue.pop_front() {
                (Poll::Ready(Some(item)), state.send_wakers.pop_front())
            } else if state.closed {
                (Poll::Ready(None), None)
            } else {
                state.recv_waker = Some(cx.waker().clone());
                (Poll::Pending, None)
            }
        };
        if let Some(waker) = send_waker {
            waker.wake();
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::block_on;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn task_ready_resolves_synchronously() {
        let out = block_on(Task::ready(99));
        assert_eq!(out.unwrap(), 99);
    }

    #[test]
    fn background_executor_runs_blocking_and_async_futures() {
        let bg = BackgroundExecutor::new();
        let blocking = bg.spawn_blocking(|| 21 * 2);
        assert_eq!(block_on(blocking).unwrap(), 42);

        let (tx, rx) = snapshot_channel::<usize>(2);
        let producer = bg.spawn(async move {
            for i in 1..=5 {
                tx.send(i).await.unwrap();
            }
            5usize
        });

        let sum = block_on(async move {
            let mut total = 0;
            while let Some(v) = rx.recv().await {
                total += v;
            }
            let sent = producer.await.unwrap();
            (total, sent)
        });
        assert_eq!(sum, (15, 5));
    }

    #[test]
    fn foreground_executor_spawns_non_send_rc_future() {
        let queue: Arc<Mutex<Vec<Runnable>>> = Arc::new(Mutex::new(Vec::new()));
        struct VecSchedule(Arc<Mutex<Vec<Runnable>>>);
        impl Schedule for VecSchedule {
            fn schedule(&self, poll: Box<dyn FnOnce() + Send>) {
                self.0.lock().unwrap().push(Runnable::new(poll));
            }
            fn schedule_runnable(&self, runnable: Runnable) {
                self.0.lock().unwrap().push(runnable);
            }
        }

        let fg = ForegroundExecutor::new(Arc::new(VecSchedule(queue.clone())));
        let local_counter = Rc::new(Cell::new(10u32));
        let counter_clone = local_counter.clone();
        let task = fg.spawn(async move {
            counter_clone.set(counter_clone.get() + 5);
            counter_clone.get()
        });
        assert_eq!(local_counter.get(), 10);
        let jobs = std::mem::take(&mut *queue.lock().unwrap());
        for job in jobs {
            job.run();
        }
        assert_eq!(block_on(task).unwrap(), 15);
        assert_eq!(local_counter.get(), 15);
    }

    #[test]
    fn snapshot_channel_backpressure_and_close() {
        let (tx, rx) = snapshot_channel::<u32>(2);
        assert_eq!(tx.try_send(1), Ok(()));
        assert_eq!(tx.try_send(2), Ok(()));
        assert_eq!(tx.try_send(3), Err(TrySendError::Full(3)));
        assert_eq!(rx.try_recv(), Ok(1));
        assert_eq!(tx.try_send(3), Ok(()));
        drop(tx);
        assert_eq!(rx.try_recv(), Ok(2));
        assert_eq!(rx.try_recv(), Ok(3));
        assert_eq!(rx.try_recv(), Err(TryRecvError::Closed));
    }
}
