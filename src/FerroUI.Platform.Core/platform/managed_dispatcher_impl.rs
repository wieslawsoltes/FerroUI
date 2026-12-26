// The managed implementation needs a monotonic clock and a blocking wait,
// neither of which exists on bare WebAssembly.
#![cfg(not(target_family = "wasm"))]

use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use crate::threading::{
    CancellationToken, DispatcherImplEvent, IControlledDispatcherImpl, IDispatcherImpl,
    IDispatcherImplWithExplicitBackgroundProcessing, IDispatcherImplWithPendingInput, IDispatcherSignal,
    IHostPumpedDispatcherImpl,
};

/// Supplies input events to a [`ManagedDispatcherImpl`] run loop.
pub trait IManagedDispatcherInputProvider {
    fn has_input(&self) -> bool;
    fn dispatch_next_input_event(&self);
}

#[derive(Default)]
struct State {
    signaled: bool,
    next_timer: Option<Duration>,
    background_processing_requested: bool,
    /// The auto-reset wake-up event.
    wakeup: bool,
}

struct Shared {
    state: Mutex<State>,
    wakeup: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set_wakeup(&self, state: &mut State) {
        state.wakeup = true;
        self.wakeup.notify_all();
    }
}

impl IDispatcherSignal for Shared {
    fn signal(&self) {
        let mut state = self.lock();
        state.signaled = true;
        self.set_wakeup(&mut state);
    }
}

/// A dispatcher implementation with a run loop built on standard library
/// primitives. It is what a dispatcher uses until the platform installs its
/// own implementation, and what headless platforms can use directly.
///
/// The wake-up state is shared with other threads; everything else belongs
/// to the loop thread.
pub struct ManagedDispatcherImpl {
    input_provider: Option<Rc<dyn IManagedDispatcherInputProvider>>,
    shared: Arc<Shared>,
    clock: Instant,
    loop_thread: ThreadId,
    signaled: DispatcherImplEvent,
    timer: DispatcherImplEvent,
    ready_for_background_processing: DispatcherImplEvent,
}

impl ManagedDispatcherImpl {
    pub fn new(input_provider: Option<Rc<dyn IManagedDispatcherInputProvider>>) -> Self {
        Self {
            input_provider,
            shared: Arc::new(Shared { state: Mutex::new(State::default()), wakeup: Condvar::new() }),
            clock: Instant::now(),
            loop_thread: thread::current().id(),
            signaled: DispatcherImplEvent::new(),
            timer: DispatcherImplEvent::new(),
            ready_for_background_processing: DispatcherImplEvent::new(),
        }
    }
}

impl IDispatcherImpl for ManagedDispatcherImpl {
    fn current_thread_is_loop_thread(&self) -> bool {
        self.loop_thread == thread::current().id()
    }

    fn signal(&self) {
        IDispatcherSignal::signal(&*self.shared);
    }

    fn signal_handle(&self) -> Arc<dyn IDispatcherSignal> {
        self.shared.clone()
    }

    fn signaled(&self) -> &DispatcherImplEvent {
        &self.signaled
    }

    fn timer(&self) -> &DispatcherImplEvent {
        &self.timer
    }

    fn now(&self) -> i64 {
        self.clock.elapsed().as_millis() as i64
    }

    fn update_timer(&self, due_time_in_ms: Option<i64>) {
        let mut state = self.shared.lock();
        state.next_timer = due_time_in_ms.map(|due| Duration::from_millis(due.max(0) as u64));
        if !self.current_thread_is_loop_thread() {
            self.shared.set_wakeup(&mut state);
        }
    }

    fn as_pending_input(&self) -> Option<&dyn IDispatcherImplWithPendingInput> {
        Some(self)
    }

    fn as_explicit_background_processing(&self) -> Option<&dyn IDispatcherImplWithExplicitBackgroundProcessing> {
        Some(self)
    }

    fn as_controlled(&self) -> Option<&dyn IControlledDispatcherImpl> {
        Some(self)
    }

    fn as_host_pumped(&self) -> Option<&dyn IHostPumpedDispatcherImpl> {
        Some(self)
    }
}

impl IDispatcherImplWithPendingInput for ManagedDispatcherImpl {
    fn can_query_pending_input(&self) -> bool {
        self.input_provider.is_some()
    }

    fn has_pending_input(&self) -> bool {
        self.input_provider.as_ref().is_some_and(|provider| provider.has_input())
    }
}

impl IDispatcherImplWithExplicitBackgroundProcessing for ManagedDispatcherImpl {
    fn ready_for_background_processing(&self) -> &DispatcherImplEvent {
        &self.ready_for_background_processing
    }

    fn request_background_processing(&self) {
        let mut state = self.shared.lock();
        state.background_processing_requested = true;
        self.shared.set_wakeup(&mut state);
    }
}

impl ManagedDispatcherImpl {
    /// Raises the first thing that is ready: the signal, the timer, the next input event, the
    /// background processing that was asked for. `false` when nothing is.
    fn dispatch_ready(&self) -> bool {
        let signaled = std::mem::take(&mut self.shared.lock().signaled);
        if signaled {
            self.signaled.raise();
            return true;
        }

        let fire_timer = {
            let mut state = self.shared.lock();
            if state.next_timer.is_some_and(|next| next < self.clock.elapsed()) {
                state.next_timer = None;
                true
            } else {
                false
            }
        };
        if fire_timer {
            self.timer.raise();
            return true;
        }

        if let Some(provider) = &self.input_provider {
            if provider.has_input() {
                provider.dispatch_next_input_event();
                return true;
            }
        }

        let trigger_background_processing = std::mem::take(&mut self.shared.lock().background_processing_requested);
        if trigger_background_processing {
            self.ready_for_background_processing.raise();
            return true;
        }
        false
    }
}

impl IControlledDispatcherImpl for ManagedDispatcherImpl {
    fn run_loop(&self, token: CancellationToken) {
        let registration = token.can_be_cancelled().then(|| {
            let shared = self.shared.clone();
            token.register(move || {
                let mut state = shared.lock();
                shared.set_wakeup(&mut state);
            })
        });

        while !token.is_cancelled() {
            if self.dispatch_ready() {
                continue;
            }

            let mut state = self.shared.lock();
            match state.next_timer {
                Some(next_timer) => {
                    let wait_for = next_timer.saturating_sub(self.clock.elapsed());
                    if wait_for.as_millis() < 1 {
                        continue;
                    }
                    if !state.wakeup {
                        state = self
                            .shared
                            .wakeup
                            .wait_timeout(state, wait_for)
                            .unwrap_or_else(PoisonError::into_inner)
                            .0;
                    }
                }
                None => {
                    while !state.wakeup {
                        state = self.shared.wakeup.wait(state).unwrap_or_else(PoisonError::into_inner);
                    }
                }
            }
            state.wakeup = false;
        }

        if let Some(registration) = registration {
            registration.dispose();
        }
    }
}

impl IHostPumpedDispatcherImpl for ManagedDispatcherImpl {
    /// The loop of [`run_loop`](IControlledDispatcherImpl::run_loop) for one step: what is ready
    /// runs; when nothing is, the wait for the wake-up, the timer or the end of `timeout_ms`.
    fn pump(&self, timeout_ms: i64) {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(0) as u64);
        let mut handled = false;
        loop {
            if self.dispatch_ready() {
                handled = true;
                if Instant::now() >= deadline {
                    return;
                }
                continue;
            }
            let now = Instant::now();
            if handled || now >= deadline {
                return;
            }
            let mut state = self.shared.lock();
            if !state.wakeup {
                let mut wait_for = deadline - now;
                if let Some(next_timer) = state.next_timer {
                    // Until the timer is due (`dispatch_ready` fires it once the time is past).
                    wait_for = wait_for.min(next_timer.saturating_sub(self.clock.elapsed()) + Duration::from_millis(1));
                }
                state = self.shared.wakeup.wait_timeout(state, wait_for).unwrap_or_else(PoisonError::into_inner).0;
            }
            state.wakeup = false;
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from upstream: the host-driven pump (#1490).
    use super::*;
    use std::cell::Cell;

    fn count(event: &DispatcherImplEvent) -> Rc<Cell<u32>> {
        let count = Rc::new(Cell::new(0));
        let raised = count.clone();
        event.add(Rc::new(move |()| raised.set(raised.get() + 1)));
        count
    }

    #[test]
    fn a_pump_runs_the_signal_and_returns_once_nothing_is_ready() {
        let managed = ManagedDispatcherImpl::new(None);
        let signaled = count(managed.signaled());
        managed.pump(0);
        assert_eq!(signaled.get(), 0);
        managed.signal_handle().signal();
        let start = Instant::now();
        managed.pump(5_000);
        assert_eq!(signaled.get(), 1);
        assert!(start.elapsed() < Duration::from_millis(2_500), "the pump returned once the signal ran");
    }

    #[test]
    fn a_pump_waits_for_the_timer_and_not_longer_than_its_timeout() {
        let managed = ManagedDispatcherImpl::new(None);
        let timer = count(managed.timer());
        let start = Instant::now();
        managed.pump(30);
        assert!(start.elapsed() >= Duration::from_millis(30), "an idle pump waits for its timeout");
        assert_eq!(timer.get(), 0);

        managed.update_timer(Some(managed.now() + 20));
        let start = Instant::now();
        managed.pump(5_000);
        assert_eq!(timer.get(), 1);
        let elapsed = start.elapsed();
        assert!(elapsed >= Duration::from_millis(15), "the timer fired when it was due, after {elapsed:?}");
        assert!(elapsed < Duration::from_millis(2_500), "the pump returned once the timer fired");
    }

    #[test]
    fn a_signal_from_another_thread_ends_the_wait_of_a_pump() {
        let managed = ManagedDispatcherImpl::new(None);
        let signaled = count(managed.signaled());
        let signal = managed.signal_handle();
        let sender = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            signal.signal();
        });
        let start = Instant::now();
        managed.pump(5_000);
        sender.join().unwrap();
        assert_eq!(signaled.get(), 1);
        assert!(start.elapsed() < Duration::from_millis(2_500), "the signal woke the pump");
    }
}
