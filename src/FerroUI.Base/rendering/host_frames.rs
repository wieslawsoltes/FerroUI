//! Frames paced by a host, and the clock of a host (feature `host-frames`, #2113). Not from
//! upstream.
//!
//! A host that owns the display and its vertical sync (a game loop, a host that embeds the
//! framework and draws its own frames, the animation frame of a browser) installs a
//! [`HostRenderTimer`] before the platform is set up: every render loop made from then on
//! ([`RenderLoop::from_timer`](super::RenderLoop::from_timer)) ticks when the host calls
//! [`HostRenderTimer::frame`], in place of the timer of the platform, and asks the host for a frame
//! through its request function when it has work. A host clock ([`set_clock`]) is the time of the
//! compositors made from then on.
//!
//! The feature is off unless a crate that drives the framework from a host enables it (the C ABI);
//! without it nothing here is compiled and the render loop takes the timer of the platform.

use super::{IRenderTimer, RenderTimerTick};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

/// What the host is asked for: a frame (it schedules [`HostRenderTimer::frame`] for its next
/// vertical sync). Called on any thread; it only schedules.
pub type FrameRequest = Arc<dyn Fn() + Send + Sync>;

/// The time of a host clock: monotonic, from any origin.
pub type HostClock = Arc<dyn Fn() -> Duration + Send + Sync>;

/// A render timer that ticks when the host says so.
pub struct HostRenderTimer {
    tick: Mutex<Option<RenderTimerTick>>,
    request: FrameRequest,
}

impl HostRenderTimer {
    /// A timer that asks for frames with `request`.
    pub fn new(request: FrameRequest) -> Arc<HostRenderTimer> {
        Arc::new(HostRenderTimer { tick: Mutex::new(None), request })
    }

    /// Runs one frame of the render loops that tick on this timer, at the time `time` of the host
    /// (on the thread of the loop: the UI thread). Returns whether the loops want another frame.
    pub fn frame(&self, time: Duration) -> bool {
        let tick = self.tick.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let Some(tick) = tick else {
            return false;
        };
        tick(time);
        self.wants_frame()
    }

    /// Whether a render loop ticks on this timer: the host schedules frames while it does.
    pub fn wants_frame(&self) -> bool {
        self.tick.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    }
}

impl IRenderTimer for HostRenderTimer {
    fn tick(&self) -> Option<RenderTimerTick> {
        self.tick.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set_tick(&self, value: Option<RenderTimerTick>) {
        let starts = value.is_some();
        *self.tick.lock().unwrap_or_else(PoisonError::into_inner) = value;
        if starts {
            // The host schedules a frame; the tick is never run from here.
            (self.request)();
        }
    }

    fn runs_in_background(&self) -> bool {
        false
    }

    fn request_tick_out_of_turn(&self) {
        (self.request)();
    }
}

static TIMER: OnceLock<Arc<HostRenderTimer>> = OnceLock::new();
static CLOCK: OnceLock<HostClock> = OnceLock::new();

/// Makes `timer` the timer of every render loop made from now on. Once per process: `false` when a
/// timer is installed already.
pub fn install(timer: Arc<HostRenderTimer>) -> bool {
    TIMER.set(timer).is_ok()
}

/// The timer of the host, once installed.
pub fn timer() -> Option<&'static Arc<HostRenderTimer>> {
    TIMER.get()
}

/// Makes `clock` the clock of every compositor made from now on. Once per process: `false` when a
/// clock is set already.
pub fn set_clock(clock: HostClock) -> bool {
    CLOCK.set(clock).is_ok()
}

/// The clock of the host, once set.
pub fn clock() -> Option<HostClock> {
    CLOCK.get().cloned()
}

/// The timer a render loop made now ticks on: the host's, or `timer`.
pub(crate) fn timer_or(timer: Arc<dyn IRenderTimer>) -> Arc<dyn IRenderTimer> {
    match TIMER.get() {
        Some(host) => host.clone(),
        None => timer,
    }
}
