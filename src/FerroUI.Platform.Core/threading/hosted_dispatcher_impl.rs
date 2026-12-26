//! The dispatcher of a UI thread whose loop a host owns (#1490): an application or a toolkit that
//! runs the loop of the thread itself (a Flutter engine, a native application that embeds views of
//! the framework, a game loop) and calls the framework from it, instead of the framework running
//! the loop until the application ends.
//!
//! [`HostedDispatcherImpl`] wraps the implementation the platform installed and passes every call
//! on, so the platform works as it does under its own loop. It adds what a host needs to drive
//! the thread: a wake callback that is called, on any thread, whenever the thread has new work
//! or a new timer; the time until the next timer ([`next_wake`](HostedDispatcherImpl::next_wake));
//! and a step of the loop ([`pump`](HostedDispatcherImpl::pump)).
//!
//! There are two kinds of platform loops:
//!
//! - **Loops of the system that the host runs anyway** (the run loop of the main thread on macOS
//!   and iOS, the message queue of the thread on Windows, the main looper on Android, the main
//!   context of GLib): the signal and the timers of the platform are sources of that loop, so they
//!   run while the host runs its loop, and a pump only runs what is ready without waiting.
//! - **Loops of the framework's own** ([`IHostPumpedDispatcherImpl`]: the connection to the X
//!   server, the managed loop of headless and Wayland platforms): nothing runs unless the host
//!   pumps, so the host calls [`pump`](HostedDispatcherImpl::pump) when it is woken, when its
//!   timer for [`next_wake`](HostedDispatcherImpl::next_wake) is due, or when the
//!   [`wait_handle`](HostedDispatcherImpl::wait_handle) is readable. A pump of the Windows
//!   platform also takes the messages of the thread, for a host that does not run a message loop.
//!
//! Not from upstream: the framework this one is ported from has no host-driven mode.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use super::{
    Dispatcher, DispatcherImplEvent, IControlledDispatcherImpl, IDispatcherImpl,
    IDispatcherImplWithExplicitBackgroundProcessing, IDispatcherImplWithPendingInput, IDispatcherSignal,
};

/// The wake callback of a host: called on any thread, the UI thread included, when the UI thread
/// has new work or a new timer. It must not call into the framework (it may run inside a call of
/// the dispatcher); it schedules a [`pump`](HostedDispatcherImpl::pump) on the loop of the host.
pub type HostWakeFn = Arc<dyn Fn() + Send + Sync>;

/// The part other threads reach.
struct Shared {
    wake: RwLock<Option<HostWakeFn>>,
    /// A signal that the dispatcher has not handled yet.
    pending: AtomicBool,
}

impl Shared {
    fn wake(&self) {
        let wake = self.wake.read().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(wake) = wake {
            wake();
        }
    }
}

/// The cross-thread signal: the signal of the platform, then the wake callback of the host.
struct HostedSignal {
    inner: Arc<dyn IDispatcherSignal>,
    shared: Arc<Shared>,
}

impl IDispatcherSignal for HostedSignal {
    fn signal(&self) {
        self.shared.pending.store(true, Ordering::Release);
        self.inner.signal();
        self.shared.wake();
    }
}

/// The dispatcher implementation of a UI thread whose loop a host drives: the implementation of
/// the platform, with the wake callback, the next wake time and the pump of a host (see the
/// [module](self)).
pub struct HostedDispatcherImpl {
    inner: Rc<dyn IDispatcherImpl>,
    shared: Arc<Shared>,
    signal: Arc<HostedSignal>,
    /// The due time of the timer the dispatcher asked for, on the clock of `inner`.
    due: Cell<Option<i64>>,
    /// Background processing was asked for and has not run yet.
    background_requested: Rc<Cell<bool>>,
    signaled: Rc<DispatcherImplEvent>,
    timer: Rc<DispatcherImplEvent>,
    /// The event of background processing when `inner` has none (never raised).
    no_background: DispatcherImplEvent,
    /// The handlers on the events of `inner`: signaled, timer, ready for background processing.
    subscriptions: (u64, u64, Option<u64>),
}

impl HostedDispatcherImpl {
    /// Wraps `inner`, the implementation of the platform, and forwards its events.
    pub fn new(inner: Rc<dyn IDispatcherImpl>) -> HostedDispatcherImpl {
        let shared = Arc::new(Shared { wake: RwLock::new(None), pending: AtomicBool::new(false) });
        let signal = Arc::new(HostedSignal { inner: inner.signal_handle(), shared: shared.clone() });
        let signaled = Rc::new(DispatcherImplEvent::new());
        let timer = Rc::new(DispatcherImplEvent::new());
        let background_requested = Rc::new(Cell::new(false));

        let forward = signaled.clone();
        let pending = shared.clone();
        let on_signaled = inner.signaled().add(Rc::new(move |()| {
            pending.pending.store(false, Ordering::Release);
            forward.raise();
        }));
        let forward = timer.clone();
        let on_timer = inner.timer().add(Rc::new(move |()| forward.raise()));
        // Subscribed before the dispatcher, which handles the same event after this.
        let on_ready = inner.as_explicit_background_processing().map(|background| {
            let requested = background_requested.clone();
            background.ready_for_background_processing().add(Rc::new(move |()| requested.set(false)))
        });

        HostedDispatcherImpl {
            inner,
            shared,
            signal,
            due: Cell::new(None),
            background_requested,
            signaled,
            timer,
            no_background: DispatcherImplEvent::new(),
            subscriptions: (on_signaled, on_timer, on_ready),
        }
    }

    /// Makes the dispatcher of the UI thread a hosted one: wraps the implementation it has (the
    /// one the platform installed, or the managed one before a platform is set up) and installs
    /// the wrapper in its place. Work queued and timers set before keep their place. Called once,
    /// on the UI thread, after the platform is set up.
    ///
    /// # Panics
    /// Off the UI thread.
    pub fn install(wake: Option<HostWakeFn>) -> Rc<HostedDispatcherImpl> {
        let dispatcher = Dispatcher::ui_thread();
        dispatcher.verify_access();
        let hosted = Rc::new(HostedDispatcherImpl::new(dispatcher.platform_impl()));
        hosted.set_wake(wake);
        let as_impl: Rc<dyn IDispatcherImpl> = hosted.clone();
        dispatcher.replace_implementation(Some(as_impl));
        hosted
    }

    /// Sets (or, with `None`, removes) the wake callback of the host. Any thread.
    pub fn set_wake(&self, wake: Option<HostWakeFn>) {
        *self.shared.wake.write().unwrap_or_else(PoisonError::into_inner) = wake;
    }

    /// Whether the platform loop is one of the framework's own, which runs only when the host
    /// pumps it; `false` when the host's loop of the system runs it (see the [module](self)).
    pub fn is_pumped(&self) -> bool {
        self.inner.as_host_pumped().is_some()
    }

    /// One step of the loop, on the UI thread: runs what is ready (posted work, due timers, layout
    /// and rendering jobs, events of the platform). A loop of the framework's own waits at most
    /// `timeout_ms` milliseconds when nothing is ready; under a loop of the system nothing is
    /// waited for, since the host's loop delivers the events of the platform.
    pub fn pump(&self, timeout_ms: i64) {
        match self.inner.as_host_pumped() {
            Some(pumped) => pumped.pump(timeout_ms),
            None => {
                if self.shared.pending.swap(false, Ordering::AcqRel) {
                    self.signaled.raise();
                }
                if self.due.get().is_some_and(|due| due <= self.inner.now()) {
                    self.timer.raise();
                }
            }
        }
    }

    /// The milliseconds until the thread needs a [`pump`](Self::pump): `Some(0)` when work is
    /// ready, the time until the next timer, or `None` when nothing is scheduled. UI thread.
    pub fn next_wake(&self) -> Option<i64> {
        if self.shared.pending.load(Ordering::Acquire) {
            return Some(0);
        }
        if self.is_pumped() {
            let input = self
                .inner
                .as_pending_input()
                .is_some_and(|pending| pending.can_query_pending_input() && pending.has_pending_input());
            if input || self.background_requested.get() {
                return Some(0);
            }
        }
        self.due.get().map(|due| (due - self.inner.now()).max(0))
    }

    /// The file descriptor a host can wait on for events of the platform
    /// ([`IHostPumpedDispatcherImpl::wait_handle`](super::IHostPumpedDispatcherImpl::wait_handle)),
    /// or `None`.
    pub fn wait_handle(&self) -> Option<i64> {
        self.inner.as_host_pumped().and_then(|pumped| pumped.wait_handle())
    }
}

impl Drop for HostedDispatcherImpl {
    fn drop(&mut self) {
        let (on_signaled, on_timer, on_ready) = self.subscriptions;
        self.inner.signaled().remove(on_signaled);
        self.inner.timer().remove(on_timer);
        if let (Some(on_ready), Some(background)) = (on_ready, self.inner.as_explicit_background_processing()) {
            background.ready_for_background_processing().remove(on_ready);
        }
    }
}

impl IDispatcherImpl for HostedDispatcherImpl {
    fn current_thread_is_loop_thread(&self) -> bool {
        self.inner.current_thread_is_loop_thread()
    }

    fn signal(&self) {
        self.shared.pending.store(true, Ordering::Release);
        self.inner.signal();
        self.shared.wake();
    }

    fn signal_handle(&self) -> Arc<dyn IDispatcherSignal> {
        self.signal.clone()
    }

    fn signaled(&self) -> &DispatcherImplEvent {
        &self.signaled
    }

    fn timer(&self) -> &DispatcherImplEvent {
        &self.timer
    }

    fn now(&self) -> i64 {
        self.inner.now()
    }

    fn update_timer(&self, due_time_in_ms: Option<i64>) {
        self.due.set(due_time_in_ms);
        self.inner.update_timer(due_time_in_ms);
        if due_time_in_ms.is_some() {
            // The host sets its timer again for the new due time.
            self.shared.wake();
        }
    }

    fn as_pending_input(&self) -> Option<&dyn IDispatcherImplWithPendingInput> {
        self.inner.as_pending_input()
    }

    fn as_explicit_background_processing(&self) -> Option<&dyn IDispatcherImplWithExplicitBackgroundProcessing> {
        let this: &dyn IDispatcherImplWithExplicitBackgroundProcessing = self;
        self.inner.as_explicit_background_processing().map(|_| this)
    }

    fn as_controlled(&self) -> Option<&dyn IControlledDispatcherImpl> {
        // A nested loop (a modal dialog) runs the loop of the platform until it ends.
        self.inner.as_controlled()
    }
}

impl IDispatcherImplWithExplicitBackgroundProcessing for HostedDispatcherImpl {
    fn ready_for_background_processing(&self) -> &DispatcherImplEvent {
        match self.inner.as_explicit_background_processing() {
            Some(background) => background.ready_for_background_processing(),
            // Not reached: `as_explicit_background_processing` is `None` then.
            None => &self.no_background,
        }
    }

    fn request_background_processing(&self) {
        if let Some(background) = self.inner.as_explicit_background_processing() {
            self.background_requested.set(true);
            background.request_background_processing();
            self.shared.wake();
        }
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::platform::ManagedDispatcherImpl;
    use std::sync::atomic::AtomicUsize;

    fn count(event: &DispatcherImplEvent) -> Rc<Cell<u32>> {
        let count = Rc::new(Cell::new(0));
        let raised = count.clone();
        event.add(Rc::new(move |()| raised.set(raised.get() + 1)));
        count
    }

    /// A hosted dispatcher over the managed loop, and the number of times it woke the host.
    fn hosted() -> (HostedDispatcherImpl, Arc<AtomicUsize>) {
        let hosted = HostedDispatcherImpl::new(Rc::new(ManagedDispatcherImpl::new(None)));
        let wakes = Arc::new(AtomicUsize::new(0));
        let counter = wakes.clone();
        hosted.set_wake(Some(Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        })));
        (hosted, wakes)
    }

    #[test]
    fn a_signal_from_another_thread_wakes_the_host_and_a_pump_raises_it() {
        let (hosted, wakes) = hosted();
        let signaled = count(hosted.signaled());
        assert!(hosted.is_pumped());
        assert_eq!(hosted.wait_handle(), None);
        assert_eq!(hosted.next_wake(), None);
        let signal = hosted.signal_handle();
        std::thread::spawn(move || signal.signal()).join().unwrap();
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert_eq!(hosted.next_wake(), Some(0));
        hosted.pump(0);
        assert_eq!(signaled.get(), 1);
        assert_eq!(hosted.next_wake(), None);
    }

    #[test]
    fn a_timer_wakes_the_host_and_is_its_next_wake() {
        let (hosted, wakes) = hosted();
        let timer = count(hosted.timer());
        hosted.update_timer(Some(hosted.now() + 40));
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        let next = hosted.next_wake().expect("a timer is set");
        assert!((0..=40).contains(&next), "{next}");
        hosted.pump(5_000);
        assert_eq!(timer.get(), 1);
        hosted.update_timer(None);
        assert_eq!(hosted.next_wake(), None);
        assert_eq!(wakes.load(Ordering::SeqCst), 1, "clearing the timer does not wake the host");
    }

    #[test]
    fn background_processing_wakes_the_host_and_runs_in_the_next_pump() {
        let (hosted, wakes) = hosted();
        let background = hosted.as_explicit_background_processing().expect("the managed loop has it");
        let ready = count(background.ready_for_background_processing());
        background.request_background_processing();
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert_eq!(hosted.next_wake(), Some(0));
        hosted.pump(0);
        assert_eq!(ready.get(), 1);
        assert_eq!(hosted.next_wake(), None);
    }

    #[test]
    fn without_a_wake_callback_nothing_is_called() {
        let (hosted, wakes) = hosted();
        hosted.set_wake(None);
        hosted.signal();
        assert_eq!(wakes.load(Ordering::SeqCst), 0);
        assert_eq!(hosted.next_wake(), Some(0));
    }
}
