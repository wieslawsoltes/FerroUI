//! The manual clock of the headless platform (not from upstream, #2042).
//!
//! By default the render timer of a headless window ticks on a dispatcher timer and reports the
//! time elapsed since it started, and input events carry the time elapsed since the window was
//! made, as on a desktop platform. With the manual clock
//! ([`FerroHeadlessPlatform::use_manual_time`](crate::FerroHeadlessPlatform::use_manual_time)) the
//! renderer ticks only when a test forces it, and the time of the ticks (which drives the
//! animations of the framework) and of input events is a time the test advances itself
//! ([`FerroHeadlessPlatform::advance_time`](crate::FerroHeadlessPlatform::advance_time)), so the
//! same steps give the same frames on every run and every machine.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// Whether the manual clock is in use. Set once, before the platform starts its render timer.
static MANUAL: AtomicBool = AtomicBool::new(false);

/// The time of the manual clock, in nanoseconds.
static NANOS: AtomicU64 = AtomicU64::new(0);

/// Uses the manual clock from now on.
pub(crate) fn use_manual() {
    MANUAL.store(true, Ordering::Relaxed);
}

/// The time of the manual clock, when it is in use.
pub(crate) fn manual_time() -> Option<Duration> {
    MANUAL.load(Ordering::Relaxed).then(|| Duration::from_nanos(NANOS.load(Ordering::Relaxed)))
}

/// Advances the manual clock by `by` (saturating).
pub(crate) fn advance(by: Duration) {
    let by = u64::try_from(by.as_nanos()).unwrap_or(u64::MAX);
    // A loop of `compare_exchange_weak`: `fetch_update` is deprecated, and `try_update` is newer
    // than the minimum Rust version of the workspace.
    let mut nanos = NANOS.load(Ordering::Relaxed);
    while let Err(current) = NANOS.compare_exchange_weak(
        nanos,
        nanos.saturating_add(by),
        Ordering::Relaxed,
        Ordering::Relaxed,
    ) {
        nanos = current;
    }
}
