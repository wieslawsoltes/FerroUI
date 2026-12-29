//! Low-level Win32 mouse capture helpers.
//!
//! FerroUI's `MouseDevice` / `Pointer` platform capture hook lives in
//! `ferroui-platform-integration::win32` and delegates here.

use crate::interop::unmanaged_methods::{release_capture, set_capture};

/// Captures mouse input to the specified Win32 `HWND`, or releases capture when `hwnd == 0`.
pub fn set_window_capture(hwnd: isize) {
    if hwnd != 0 {
        set_capture(hwnd);
    } else {
        release_capture();
    }
}

/// Releases Win32 mouse capture on the calling thread.
pub fn release_window_capture() {
    release_capture();
}
