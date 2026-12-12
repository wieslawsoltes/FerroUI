//! Asynchronous operations (#2073): the completion callback, polling, cancellation, progress and the
//! result, for operations of the caller and for work the framework runs.

use super::support::*;
use crate::error::Error;
use crate::operation::{self, Item, Outcome};
use crate::*;
use std::ffi::{c_void, CStr};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;

/// The tests share the counters below: one at a time.
static OPERATION_TESTS: Mutex<()> = Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    OPERATION_TESTS.lock().unwrap_or_else(|error| error.into_inner())
}

static COMPLETIONS: AtomicI64 = AtomicI64::new(0);
static LAST_TOKEN: AtomicI64 = AtomicI64::new(0);
static LAST_OPERATION: AtomicI64 = AtomicI64::new(0);
static LAST_STATUS: AtomicI64 = AtomicI64::new(0);
static PROGRESS_CALLS: AtomicI64 = AtomicI64::new(0);
static LAST_PROGRESS: AtomicI64 = AtomicI64::new(0);
static RELEASED: AtomicI64 = AtomicI64::new(0);

fn reset() {
    for counter in
        [&COMPLETIONS, &LAST_TOKEN, &LAST_OPERATION, &LAST_STATUS, &PROGRESS_CALLS, &LAST_PROGRESS, &RELEASED]
    {
        counter.store(0, Ordering::SeqCst);
    }
}

unsafe extern "C" fn on_complete(token: i64, operation: i64, status: FerroStatus) -> i64 {
    COMPLETIONS.fetch_add(1, Ordering::SeqCst);
    LAST_TOKEN.store(token, Ordering::SeqCst);
    LAST_OPERATION.store(operation, Ordering::SeqCst);
    LAST_STATUS.store(i64::from(status), Ordering::SeqCst);
    0
}

/// Releases the operation from inside its own completion callback.
unsafe extern "C" fn releases_itself(_token: i64, operation: i64, status: FerroStatus) -> i64 {
    COMPLETIONS.fetch_add(1, Ordering::SeqCst);
    LAST_STATUS.store(i64::from(status), Ordering::SeqCst);
    assert_eq!(ferro_operation_release(operation), FERRO_OK, "{}", last_error());
    0
}

unsafe extern "C" fn on_complete_data(user_data: *mut c_void, operation: i64, status: FerroStatus) -> i64 {
    COMPLETIONS.fetch_add(1, Ordering::SeqCst);
    LAST_TOKEN.store(user_data as i64, Ordering::SeqCst);
    LAST_OPERATION.store(operation, Ordering::SeqCst);
    LAST_STATUS.store(i64::from(status), Ordering::SeqCst);
    0
}

unsafe extern "C" fn release(user_data: *mut c_void) {
    RELEASED.fetch_add(user_data as i64, Ordering::SeqCst);
}

unsafe extern "C" fn on_progress(_token: i64, _operation: i64, progress: f64) -> i64 {
    PROGRESS_CALLS.fetch_add(1, Ordering::SeqCst);
    LAST_PROGRESS.store((progress * 100.0) as i64, Ordering::SeqCst);
    0
}

fn run_jobs() {
    assert_eq!(ferro_run_jobs(), FERRO_OK, "{}", last_error());
}

fn add_str(operation: i64, text: &str) -> FerroStatus {
    // SAFETY: a pointer and the length of a Rust string.
    unsafe { ferro_operation_add_str(operation, text.as_ptr().cast(), text.len() as i64) }
}

fn complete(operation: i64, code: FerroStatus, message: &str) -> FerroStatus {
    // SAFETY: a pointer and the length of a Rust string.
    unsafe { ferro_operation_complete(operation, code, message.as_ptr().cast(), message.len() as i64) }
}

fn result_str(operation: i64, index: i64) -> Result<String, FerroStatus> {
    let mut length = 0i64;
    // SAFETY: a NULL buffer with a capacity of 0 asks for the length.
    let code = unsafe { ferro_operation_str(operation, index, std::ptr::null_mut(), 0, &mut length) };
    if code != FERRO_BUFFER_TOO_SMALL {
        return Err(code);
    }
    let mut buffer = vec![0u8; length as usize + 1];
    // SAFETY: the buffer has the capacity given.
    let code =
        unsafe { ferro_operation_str(operation, index, buffer.as_mut_ptr().cast(), buffer.len() as i64, &mut length) };
    if code != FERRO_OK {
        return Err(code);
    }
    buffer.truncate(length as usize);
    Ok(String::from_utf8(buffer).expect("UTF-8"))
}

fn result_bytes(operation: i64, index: i64) -> Result<Vec<u8>, FerroStatus> {
    let mut data = std::ptr::null();
    let mut length = 0i64;
    // SAFETY: pointers to locals.
    match unsafe { ferro_operation_bytes(operation, index, &mut data, &mut length) } {
        // SAFETY: the operation lends `length` bytes at `data` until its release.
        FERRO_OK => Ok(unsafe { std::slice::from_raw_parts(data, length as usize) }.to_vec()),
        code => Err(code),
    }
}

fn error_of(operation: i64) -> String {
    let text = ferro_operation_error(operation);
    assert!(!text.is_null());
    // SAFETY: a NUL-terminated string owned by the operation.
    unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
}

#[test]
fn an_operation_of_the_caller_completes_once_from_the_dispatcher() {
    let _serial = serial();
    ui(|| {
        reset();
        let operation = ferro_operation_new();
        assert!(operation > 0, "{}", last_error());
        assert_eq!(ferro_operation_status(operation), FERRO_PENDING);
        assert!(ferro_operation_progress(operation).is_nan());
        assert_eq!(ferro_operation_on_complete(operation, Some(on_complete), 41), FERRO_OK);
        // No result while it runs.
        assert_eq!(ferro_operation_value(operation), 0);
        assert_eq!(ferro_last_error_code(), FERRO_INVALID_STATE);
        assert_eq!(ferro_operation_count(operation), i64::from(FERRO_INVALID_STATE));

        assert_eq!(ferro_operation_set_value(operation, 7), FERRO_OK);
        assert_eq!(add_str(operation, "first.txt"), FERRO_OK);
        let bytes = [1u8, 2, 3, 0, 4];
        // SAFETY: a pointer and the length of an array.
        assert_eq!(unsafe { ferro_operation_add_bytes(operation, bytes.as_ptr(), bytes.len() as i64) }, FERRO_OK);
        assert_eq!(complete(operation, FERRO_OK, ""), FERRO_OK);
        // Ended, but the callback runs from the dispatcher, not inside the call.
        assert_eq!(ferro_operation_status(operation), FERRO_OK);
        assert_eq!(COMPLETIONS.load(Ordering::SeqCst), 0);
        run_jobs();
        assert_eq!(COMPLETIONS.load(Ordering::SeqCst), 1);
        assert_eq!(LAST_TOKEN.load(Ordering::SeqCst), 41);
        assert_eq!(LAST_OPERATION.load(Ordering::SeqCst), operation);
        assert_eq!(LAST_STATUS.load(Ordering::SeqCst), i64::from(FERRO_OK));
        run_jobs();
        assert_eq!(COMPLETIONS.load(Ordering::SeqCst), 1, "called once");

        // The result stays until the release.
        assert_eq!(ferro_operation_value(operation), 7);
        assert_eq!(ferro_operation_count(operation), 2);
        assert_eq!(result_str(operation, 0), Ok("first.txt".to_string()));
        let text = ferro_operation_cstr(operation, 0);
        // SAFETY: a NUL-terminated string owned by the operation.
        assert_eq!(unsafe { CStr::from_ptr(text) }.to_str(), Ok("first.txt"));
        assert_eq!(result_bytes(operation, 0), Ok(b"first.txt".to_vec()), "text as its bytes");
        assert_eq!(result_bytes(operation, 1), Ok(bytes.to_vec()));
        assert_eq!(result_str(operation, 1), Err(FERRO_TYPE_MISMATCH));
        assert_eq!(result_str(operation, 2), Err(FERRO_INVALID_ARGUMENT));
        ferro_clear_error();
        // SAFETY: never NULL.
        assert_eq!(unsafe { CStr::from_ptr(ferro_operation_cstr(operation, -1)) }.to_bytes(), b"");
        assert_eq!(ferro_last_error_code(), FERRO_INVALID_ARGUMENT);
        assert_eq!(error_of(operation), "");
        // A small buffer: the length, and nothing written.
        let mut buffer = [0x55u8; 4];
        let mut length = 0i64;
        // SAFETY: the buffer has the capacity given.
        let code = unsafe { ferro_operation_str(operation, 0, buffer.as_mut_ptr().cast(), 4, &mut length) };
        assert_eq!(code, FERRO_BUFFER_TOO_SMALL);
        assert_eq!(length, 9);
        assert_eq!(buffer, [0x55; 4]);

        // An ended operation of the caller takes no more results.
        assert_eq!(add_str(operation, "late"), FERRO_INVALID_STATE);
        assert_eq!(complete(operation, FERRO_OK, ""), FERRO_INVALID_STATE);
        assert_eq!(ferro_operation_cancel(operation), FERRO_INVALID_STATE);

        assert_eq!(ferro_operation_release(operation), FERRO_OK);
        assert_eq!(ferro_operation_status(operation), FERRO_NOT_FOUND);
        assert_eq!(ferro_operation_release(operation), FERRO_NOT_FOUND);
        assert_eq!(error_of(operation), "", "never NULL");
        assert_eq!(ferro_last_error_code(), FERRO_NOT_FOUND);
    });
}

#[test]
fn a_callback_attached_after_the_end_is_called_from_the_next_round() {
    let _serial = serial();
    ui(|| {
        reset();
        let operation = ferro_operation_new();
        assert_eq!(complete(operation, FERRO_NOT_SUPPORTED, "no picker here"), FERRO_OK);
        assert_eq!(ferro_operation_status(operation), FERRO_NOT_SUPPORTED);
        assert_eq!(error_of(operation), "no picker here");
        // The failure of the operation is not the failure of the call.
        ferro_clear_error();
        assert_eq!(ferro_operation_status(operation), FERRO_NOT_SUPPORTED);
        assert_eq!(ferro_last_error_code(), FERRO_OK);
        // A failed operation has no result.
        assert_eq!(ferro_operation_count(operation), i64::from(FERRO_NOT_SUPPORTED));

        assert_eq!(ferro_operation_on_complete(operation, Some(on_complete), 5), FERRO_OK);
        assert_eq!(COMPLETIONS.load(Ordering::SeqCst), 0, "not inside the call");
        run_jobs();
        assert_eq!(COMPLETIONS.load(Ordering::SeqCst), 1);
        assert_eq!(LAST_STATUS.load(Ordering::SeqCst), i64::from(FERRO_NOT_SUPPORTED));
        assert_eq!(ferro_operation_release(operation), FERRO_OK);
    });
}

#[test]
fn a_cancel_ends_the_operation_with_canceled() {
    let _serial = serial();
    ui(|| {
        reset();
        let operation = ferro_operation_new();
        assert_eq!(ferro_operation_on_complete(operation, Some(on_complete), 3), FERRO_OK);
        assert_eq!(ferro_operation_cancel(operation), FERRO_OK);
        assert_eq!(ferro_operation_status(operation), FERRO_CANCELED);
        assert_eq!(error_of(operation), "the operation was canceled");
        assert_eq!(ferro_operation_cancel(operation), FERRO_INVALID_STATE);
        // The caller can no longer complete it.
        assert_eq!(complete(operation, FERRO_OK, ""), FERRO_INVALID_STATE);
        run_jobs();
        assert_eq!(COMPLETIONS.load(Ordering::SeqCst), 1);
        assert_eq!(LAST_STATUS.load(Ordering::SeqCst), i64::from(FERRO_CANCELED));
        assert_eq!(ferro_operation_release(operation), FERRO_OK);
    });
}

#[test]
fn a_release_before_the_end_drops_the_callback_and_releases_its_data() {
    let _serial = serial();
    ui(|| {
        reset();
        let operation = ferro_operation_new();
        let code = ferro_operation_on_complete_data(operation, Some(on_complete_data), 9 as *mut c_void, Some(release));
        assert_eq!(code, FERRO_OK);
        // A replaced callback releases its data at once.
        let code =
            ferro_operation_on_complete_data(operation, Some(on_complete_data), 20 as *mut c_void, Some(release));
        assert_eq!(code, FERRO_OK);
        assert_eq!(RELEASED.load(Ordering::SeqCst), 9);
        assert_eq!(ferro_operation_release(operation), FERRO_OK);
        assert_eq!(RELEASED.load(Ordering::SeqCst), 29);
        run_jobs();
        assert_eq!(COMPLETIONS.load(Ordering::SeqCst), 0);

        // Called once, then its data released.
        let operation = ferro_operation_new();
        let code =
            ferro_operation_on_complete_data(operation, Some(on_complete_data), 100 as *mut c_void, Some(release));
        assert_eq!(code, FERRO_OK);
        assert_eq!(complete(operation, FERRO_OK, ""), FERRO_OK);
        run_jobs();
        assert_eq!(COMPLETIONS.load(Ordering::SeqCst), 1);
        assert_eq!(LAST_TOKEN.load(Ordering::SeqCst), 100);
        assert_eq!(RELEASED.load(Ordering::SeqCst), 129);
        assert_eq!(ferro_operation_release(operation), FERRO_OK);
        assert_eq!(RELEASED.load(Ordering::SeqCst), 129, "released once");

        // A NULL function: the data is released, and the call fails.
        let operation = ferro_operation_new();
        let code = ferro_operation_on_complete_data(operation, None, 1000 as *mut c_void, Some(release));
        assert_eq!(code, FERRO_NULL_POINTER);
        assert_eq!(RELEASED.load(Ordering::SeqCst), 1129);
        assert_eq!(ferro_operation_release(operation), FERRO_OK);
    });
}

#[test]
fn a_callback_may_release_its_operation() {
    let _serial = serial();
    ui(|| {
        reset();
        let operation = ferro_operation_new();
        assert_eq!(ferro_operation_on_complete(operation, Some(releases_itself), 0), FERRO_OK);
        assert_eq!(complete(operation, FERRO_OK, ""), FERRO_OK);
        run_jobs();
        assert_eq!(COMPLETIONS.load(Ordering::SeqCst), 1);
        assert_eq!(ferro_operation_status(operation), FERRO_NOT_FOUND);
    });
}

#[test]
fn progress_is_read_and_reported_from_the_dispatcher() {
    let _serial = serial();
    ui(|| {
        reset();
        let operation = ferro_operation_new();
        assert_eq!(ferro_operation_on_progress(operation, Some(on_progress), 0), FERRO_OK);
        assert_eq!(ferro_operation_set_progress(operation, 0.25), FERRO_OK);
        assert_eq!(ferro_operation_progress(operation), 0.25);
        assert_eq!(PROGRESS_CALLS.load(Ordering::SeqCst), 0, "not inside the call");
        run_jobs();
        assert_eq!(PROGRESS_CALLS.load(Ordering::SeqCst), 1);
        assert_eq!(LAST_PROGRESS.load(Ordering::SeqCst), 25);
        // Clamped to 0..=1.
        assert_eq!(ferro_operation_set_progress(operation, 3.0), FERRO_OK);
        assert_eq!(ferro_operation_progress(operation), 1.0);
        run_jobs();
        assert_eq!(LAST_PROGRESS.load(Ordering::SeqCst), 100);
        // A report made just before the end is still delivered, before the completion.
        assert_eq!(ferro_operation_set_progress(operation, 0.75), FERRO_OK);
        assert_eq!(complete(operation, FERRO_OK, ""), FERRO_OK);
        run_jobs();
        assert_eq!(LAST_PROGRESS.load(Ordering::SeqCst), 75);
        assert_eq!(ferro_operation_set_progress(operation, 0.5), FERRO_INVALID_STATE);
        assert_eq!(ferro_operation_release(operation), FERRO_OK);
        assert!(ferro_operation_progress(operation).is_nan());
        assert_eq!(ferro_last_error_code(), FERRO_NOT_FOUND);
    });
}

#[test]
fn work_of_the_framework_completes_cancels_and_fails() {
    let _serial = serial();
    ui(|| {
        reset();
        // Work that succeeds: its result when the dispatcher has run it.
        let done = operation::spawn(async { Ok(Outcome::items(vec![Item::text("a.txt"), Item::text("b.txt")])) })
            .expect("spawned");
        assert_eq!(ferro_operation_on_complete(done, Some(on_complete), 1), FERRO_OK);
        assert_eq!(ferro_operation_status(done), FERRO_PENDING);
        run_jobs();
        assert_eq!(ferro_operation_status(done), FERRO_OK);
        assert_eq!(COMPLETIONS.load(Ordering::SeqCst), 1);
        assert_eq!(ferro_operation_value(done), 2);
        assert_eq!(result_str(done, 1), Ok("b.txt".to_string()));
        // The caller cannot complete work of the framework.
        assert_eq!(ferro_operation_set_value(done, 1), FERRO_INVALID_STATE);
        assert_eq!(ferro_operation_release(done), FERRO_OK);

        // Work that fails: its status and message.
        let failed =
            operation::spawn(async { Err(Error::new(FERRO_NOT_SUPPORTED, "no clipboard on this platform")) }).unwrap();
        run_jobs();
        assert_eq!(ferro_operation_status(failed), FERRO_NOT_SUPPORTED);
        assert_eq!(error_of(failed), "no clipboard on this platform");
        assert_eq!(ferro_operation_release(failed), FERRO_OK);

        // Work that never ends: a cancel drops it.
        struct Dropped;
        impl Drop for Dropped {
            fn drop(&mut self) {
                RELEASED.fetch_add(1, Ordering::SeqCst);
            }
        }
        let forever = operation::spawn(async {
            let _dropped = Dropped;
            std::future::pending::<()>().await;
            Ok(Outcome::default())
        })
        .unwrap();
        assert_eq!(ferro_operation_on_complete(forever, Some(on_complete), 2), FERRO_OK);
        run_jobs();
        assert_eq!(ferro_operation_status(forever), FERRO_PENDING);
        assert_eq!(ferro_operation_cancel(forever), FERRO_OK);
        run_jobs();
        assert_eq!(RELEASED.load(Ordering::SeqCst), 1, "the work was dropped");
        assert_eq!(ferro_operation_status(forever), FERRO_CANCELED);
        assert_eq!(COMPLETIONS.load(Ordering::SeqCst), 2);
        assert_eq!(LAST_STATUS.load(Ordering::SeqCst), i64::from(FERRO_CANCELED));
        assert_eq!(ferro_operation_release(forever), FERRO_OK);

        // An answer known at once still comes from the dispatcher.
        let answered = operation::completed(Ok(Outcome::value(1))).unwrap();
        assert_eq!(ferro_operation_on_complete(answered, Some(on_complete), 3), FERRO_OK);
        assert_eq!(COMPLETIONS.load(Ordering::SeqCst), 2);
        run_jobs();
        assert_eq!(COMPLETIONS.load(Ordering::SeqCst), 3);
        assert_eq!(ferro_operation_value(answered), 1);
        assert_eq!(ferro_operation_release(answered), FERRO_OK);
    });
}

#[test]
fn operations_belong_to_the_ui_thread() {
    let _serial = serial();
    let operation = ui(|| {
        let operation = ferro_operation_new();
        assert!(operation > 0, "{}", last_error());
        operation
    });
    assert_eq!(ferro_operation_status(operation), FERRO_WRONG_THREAD);
    assert_eq!(ferro_operation_release(operation), FERRO_WRONG_THREAD);
    assert!(ferro_operation_new() < 0);
    ui(move || {
        assert_eq!(ferro_operation_on_complete(operation, None, 0), FERRO_NULL_POINTER);
        assert_eq!(complete(operation, 3, ""), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_operation_release(operation), FERRO_OK);
    });
}
