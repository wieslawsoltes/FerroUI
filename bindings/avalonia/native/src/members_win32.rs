//! The keys of Windows for .NET, by the rules of [`crate::members`]: the functions of `KeyInterop`. All of them read only. Any thread.

use ferroui_capi::shim;
use ferroui_capi::FerroStatus;
use ferroui_capi_base::enums;
use ferroui_win32::input::KeyInterop;
use std::ffi::c_char;

/// The key of a virtual key and the data of its message (`lParam` of `WM_KEYDOWN`).
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_key_interop_key_from_virtual_key(virtual_key: i32, key_data: i32, out: *mut i32) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(KeyInterop::key_from_virtual_key(virtual_key, key_data) as i32);
        Ok(())
    })
}

/// The physical key of a virtual key and the data of its message.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_key_interop_physical_key_from_virtual_key(virtual_key: i32, key_data: i32, out: *mut i32) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(KeyInterop::physical_key_from_virtual_key(virtual_key, key_data) as i32);
        Ok(())
    })
}

/// The virtual key of a key, 0 for one Windows does not have.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_key_interop_virtual_key_from_key(key: i32, out: *mut i32) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(enums::key_from(key).map_or(0, KeyInterop::virtual_key_from_key));
        Ok(())
    })
}

/// The text a virtual key and the data of its message stand for in the layout of the keyboard, where there is one.
///
/// # Safety
/// `buffer` has `capacity` bytes, `length` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_key_interop_get_key_symbol(
    virtual_key: i32,
    key_data: i32,
    buffer: *mut c_char,
    capacity: i64,
    length: *mut i64,
    present: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (out, present) = unsafe { (shim::text_out(buffer, capacity, length)?, shim::optional_out(present)) };
        out.set_optional(KeyInterop::get_key_symbol(virtual_key, key_data).as_deref(), present)
    })
}

/// The text a virtual key stands for without a modifier, where there is one. The state of the keyboard stays as it is.
///
/// # Safety
/// `buffer` has `capacity` bytes, `length` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_key_interop_get_key_symbol_from_virtual_key(
    virtual_key: i32,
    buffer: *mut c_char,
    capacity: i64,
    length: *mut i64,
    present: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (out, present) = unsafe { (shim::text_out(buffer, capacity, length)?, shim::optional_out(present)) };
        out.set_optional(KeyInterop::get_key_symbol_from_virtual_key(virtual_key).as_deref(), present)
    })
}
