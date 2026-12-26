//! Headless unit test session, test attributes, and assembly isolation helpers
//! integrated with FerroUI `AppBuilder`, `Application`, `Control`, and `IToolTipService`.

use crate::headless::{release_headless_compositor, FerroHeadlessPlatformExtensions};
#[cfg(feature = "headless-harfbuzz")]
use crate::HarfBuzzApplicationExtensions;
use ferroui_base::media::{FontManager, MediaContext};
use ferroui_base::reactive::IDisposable;
use ferroui_base::threading::{CancellationToken, Canceled, Dispatcher, DispatcherFrame, DispatcherPriority};
use ferroui_base::{FerroLocator, LocatorExtensions};
use ferroui_controls::{AppBuilder, Application, Control, IToolTipService};
use ferroui_headless::{FerroHeadlessPlatform, FerroHeadlessPlatformOptions};
use ferroui_system::task::oneshot;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Sets up global test framework using the application builder passed as a parameter.
#[derive(Clone, Copy, Debug)]
pub struct FerroTestApplicationAttribute {
    app_builder_entry_point_type: fn() -> AppBuilder,
}

impl FerroTestApplicationAttribute {
    /// Creates instance of [`FerroTestApplicationAttribute`].
    pub const fn new(app_builder_entry_point_type: fn() -> AppBuilder) -> Self {
        Self { app_builder_entry_point_type }
    }

    pub fn app_builder_entry_point_type(&self) -> fn() -> AppBuilder {
        self.app_builder_entry_point_type
    }
}

/// Defines the isolation level for headless unit tests, controlling how the
/// application and its associated dispatcher are managed between test runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FerroTestIsolationLevel {
    /// Reuses a single application and dispatcher instance across all tests within the assembly.
    PerAssembly,
    /// Recreates the application and dispatcher for each individual test method.
    PerTest,
}

/// Specifies how headless unit tests should be isolated from each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FerroTestIsolationAttribute {
    isolation_level: FerroTestIsolationLevel,
}

impl FerroTestIsolationAttribute {
    pub const fn new(isolation_level: FerroTestIsolationLevel) -> Self {
        Self { isolation_level }
    }

    /// Gets the isolation level for headless tests.
    pub fn isolation_level(&self) -> FerroTestIsolationLevel {
        self.isolation_level
    }
}

/// A panic payload: what the original carries as an exception.
type Exception = Box<dyn Any + Send + 'static>;

/// A test assembly as the session sees it: its name, by which
/// [`HeadlessUnitTestSession::get_or_start_for_assembly`] keeps one session
/// per assembly, and the two assembly attributes of the original.
#[derive(Debug)]
pub struct FerroTestAssembly {
    pub name: &'static str,
    pub test_application: Option<FerroTestApplicationAttribute>,
    pub test_isolation: Option<FerroTestIsolationAttribute>,
}

struct TaskCompletionSource<T>(oneshot::Sender<Result<T, Exception>>);

impl<T> TaskCompletionSource<T> {
    fn new() -> (Self, HeadlessUnitTestTask<T>) {
        let (sender, receiver) = oneshot::channel();
        (Self(sender), HeadlessUnitTestTask { receiver })
    }

    fn set_result(self, result: T) {
        let _ = self.0.send(Ok(result));
    }

    fn set_exception(self, exception: Exception) {
        let _ = self.0.send(Err(exception));
    }

    fn set_canceled(self) {
        drop(self);
    }
}

/// The outcome of an action dispatched to a [`HeadlessUnitTestSession`].
pub struct HeadlessUnitTestTask<T> {
    receiver: oneshot::Receiver<Result<T, Exception>>,
}

impl<T> HeadlessUnitTestTask<T> {
    /// Whether the task has finished: completed, failed or cancelled.
    pub fn is_completed(&self) -> bool {
        self.receiver.is_finished()
    }

    /// Blocks until the task has finished and takes its result.
    pub fn wait(self) -> Result<T, Canceled> {
        Self::take(self.receiver.blocking_recv())
    }

    /// Blocks until the task has finished or `timeout` has passed.
    pub fn wait_timeout(self, timeout: Duration) -> Result<T, Canceled> {
        let mut receiver = self.receiver;
        match receiver.recv_timeout(timeout) {
            Ok(None) => panic!("The operation has timed out."),
            Ok(Some(outcome)) => Self::take(Ok(outcome)),
            Err(canceled) => Self::take(Err(canceled)),
        }
    }

    fn take(outcome: Result<Result<T, Exception>, Canceled>) -> Result<T, Canceled> {
        match outcome {
            Ok(Ok(result)) => Ok(result),
            Ok(Err(exception)) => resume_unwind(exception),
            Err(canceled) => Err(canceled),
        }
    }
}

struct SessionThread {
    app_builder: AppBuilder,
    shared_priority: Cell<Option<DispatcherPriority>>,
}

type WorkItem = Box<dyn FnOnce(&SessionThread) + Send + 'static>;

#[derive(Default)]
struct QueueState {
    items: VecDeque<WorkItem>,
    adding_completed: bool,
}

#[derive(Default)]
struct BlockingQueue {
    state: Mutex<QueueState>,
    changed: Condvar,
}

impl BlockingQueue {
    fn lock(&self) -> MutexGuard<'_, QueueState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(&self, item: WorkItem) {
        let mut state = self.lock();
        if state.adding_completed {
            drop(state);
            panic!("The collection has been marked as complete with regards to additions.");
        }
        state.items.push_back(item);
        self.changed.notify_all();
    }

    fn take(&self, cancellation_token: &CancellationToken) -> Option<WorkItem> {
        let mut state = self.lock();
        loop {
            if cancellation_token.is_cancelled() {
                return None;
            }
            if let Some(item) = state.items.pop_front() {
                return Some(item);
            }
            state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn wake(&self) {
        let _state = self.lock();
        self.changed.notify_all();
    }

    fn complete_adding(&self) {
        let dropped = {
            let mut state = self.lock();
            state.adding_completed = true;
            std::mem::take(&mut state.items)
        };
        drop(dropped);
    }
}

/// Headless unit test session executing UI tests on a dedicated UI dispatcher thread.
pub struct HeadlessUnitTestSession {
    cancellation_token: CancellationToken,
    queue: Arc<BlockingQueue>,
    dispatch_task: Mutex<Option<JoinHandle<()>>>,
    isolated: bool,
}

fn sessions() -> &'static Mutex<HashMap<&'static str, Arc<HeadlessUnitTestSession>>> {
    static SESSIONS: OnceLock<Mutex<HashMap<&'static str, Arc<HeadlessUnitTestSession>>>> = OnceLock::new();
    SESSIONS.get_or_init(Default::default)
}

static HEADLESS_ASSEMBLY: FerroTestAssembly =
    FerroTestAssembly { name: "ferroui-headless", test_application: None, test_isolation: None };

struct ReleaseCompositorOnDrop;

impl Drop for ReleaseCompositorOnDrop {
    fn drop(&mut self) {
        release_headless_compositor();
    }
}

impl HeadlessUnitTestSession {
    /// Queues an action on the dispatcher thread.
    pub fn dispatch(
        &self,
        action: impl FnOnce() + Send + 'static,
        cancellation_token: CancellationToken,
    ) -> HeadlessUnitTestTask<()> {
        self.dispatch_core(
            move || {
                action();
                std::future::ready(())
            },
            cancellation_token,
        )
    }

    /// Queues an action with a result on the dispatcher thread.
    pub fn dispatch_result<TResult: Send + 'static>(
        &self,
        action: impl FnOnce() -> TResult + Send + 'static,
        cancellation_token: CancellationToken,
    ) -> HeadlessUnitTestTask<TResult> {
        self.dispatch_core(move || std::future::ready(action()), cancellation_token)
    }

    /// Queues an async operation on the dispatcher thread.
    pub fn dispatch_task<F, Fut>(&self, action: F, cancellation_token: CancellationToken) -> HeadlessUnitTestTask<Fut::Output>
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future + 'static,
        Fut::Output: Send + 'static,
    {
        self.dispatch_core(action, cancellation_token)
    }

    fn dispatch_core<F, Fut>(&self, action: F, cancellation_token: CancellationToken) -> HeadlessUnitTestTask<Fut::Output>
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future + 'static,
        Fut::Output: Send + 'static,
    {
        if self.cancellation_token.is_cancelled() {
            panic!("Cannot access a disposed object.\nObject name: 'Session was already disposed.'.");
        }

        let token = self.cancellation_token.clone();
        let isolated = self.isolated;

        let (tcs, task) = TaskCompletionSource::<Fut::Output>::new();
        self.queue.add(Box::new(move |session: &SessionThread| {
            let cts = CancellationToken::new();
            let global_cts = {
                let cts = cts.clone();
                token.register(move || cts.cancel())
            };
            let local_cts = {
                let cts = cts.clone();
                cancellation_token.register(move || cts.cancel())
            };

            let application = match catch_unwind(AssertUnwindSafe(|| {
                if isolated {
                    session.ensure_isolated_application()
                } else {
                    session.ensure_shared_application()
                }
            })) {
                Ok(application) => application,
                Err(ex) => {
                    tcs.set_exception(ex);
                    local_cts.dispose();
                    global_cts.dispose();
                    return;
                }
            };

            let mut should_cancel = false;
            let mut caught: Option<Exception> = None;
            let mut result: Option<Fut::Output> = None;

            match catch_unwind(AssertUnwindSafe(|| {
                let future = action();
                let guard = cts.clone().drop_guard();
                let mut task = Dispatcher::ui_thread().start_local(async move {
                    let _guard = guard;
                    future.await
                });
                if task.is_finished() {
                    return Some(result_of(&mut task));
                }

                if cts.is_cancelled() {
                    should_cancel = true;
                    None
                } else {
                    let frame = DispatcherFrame::new();
                    let inner_cts = {
                        let frame = frame.clone();
                        cts.register(move || frame.set_continue(false))
                    };
                    Dispatcher::ui_thread().push_frame(&frame);
                    inner_cts.dispose();
                    Some(result_of(&mut task))
                }
            })) {
                Ok(value) => result = value,
                Err(ex) => caught = Some(ex),
            }

            if let Err(ex) = catch_unwind(AssertUnwindSafe(|| application.dispose())) {
                caught = Some(ex);
            }

            local_cts.dispose();
            global_cts.dispose();

            if let Some(caught) = caught {
                tcs.set_exception(caught);
            } else if should_cancel {
                tcs.set_canceled();
            } else if let Some(result) = result {
                tcs.set_result(result);
            }
        }));
        task
    }

    pub fn dispose(&self) {
        self.cancellation_token.cancel();
        self.queue.wake();
        let dispatch_task = self.dispatch_task.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(dispatch_task) = dispatch_task {
            if let Err(ex) = dispatch_task.join() {
                resume_unwind(ex);
            }
        }
        self.queue.complete_adding();
    }

    pub async fn dispose_async(&self) {
        self.dispose();
    }

    pub fn start_new(entry_point_type: fn() -> AppBuilder) -> Arc<HeadlessUnitTestSession> {
        Self::start_new_with_isolation(entry_point_type, FerroTestIsolationLevel::PerTest)
    }

    pub fn start_new_with_isolation(
        entry_point_type: fn() -> AppBuilder,
        isolation_level: FerroTestIsolationLevel,
    ) -> Arc<HeadlessUnitTestSession> {
        let (tcs, started) = mpsc::channel::<Result<(), Exception>>();
        let cancellation_token = CancellationToken::new();
        let queue = Arc::new(BlockingQueue::default());

        let task = {
            let cancellation_token = cancellation_token.clone();
            let queue = queue.clone();
            thread::Builder::new()
                .name("HeadlessUnitTestSession".to_owned())
                .spawn(move || {
                    let _dispatcher = Dispatcher::unit_test_scope();
                    let _compositor = ReleaseCompositorOnDrop;
                    let session = match catch_unwind(|| {
                        let mut app_builder = entry_point_type();

                        if app_builder.windowing_subsystem_name().as_deref() != Some("Headless") {
                            app_builder = app_builder.use_headless(FerroHeadlessPlatformOptions::default());
                        }

                        if app_builder.text_shaping_subsystem_initializer().is_none() {
                            #[cfg(feature = "headless-harfbuzz")]
                            {
                                app_builder = app_builder.use_harfbuzz();
                            }
                        }

                        SessionThread { app_builder, shared_priority: Cell::new(None) }
                    }) {
                        Ok(session) => {
                            let _ = tcs.send(Ok(()));
                            session
                        }
                        Err(e) => {
                            let _ = tcs.send(Err(e));
                            return;
                        }
                    };

                    while !cancellation_token.is_cancelled() {
                        if let Some(action) = queue.take(&cancellation_token) {
                            action(&session);
                        }
                    }
                })
                .expect("the thread of the headless unit test session")
        };

        match started.recv() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => resume_unwind(e),
            Err(_) => panic!("The thread of the headless unit test session ended before the session was created."),
        }

        let run_isolated = isolation_level == FerroTestIsolationLevel::PerTest;
        Arc::new(HeadlessUnitTestSession {
            cancellation_token,
            queue,
            dispatch_task: Mutex::new(Some(task)),
            isolated: run_isolated,
        })
    }

    pub fn get_or_start_for_assembly(assembly: Option<&FerroTestAssembly>) -> Arc<HeadlessUnitTestSession> {
        let assembly = assembly.unwrap_or(&HEADLESS_ASSEMBLY);

        let mut sessions = sessions().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(session) = sessions.get(assembly.name) {
            return session.clone();
        }

        let app_builder_entry_point_type =
            assembly.test_application.map(|attribute| attribute.app_builder_entry_point_type());

        let isolation_level = assembly
            .test_isolation
            .map_or(FerroTestIsolationLevel::PerTest, |attribute| attribute.isolation_level());

        let session = match app_builder_entry_point_type {
            Some(app_builder_entry_point_type) => {
                Self::start_new_with_isolation(app_builder_entry_point_type, isolation_level)
            }
            None => Self::start_new_with_isolation(AppBuilder::configure::<Application>, isolation_level),
        };

        sessions.insert(assembly.name, session.clone());
        session
    }
}

impl IDisposable for HeadlessUnitTestSession {
    fn dispose(&self) {
        HeadlessUnitTestSession::dispose(self)
    }
}

fn finish_composition_in_flight() {
    let Some(media_context) = FerroLocator::current().get_service::<MediaContext>() else {
        return;
    };
    for _ in 0..10 {
        if !media_context.has_composition_batches_in_flight() {
            return;
        }
        FerroHeadlessPlatform::force_render_timer_tick(1);
        Dispatcher::ui_thread().run_jobs(None);
    }
}

impl SessionThread {
    fn ensure_shared_application(&self) -> Box<dyn IDisposable> {
        let old_priority = Dispatcher::current_priority();
        if Application::current().is_none() {
            self.app_builder.setup_unsafe();
            self.shared_priority.set(Dispatcher::current_priority());
        } else {
            Dispatcher::set_current_priority(self.shared_priority.get());
        }

        Box::new(Cleanup::new(move || {
            let jobs = catch_unwind(|| {
                Dispatcher::ui_thread().run_jobs(None);
                finish_composition_in_flight();
            });
            Dispatcher::set_current_priority(old_priority);
            if let Err(ex) = jobs {
                resume_unwind(ex);
            }
        }))
    }

    fn ensure_isolated_application(&self) -> Box<dyn IDisposable> {
        let scope = FerroLocator::enter_scope();
        let old_priority = Dispatcher::current_priority();
        if let Err(ex) = catch_unwind(AssertUnwindSafe(|| {
            Dispatcher::reset_before_unit_tests();
            self.app_builder.setup_unsafe();
        })) {
            scope.dispose();
            resume_unwind(ex);
        }

        Box::new(Cleanup::new(move || {
            let services = catch_unwind(|| {
                let tool_tip_service = FerroLocator::current().get_service::<dyn IToolTipService>();
                if let Some(tool_tip_service) =
                    tool_tip_service.as_ref().and_then(|service| service.as_tool_tip_service())
                {
                    tool_tip_service.dispose();
                }
                if let Some(font_manager) = FerroLocator::current().get_service::<FontManager>() {
                    font_manager.dispose();
                }
                Dispatcher::reset_for_unit_tests();
            });

            let scope = catch_unwind(AssertUnwindSafe(|| scope.dispose()));
            Dispatcher::reset_before_unit_tests();
            Dispatcher::set_current_priority(old_priority);
            Control::reset_loaded_queue_for_unit_tests();

            if let Err(ex) = scope {
                resume_unwind(ex);
            }
            if let Err(ex) = services {
                resume_unwind(ex);
            }
        }))
    }
}

struct Cleanup(RefCell<Option<Box<dyn FnOnce()>>>);

impl Cleanup {
    fn new(action: impl FnOnce() + 'static) -> Self {
        Self(RefCell::new(Some(Box::new(action))))
    }
}

impl IDisposable for Cleanup {
    fn dispose(&self) {
        let action = self.0.borrow_mut().take();
        if let Some(action) = action {
            action();
        }
    }
}

fn result_of<T>(task: &mut ferroui_system::task::JoinHandle<T>) -> T {
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    match std::pin::Pin::new(task).poll(&mut context) {
        std::task::Poll::Ready(Ok(result)) => result,
        std::task::Poll::Ready(Err(ferroui_system::task::JoinError::Panicked(payload))) => resume_unwind(payload),
        std::task::Poll::Ready(Err(ferroui_system::task::JoinError::Canceled)) => std::panic::panic_any(Canceled),
        std::task::Poll::Pending => panic!("Synchronous wait is only supported on non-UI threads"),
    }
}
