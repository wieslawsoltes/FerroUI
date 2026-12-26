//! The local time zone hook (a minimal counterpart of .NET `System.TimeZoneInfo`).
//!
//! The base library carries no time zone data. The offset of local time from
//! UTC is the one the system has; a provider that a platform layer (or a test)
//! installs for a thread comes before it. Where the system is not asked, as in
//! a browser, local time is UTC without a provider.

use super::date_time::system_time_of_utc_ticks;
use super::DateTime;
use crate::utilities::SignedDuration;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::SystemTime;

/// Gives the offset of local time from UTC at an instant.
///
/// Since 0.5 the provider takes a [`SystemTime`], where it took a `DateTime`
/// of kind UTC: a provider that works on dates converts the instant with
/// `DateTime::try_from`.
pub type LocalUtcOffsetProvider = Rc<dyn Fn(SystemTime) -> SignedDuration>;

crate::ferro_thread_local! {
    // TIMEZONE-SEAM: who has another time zone than the system installs its offset here
    // (`TimeZoneInfo::set_local_utc_offset_provider`); the default is that of the system.
    static LOCAL_UTC_OFFSET_PROVIDER: RefCell<Option<LocalUtcOffsetProvider>> = const { RefCell::new(None) };
}

/// Access to the local time zone of the current thread.
pub struct TimeZoneInfo;

impl TimeZoneInfo {
    /// The largest offset from UTC, 14 hours (in either direction).
    pub const MAX_OFFSET: SignedDuration = SignedDuration::from_ticks(14 * SignedDuration::TICKS_PER_HOUR);

    /// Installs (or with `None` removes) the provider of the local UTC offset
    /// of the current thread and returns the previous one.
    pub fn set_local_utc_offset_provider(provider: Option<LocalUtcOffsetProvider>) -> Option<LocalUtcOffsetProvider> {
        LOCAL_UTC_OFFSET_PROVIDER.with(|current| current.replace(provider))
    }

    /// The offset of local time from UTC at the UTC instant `utc_time`
    /// (that of the system when no provider is installed). The offset is truncated to
    /// whole minutes and limited to 14 hours in either direction.
    ///
    /// The provider is asked at the instant of `utc_time`; a date the
    /// platform's `SystemTime` cannot hold (before 1970 on
    /// `wasm32-unknown-unknown`) is asked at the Unix epoch.
    pub fn get_local_utc_offset(utc_time: DateTime) -> SignedDuration {
        let provider = LOCAL_UTC_OFFSET_PROVIDER.with(|current| current.borrow().clone());
        let ticks = match provider {
            Some(provider) => {
                let instant = system_time_of_utc_ticks(utc_time.ticks()).unwrap_or(SystemTime::UNIX_EPOCH);
                provider(instant).ticks()
            }
            None => system_offset_ticks(utc_time),
        };
        let ticks = ticks - ticks % SignedDuration::TICKS_PER_MINUTE;
        SignedDuration::from_ticks(ticks.clamp(-Self::MAX_OFFSET.ticks(), Self::MAX_OFFSET.ticks()))
    }

    /// The offset of local time from UTC for the local clock time
    /// `local_time`. Around a transition of the offset the clock time can be
    /// ambiguous or invalid; the offset in effect after the transition is
    /// preferred.
    pub fn get_utc_offset_of_local_time(local_time: DateTime) -> SignedDuration {
        let first = Self::get_local_utc_offset(local_time);
        let ticks = (local_time.ticks() - first.ticks()).clamp(DateTime::MIN_VALUE.ticks(), DateTime::MAX_VALUE.ticks());
        Self::get_local_utc_offset(DateTime::from_ticks(ticks))
    }
}

/// The offset of local time the system has at a UTC instant, in ticks. The tests of this crate have UTC on every machine.
#[cfg(all(unix, not(target_os = "emscripten"), not(test)))]
fn system_offset_ticks(utc_time: DateTime) -> i64 {
    let seconds = (utc_time.ticks() - super::date_time::UNIX_EPOCH_TICKS).div_euclid(SignedDuration::TICKS_PER_SECOND);
    // SAFETY: the parts of a time are numbers and an address, for which zero is a value.
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both are there for the call, which writes the parts.
    let found = unsafe { libc::localtime_r(&(seconds as libc::time_t), &mut parts) };
    if found.is_null() {
        return 0;
    }
    i64::from(parts.tm_gmtoff) * SignedDuration::TICKS_PER_SECOND
}

/// The offset of local time the system has at a UTC instant, in ticks. The tests of this crate have UTC on every machine.
#[cfg(all(windows, not(test)))]
fn system_offset_ticks(utc_time: DateTime) -> i64 {
    /// `SYSTEMTIME`: the year, the month, the day of the week, the day, the hour, the minute, the second and the millisecond.
    type Parts = [u16; 8];
    #[link(name = "kernel32")]
    extern "system" {
        fn SystemTimeToTzSpecificLocalTimeEx(zone: *const std::ffi::c_void, universal: *const Parts, local: *mut Parts) -> i32;
    }

    let part = |value: i32| value as u16;
    let universal: Parts = [part(utc_time.year()), part(utc_time.month()), 0, part(utc_time.day()), part(utc_time.hour()), part(utc_time.minute()), 0, 0];
    let mut local: Parts = [0; 8];
    // SAFETY: both are there for the call; without a zone it takes the one of the system.
    if unsafe { SystemTimeToTzSpecificLocalTimeEx(std::ptr::null(), &universal, &mut local) } == 0 {
        return 0;
    }
    let ticks = |of: Parts| DateTime::new_with_time(i32::from(of[0]), i32::from(of[1]), i32::from(of[3]), i32::from(of[4]), i32::from(of[5]), 0).ticks();
    ticks(local) - ticks(universal)
}

/// Who runs it here installs a provider: without one, local time is UTC.
#[cfg(any(test, not(any(windows, all(unix, not(target_os = "emscripten"))))))]
fn system_offset_ticks(_: DateTime) -> i64 {
    0
}
