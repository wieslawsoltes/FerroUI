// The timer owns a thread and sleeps on it; neither exists on bare
// WebAssembly.
#![cfg(not(target_family = "wasm"))]

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::auto_reset_event::AutoResetEvent;
use super::{IRenderTimer, RenderTimerTick};

/// Wakeable event with sub-millisecond high-resolution waitable timer support on Windows.
///
/// On Windows, `std::sync::Condvar::wait_timeout` is quantized to the 15.625 ms system timer
/// tick, which drops 60 Hz timers toward 32 Hz and 120 Hz timers toward 64 Hz. Using
/// `CreateWaitableTimerExW` with `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION` (Windows 10 1803+)
/// combined with a Win32 auto-reset event provides <0.5 ms wake precision without modifying
/// the global system timer period (`timeBeginPeriod`).
enum WakeEvent {
    #[cfg(windows)]
    WindowsHighRes(win_high_res::HighResWakeEvent),
    Portable(AutoResetEvent),
}

impl WakeEvent {
    fn new() -> Self {
        #[cfg(windows)]
        if let Some(high_res) = win_high_res::HighResWakeEvent::try_new() {
            return Self::WindowsHighRes(high_res);
        }
        Self::Portable(AutoResetEvent::new(false))
    }

    fn set(&self) {
        match self {
            #[cfg(windows)]
            Self::WindowsHighRes(ev) => ev.set(),
            Self::Portable(ev) => ev.set(),
        }
    }

    fn wait_one(&self) {
        match self {
            #[cfg(windows)]
            Self::WindowsHighRes(ev) => ev.wait_one(),
            Self::Portable(ev) => ev.wait_one(),
        }
    }

    fn wait_one_timeout(&self, timeout: Duration) -> bool {
        match self {
            #[cfg(windows)]
            Self::WindowsHighRes(ev) => ev.wait_one_timeout(timeout),
            Self::Portable(ev) => ev.wait_one_timeout(timeout),
        }
    }

    fn min_wait_threshold(&self) -> Duration {
        match self {
            #[cfg(windows)]
            Self::WindowsHighRes(_) => Duration::from_micros(250),
            Self::Portable(_) => Duration::from_millis(1),
        }
    }
}

#[cfg(windows)]
mod win_high_res {
    use std::ffi::c_void;
    use std::ptr;
    use std::time::Duration;

    type Handle = *mut c_void;
    const CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: u32 = 0x0000_0002;
    const TIMER_ALL_ACCESS: u32 = 0x001F_0003;
    const INFINITE: u32 = 0xFFFF_FFFF;
    const WAIT_OBJECT_0: u32 = 0x0000_0000;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateEventW(
            lp_event_attributes: *mut c_void,
            b_manual_reset: i32,
            b_initial_state: i32,
            lp_name: *const u16,
        ) -> Handle;
        fn SetEvent(h_event: Handle) -> i32;
        fn CreateWaitableTimerExW(
            lp_timer_attributes: *mut c_void,
            lp_timer_name: *const u16,
            dw_flags: u32,
            dw_desired_access: u32,
        ) -> Handle;
        fn SetWaitableTimer(
            h_timer: Handle,
            lp_due_time: *const i64,
            l_period: i32,
            pfn_completion_routine: *const c_void,
            lp_arg_to_completion_routine: *mut c_void,
            f_resume: i32,
        ) -> i32;
        fn CancelWaitableTimer(h_timer: Handle) -> i32;
        fn WaitForSingleObject(h_handle: Handle, dw_milliseconds: u32) -> u32;
        fn WaitForMultipleObjects(
            n_count: u32,
            lp_handles: *const Handle,
            b_wait_all: i32,
            dw_milliseconds: u32,
        ) -> u32;
        fn CloseHandle(h_object: Handle) -> i32;
    }

    pub(super) struct HighResWakeEvent {
        event: Handle,
        timer: Handle,
    }

    // SAFETY: Win32 kernel event and waitable timer handles are thread-safe to signal/wait on.
    unsafe impl Send for HighResWakeEvent {}
    unsafe impl Sync for HighResWakeEvent {}

    impl HighResWakeEvent {
        pub(super) fn try_new() -> Option<Self> {
            // SAFETY: null pointers request unnamed auto-reset event and high-res waitable timer.
            unsafe {
                let timer = CreateWaitableTimerExW(
                    ptr::null_mut(),
                    ptr::null(),
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS,
                );
                if timer.is_null() {
                    return None;
                }
                let event = CreateEventW(ptr::null_mut(), 0, 0, ptr::null());
                if event.is_null() {
                    CloseHandle(timer);
                    return None;
                }
                Some(Self { event, timer })
            }
        }

        pub(super) fn set(&self) {
            // SAFETY: `self.event` is a valid kernel handle owned for the lifetime of `self`.
            unsafe {
                SetEvent(self.event);
            }
        }

        pub(super) fn wait_one(&self) {
            // SAFETY: `self.event` is a valid auto-reset kernel event handle.
            unsafe {
                WaitForSingleObject(self.event, INFINITE);
            }
        }

        pub(super) fn wait_one_timeout(&self, timeout: Duration) -> bool {
            // Relative due time in 100-nanosecond intervals (negative = relative).
            let ticks_100ns = (timeout.as_nanos() / 100).clamp(1, i64::MAX as u128) as i64;
            let due_time = -ticks_100ns;
            let handles = [self.event, self.timer];
            // SAFETY: handles are valid for the lifetime of `self`; `due_time` lives across the call.
            unsafe {
                if SetWaitableTimer(self.timer, &due_time, 0, ptr::null(), ptr::null_mut(), 0) == 0 {
                    return false;
                }
                let result = WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE);
                if result == WAIT_OBJECT_0 {
                    CancelWaitableTimer(self.timer);
                    true
                } else {
                    false
                }
            }
        }
    }

    impl Drop for HighResWakeEvent {
        fn drop(&mut self) {
            // SAFETY: handles are owned exclusively by `self` and closed once on drop.
            unsafe {
                CloseHandle(self.timer);
                CloseHandle(self.event);
            }
        }
    }
}

/// The state shared with the timer thread.
struct Shared {
    tick: Mutex<Option<RenderTimerTick>>,
    stopped: AtomicBool,
    wake_event: WakeEvent,
    st: Instant,
    desired_fps: AtomicI32,
    pacer: Arc<super::FramePacer>,
    /// Set when the timer is dropped, to let the thread exit.
    released: AtomicBool,
}

/// A render timer that ticks on a thread of its own, sleeping between the
/// ticks.
pub struct SleepLoopRenderTimer {
    shared: Arc<Shared>,
    thread_started: Mutex<bool>,
}

impl SleepLoopRenderTimer {
    /// # Panics
    /// Panics when `fps` is less than 1.
    pub fn new(fps: i32) -> Self {
        let pacer = Arc::new(super::FramePacer::new(fps.max(1) as u32));
        Self::with_pacer(fps, pacer)
    }

    /// Creates a timer governed by an explicit [`FramePacer`](super::FramePacer).
    ///
    /// # Panics
    /// Panics when `fps` is less than 1.
    pub fn with_pacer(fps: i32, pacer: Arc<super::FramePacer>) -> Self {
        let timer = Self {
            shared: Arc::new(Shared {
                tick: Mutex::new(None),
                stopped: AtomicBool::new(true),
                wake_event: WakeEvent::new(),
                st: Instant::now(),
                desired_fps: AtomicI32::new(0),
                pacer,
                released: AtomicBool::new(false),
            }),
            thread_started: Mutex::new(false),
        };
        timer.set_desired_fps(fps);
        timer
    }

    pub fn desired_fps(&self) -> i32 {
        self.shared.desired_fps.load(Ordering::SeqCst)
    }

    /// # Panics
    /// Panics when `value` is less than 1.
    pub fn set_desired_fps(&self, value: i32) {
        if value < 1 {
            crate::refuse!(Argument, return, "value ('{value}') must be greater than or equal to '1'. (Parameter 'value')");
        }
        self.shared.desired_fps.store(value, Ordering::SeqCst);
        self.shared.pacer.set_display_fps(value as u32);
    }
}

impl Shared {
    fn loop_proc(&self) {
        let mut last_deadline = self.st.elapsed();
        let mut immediate_first_tick = true;
        loop {
            if self.stopped.load(Ordering::SeqCst) {
                self.wake_event.wait_one();
                immediate_first_tick = true;
            }
            if self.released.load(Ordering::SeqCst) {
                return;
            }

            let now = self.st.elapsed();
            let tick_interval = self.pacer.target_interval(now);
            let (deadline, interrupted) = if immediate_first_tick {
                immediate_first_tick = false;
                (now, true)
            } else {
                let deadline = last_deadline + tick_interval;
                let threshold = self.wake_event.min_wait_threshold();
                let interrupted = deadline
                    .checked_sub(now)
                    .filter(|remaining| *remaining > threshold)
                    .is_some_and(|remaining| self.wake_event.wait_one_timeout(remaining));
                (deadline, interrupted)
            };
            if self.released.load(Ordering::SeqCst) {
                return;
            }
            let now = self.st.elapsed();
            // Apply the 1/4-interval phase-reset pacing rule: carry small jitter into
            // the next wait, and rebase the phase when overshoot exceeds interval / 4 or
            // an out-of-turn wakeup fired.
            last_deadline = super::FramePacer::advance_deadline(now, deadline, tick_interval, interrupted);

            let tick = self.tick.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if let Some(tick) = tick {
                tick(now);
            }
        }
    }
}

impl IRenderTimer for SleepLoopRenderTimer {
    fn tick(&self) -> Option<RenderTimerTick> {
        self.shared.tick.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set_tick(&self, value: Option<RenderTimerTick>) {
        match value {
            Some(value) => {
                *self.shared.tick.lock().unwrap_or_else(PoisonError::into_inner) = Some(value);
                self.shared.stopped.store(false, Ordering::SeqCst);
                let mut thread_started = self.thread_started.lock().unwrap_or_else(PoisonError::into_inner);
                if !*thread_started {
                    *thread_started = true;
                    let shared = self.shared.clone();
                    thread::Builder::new()
                        .name("SleepLoopRenderTimer".to_string())
                        .spawn(move || shared.loop_proc())
                        .expect("failed to start the render timer thread");
                } else {
                    self.shared.wake_event.set();
                }
            }
            None => {
                self.shared.stopped.store(true, Ordering::SeqCst);
                *self.shared.tick.lock().unwrap_or_else(PoisonError::into_inner) = None;
            }
        }
    }

    fn runs_in_background(&self) -> bool {
        true
    }

    fn request_tick_out_of_turn(&self) {
        if !self.shared.stopped.load(Ordering::SeqCst) {
            self.shared.wake_event.set();
        }
    }

    fn frame_pacer(&self) -> Option<Arc<super::FramePacer>> {
        Some(self.shared.pacer.clone())
    }
}

impl Drop for SleepLoopRenderTimer {
    fn drop(&mut self) {
        self.shared.released.store(true, Ordering::SeqCst);
        self.shared.stopped.store(true, Ordering::SeqCst);
        self.shared.wake_event.set();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    #[should_panic(expected = "must be greater than or equal to '1'")]
    fn fps_must_be_positive() {
        SleepLoopRenderTimer::new(0);
    }

    #[test]
    fn ticks_with_increasing_timestamps_until_stopped() {
        let timer = SleepLoopRenderTimer::new(500);
        assert!(timer.runs_in_background());
        assert_eq!(timer.desired_fps(), 500);
        timer.set_desired_fps(1000);
        assert_eq!(timer.desired_fps(), 1000);
        assert!(timer.tick().is_none());

        let (sender, receiver) = mpsc::channel();
        let sender = Mutex::new(sender);
        timer.set_tick(Some(Arc::new(move |time| {
            let _ = sender.lock().unwrap().send(time);
        })));
        assert!(timer.tick().is_some());

        let first = receiver.recv_timeout(Duration::from_secs(10)).unwrap();
        let second = receiver.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(second > first);

        timer.set_tick(None);
        assert!(timer.tick().is_none());
        // The callback (and with it the sender) is released by the timer and,
        // at the latest after the tick in flight, by the thread.
        loop {
            match receiver.recv_timeout(Duration::from_secs(10)) {
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => panic!("the timer did not stop"),
            }
        }

        // Restarting wakes the sleeping thread up.
        let (sender, receiver) = mpsc::channel();
        let sender = Mutex::new(sender);
        timer.set_tick(Some(Arc::new(move |time| {
            let _ = sender.lock().unwrap().send(time);
        })));
        assert!(receiver.recv_timeout(Duration::from_secs(10)).unwrap() > second);
    }
}
