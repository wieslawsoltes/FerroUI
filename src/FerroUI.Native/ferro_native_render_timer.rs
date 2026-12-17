//! The render timer over the native display link, with a plain timer fallback
//! when no active display is available (for example, while every macOS display
//! is asleep; #2369).

use crate::interop::*;
use ferroui_base::rendering::{DefaultRenderTimer, IRenderTimer, RenderTimerTick};
use ferroui_microcom::ComPtr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Instant;

/// What the timer shares with the callback the display link invokes.
struct Shared {
    stopwatch: Instant,
    tick: Mutex<Option<RenderTimerTick>>,
}

/// The callback registered with the native timer; runs on the display link
/// thread.
struct TickCallback(Arc<Shared>);

impl IFrnActionCallbackImpl for TickCallback {
    fn run(&self) {
        crate::callback_base::guard((), || {
            let tick = self.0.tick.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if let Some(tick) = tick {
                tick(self.0.stopwatch.elapsed());
            }
        })
    }
}

/// A render timer that ticks with the display refresh, falling back to a plain
/// 60 Hz timer if native display-link registration fails.
pub struct FerroNativeRenderTimer {
    platform_render_timer: ComPtr<IFrnPlatformRenderTimer>,
    shared: Arc<Shared>,
    registered: AtomicBool,
    fallback: OnceLock<DefaultRenderTimer>,
}

// SAFETY: the render loop changes the tick from whichever thread adds or
// removes its last task, never concurrently. The native timer wraps a display
// link (or GCD fallback timer) guarded by an unfair lock, `OnceLock<DefaultRenderTimer>`
// is `Send + Sync`, and reference counting of native objects is atomic.
unsafe impl Send for FerroNativeRenderTimer {}
// SAFETY: see `Send`.
unsafe impl Sync for FerroNativeRenderTimer {}

impl FerroNativeRenderTimer {
    pub fn new(platform_render_timer: ComPtr<IFrnPlatformRenderTimer>) -> Self {
        Self {
            platform_render_timer,
            shared: Arc::new(Shared { stopwatch: Instant::now(), tick: Mutex::new(None) }),
            registered: AtomicBool::new(false),
            fallback: OnceLock::new(),
        }
    }

    fn ensure_registered(&self) -> Option<&DefaultRenderTimer> {
        if !self.registered.swap(true, Ordering::SeqCst) {
            let callback = IFrnActionCallback::from_impl(TickCallback(self.shared.clone()));
            let registration_result = self.platform_render_timer.register_tick(Some(&callback));
            if registration_result != 0 {
                let _ = self.fallback.set(DefaultRenderTimer::new(60));
            }
        }
        self.fallback.get()
    }
}

impl IRenderTimer for FerroNativeRenderTimer {
    fn tick(&self) -> Option<RenderTimerTick> {
        if let Some(fallback) = self.fallback.get() {
            return fallback.tick();
        }
        self.shared.tick.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set_tick(&self, value: Option<RenderTimerTick>) {
        match value {
            Some(value) => {
                if let Some(fallback) = self.ensure_registered() {
                    fallback.set_tick(Some(value));
                } else {
                    *self.shared.tick.lock().unwrap_or_else(PoisonError::into_inner) = Some(value);
                    self.platform_render_timer.start();
                }
            }
            None => {
                if let Some(fallback) = self.fallback.get() {
                    fallback.set_tick(None);
                } else {
                    self.platform_render_timer.stop();
                    *self.shared.tick.lock().unwrap_or_else(PoisonError::into_inner) = None;
                }
            }
        }
    }

    fn runs_in_background(&self) -> bool {
        if let Some(fallback) = self.fallback.get() {
            return fallback.runs_in_background();
        }
        self.platform_render_timer.runs_in_background()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    struct StubPlatformRenderTimer {
        register_result: i32,
        starts: Arc<AtomicUsize>,
        stops: Arc<AtomicUsize>,
    }

    impl IFrnPlatformRenderTimerImpl for StubPlatformRenderTimer {
        fn register_tick(&self, _callback: Option<&ComPtr<IFrnActionCallback>>) -> i32 {
            self.register_result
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
    fn falls_back_without_panicking_when_native_register_tick_fails() {
        let starts = Arc::new(AtomicUsize::new(0));
        let stops = Arc::new(AtomicUsize::new(0));
        let native = IFrnPlatformRenderTimer::from_impl(StubPlatformRenderTimer {
            register_result: -6661,
            starts: starts.clone(),
            stops: stops.clone(),
        });
        let timer = FerroNativeRenderTimer::new(native);
        let ticks = Arc::new(AtomicUsize::new(0));
        let ticks_cb = ticks.clone();

        timer.set_tick(Some(Arc::new(move |_| {
            ticks_cb.fetch_add(1, Ordering::SeqCst);
        })));
        assert!(timer.tick().is_some(), "fallback timer records the tick callback");
        assert!(timer.runs_in_background());
        assert_eq!(starts.load(Ordering::SeqCst), 0, "native start is not called when registration failed");

        let deadline = Instant::now() + Duration::from_millis(500);
        while ticks.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(ticks.load(Ordering::SeqCst) > 0, "fallback timer delivers ticks while displays are asleep");

        timer.set_tick(None);
        assert!(timer.tick().is_none(), "stopping clears the fallback tick callback");
        assert_eq!(stops.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn uses_native_timer_when_register_tick_succeeds() {
        let starts = Arc::new(AtomicUsize::new(0));
        let stops = Arc::new(AtomicUsize::new(0));
        let native = IFrnPlatformRenderTimer::from_impl(StubPlatformRenderTimer {
            register_result: 0,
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
