//! The dispatcher: the per-thread work queue that everything UI-related
//! runs on, and the one place where other threads can hand work to a UI
//! thread.

mod awaited;
mod dispatcher;
mod dispatcher_event_args;
mod dispatcher_exceptions;
mod dispatcher_frame;
mod dispatcher_invoke;
mod dispatcher_main_loop;
mod dispatcher_operation;
mod dispatcher_options;
mod dispatcher_priority;
mod dispatcher_priority_awaitable;
mod dispatcher_priority_queue;
mod dispatcher_spawn;
mod dispatcher_queue;
mod dispatcher_thread_storage;
mod dispatcher_timer;
mod dispatcher_timers;
mod dispatcher_unhandled_exception_event_args;
mod dispatcher_unhandled_exception_filter_event_args;
mod i_dispatcher;
mod i_dispatcher_impl;
mod hosted_dispatcher_impl;
mod job_priority;
#[cfg(feature = "language-binding")]
pub mod task_wake;
#[cfg(feature = "language-binding")]
mod turn_host;

#[doc(hidden)]
pub use awaited::Awaited;
pub use ferroui_system::task::Canceled;
// The handle of a task of the dispatcher (`Dispatcher::spawn_local`, `spawn`, `start_local`,
// `spawn_background`) and executor types of `ferroui-system`.
pub use ferroui_system::task::{
    snapshot_channel, AbortHandle, BackgroundExecutor, ForegroundExecutor, JoinError, JoinHandle, Runnable,
    SnapshotReceiver, SnapshotSender, Task, TryRecvError, TrySendError,
};
pub use ferroui_system::threading::{CancellationGuard, CancellationToken, DropGuard, WaitForCancellation};
pub use dispatcher::{
    Dispatcher, DispatcherUnhandledExceptionEventHandler, DispatcherUnhandledExceptionFilterEventHandler,
};
pub use dispatcher_event_args::DispatcherEventArgs;
pub use dispatcher_frame::DispatcherFrame;
pub use dispatcher_main_loop::DispatcherProcessingDisabled;
pub use dispatcher_operation::{DispatcherException, DispatcherOperation, DispatcherOperationStatus};
pub use dispatcher_options::DispatcherOptions;
pub use dispatcher_priority::{DispatcherPriority, DispatcherPriorityOutOfRangeError};
pub use dispatcher_invoke::DispatcherInvokeError;
pub use dispatcher_priority_awaitable::{DispatcherPriorityAwaitable, DispatcherPriorityTaskAwaitable};
mod thread_safe_object_pool;
pub use thread_safe_object_pool::ThreadSafeObjectPool;
pub use dispatcher_thread_storage::UnitTestDispatcherScope;
pub use dispatcher_timer::DispatcherTimer;
pub use dispatcher_unhandled_exception_event_args::DispatcherUnhandledExceptionEventArgs;
pub use dispatcher_unhandled_exception_filter_event_args::DispatcherUnhandledExceptionFilterEventArgs;
pub use i_dispatcher::IDispatcher;
pub use i_dispatcher_impl::{
    DispatcherImplEvent, IControlledDispatcherImpl, IDispatcherImpl, IDispatcherImplWithExplicitBackgroundProcessing,
    IDispatcherImplWithPendingInput, IDispatcherSignal, IHostPumpedDispatcherImpl, IPlatformThreadingSignal,
};
#[cfg(feature = "language-binding")]
pub use turn_host::TurnHost;
pub use hosted_dispatcher_impl::{HostWakeFn, HostedDispatcherImpl};

#[cfg(test)]
mod dispatcher_priority_queue_tests;
#[cfg(test)]
mod dispatcher_tests;
#[cfg(test)]
mod dispatcher_tests_exception;
