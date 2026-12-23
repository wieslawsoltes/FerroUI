//! The shapes of host integration (#2113, docs/c-abi.md, section 30): the callback types and
//! constants of assets and of frames paced by the host. Types and constants only, in every library
//! (the function table names them); the calls are `assets.rs` and `host_frames.rs`, behind their
//! features.

use crate::FerroStatus;
use std::ffi::c_char;

/// The status of an asynchronous call that has not ended: what a loader returns when it completes
/// the request later. The value of `FERRO_PENDING` of the completions of the ABI.
pub const FERRO_ASSET_PENDING: FerroStatus = 1;

/// The loader of a scheme (`ferro_asset_scheme`): called on the UI thread with its token, the URI
/// (UTF-8 with its length, borrowed for the call) and a request ID. It adds the bytes of the asset
/// to the request (`ferro_asset_add_bytes`, `ferro_asset_add_borrowed`) and returns `0`, or
/// returns [`FERRO_ASSET_PENDING`] and completes it later (`ferro_asset_complete`), or a
/// negative status (`FERRO_NOT_FOUND`: no such asset).
pub type FerroAssetFn =
    Option<unsafe extern "C" fn(token: i64, uri: *const c_char, length: i64, request: i64) -> FerroStatus>;

/// The function `ferro_asset_fetch` calls when its request ends: on the UI thread, from the
/// dispatcher, with its token, the request and its status. The shape of the completion callbacks
/// of the ABI.
pub type FerroAssetDoneFn = Option<unsafe extern "C" fn(token: i64, request: i64, status: FerroStatus) -> i64>;

/// The clock of a host (`ferro_app_set_clock`): called with its token on any thread, it returns
/// the time in microseconds, monotonic, from any origin.
pub type FerroClockFn = Option<unsafe extern "C" fn(token: i64) -> i64>;
