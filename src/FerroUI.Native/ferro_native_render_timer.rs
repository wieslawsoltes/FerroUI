//! The render timer over the native display link (with native macOS fallback
//! when every display is asleep; #2369) and adaptive 30/60/120 Hz [`FramePacer`] gating.

use crate::interop::*;
use ferroui_platform_core::rendering::{FramePacer, IRenderTimer, RenderTimerTick};
use ferroui_microcom::ComPtr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// What the timer shares with the callback the display link invokes.
struct Shared {
    stopwatch: Instant,
    tick: Mutex<Option<RenderTimerTick>>,
    pacer: Arc<FramePacer>,
    last_delivered: Mutex<Option<Duration>>,
}

/// The callback registered with the native timer; runs on the display link
/// thread.
struct TickCallback(Arc<Shared>);

impl IFrnActionCallbackImpl for TickCallback {
    fn run(&self) {
        crate::callback_base::guard((), || {
            let now = self.0.stopwatch.elapsed();
            {
                let mut last = self.0.last_delivered.lock().unwrap_or_else(PoisonError::into_inner);
                if !self.0.pacer.should_deliver_display_link_tick(now, *last) {
                    return;
                }
                *last = Some(now);
            }
            let tick = self.0.tick.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if let Some(tick) = tick {
                tick(now);
            }
        })
    }
}

/// A render timer that ticks with the display refresh (or the native fallback
/// timer when displays are asleep).
pub struct FerroNativeRenderTimer {
    platform_render_timer: ComPtr<IFrnPlatformRenderTimer>,
    shared: Arc<Shared>,
    registered: AtomicBool,
}

// SAFETY: the render loop changes the tick from whichever thread adds or
// removes its last task, never concurrently. The native timer wraps a display
// link (or GCD fallback timer) guarded by an unfair lock, and reference
// counting of native objects is atomic.
unsafe impl Send for FerroNativeRenderTimer {}
// SAFETY: see `Send`.
unsafe impl Sync for FerroNativeRenderTimer {}

impl FerroNativeRenderTimer {
    pub fn new(platform_render_timer: ComPtr<IFrnPlatformRenderTimer>) -> Self {
        Self {
            platform_render_timer,
            shared: Arc::new(Shared {
                stopwatch: Instant::now(),
                tick: Mutex::new(None),
                pacer: Arc::new(FramePacer::new(120)),
                last_delivered: Mutex::new(None),
            }),
            registered: AtomicBool::new(false),
        }
    }

    fn ensure_registered(&self) -> bool {
        if !self.registered.load(Ordering::SeqCst) {
            let callback = IFrnActionCallback::from_impl(TickCallback(self.shared.clone()));
            if self.platform_render_timer.register_tick(Some(&callback)) != 0 {
                return false;
            }
            self.registered.store(true, Ordering::SeqCst);
        }
        true
    }
}

impl IRenderTimer for FerroNativeRenderTimer {
    fn tick(&self) -> Option<RenderTimerTick> {
        self.shared.tick.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set_tick(&self, value: Option<RenderTimerTick>) {
        match value {
            Some(value) => {
                *self.shared.last_delivered.lock().unwrap_or_else(PoisonError::into_inner) = None;
                *self.shared.tick.lock().unwrap_or_else(PoisonError::into_inner) = Some(value);
                if self.ensure_registered() {
                    self.platform_render_timer.start();
                }
            }
            None => {
                if self.registered.load(Ordering::SeqCst) {
                    self.platform_render_timer.stop();
                }
                *self.shared.tick.lock().unwrap_or_else(PoisonError::into_inner) = None;
            }
        }
    }

    fn runs_in_background(&self) -> bool {
        self.platform_render_timer.runs_in_background()
    }

    fn frame_pacer(&self) -> Option<Arc<FramePacer>> {
        Some(self.shared.pacer.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI32, AtomicUsize};

    struct StubPlatformRenderTimer {
        register_result: Arc<AtomicI32>,
        starts: Arc<AtomicUsize>,
        stops: Arc<AtomicUsize>,
    }

    impl IFrnPlatformRenderTimerImpl for StubPlatformRenderTimer {
        fn register_tick(&self, _callback: Option<&IFrnActionCallback>) -> i32 {
            self.register_result.load(Ordering::SeqCst)
        }

        fn start(&self) {
            self.starts.fetch_add(1, Ordering::SeqCst);
        }

        fn stop(&self) {
            self.stops.fetch_add(1, Ordering::SeqCst);
        }

        fn runs_in_background(&self) -> bool {
            true
        }
    }

    #[test]
    fn does_not_panic_when_native_register_tick_fails_and_retries_later() {
        let register_result = Arc::new(AtomicI32::new(-6661));
        let starts = Arc::new(AtomicUsize::new(0));
        let stops = Arc::new(AtomicUsize::new(0));
        let native = IFrnPlatformRenderTimer::from_impl(StubPlatformRenderTimer {
            register_result: register_result.clone(),
            starts: starts.clone(),
            stops: stops.clone(),
        });
        let timer = FerroNativeRenderTimer::new(native);

        timer.set_tick(Some(Arc::new(|_| {})));
        assert!(timer.tick().is_some(), "tick callback is recorded without panicking");
        assert!(timer.runs_in_background());
        assert_eq!(starts.load(Ordering::SeqCst), 0, "native start is skipped while unregistered");

        timer.set_tick(None);
        assert!(timer.tick().is_none());
        assert_eq!(stops.load(Ordering::SeqCst), 0, "native stop is skipped while unregistered");

        // Once native registration succeeds, a subsequent start registers and starts.
        register_result.store(0, Ordering::SeqCst);
        timer.set_tick(Some(Arc::new(|_| {})));
        assert_eq!(starts.load(Ordering::SeqCst), 1);

        timer.set_tick(None);
        assert_eq!(stops.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn uses_native_timer_when_register_tick_succeeds() {
        let register_result = Arc::new(AtomicI32::new(0));
        let starts = Arc::new(AtomicUsize::new(0));
        let stops = Arc::new(AtomicUsize::new(0));
        let native = IFrnPlatformRenderTimer::from_impl(StubPlatformRenderTimer {
            register_result,
            starts: starts.clone(),
            stops: stops.clone(),
        });
        let timer = FerroNativeRenderTimer::new(native);

        timer.set_tick(Some(Arc::new(|_| {})));
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        assert!(timer.tick().is_some());

        timer.set_tick(None);
        assert_eq!(stops.load(Ordering::SeqCst), 1);
        assert!(timer.tick().is_none());
    }
}
