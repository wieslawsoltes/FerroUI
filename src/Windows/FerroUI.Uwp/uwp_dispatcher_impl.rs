//! The dispatcher of the UI thread over the `CoreDispatcher` of the window
//! (docs/porting/uwp-xbox.md, section 3.2).
//!
//! * **Signal**: `CoreDispatcher.RunAsync` with a delegate that raises
//!   `signaled` on the UI thread. `RunAsync` is agile, so the handle of the
//!   signal may be used from any thread; one delegate is in flight at a
//!   time.
//! * **Timer**: a timer of the thread pool of the system
//!   (`CreateThreadpoolTimer`), which posts through `RunAsync` when it is
//!   due; the UI thread raises `timer` once the time has come. Nothing waits
//!   in a loop: between events the UI thread sleeps inside
//!   `ProcessEvents`, and the timer is a kernel timer of the pool.
//! * **Loop**: `run_loop` calls `ProcessEvents(ProcessOneAndAllPending)`
//!   until the token of the frame is cancelled. That option sleeps until
//!   an event (input, a window event, a posted delegate) arrives, handles it
//!   and everything else pending, and returns: the loop then checks the
//!   token and raises the panic a callback was kept from raising
//!   (`wnd_proc_guard`). `ProcessUntilQuit` would return only when the
//!   window closes, leaving the lifetime's token (the shutdown of the
//!   application) and the nested frames of the dispatcher no way to end it.

/// The due time of the timer of the pool, in the unit of `SetThreadpoolTimer`:
/// a relative time is negative, in hundreds of nanoseconds.
pub(crate) fn relative_due_time(delay_ms: i64) -> i64 {
    -delay_ms.max(0).saturating_mul(10_000)
}

#[cfg(windows)]
pub(crate) use imp::UwpDispatcherImpl;

#[cfg(windows)]
mod imp {
    use super::relative_due_time;
    use crate::interop::delegates::dispatched_handler;
    use crate::interop::win_rt::AgileComPtr;
    use crate::interop::{CoreDispatcherPriority, CoreProcessEventsOption, ICoreDispatcher};
    use crate::process_end::{end_process, FAILURE_EXIT_CODE};
    use crate::uwp_log;
    use ferroui_base::threading::{
        CancellationToken, DispatcherImplEvent, IControlledDispatcherImpl, IDispatcherImpl,
        IDispatcherImplWithPendingInput, IDispatcherSignal,
    };
    use ferroui_microcom::ComPtr;
    use std::cell::{Cell, RefCell};
    use std::ffi::c_void;
    use std::rc::{Rc, Weak};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread::ThreadId;
    use std::time::Instant;
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{
        CloseThreadpoolTimer, CreateThreadpoolTimer, SetThreadpoolTimer,
        WaitForThreadpoolTimerCallbacks, PTP_CALLBACK_INSTANCE, PTP_TIMER,
    };

    ferroui_base::ferro_thread_local! {
        /// The dispatcher implementation of this thread, for the delegates
        /// that the system calls on it.
        static CURRENT: RefCell<Weak<UwpDispatcherImpl>> = RefCell::new(Weak::new());
    }

    /// What the other threads share with the UI thread: the dispatcher of
    /// the window (agile) and the flags that keep one delegate of each kind
    /// in flight.
    struct Shared {
        dispatcher: AgileComPtr<ICoreDispatcher>,
        signal_posted: AtomicBool,
        timer_posted: AtomicBool,
    }

    impl Shared {
        /// Posts `work` to the UI thread; false when the dispatcher refused
        /// it (the window has closed).
        fn post(&self, what: &str, work: impl FnOnce() + Send + 'static) -> bool {
            let handler = dispatched_handler(work);
            match self
                .dispatcher
                .get()
                .run_async(CoreDispatcherPriority::Normal, Some(&handler))
            {
                // The asynchronous action is not awaited.
                Ok(_action) => true,
                Err(error) => {
                    uwp_log::warn(&format!("CoreDispatcher.RunAsync ({what}) failed: {error}"));
                    false
                }
            }
        }

        fn post_signal(self: &Arc<Self>) {
            if self.signal_posted.swap(true, Ordering::AcqRel) {
                return;
            }
            let shared = self.clone();
            let posted = self.post("signal", move || {
                shared.signal_posted.store(false, Ordering::Release);
                with_current(|dispatcher| dispatcher.signaled.raise());
            });
            if !posted {
                self.signal_posted.store(false, Ordering::Release);
            }
        }

        fn post_timer(self: &Arc<Self>) {
            if self.timer_posted.swap(true, Ordering::AcqRel) {
                return;
            }
            let shared = self.clone();
            let posted = self.post("timer", move || {
                shared.timer_posted.store(false, Ordering::Release);
                with_current(|dispatcher| dispatcher.on_timer_posted());
            });
            if !posted {
                self.timer_posted.store(false, Ordering::Release);
            }
        }
    }

    fn with_current(action: impl FnOnce(&UwpDispatcherImpl)) {
        if let Some(dispatcher) = CURRENT
            .try_with(|current| current.borrow().upgrade())
            .ok()
            .flatten()
        {
            action(&dispatcher);
        }
    }

    struct Signal(Arc<Shared>);

    impl IDispatcherSignal for Signal {
        fn signal(&self) {
            self.0.post_signal();
        }
    }

    /// The timer of the thread pool and the reference it holds to the
    /// shared state (its context).
    struct PoolTimer {
        timer: PTP_TIMER,
        context: *const Shared,
    }

    unsafe extern "system" fn pool_timer_callback(
        _instance: PTP_CALLBACK_INSTANCE,
        context: *mut c_void,
        _timer: PTP_TIMER,
    ) {
        // The pool calls this outside of any frame of the host: a panic
        // must not unwind into it.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let context = context as *const Shared;
            // SAFETY: the context is the reference to the shared state the
            // timer holds (`PoolTimer::context`), released only after the
            // callbacks have been waited for; a reference of this call is
            // added, so the timer's is not consumed.
            let shared = unsafe {
                Arc::increment_strong_count(context);
                Arc::from_raw(context)
            };
            shared.post_timer();
        }));
    }

    /// The dispatcher implementation of the UI thread of a UWP application.
    pub(crate) struct UwpDispatcherImpl {
        dispatcher: ComPtr<ICoreDispatcher>,
        shared: Arc<Shared>,
        loop_thread: ThreadId,
        clock: Instant,
        due: Cell<Option<i64>>,
        pool_timer: PoolTimer,
        signaled: DispatcherImplEvent,
        timer: DispatcherImplEvent,
    }

    impl UwpDispatcherImpl {
        /// The implementation over the dispatcher of the window of the
        /// calling thread, which becomes its loop thread.
        pub(crate) fn new(dispatcher: ComPtr<ICoreDispatcher>) -> Rc<UwpDispatcherImpl> {
            // SAFETY: CoreDispatcher is agile (its RunAsync is the way other
            // threads reach the UI thread).
            let shared = Arc::new(Shared {
                dispatcher: unsafe { AgileComPtr::new(dispatcher.clone()) },
                signal_posted: AtomicBool::new(false),
                timer_posted: AtomicBool::new(false),
            });
            let context = Arc::into_raw(shared.clone());
            // SAFETY: a callback of the signature of the pool, the context
            // it is given back (a counted reference released in `drop`), and
            // the default environment of the process's pool.
            let timer = unsafe {
                CreateThreadpoolTimer(
                    Some(pool_timer_callback),
                    context as *mut c_void,
                    std::ptr::null(),
                )
            };
            if timer == 0 {
                let error = std::io::Error::last_os_error();
                // SAFETY: the reference made above, which no timer holds.
                unsafe { drop(Arc::from_raw(context)) };
                uwp_log::error(&format!("CreateThreadpoolTimer failed: {error}"));
                end_process(FAILURE_EXIT_CODE);
            }
            let this = Rc::new(UwpDispatcherImpl {
                dispatcher,
                shared,
                loop_thread: std::thread::current().id(),
                clock: Instant::now(),
                due: Cell::new(None),
                pool_timer: PoolTimer { timer, context },
                signaled: DispatcherImplEvent::new(),
                timer: DispatcherImplEvent::new(),
            });
            CURRENT.with(|current| *current.borrow_mut() = Rc::downgrade(&this));
            this
        }

        fn elapsed_ms(&self) -> i64 {
            self.clock.elapsed().as_millis() as i64
        }

        fn arm(&self, delay_ms: i64) {
            let due = relative_due_time(delay_ms);
            let due = FILETIME {
                dwLowDateTime: due as u32,
                dwHighDateTime: (due >> 32) as u32,
            };
            // SAFETY: a live timer of the pool and a time of this frame; no
            // period and no window, so the timer is due once at that time.
            unsafe { SetThreadpoolTimer(self.pool_timer.timer, &due, 0, 0) };
        }

        fn disarm(&self) {
            // SAFETY: a live timer of the pool; no time cancels it.
            unsafe { SetThreadpoolTimer(self.pool_timer.timer, std::ptr::null(), 0, 0) };
        }

        /// The UI thread was told the timer may be due: it is raised when
        /// its time has come, and armed again when it was moved later.
        fn on_timer_posted(&self) {
            let Some(due) = self.due.get() else {
                return;
            };
            let now = self.elapsed_ms();
            if now >= due {
                self.due.set(None);
                self.timer.raise();
            } else {
                self.arm(due - now);
            }
        }
    }

    impl Drop for UwpDispatcherImpl {
        fn drop(&mut self) {
            self.disarm();
            // SAFETY: the timer is stopped. Wait for its callbacks, then
            // close it and release the reference held by its context.
            unsafe {
                WaitForThreadpoolTimerCallbacks(self.pool_timer.timer, 1);
                CloseThreadpoolTimer(self.pool_timer.timer);
                drop(Arc::from_raw(self.pool_timer.context));
            }
        }
    }

    impl IDispatcherImpl for UwpDispatcherImpl {
        fn current_thread_is_loop_thread(&self) -> bool {
            std::thread::current().id() == self.loop_thread
        }

        fn signal(&self) {
            self.shared.post_signal();
        }

        fn signal_handle(&self) -> Arc<dyn IDispatcherSignal> {
            Arc::new(Signal(self.shared.clone()))
        }

        fn signaled(&self) -> &DispatcherImplEvent {
            &self.signaled
        }

        fn timer(&self) -> &DispatcherImplEvent {
            &self.timer
        }

        fn now(&self) -> i64 {
            self.elapsed_ms()
        }

        fn update_timer(&self, due_time_in_ms: Option<i64>) {
            self.due.set(due_time_in_ms);
            match due_time_in_ms {
                None => self.disarm(),
                Some(due) => {
                    let delay = due.saturating_sub(self.elapsed_ms());
                    if delay <= 0 {
                        // Due already: through the dispatcher, never from
                        // here (the dispatcher holds its lock).
                        self.disarm();
                        self.shared.post_timer();
                    } else {
                        self.arm(delay);
                    }
                }
            }
        }

        fn as_pending_input(&self) -> Option<&dyn IDispatcherImplWithPendingInput> {
            Some(self)
        }

        fn as_controlled(&self) -> Option<&dyn IControlledDispatcherImpl> {
            Some(self)
        }
    }

    impl IDispatcherImplWithPendingInput for UwpDispatcherImpl {
        /// `CoreDispatcher` does not say whether input waits (its
        /// `ShouldYield` is about priorities of its own queue).
        fn can_query_pending_input(&self) -> bool {
            false
        }

        fn has_pending_input(&self) -> bool {
            false
        }
    }

    impl IControlledDispatcherImpl for UwpDispatcherImpl {
        fn run_loop(&self, token: CancellationToken) {
            // A cancellation from another thread wakes the loop up.
            let shared = self.shared.clone();
            let _wake = token.register(move || shared.post_signal());
            while !token.is_cancelled() {
                let result = self
                    .dispatcher
                    .process_events(CoreProcessEventsOption::ProcessOneAndAllPending);
                // Out of the frames of the system: a panic a callback was
                // kept from raising is raised here.
                ferroui_win32::wnd_proc_guard::resume_pending();
                if let Err(error) = result {
                    // The window has closed and its dispatcher with it.
                    uwp_log::info(&format!(
                        "CoreDispatcher.ProcessEvents returned {error}: the loop ends"
                    ));
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_due_time_of_the_pool_is_relative_and_in_hundreds_of_nanoseconds() {
        assert_eq!(-160_000, relative_due_time(16));
        assert_eq!(0, relative_due_time(0));
        assert_eq!(0, relative_due_time(-5));
        assert_eq!(-i64::MAX, relative_due_time(i64::MAX));
    }
}
