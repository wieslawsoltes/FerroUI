//! The text of a failure and of a message of the log for .NET. A function records what went wrong with its status (`ferro_last_error`), and many of this library return a
//! status alone: the text of an older failure is none of theirs.

use crate::managed_media::give;
use crate::store::FERRO_AVALONIA_OUT_OF_RANGE;
use ferroui_base::language_binding::log_message;
use ferroui_capi::{
    ferro_clear_error, ferro_last_error, ferro_last_error_code, last_error_is_range, shim, FerroStatus, FERRO_BAD_HANDLE, FERRO_BUFFER_TOO_SMALL, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE,
    FERRO_INVALID_UTF8, FERRO_INVALID_VALUE, FERRO_NOT_FOUND, FERRO_NOT_INITIALIZED, FERRO_NOT_SUPPORTED, FERRO_NULL_POINTER, FERRO_OK, FERRO_PANIC, FERRO_READ_ONLY,
    FERRO_TYPE_MISMATCH, FERRO_WRONG_THREAD,
};
use ferroui_capi_base::FerroSlice;
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, CStr, CString};
use std::fmt::Display;

ferroui_base::ferro_thread_local! {
    /// The text given last, which lives until the next.
    static GIVEN: RefCell<CString> = RefCell::new(CString::default());
    /// The status that is for ([`kind_of`]).
    static KIND: Cell<FerroStatus> = const { Cell::new(FERRO_OK) };
}

/// What a status says by itself.
fn text_of(status: FerroStatus) -> &'static CStr {
    match status {
        FERRO_INVALID_ARGUMENT => c"An argument is out of range.",
        FERRO_NULL_POINTER => c"An argument that has to be there is null.",
        FERRO_INVALID_UTF8 => c"A text is not valid UTF-8.",
        FERRO_NOT_FOUND => c"No type, property or event has the name or the number.",
        FERRO_BAD_HANDLE => c"The handle is of no object, of one that is gone, or of one of another class.",
        FERRO_WRONG_THREAD => c"The call is not from the UI thread.",
        FERRO_NOT_INITIALIZED => c"No thread is the UI thread yet.",
        FERRO_TYPE_MISMATCH => c"The value or the object is of another type.",
        FERRO_READ_ONLY => c"The property is read-only.",
        FERRO_INVALID_VALUE => c"The property refuses the value.",
        FERRO_NOT_SUPPORTED => c"The operation is not available here.",
        FERRO_INVALID_STATE => c"The operation is not valid in the current state.",
        FERRO_BUFFER_TOO_SMALL => c"The buffer is too small.",
        _ => c"The operation failed.",
    }
}

/// What says that FerroUI refused with a panic: an object cannot do now what it was asked.
const REFUSED: &str = "the framework panicked: ";

/// What a failure is for .NET, and its text: an argument that lies outside of what is taken has a status of its own, and what FerroUI refuses with a panic
/// is the state of an object.
pub(crate) fn kind_of(status: FerroStatus, text: &str, is_range: bool) -> (FerroStatus, &str) {
    match (status, text.strip_prefix(REFUSED)) {
        (FERRO_PANIC, Some(refused)) => (FERRO_INVALID_STATE, refused),
        (FERRO_INVALID_ARGUMENT, _) if is_range || text.ends_with("is out of range") => (FERRO_AVALONIA_OUT_OF_RANGE, text),
        _ => (status, text),
    }
}

/// The text of the status a call of this thread just returned, as UTF-8 with a NUL at the end: what the call recorded, once, or what the status
/// says where it recorded nothing. It is valid until the next call on the thread. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_error_text(status: FerroStatus) -> *const c_char {
    KIND.set(status);
    if ferro_last_error_code() != status {
        return text_of(status).as_ptr();
    }
    // SAFETY: the text of the library ends with a NUL, and lives until it is cleared below.
    let recorded = unsafe { CStr::from_ptr(ferro_last_error()) }.to_string_lossy();
    let (kind, text) = kind_of(status, &recorded, last_error_is_range());
    KIND.set(kind);
    let text = CString::new(text).unwrap_or_default();
    ferro_clear_error();
    GIVEN.with(|given| {
        *given.borrow_mut() = text;
        given.borrow().as_ptr()
    })
}

/// The status the text given last is for, where .NET has an error of its own for what it says. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_error_kind() -> FerroStatus {
    KIND.get()
}

/// The text of a message for a log, whose bytes are the caller's (`ferro_slice_release`): the area, the template with the values in the places it has for them, and the
/// source by the name of its class and its own, without which there is none. The values are one text with a NUL between two of them. Any thread.
///
/// # Safety
/// The texts have the UTF-8 bytes their lengths say, or are null; `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_log_text(
    area: *const c_char, area_length: i64, template: *const c_char, template_length: i64, values: *const c_char, values_length: i64, class: *const c_char, class_length: i64,
    name: *const c_char, name_length: i64, out: *mut FerroSlice,
) -> FerroStatus {
    let mut text = String::new();
    let status = shim::run(|| {
        // SAFETY: the caller's.
        let (area, template, values, class, name) = unsafe {
            (shim::text(area, area_length)?, shim::text(template, template_length)?, shim::text(values, values_length)?, shim::text(class, class_length)?, shim::text(name, name_length)?)
        };
        let values: Vec<&str> = values.split('\0').collect();
        text = log_message(area, template, Some(&values.iter().map(|value| value as &dyn Display).collect::<Vec<_>>()));
        if !class.is_empty() {
            text.push_str(&format!(" ({class} #{name})"));
        }
        Ok(())
    });
    // SAFETY: the caller's.
    if status == FERRO_OK { unsafe { give(text.into_bytes(), out) } } else { status }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A failure has the text it recorded, and only that failure.
    pub(crate) fn a_status_without_a_text_has_its_own() {
        // SAFETY: the texts live until the next call.
        let text = |status| unsafe { CStr::from_ptr(ferro_avalonia_error_text(status)) }.to_str().unwrap();
        assert_eq!(shim::run(|| Err(shim::failed_as(FERRO_NOT_FOUND, &"Nobody has it."))), FERRO_NOT_FOUND);
        assert_eq!(text(FERRO_BAD_HANDLE), text_of(FERRO_BAD_HANDLE).to_str().unwrap());
        assert_eq!(text(FERRO_NOT_FOUND), "Nobody has it.");
        assert_eq!(text(FERRO_NOT_FOUND), text_of(FERRO_NOT_FOUND).to_str().unwrap());
        assert_eq!(ferro_avalonia_error_kind(), FERRO_NOT_FOUND);
        // .NET has errors of its own for a place outside of a list and for what an object cannot do now.
        shim::run(|| Err(shim::failed_as(FERRO_INVALID_ARGUMENT, &"The index is out of range")));
        assert_eq!((text(FERRO_INVALID_ARGUMENT), ferro_avalonia_error_kind()), ("The index is out of range", FERRO_AVALONIA_OUT_OF_RANGE));
        shim::run(|| Err(shim::failed_as(FERRO_PANIC, &"the framework panicked: The window is closed.")));
        assert_eq!((text(FERRO_PANIC), ferro_avalonia_error_kind()), ("The window is closed.", FERRO_INVALID_STATE));
    }
}
