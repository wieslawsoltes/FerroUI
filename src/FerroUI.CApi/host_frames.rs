//! Frames paced by the host and the clock of the host (#2113, docs/c-abi.md, section 29): a host
//! that owns the vertical sync of its display (a game loop, an embedding that draws its own frames,
//! the animation frames of a browser, a display link of its own) renders the framework at its
//! frames, and gives it its time.
//!
//! [`ferro_app_frames_from_host`] and [`ferro_app_set_clock`] are called before the application is
//! set up (`ferro_app_init_hosted`, `ferro_app_run`), because the platform makes its render loop and
//! its compositor then. From that point every render loop asks the host for a frame with the
//! request function when it has work, and renders when the host calls [`ferro_app_frame`]; the
//! compositors read the host's clock. Behind the feature `host-frames` (`ferroui-base/host-frames`)
//! and the optional group `host` of a manifest.

use crate::error::{status, status_or_value, Error};
use crate::thread;
use crate::{FerroStatus, FerroWakeFn, FERRO_INVALID_STATE, FERRO_NULL_POINTER};
use ferroui_base::rendering::host_frames::{self, HostRenderTimer};
use std::sync::Arc;
use std::time::Duration;

/// The clock of a host ([`ferro_app_set_clock`]): called with its token on any thread, it returns
/// the time in microseconds, monotonic, from any origin.
pub type FerroClockFn = Option<unsafe extern "C" fn(token: i64) -> i64>;

/// Makes the host pace the frames: every render loop the platform makes from now on renders when
/// the host calls [`ferro_app_frame`], and calls `request(token)` (on any thread; it only
/// schedules a frame on the host's loop, as the wake function of `ferro_app_set_wake` does) when it
/// has work and wants the next frame. Call it before the application is set up
/// (`ferro_app_init_hosted`); once per process ([`FERRO_INVALID_STATE`] after the first). Any
/// thread.
#[no_mangle]
pub extern "C" fn ferro_app_frames_from_host(request: FerroWakeFn, token: i64) -> FerroStatus {
    status(|| {
        let request = request.ok_or_else(|| Error::new(FERRO_NULL_POINTER, "the request function is NULL"))?;
        let timer = HostRenderTimer::new(Arc::new(move || {
            // SAFETY: the host gave a function of the `FerroWakeFn` signature, callable on any thread.
            unsafe { request(token) }
        }));
        if host_frames::install(timer) {
            Ok(())
        } else {
            Err(Error::new(FERRO_INVALID_STATE, "the host paces the frames already"))
        }
    })
}

/// Renders one frame at the time `time_us` of the host (microseconds, the clock of
/// [`ferro_app_set_clock`] when there is one): what the render loops have to do (animations, the
/// commit and the render of the compositors). Returns `1` when they want another frame (the host
/// schedules one for its next vertical sync), `0` when they are idle until the request function is
/// called again, or a negative status ([`FERRO_INVALID_STATE`] without
/// [`ferro_app_frames_from_host`]). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_app_frame(time_us: i64) -> i64 {
    status_or_value(|| {
        thread::check()?;
        let timer = host_frames::timer().ok_or_else(|| {
            Error::new(FERRO_INVALID_STATE, "the frames are not paced by the host: ferro_app_frames_from_host")
        })?;
        let time = Duration::from_micros(u64::try_from(time_us).unwrap_or(0));
        Ok(i64::from(timer.frame(time)))
    })
}

/// Whether a render loop wants a frame now (the host schedules one while this is true). Never
/// fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_app_wants_frame() -> bool {
    host_frames::timer().is_some_and(|timer| timer.wants_frame())
}

/// Makes `clock(token)` the time of the compositors the platform makes from now on (the time of
/// their animations), in place of the monotonic clock of the system: a host that runs at a time of
/// its own (a game paused, a recording rendered frame by frame) gives it. Call it before the
/// application is set up; once per process ([`FERRO_INVALID_STATE`] after the first). Any thread.
#[no_mangle]
pub extern "C" fn ferro_app_set_clock(clock: FerroClockFn, token: i64) -> FerroStatus {
    status(|| {
        let clock = clock.ok_or_else(|| Error::new(FERRO_NULL_POINTER, "the clock is NULL"))?;
        let set = host_frames::set_clock(Arc::new(move || {
            // SAFETY: the host gave a function of the `FerroClockFn` signature, callable on any thread.
            let micros = unsafe { clock(token) };
            Duration::from_micros(u64::try_from(micros).unwrap_or(0))
        }));
        if set {
            Ok(())
        } else {
            Err(Error::new(FERRO_INVALID_STATE, "the host gives its clock already"))
        }
    })
}
