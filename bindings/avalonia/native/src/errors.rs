//! The text of a failure for .NET. A function records what went wrong with its status (`ferro_last_error`), and many of this library return a
//! status alone: the text of an older failure is none of theirs.

use ferroui_capi::{
    ferro_clear_error, ferro_last_error, ferro_last_error_code, last_error_is_range, FerroStatus, FERRO_BAD_HANDLE, FERRO_BUFFER_TOO_SMALL, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE,
    FERRO_INVALID_UTF8, FERRO_INVALID_VALUE, FERRO_NOT_FOUND, FERRO_NOT_INITIALIZED, FERRO_NOT_SUPPORTED, FERRO_NULL_POINTER, FERRO_READ_ONLY, FERRO_TYPE_MISMATCH,
    FERRO_WRONG_THREAD,
};
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, CStr, CString};

ferroui_base::ferro_thread_local! {
    /// The text given last, which lives until the next.
    static GIVEN: RefCell<CString> = RefCell::new(CString::default());
    /// Whether that says of an argument that it lies outside of what is taken.
    static IS_RANGE: Cell<bool> = const { Cell::new(false) };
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

/// The text of the status a call of this thread just returned, as UTF-8 with a NUL at the end: what the call recorded, once, or what the status
/// says where it recorded nothing. It is valid until the next call on the thread. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_error_text(status: FerroStatus) -> *const c_char {
    let is_recorded = ferro_last_error_code() == status;
    IS_RANGE.set(is_recorded && last_error_is_range());
    if !is_recorded {
        return text_of(status).as_ptr();
    }
    // SAFETY: the text of the library ends with a NUL, and lives until it is cleared below.
    let recorded = unsafe { CStr::from_ptr(ferro_last_error()) }.to_owned();
    ferro_clear_error();
    GIVEN.with(|given| {
        *given.borrow_mut() = recorded;
        given.borrow().as_ptr()
    })
}

/// Whether the text given last says of an argument that it lies outside of what is taken. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_error_is_range() -> bool {
    IS_RANGE.get()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ferroui_capi::shim;

    /// A failure has the text it recorded, and only that failure.
    pub(crate) fn a_status_without_a_text_has_its_own() {
        // SAFETY: the texts live until the next call.
        let text = |status| unsafe { CStr::from_ptr(ferro_avalonia_error_text(status)) }.to_str().unwrap();
        assert_eq!(shim::run(|| Err(shim::failed_as(FERRO_NOT_FOUND, &"Nobody has it."))), FERRO_NOT_FOUND);
        assert_eq!(text(FERRO_BAD_HANDLE), text_of(FERRO_BAD_HANDLE).to_str().unwrap());
        assert_eq!(text(FERRO_NOT_FOUND), "Nobody has it.");
        assert_eq!(text(FERRO_NOT_FOUND), text_of(FERRO_NOT_FOUND).to_str().unwrap());
    }
}
