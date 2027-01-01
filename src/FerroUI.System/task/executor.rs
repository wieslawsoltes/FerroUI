//! The task table, the poll loop and the queue of a thread (the module's documentation).

use super::join::{AbortHandle, Id, JoinCell, JoinError, JoinHandle};
use super::schedule::{FirstPoll, Schedule};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::ThreadId;

/// How a task ended without the output of its future: what its spawner is told.
pub(crate) enum Failure {
    /// The task was aborted, and its future dropped.
    Canceled,
    /// The future panicked: the payload of the panic.
    Panicked(Box<dyn Any + Send>),
}

/// The text of a panic payload: the message of `panic!` with a literal or a format, or a generic
/// text for any other payload.
pub(crate) fn panic_message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a task panicked".to_string())
}

pub(crate) type LocalFuture = Pin<Box<dyn Future<Output = ()>>>;
pub(crate) type OnFailure = Box<dyn FnOnce(Failure)>;
pub(crate) type LocalCallbackFn = Box<dyn FnOnce()>;

/// What another thread asks of a thread: to poll a task of its queue, to run a callback that
/// was registered there, or to forget one (and drop it there).
#[derive(Clone, Copy)]
enum Pending {
    Task(u64),
    Callback(u64),
    Forget(u64),
}

/// The queue of a thread: the wakes and callbacks that came from other threads, and the schedule
/// of the thread that is told of them.
pub(crate) struct Inbox {
    queue: Mutex<Vec<Pending>>,
    arrived: Condvar,
    schedule: Mutex<Option<Arc<dyn Schedule>>>,
}

impl Inbox {
    fn new() -> Self {
        Self { queue: Mutex::new(Vec::new()), arrived: Condvar::new(), schedule: Mutex::new(None) }
    }

    fn push(&self, pending: Pending) {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner).push(pending);
        self.arrived.notify_all();
        let schedule = self.schedule.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(schedule) = schedule {
            schedule.schedule(Box::new(|| {
                run_pending();
            }));
        }
    }

    fn take(&self) -> Vec<Pending> {
        std::mem::take(&mut *self.queue.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn is_empty(&self) -> bool {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner).is_empty()
    }

    /// Waits until something is in the queue.
    fn wait(&self) {
        let queue = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
        if queue.is_empty() {
            drop(self.arrived.wait(queue).unwrap_or_else(PoisonError::into_inner));
        }
    }
}

/// Where the wakes of a task go.
enum Route {
    /// The queue of the task's thread: a wake on that thread polls at once, one from another
    /// thread waits in the inbox.
    Thread(Arc<Inbox>),
    /// Every wake queues a poll on the schedule.
    Schedule(Arc<dyn Schedule>),
    /// The schedule that was current where the task was spawned ([`spawn_local`] in the work of a
    /// schedule, a dispatcher job): a wake on the task's thread while that schedule is current
    /// polls at once, any other wake queues one poll on it (the rule of `await` with a
    /// `SynchronizationContext`).
    Current(Arc<dyn Schedule>),
}

/// The part of a task that any thread reaches: its waker, and the abort of its handles.
pub(crate) struct Header {
    id: u64,
    /// The thread of the task: the spawning thread, or for [`spawn_on`] the thread where the
    /// schedule runs the first poll (unset until then).
    thread: OnceLock<ThreadId>,
    route: Route,
    /// A poll is queued on the schedule and has not started (one at a time).
    scheduled: AtomicBool,
    /// The task was aborted; its future is dropped on its thread.
    aborted: AtomicBool,
    /// The task has ended, and its future is dropped.
    finished: AtomicBool,
}

impl Header {
    fn new(route: Route, thread: Option<ThreadId>) -> Arc<Self> {
        let header = Arc::new(Self {
            id: NEXT_TASK.fetch_add(1, Ordering::Relaxed),
            thread: OnceLock::new(),
            route,
            scheduled: AtomicBool::new(false),
            aborted: AtomicBool::new(false),
            finished: AtomicBool::new(false),
        });
        if let Some(thread) = thread {
            let _ = header.thread.set(thread);
        }
        header
    }

    fn on_its_thread(&self) -> bool {
        try_thread_id().is_some_and(|current| self.thread.get() == Some(&current))
    }

    /// Queues a poll of the task: in the queue of its thread, or on its schedule unless one is
    /// queued there already.
    fn queue_poll(self: &Arc<Self>) {
        match &self.route {
            Route::Thread(inbox) => inbox.push(Pending::Task(self.id)),
            Route::Schedule(schedule) | Route::Current(schedule) => {
                if !self.scheduled.swap(true, Ordering::AcqRel) {
                    let header = self.clone();
                    schedule.schedule(Box::new(move || {
                        header.scheduled.store(false, Ordering::Release);
                        poll_task(header.id);
                    }));
                }
            }
        }
    }

    /// Aborts the task: on its thread its future is dropped at once (after the poll that runs,
    /// when it is polled), from another thread when that thread polls it next.
    pub(crate) fn abort(self: &Arc<Self>) {
        self.aborted.store(true, Ordering::Release);
        if self.on_its_thread() {
            poll_task(self.id);
        } else {
            self.queue_poll();
        }
    }

    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    pub(crate) fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }
}

impl Wake for Header {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        match &self.route {
            Route::Thread(_) if self.on_its_thread() => {
                poll_task(self.id);
            }
            Route::Current(schedule) if self.on_its_thread() && is_current_schedule(schedule) => {
                poll_task(self.id);
            }
            _ => self.queue_poll(),
        }
    }
}

/// A task in the table of its thread.
struct LocalTask {
    header: Arc<Header>,
    waker: Waker,
    future: RefCell<Option<LocalFuture>>,
    on_failure: RefCell<Option<OnFailure>>,
    polling: Cell<bool>,
    repoll: Cell<bool>,
}

crate::ferro_thread_local! {
    /// The tasks of the thread, by id.
    static TASKS: RefCell<HashMap<u64, Rc<LocalTask>>> = RefCell::new(HashMap::new());
    /// The queue of the thread.
    static INBOX: Arc<Inbox> = Arc::new(Inbox::new());
    /// The callbacks of the thread that another thread may ask to run, by id.
    static CALLBACKS: RefCell<HashMap<u64, LocalCallbackFn>> = RefCell::new(HashMap::new());
    /// The id of the task being polled on the thread ([`try_id`]).
    static CURRENT: Cell<Option<u64>> = const { Cell::new(None) };
    /// The schedule of the work that runs on the thread ([`current_schedule`]).
    static CURRENT_SCHEDULE: RefCell<Option<Arc<dyn Schedule>>> = const { RefCell::new(None) };
    /// The id of the thread, kept once known ([`thread_id`]).
    static THREAD_ID: Cell<Option<ThreadId>> = const { Cell::new(None) };
}

/// The id of the calling thread, kept in a variable of the thread the first time it is asked
/// for. Taking it from `std::thread::current` again while the thread ends panics once the
/// standard library has destroyed its own data of the thread, and the values of the thread
/// (a dispatcher with its queued work) are destroyed after that: the work they drop forgets its
/// callbacks and compares threads (#567).
fn thread_id() -> ThreadId {
    try_thread_id().unwrap_or_else(|| std::thread::current().id())
}

/// The id of the calling thread when it is known without `std::thread::current`, or can still be
/// taken from it; `None` once the variables of the thread are destroyed, as the thread ends.
fn try_thread_id() -> Option<ThreadId> {
    THREAD_ID
        .try_with(|id| match id.get() {
            Some(id) => id,
            None => {
                let current = std::thread::current().id();
                id.set(Some(current));
                current
            }
        })
        .ok()
}

/// The ids of the tasks and of the callbacks, unique in the process so that a poll or a request
/// that reaches the wrong thread finds nothing.
static NEXT_TASK: AtomicU64 = AtomicU64::new(1);
static NEXT_CALLBACK: AtomicU64 = AtomicU64::new(1);

/// Polls a task of the current thread: again after the poll when it was woken from inside it
/// (the queue of the thread, or the schedule it was spawned in while that is current) or a queued
/// poll ran inside it (a schedule, which gets a new poll);
/// ends it when its future is ready, panics, or the task was aborted. False when the thread has
/// no such task.
fn poll_task(id: u64) -> bool {
    let Some(task) = TASKS.try_with(|tasks| tasks.borrow().get(&id).cloned()).ok().flatten() else { return false };
    if task.polling.get() {
        task.repoll.set(true);
        return true;
    }
    loop {
        if task.header.aborted.load(Ordering::Acquire) {
            end_task(&task, Some(Failure::Canceled));
            return true;
        }
        task.polling.set(true);
        task.repoll.set(false);
        let polled = {
            let mut slot = task.future.borrow_mut();
            match slot.as_mut() {
                Some(future) => {
                    let mut context = Context::from_waker(&task.waker);
                    let previous = CURRENT.try_with(|current| current.replace(Some(id))).ok().flatten();
                    // Boundary (#567): the future is application code; its panic fails the task
                    // (`JoinError::Panicked` for its handle), as an exception faults a task of the
                    // reference, instead of unwinding through the poll loop.
                    let polled = catch_unwind(AssertUnwindSafe(|| future.as_mut().poll(&mut context)));
                    let _ = CURRENT.try_with(|current| current.set(previous));
                    Some(polled)
                }
                None => None,
            }
        };
        task.polling.set(false);
        match polled {
            None => return true,
            Some(Ok(Poll::Ready(()))) => {
                end_task(&task, None);
                return true;
            }
            Some(Err(payload)) => {
                end_task(&task, Some(Failure::Panicked(payload)));
                return true;
            }
            Some(Ok(Poll::Pending)) => {}
        }
        if task.header.aborted.load(Ordering::Acquire) {
            end_task(&task, Some(Failure::Canceled));
            return true;
        }
        if !task.repoll.get() {
            return true;
        }
        let queued = match &task.header.route {
            Route::Thread(_) => false,
            Route::Schedule(_) => true,
            Route::Current(schedule) => !is_current_schedule(schedule),
        };
        if queued {
            task.header.queue_poll();
            return true;
        }
    }
}

/// Removes a task from the table, drops its future, and tells its spawner of a failure.
fn end_task(task: &LocalTask, failure: Option<Failure>) {
    task.header.finished.store(true, Ordering::Release);
    let removed = TASKS.try_with(|tasks| tasks.borrow_mut().remove(&task.header.id)).ok().flatten();
    let future = task.future.borrow_mut().take();
    let on_failure = task.on_failure.borrow_mut().take();
    // Dropped outside of the borrows: what the future holds may wake, spawn or abort tasks.
    drop(future);
    drop(removed);
    if let (Some(failure), Some(on_failure)) = (failure, on_failure) {
        on_failure(failure);
    }
}

/// Where the wakes of a task spawned on the current thread without a schedule go: the schedule of
/// the work that spawns it when there is one ([`current_schedule`]: a dispatcher job), the queue of
/// the thread otherwise.
fn local_route() -> Route {
    match current_schedule() {
        Some(schedule) => Route::Current(schedule),
        None => Route::Thread(INBOX.with(Arc::clone)),
    }
}

fn spawn_routed(future: LocalFuture, route: Route, first_poll: FirstPoll, on_failure: OnFailure) -> Arc<Header> {
    let header = Header::new(route, Some(thread_id()));
    start_task(header.clone(), future, on_failure, first_poll);
    header
}

/// Adds the task of `header` to the table of the current thread, tells its schedule, and polls
/// it or queues its first poll.
fn start_task(header: Arc<Header>, future: LocalFuture, on_failure: OnFailure, first_poll: FirstPoll) {
    let id = header.id;
    let task = Rc::new(LocalTask {
        header: header.clone(),
        waker: Waker::from(header.clone()),
        future: RefCell::new(Some(future)),
        on_failure: RefCell::new(Some(on_failure)),
        polling: Cell::new(false),
        repoll: Cell::new(false),
    });
    TASKS.with_borrow_mut(|tasks| tasks.insert(id, task));
    if let Route::Schedule(schedule) = &header.route {
        // The schedule may end the task here (a dispatcher that has shut down aborts it).
        schedule.spawned(AbortHandle::new(header.clone()));
    }
    if header.is_finished() {
        return;
    }
    match first_poll {
        FirstPoll::Now => {
            poll_task(id);
        }
        FirstPoll::Scheduled => header.queue_poll(),
    }
}

/// Lightweight future wrapper that writes the output of `future` to `cell` without generating
/// a coroutine state machine or forcing `opt-level = 3` inlining of cold `-Oz` inner futures.
struct HandleFuture<F: Future> {
    future: F,
    cell: Arc<JoinCell<F::Output>>,
}

impl<F: Future> Future for HandleFuture<F> {
    type Output = ();

    #[optimize(size)]
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        // SAFETY: `future` is structurally pinned and `cell` is never pinned.
        let (future, cell) = unsafe {
            let this = self.get_unchecked_mut();
            (Pin::new_unchecked(&mut this.future), &this.cell)
        };
        match future.poll(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(value) => {
                drop(cell.complete(Ok(value)));
                Poll::Ready(())
            }
        }
    }
}

/// The future of a task with a handle: `future`, whose output is written to `cell`.
fn handle_future<F>(future: F, cell: Arc<JoinCell<F::Output>>) -> LocalFuture
where
    F: Future + 'static,
    F::Output: 'static,
{
    Box::pin(HandleFuture { future, cell })
}

/// Lightweight future wrapper for [`spawn_local_on_result`].
struct ResultFuture<F, T> {
    future: F,
    cell: Arc<JoinCell<T>>,
}

impl<F, T> Future for ResultFuture<F, T>
where
    F: Future<Output = Result<T, JoinError>>,
{
    type Output = ();

    #[optimize(size)]
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        // SAFETY: `future` is structurally pinned and `cell` is never pinned.
        let (future, cell) = unsafe {
            let this = self.get_unchecked_mut();
            (Pin::new_unchecked(&mut this.future), &this.cell)
        };
        match future.poll(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(outcome) => {
                drop(cell.complete(outcome));
                Poll::Ready(())
            }
        }
    }
}

/// The future of a task whose outcome its future gives: the output of `future`, an error
/// included, is written to `cell` ([`spawn_local_on_result`]).
fn result_future<F, T>(future: F, cell: Arc<JoinCell<T>>) -> LocalFuture
where
    F: Future<Output = Result<T, JoinError>> + 'static,
    T: 'static,
{
    Box::pin(ResultFuture { future, cell })
}

/// What a task with a handle does when it fails: writes the failure to `cell`.
fn handle_failure<T: 'static>(cell: Arc<JoinCell<T>>) -> OnFailure {
    Box::new(move |failure: Failure| {
        // A panic after the outcome was written (in what the completion ran) cannot fault the
        // task: it goes on from the call that polled it.
        if let Some(Err(JoinError::Panicked(payload))) = cell.complete(Err(failure.into())) {
            // Boundary (#567): the panic of the poll that cannot fault the task is raised again
            // to the caller of the poll (belongs to the catch of `poll_task`).
            std::panic::resume_unwind(payload);
        }
    })
}

fn spawn_with_handle<F>(future: F, route: Route, first_poll: FirstPoll) -> JoinHandle<F::Output>
where
    F: Future + 'static,
    F::Output: 'static,
{
    let cell = Arc::new(JoinCell::new());
    let header = spawn_routed(handle_future(future, cell.clone()), route, first_poll, handle_failure(cell.clone()));
    JoinHandle::new(header, cell)
}

/// Runs `future` as a task of the current thread, in the queue of the thread, and gives its
/// handle. The future is polled at once, up to its first pending await, and again whenever it is
/// woken: at once on this thread (inside the call that wakes it, or right after its own poll when
/// the wake comes from inside it), and when the thread runs [`run_pending`] for a wake from
/// another thread (the module's documentation).
///
/// Spawned in the work of a schedule ([`current_schedule`]: a dispatcher job), the task takes that
/// schedule instead: a wake on this thread while the same schedule is current (a job of the same
/// dispatcher and priority) polls it at once, as above; any other wake, from this thread or
/// another, queues one poll on the schedule (a job at that priority). This is the rule of `await`
/// in .NET, which runs a continuation inline when the completing code runs in the captured
/// `SynchronizationContext` and posts it there otherwise.
pub fn spawn_local<F>(future: F) -> JoinHandle<F::Output>
where
    F: Future + 'static,
    F::Output: 'static,
{
    spawn_with_handle(future, local_route(), FirstPoll::Now)
}

/// Runs `future` as a task of the current thread whose polls run on `schedule`, and gives its
/// handle. Every wake, from any thread, queues one poll on the schedule; the first poll runs
/// inside this call or is queued as well (`first_poll`).
pub fn spawn_local_on<F>(future: F, schedule: Arc<dyn Schedule>, first_poll: FirstPoll) -> JoinHandle<F::Output>
where
    F: Future + 'static,
    F::Output: 'static,
{
    spawn_with_handle(future, Route::Schedule(schedule), first_poll)
}

/// Runs `future` as a task of the current thread whose polls run on `schedule`, as
/// [`spawn_local_on`], and gives a handle whose outcome is the output of the future: `Ok(value)`
/// is the value of the task, and `Err(error)` ends the task with `error`, as if it had been
/// aborted ([`JoinError::Canceled`]) or had panicked ([`JoinError::Panicked`], whose payload
/// the future makes). A future reports the failure of its task this way without unwinding, so
/// that the failure reaches the observers of the handle with `panic = "abort"` too (#567). A
/// panic of the future still fails the task as with [`spawn_local_on`], and an abort still
/// cancels it.
pub fn spawn_local_on_result<F, T>(future: F, schedule: Arc<dyn Schedule>, first_poll: FirstPoll) -> JoinHandle<T>
where
    F: Future<Output = Result<T, JoinError>> + 'static,
    T: 'static,
{
    let cell = Arc::new(JoinCell::new());
    let header = spawn_routed(
        result_future(future, cell.clone()),
        Route::Schedule(schedule),
        first_poll,
        handle_failure(cell.clone()),
    );
    JoinHandle::new(header, cell)
}

/// Runs the future that `create` makes as a task of the thread of `schedule`, and gives its
/// handle, from any thread: `create` is `Send`, the future it makes need not be. The schedule is
/// given one piece of work that, on its thread, calls `create` and polls the future at once (both
/// inside that work, as [`FirstPoll::Now`] does inside a spawning call); every later wake queues a
/// poll there, as for [`spawn_local_on`].
///
/// The task ends canceled when it is aborted before that work runs, or when the schedule drops the
/// work without running it (a dispatcher that has shut down); a panic of `create` faults it like a
/// panic of the future.
pub fn spawn_on<C, F>(create: C, schedule: Arc<dyn Schedule>) -> JoinHandle<F::Output>
where
    C: FnOnce() -> F + Send + 'static,
    F: Future + 'static,
    F::Output: Send + 'static,
{
    let header = Header::new(Route::Schedule(schedule.clone()), None);
    // The work below is the task's queued poll until it runs.
    header.scheduled.store(true, Ordering::Release);
    let cell = Arc::new(JoinCell::new());
    let start = Start { header: header.clone(), cell: cell.clone(), create: Some(create) };
    schedule.schedule(Box::new(move || start.run::<F>()));
    JoinHandle::new(header, cell)
}

/// The first work of a task of [`spawn_on`]: makes its future on the schedule's thread and starts
/// it there; dropped without running, it cancels the task.
struct Start<C, T> {
    header: Arc<Header>,
    cell: Arc<JoinCell<T>>,
    create: Option<C>,
}

impl<C, T: 'static> Start<C, T> {
    fn run<F>(mut self)
    where
        C: FnOnce() -> F,
        F: Future<Output = T> + 'static,
    {
        let Some(create) = self.create.take() else { return };
        let header = self.header.clone();
        let _ = header.thread.set(thread_id());
        header.scheduled.store(false, Ordering::Release);
        if header.aborted.load(Ordering::Acquire) {
            header.finished.store(true, Ordering::Release);
            drop(self.cell.complete(Err(JoinError::Canceled)));
            return;
        }
        // Boundary (#567): `create` is application code; its panic fails the task, as a panic of
        // the future does.
        let future = match catch_unwind(AssertUnwindSafe(create)) {
            Ok(future) => future,
            Err(payload) => {
                header.finished.store(true, Ordering::Release);
                drop(self.cell.complete(Err(JoinError::Panicked(payload))));
                return;
            }
        };
        let cell = self.cell.clone();
        start_task(header, handle_future(future, cell.clone()), handle_failure(cell), FirstPoll::Now);
    }
}

impl<C, T> Drop for Start<C, T> {
    fn drop(&mut self) {
        if self.create.take().is_some() {
            self.header.finished.store(true, Ordering::Release);
            drop(self.cell.complete(Err(JoinError::Canceled)));
        }
    }
}

/// The id of the task being polled on the current thread, `None` outside of a poll of a task of
/// this module. In a task polled inside the poll of another (a wake of a task of the thread's
/// queue), the inner one.
pub fn try_id() -> Option<Id> {
    CURRENT.try_with(Cell::get).ok().flatten().map(Id::new)
}

/// Polls the task `id` of the current thread now, inside the calling code, whatever its schedule:
/// what moves one continuation of a task into the work of another schedule (a dispatcher job of
/// another priority). A task that is being polled is not polled inside its own poll: it is marked,
/// and polled again once that poll has returned (through its schedule, or at once for the queue of
/// the thread), as for a queued poll. False when the current thread has no such task (it has
/// ended, or belongs to another thread).
pub fn poll_now(id: Id) -> bool {
    poll_task(id.get())
}

/// Makes `schedule` the schedule of the current thread, `None` removes it: when a wake of a task
/// of the thread's queue, or a callback of the thread (`CancellationToken::register_local`), comes
/// from another thread, the schedule is given work that runs [`run_pending`]. When a schedule is
/// set, the wakes that are waiting already run at once. A dispatcher is the schedule of its thread
/// from its start to its shutdown.
pub fn set_thread_schedule(schedule: Option<Arc<dyn Schedule>>) {
    let Ok(inbox) = INBOX.try_with(Arc::clone) else { return };
    let installed = schedule.is_some();
    let previous = std::mem::replace(&mut *inbox.schedule.lock().unwrap_or_else(PoisonError::into_inner), schedule);
    drop(previous);
    if installed && !inbox.is_empty() {
        run_pending();
    }
}

/// The schedule of the current thread ([`set_thread_schedule`]), `None` when it has none.
pub fn thread_schedule() -> Option<Arc<dyn Schedule>> {
    INBOX.try_with(|inbox| inbox.schedule.lock().unwrap_or_else(PoisonError::into_inner).clone()).ok().flatten()
}

/// The schedule of the work that runs now on the current thread, which the schedule that runs it
/// set ([`set_current_schedule`]): in a dispatcher job, the dispatcher at the priority of the job.
/// `None` outside of such work. What `SynchronizationContext.Current` is for .NET code: a task
/// spawned with [`spawn_local`] takes it, and the code that posts back to where it started (the
/// reactive libraries) captures it.
pub fn current_schedule() -> Option<Arc<dyn Schedule>> {
    CURRENT_SCHEDULE.try_with(|current| current.borrow().clone()).ok().flatten()
}

/// Makes `schedule` the schedule of the work that runs now on the current thread
/// ([`current_schedule`]), and gives the previous one, which the caller restores when the work
/// ends: for a schedule that runs work (a dispatcher sets it around each job).
pub fn set_current_schedule(schedule: Option<Arc<dyn Schedule>>) -> Option<Arc<dyn Schedule>> {
    CURRENT_SCHEDULE.try_with(|current| current.replace(schedule)).ok().flatten()
}

/// Whether `schedule` is the schedule of the work that runs now on the current thread
/// ([`current_schedule`]), by its [`identity`](Schedule::identity).
pub fn is_current_schedule(schedule: &Arc<dyn Schedule>) -> bool {
    current_schedule().is_some_and(|current| current.identity() == schedule.identity())
}

/// Puts back the current schedule that a call replaced, when dropped.
struct RestoreSchedule(Option<Option<Arc<dyn Schedule>>>);

impl Drop for RestoreSchedule {
    fn drop(&mut self) {
        if let Some(previous) = self.0.take() {
            // Dropped outside of the borrow of the slot.
            let replaced = set_current_schedule(previous);
            drop(replaced);
        }
    }
}

/// Polls the tasks of the current thread's queue that other threads woke, and runs the callbacks
/// they asked for, in the order they came, until none is left; true when there was any.
pub fn run_pending() -> bool {
    let inbox = INBOX.with(Arc::clone);
    let mut ran = false;
    loop {
        let pending = inbox.take();
        if pending.is_empty() {
            return ran;
        }
        ran = true;
        for item in pending {
            match item {
                Pending::Task(id) => {
                    poll_task(id);
                }
                Pending::Callback(id) => run_callback(id),
                Pending::Forget(id) => forget_callback(id),
            }
        }
    }
}

/// Runs `future` on the current thread until it ends, and gives its output: it is spawned in the
/// queue of the thread ([`spawn_local`]), and the thread waits for wakes from other threads in
/// between (a thread with nothing else to run: a console program, a test, a worker). While it
/// runs, no schedule is current ([`current_schedule`]), so the tasks that its future spawns are in
/// the queue of the thread too, which this waits on.
///
/// # Panics
/// With the panic of the future. Never returns when nothing wakes the future again: a future that
/// waits for this thread itself (work queued on a schedule of the thread) has to be ended by
/// something that runs before it waits.
pub fn block_on<F>(future: F) -> F::Output
where
    F: Future + 'static,
    F::Output: 'static,
{
    let _restore = RestoreSchedule(Some(set_current_schedule(None)));
    let inbox = INBOX.with(Arc::clone);
    let handle = spawn_with_handle(future, Route::Thread(inbox.clone()), FirstPoll::Now);
    loop {
        run_pending();
        if let Some(outcome) = handle.try_take() {
            return match outcome {
                Ok(output) => output,
                // Boundary (#567): the panic of the future is raised again to the caller, as
                // `block_on` documents (belongs to the catch of `poll_task`).
                Err(error) => error.resume_unwind(),
            };
        }
        inbox.wait();
    }
}

/// A callback of the current thread that any thread can ask to run ([`LocalCallbackHandle::run`]):
/// on this thread it runs at once, from another it waits in the queue of this thread.
pub(crate) struct LocalCallback {
    id: u64,
    thread: ThreadId,
    inbox: Arc<Inbox>,
    /// The callback belongs to its thread.
    _thread_bound: std::marker::PhantomData<Rc<()>>,
}

impl LocalCallback {
    pub(crate) fn register(callback: LocalCallbackFn) -> Self {
        let id = NEXT_CALLBACK.fetch_add(1, Ordering::Relaxed);
        CALLBACKS.with_borrow_mut(|callbacks| callbacks.insert(id, callback));
        Self { id, thread: thread_id(), inbox: INBOX.with(Arc::clone), _thread_bound: std::marker::PhantomData }
    }

    /// The part that crosses threads.
    pub(crate) fn handle(&self) -> LocalCallbackHandle {
        LocalCallbackHandle { id: self.id, thread: self.thread, inbox: self.inbox.clone() }
    }
}

/// Asks for a [`LocalCallback`] to run, from any thread; as a [`Waker`], waking it runs it.
pub(crate) struct LocalCallbackHandle {
    id: u64,
    thread: ThreadId,
    inbox: Arc<Inbox>,
}

impl LocalCallbackHandle {
    pub(crate) fn run(&self) {
        if try_thread_id() == Some(self.thread) {
            run_callback(self.id);
        } else {
            self.inbox.push(Pending::Callback(self.id));
        }
    }

    /// Forgets the callback unless it ran, from any thread: at once on the thread of the
    /// callback; from another thread through the queue of the callback's thread, which drops the
    /// callback there (it need not be `Send`). On a thread whose variables are already destroyed
    /// (it is ending, and its dispatcher with the work it drops is being destroyed) nothing is
    /// done: a callback of this thread went with the thread's variables, and queuing would ask
    /// the schedule of a dispatcher that is being destroyed to run. A callback of another thread
    /// then stays registered until that thread ends.
    pub(crate) fn forget(&self) {
        match try_thread_id() {
            Some(current) if current == self.thread => forget_callback(self.id),
            Some(_) => self.inbox.push(Pending::Forget(self.id)),
            None => {}
        }
    }
}

/// Runs a [`LocalCallback`] once ([`run`](Self::run)), or forgets it when dropped without
/// running it (work that a schedule dropped).
pub(crate) struct RunCallback(Option<LocalCallbackHandle>);

impl RunCallback {
    pub(crate) fn new(handle: LocalCallbackHandle) -> Self {
        Self(Some(handle))
    }

    pub(crate) fn run(mut self) {
        if let Some(handle) = self.0.take() {
            handle.run();
        }
    }
}

impl Drop for RunCallback {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            handle.forget();
        }
    }
}

impl Wake for LocalCallbackHandle {
    fn wake(self: Arc<Self>) {
        self.run();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.run();
    }
}

fn run_callback(id: u64) {
    let callback = CALLBACKS.try_with(|callbacks| callbacks.borrow_mut().remove(&id)).ok().flatten();
    if let Some(callback) = callback {
        callback();
    }
}

fn forget_callback(id: u64) {
    // Dropped outside of the borrow: the callback may own something that registers another.
    let removed = CALLBACKS.try_with(|callbacks| callbacks.borrow_mut().remove(&id)).ok().flatten();
    drop(removed);
}
