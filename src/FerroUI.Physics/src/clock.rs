//! Monotonic profiling clock for native hosts and browser windows/workers.
//!
//! The browser target has no `std::time::Instant` implementation. Use its
//! `Performance` clock there while keeping native builds on the standard clock.

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub(crate) use std::time::Instant;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub(crate) use web_time::Instant;
