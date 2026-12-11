//! Asynchronous operations (#2073, docs/c-abi.md, section 20): one completion pattern for every
//! call of the ABI whose result comes later (a picker, a read of the clipboard, a launch, a
//! permission request).
//!
//! An asynchronous call returns a positive **operation ID** at once (or a negative status when it
//! cannot start). The caller then either attaches a completion callback
//! ([`ferro_operation_on_complete`], [`ferro_operation_on_complete_data`]), which is called once on
//! the UI thread when the operation ends, or polls [`ferro_operation_status`] (from a loop it
//! drives, or a timer). An operation ends in one of three ways: [`FERRO_OK`] with its result, a
//! negative status with a message ([`ferro_operation_error`]), or [`FERRO_CANCELED`]
//! ([`ferro_operation_cancel`]). Where the work reports progress, [`ferro_operation_progress`]
//! reads it and [`ferro_operation_on_progress`] is called with each report.
//!
//! **The result** is read from the operation until it is released, with no buffers of the library
//! that a later call overwrites: an integer ([`ferro_operation_value`]: a flag, a count, a state)
//! and a list of items, each text ([`ferro_operation_str`], [`ferro_operation_cstr`]) or bytes
//! ([`ferro_operation_bytes`], borrowed until the release). The call that starts an operation says
//! what its result holds.
//!
//! **Ownership.** The caller owns the ID: [`ferro_operation_release`] frees the operation and its
//! result, and a release before the end cancels the work (the completion callback is not called;
//! its user data is released). An operation is never freed behind the caller's back, so polling a
//! finished operation keeps working until the release.
//!
//! **Threads.** Everything here is UI-thread only, as the work it stands for: the work runs as a
//! task of the dispatcher of the UI thread, and the callbacks are called from the dispatcher, never
//! inside a call of the ABI the caller made (a callback attached to a finished operation is called
//! from the next round of the dispatcher). Another thread posts to the UI thread first
//! ([`ferro_post`](crate::ferro_post)).
//!
//! **Operations of the caller.** [`ferro_operation_new`] makes an operation that the caller
//! completes itself ([`ferro_operation_complete`] with its result added before), so that work of
//! the host (a custom control, a task of the language) is handed to other code in the same pattern.
//!
//! Nothing here runs unless an asynchronous call is made: the table is created on first use.

use crate::error::{guard, status, status_or_value, Error, Result};
use crate::thread;
use crate::{
    FerroCompletionDataFn, FerroCompletionFn, FerroProgressFn, FerroReleaseFn, FerroStatus, FERRO_BUFFER_TOO_SMALL,
    FERRO_CANCELED, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_NOT_FOUND, FERRO_NULL_POINTER, FERRO_OK,
    FERRO_PENDING, FERRO_TYPE_MISMATCH,
};
use ferroui_base::threading::{AbortHandle, Dispatcher, DispatcherPriority};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::future::Future;

// ---- the result --------------------------------------------------------------------------------

/// One item of the result of an operation: text (kept with a NUL, for [`ferro_operation_cstr`]) or
/// bytes.
pub(crate) enum Item {
    Text(Vec<u8>),
    Bytes(Vec<u8>),
}

impl Item {
    /// A text item.
    pub(crate) fn text(text: impl Into<String>) -> Self {
        let mut bytes = text.into().into_bytes();
        // A NUL inside the text would end it early in C: the text ends there.
        if let Some(end) = bytes.iter().position(|byte| *byte == 0) {
            bytes.truncate(end);
        }
        bytes.push(0);
        Item::Text(bytes)
    }

    /// An item of bytes.
    pub(crate) fn bytes(bytes: Vec<u8>) -> Self {
        Item::Bytes(bytes)
    }
}

/// What an operation that succeeded gives: an integer and a list of items.
#[derive(Default)]
pub(crate) struct Outcome {
    pub(crate) value: i64,
    pub(crate) items: Vec<Item>,
}

#[allow(dead_code)] // The services (#2072) give results.
impl Outcome {
    /// An outcome with an integer only (a flag, a count, a state).
    pub(crate) fn value(value: i64) -> Self {
        Outcome { value, items: Vec::new() }
    }

    /// An outcome with items, and their number as the integer.
    pub(crate) fn items(items: Vec<Item>) -> Self {
        Outcome { value: items.len() as i64, items }
    }
}

// ---- the table ---------------------------------------------------------------------------------

/// The callback of the end of an operation.
enum Completion {
    Token { function: unsafe extern "C" fn(i64, i64, FerroStatus) -> i64, token: i64 },
    Data(CompletionData),
}

/// The user data of a completion callback, released when the callback was called or is dropped.
struct CompletionData {
    function: unsafe extern "C" fn(*mut c_void, i64, FerroStatus) -> i64,
    user_data: *mut c_void,
    release: FerroReleaseFn,
}

impl Drop for CompletionData {
    fn drop(&mut self) {
        if let Some(release) = self.release {
            // SAFETY: the caller gave the release function for this user data.
            unsafe { release(self.user_data) };
        }
    }
}

impl Completion {
    fn call(&self, operation: i64, code: FerroStatus) {
        // SAFETY: the caller gave functions of the documented signatures.
        unsafe {
            match self {
                Completion::Token { function, token } => function(*token, operation, code),
                Completion::Data(data) => (data.function)(data.user_data, operation, code),
            };
        }
    }
}

struct Operation {
    /// [`FERRO_PENDING`] while it runs, then the status it ended with.
    code: FerroStatus,
    /// The message of a failure, with its NUL; empty otherwise.
    message: Vec<u8>,
    /// The last progress reported, in `0..=1`; NaN when none was.
    progress: f64,
    outcome: Outcome,
    completion: Option<Completion>,
    on_progress: Option<(unsafe extern "C" fn(i64, i64, f64) -> i64, i64)>,
    /// The task of the work, when the framework runs it; `None` for an operation of the caller.
    task: Option<AbortHandle>,
    /// Whether the caller completes it ([`ferro_operation_new`]).
    by_caller: bool,
    /// Whether a delivery of the completion is posted and not run yet.
    delivering: bool,
}

#[derive(Default)]
struct Operations {
    next: i64,
    map: HashMap<i64, Operation>,
}

ferroui_base::ferro_thread_local! {
    static OPERATIONS: RefCell<Operations> = RefCell::new(Operations::default());
}

fn with<R>(id: i64, access: impl FnOnce(&mut Operation) -> Result<R>) -> Result<R> {
    OPERATIONS.with_borrow_mut(|operations| {
        let operation = operations.map.get_mut(&id).ok_or_else(|| {
            Error::new(FERRO_NOT_FOUND, format!("{id} is not an operation (released, or never started)"))
        })?;
        access(operation)
    })
}

fn insert(task: Option<AbortHandle>, by_caller: bool) -> i64 {
    OPERATIONS.with_borrow_mut(|operations| {
        operations.next += 1;
        let id = operations.next;
        operations.map.insert(
            id,
            Operation {
                code: FERRO_PENDING,
                message: Vec::new(),
                progress: f64::NAN,
                outcome: Outcome::default(),
                completion: None,
                on_progress: None,
                task,
                by_caller,
                delivering: false,
            },
        );
        id
    })
}

/// Posts the call of the completion callback of `id` to the dispatcher of the UI thread, once.
fn post_delivery(id: i64) {
    let post = OPERATIONS.with_borrow_mut(|operations| match operations.map.get_mut(&id) {
        Some(operation)
            if operation.code != FERRO_PENDING && operation.completion.is_some() && !operation.delivering =>
        {
            operation.delivering = true;
            true
        }
        _ => false,
    });
    if post {
        Dispatcher::ui_thread().post(move || deliver(id), DispatcherPriority::NORMAL);
    }
}

/// Calls the completion callback of `id`, with no borrow of the table held, and releases its user
/// data after the call.
fn deliver(id: i64) {
    let taken = OPERATIONS.with_borrow_mut(|operations| {
        let operation = operations.map.get_mut(&id)?;
        operation.delivering = false;
        Some((operation.completion.take()?, operation.code))
    });
    if let Some((completion, code)) = taken {
        completion.call(id, code);
        drop(completion);
    }
}

/// Ends the operation `id` with `result`, unless it has ended (a cancel came first) or is gone.
pub(crate) fn finish(id: i64, result: Result<Outcome>) {
    let ended = OPERATIONS.with_borrow_mut(|operations| {
        let Some(operation) = operations.map.get_mut(&id) else { return false };
        if operation.code != FERRO_PENDING {
            return false;
        }
        operation.task = None;
        match result {
            Ok(outcome) => {
                operation.code = FERRO_OK;
                operation.outcome = outcome;
            }
            Err(error) => {
                operation.code = error.code;
                let mut message = error.message.split('\0').next().unwrap_or_default().as_bytes().to_vec();
                message.push(0);
                operation.message = message;
            }
        }
        true
    });
    if ended {
        post_delivery(id);
    }
}

fn report_progress(id: i64, value: f64) {
    let value = if value.is_nan() { value } else { value.clamp(0.0, 1.0) };
    let notify = OPERATIONS.with_borrow_mut(|operations| {
        let operation = operations.map.get_mut(&id).filter(|operation| operation.code == FERRO_PENDING)?;
        operation.progress = value;
        operation.on_progress.is_some().then_some(())
    });
    if notify.is_some() {
        Dispatcher::ui_thread().post(
            move || {
                // Delivered in the order of the reports, also when the operation ended after the
                // report (its completion is posted after it); not after a release.
                let callback = OPERATIONS
                    .with_borrow(|operations| operations.map.get(&id).and_then(|operation| operation.on_progress));
                if let Some((function, token)) = callback {
                    // SAFETY: the caller gave a function of the `FerroProgressFn` signature.
                    unsafe { function(token, id, value) };
                }
            },
            DispatcherPriority::NORMAL,
        );
    }
}

/// Starts `work` as an operation of the framework, on the dispatcher of the UI thread, and returns
/// its ID. UI thread only.
#[allow(dead_code)] // The services (#2072) start their work with it.
pub(crate) fn spawn(work: impl Future<Output = Result<Outcome>> + 'static) -> Result<i64> {
    thread::check()?;
    let id = insert(None, false);
    let handle = Dispatcher::ui_thread().spawn_local(async move {
        let result = work.await;
        finish(id, result);
    });
    let abort = handle.abort_handle();
    // Dropping the join handle detaches the task, which the abort handle still reaches.
    drop(handle);
    OPERATIONS.with_borrow_mut(|operations| {
        if let Some(operation) = operations.map.get_mut(&id) {
            if operation.code == FERRO_PENDING {
                operation.task = Some(abort);
            }
        }
    });
    Ok(id)
}

/// An operation that has ended already, with `result`: for a call that knows its answer at once (a
/// service the platform does not have). The completion is still delivered from the dispatcher.
/// UI thread only.
#[allow(dead_code)] // The services (#2072) answer with it.
pub(crate) fn completed(result: Result<Outcome>) -> Result<i64> {
    thread::check()?;
    let id = insert(None, false);
    finish(id, result);
    Ok(id)
}

// ---- the calls ---------------------------------------------------------------------------------

/// The status of the operation `operation`: [`FERRO_PENDING`] while it runs, [`FERRO_OK`] once it
/// succeeded, [`FERRO_CANCELED`] once it was canceled, or the negative status it failed with. A
/// negative status is also returned for an ID that is not an operation ([`FERRO_NOT_FOUND`]) or a
/// call off the UI thread; the error of the thread ([`ferro_last_error_code`](crate::ferro_last_error_code))
/// is set only then, not for an operation that failed. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_operation_status(operation: i64) -> FerroStatus {
    guard(crate::FERRO_PANIC, || {
        let read = thread::check().and_then(|()| with(operation, |operation| Ok(operation.code)));
        read.unwrap_or_else(Error::record)
    })
}

/// Attaches the completion callback of `operation`: `function(token, operation, status)` is called
/// once on the UI thread when the operation ends, with the status it ended with (see
/// [`ferro_operation_status`]). On an operation that has ended it is called from the next round of
/// the dispatcher. An operation has one completion callback: a second call replaces the first
/// (which is then not called). The callback may release the operation. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_operation_on_complete(operation: i64, function: FerroCompletionFn, token: i64) -> FerroStatus {
    status(|| {
        thread::check()?;
        let function = function.ok_or_else(|| Error::new(FERRO_NULL_POINTER, "the function is NULL"))?;
        set_completion(operation, Completion::Token { function, token })
    })
}

/// [`ferro_operation_on_complete`] with a `void *` in place of the token: `function(user_data,
/// operation, status)` is called once, and `release` (which may be `NULL`) is called with
/// `user_data` after it, or when the callback is replaced, or when the operation is released
/// before it ends. If the call fails, `release` is called before it returns. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_operation_on_complete_data(
    operation: i64,
    function: FerroCompletionDataFn,
    user_data: *mut c_void,
    release: FerroReleaseFn,
) -> FerroStatus {
    status(|| {
        let Some(function) = function else {
            // The user data is released as on any failure.
            drop(CompletionData { function: noop, user_data, release });
            return Err(Error::new(FERRO_NULL_POINTER, "the function is NULL"));
        };
        let data = CompletionData { function, user_data, release };
        thread::check()?;
        set_completion(operation, Completion::Data(data))
    })
}

unsafe extern "C" fn noop(_: *mut c_void, _: i64, _: FerroStatus) -> i64 {
    0
}

fn set_completion(id: i64, completion: Completion) -> Result<()> {
    // The callback it replaces is dropped (its user data released) with no borrow of the table held.
    let replaced = with(id, |operation| Ok(operation.completion.replace(completion)));
    drop(replaced?);
    post_delivery(id);
    Ok(())
}

/// Attaches the progress callback of `operation`: `function(token, operation, progress)` is called
/// on the UI thread with each progress the work reports, in `0..=1`, until the operation ends. Work
/// that reports no progress never calls it. A second call replaces the first. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_operation_on_progress(operation: i64, function: FerroProgressFn, token: i64) -> FerroStatus {
    status(|| {
        thread::check()?;
        let function = function.ok_or_else(|| Error::new(FERRO_NULL_POINTER, "the function is NULL"))?;
        with(operation, |operation| {
            operation.on_progress = Some((function, token));
            Ok(())
        })
    })
}

/// The last progress `operation` reported, in `0..=1`; NaN when it reported none (work that has no
/// progress, or none yet) and on a failure (the error of the thread is set then). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_operation_progress(operation: i64) -> f64 {
    guard(f64::NAN, || {
        let read = thread::check().and_then(|()| with(operation, |operation| Ok(operation.progress)));
        read.unwrap_or_else(|error| {
            error.record();
            f64::NAN
        })
    })
}

/// Cancels `operation`: its work stops (a dialog of the platform closes where the platform can
/// close it), and it ends with [`FERRO_CANCELED`], which the completion callback is called with.
/// [`FERRO_INVALID_STATE`] when it has ended already (its result stands). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_operation_cancel(operation: i64) -> FerroStatus {
    status(|| {
        thread::check()?;
        let task = with(operation, |entry| {
            if entry.code != FERRO_PENDING {
                return Err(Error::new(FERRO_INVALID_STATE, format!("the operation {operation} has ended already")));
            }
            entry.code = FERRO_CANCELED;
            entry.message = b"the operation was canceled\0".to_vec();
            Ok(entry.task.take())
        })?;
        // Aborted with no borrow of the table held: dropping the work runs code of the framework.
        if let Some(task) = task {
            task.abort();
        }
        post_delivery(operation);
        Ok(())
    })
}

/// Releases `operation` and its result: the ID is no longer valid, and text and bytes read from
/// its result are freed. An operation that has not ended is canceled first; its completion callback
/// is then not called, and its user data is released. It may be called from the completion
/// callback of the operation itself. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_operation_release(operation: i64) -> FerroStatus {
    status(|| {
        thread::check()?;
        let removed = OPERATIONS.with_borrow_mut(|operations| operations.map.remove(&operation));
        let mut removed =
            removed.ok_or_else(|| Error::new(FERRO_NOT_FOUND, format!("{operation} is not an operation")))?;
        // With no borrow of the table held: the abort drops the work, and the drop of the completion
        // releases the user data of the caller.
        if let Some(task) = removed.task.take() {
            task.abort();
        }
        drop(removed);
        Ok(())
    })
}

/// The message of the failure `operation` ended with, NUL-terminated and owned by the operation
/// until its release; an empty string while it runs or when it succeeded. Never `NULL`: an ID that
/// is not an operation gives an empty string too, and the failure is recorded. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_operation_error(operation: i64) -> *const c_char {
    guard(EMPTY.as_ptr().cast(), || {
        let read = thread::check().and_then(|()| {
            with(operation, |operation| {
                Ok(if operation.message.is_empty() { EMPTY.as_ptr() } else { operation.message.as_ptr() })
            })
        });
        read.unwrap_or_else(|error| {
            error.record();
            EMPTY.as_ptr()
        })
        .cast()
    })
}

/// The text of an empty string, for the calls that never return `NULL`.
static EMPTY: &[u8] = b"\0";

/// Runs `read` with the outcome of an operation that succeeded.
fn outcome<R>(id: i64, read: impl FnOnce(&Outcome) -> Result<R>) -> Result<R> {
    thread::check()?;
    with(id, |operation| match operation.code {
        FERRO_OK => read(&operation.outcome),
        FERRO_PENDING => Err(Error::new(FERRO_INVALID_STATE, format!("the operation {id} has not ended"))),
        code => Err(Error::new(code, format!("the operation {id} has no result: it ended with {code}"))),
    })
}

/// The item `index` of an outcome.
fn item(outcome: &Outcome, index: i64) -> Result<&Item> {
    usize::try_from(index).ok().and_then(|index| outcome.items.get(index)).ok_or_else(|| {
        Error::new(FERRO_INVALID_ARGUMENT, format!("the result has {} items; {index} is not one", outcome.items.len()))
    })
}

fn text_of(item: &Item) -> Result<&[u8]> {
    match item {
        Item::Text(text) => Ok(text),
        Item::Bytes(_) => {
            Err(Error::new(FERRO_TYPE_MISMATCH, "the item is bytes, not text: read it with ferro_operation_bytes"))
        }
    }
}

/// The integer result of `operation` once it succeeded (a flag, a count, a state: the call that
/// started it says which; for a result of items, their number). `0` on a failure, which is recorded
/// ([`FERRO_INVALID_STATE`] while it runs, the status it failed with after a failure). UI thread
/// only.
#[no_mangle]
pub extern "C" fn ferro_operation_value(operation: i64) -> i64 {
    guard(0, || {
        outcome(operation, |outcome| Ok(outcome.value)).unwrap_or_else(|error| {
            error.record();
            0
        })
    })
}

/// The number of items of the result of `operation` once it succeeded, or a negative status. UI
/// thread only.
#[no_mangle]
pub extern "C" fn ferro_operation_count(operation: i64) -> i64 {
    status_or_value(|| outcome(operation, |outcome| Ok(outcome.items.len() as i64)))
}

/// Copies the text item `index` of the result of `operation` into `buffer`, as
/// [`ferro_get_str`](crate::ferro_get_str) does: the text and a NUL when they fit in `capacity`
/// bytes, and the length in bytes (without the NUL) in `length` in any case;
/// [`FERRO_BUFFER_TOO_SMALL`] when they do not fit. [`FERRO_TYPE_MISMATCH`] for an item of bytes.
/// UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_operation_str(
    operation: i64,
    index: i64,
    buffer: *mut c_char,
    capacity: i64,
    length: *mut i64,
) -> FerroStatus {
    status(|| {
        let capacity =
            usize::try_from(capacity).map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "the capacity is negative"))?;
        if buffer.is_null() && capacity > 0 {
            return Err(Error::new(FERRO_NULL_POINTER, "the buffer is NULL"));
        }
        outcome(operation, |outcome| {
            let text = text_of(item(outcome, index)?)?;
            // The stored text ends with its NUL.
            let size = text.len() - 1;
            if !length.is_null() {
                // SAFETY: the caller passes NULL or a pointer to an `int64_t`.
                unsafe { length.write(size as i64) };
            }
            if text.len() > capacity {
                return Err(Error::new(
                    FERRO_BUFFER_TOO_SMALL,
                    format!("the text needs {} bytes with its NUL; the buffer has {capacity}", text.len()),
                ));
            }
            // SAFETY: the buffer has `capacity` bytes, and the text and its NUL fit in them.
            unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), buffer.cast::<u8>(), text.len()) };
            Ok(())
        })
    })
}

/// The text item `index` of the result of `operation`, NUL-terminated and owned by the operation
/// until its release (no later call overwrites it). Never `NULL`: on a failure it gives an empty
/// string and records the failure. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_operation_cstr(operation: i64, index: i64) -> *const c_char {
    guard(EMPTY.as_ptr().cast(), || {
        outcome(operation, |outcome| Ok(text_of(item(outcome, index)?)?.as_ptr()))
            .unwrap_or_else(|error| {
                error.record();
                EMPTY.as_ptr()
            })
            .cast()
    })
}

/// Lends the item `index` of the result of `operation` as bytes: `*data` points at `*length` bytes
/// owned by the operation, which stay valid and unchanged until [`ferro_operation_release`]; no
/// copy is made. A text item is lent as its UTF-8 bytes without the NUL. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_operation_bytes(
    operation: i64,
    index: i64,
    data: *mut *const u8,
    length: *mut i64,
) -> FerroStatus {
    status(|| {
        if data.is_null() || length.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "data and length must not be NULL"));
        }
        outcome(operation, |outcome| {
            let bytes = match item(outcome, index)? {
                Item::Text(text) => &text[..text.len() - 1],
                Item::Bytes(bytes) => &bytes[..],
            };
            // SAFETY: the caller passes pointers to a `const uint8_t *` and an `int64_t`.
            unsafe {
                data.write(bytes.as_ptr());
                length.write(bytes.len() as i64);
            }
            Ok(())
        })
    })
}

// ---- operations of the caller ------------------------------------------------------------------

/// Makes an operation that the caller completes itself ([`ferro_operation_complete`]): for work of
/// the host handed to other code in the pattern of the asynchronous calls of the ABI. Returns its
/// positive ID, or a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_operation_new() -> i64 {
    status_or_value(|| {
        thread::check()?;
        Ok(insert(None, true))
    })
}

/// Runs `access` with an operation of the caller that has not ended.
fn pending_of_caller(id: i64, access: impl FnOnce(&mut Operation) -> Result<()>) -> Result<()> {
    thread::check()?;
    with(id, |operation| {
        if !operation.by_caller {
            return Err(Error::new(FERRO_INVALID_STATE, format!("the operation {id} is completed by the framework")));
        }
        if operation.code != FERRO_PENDING {
            return Err(Error::new(FERRO_INVALID_STATE, format!("the operation {id} has ended already")));
        }
        access(operation)
    })
}

/// Reports the progress of an operation of the caller ([`ferro_operation_new`]), in `0..=1` (a
/// value outside is clamped; NaN says the progress is not known): read by
/// [`ferro_operation_progress`], and the progress callback is called with it from the dispatcher.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_operation_set_progress(operation: i64, progress: f64) -> FerroStatus {
    status(|| {
        pending_of_caller(operation, |_| Ok(()))?;
        report_progress(operation, progress);
        Ok(())
    })
}

/// Sets the integer result of an operation of the caller that has not ended. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_operation_set_value(operation: i64, value: i64) -> FerroStatus {
    status(|| {
        pending_of_caller(operation, |operation| {
            operation.outcome.value = value;
            Ok(())
        })
    })
}

/// Adds a text item (UTF-8, `length` bytes, negative for NUL-terminated) to the result of an
/// operation of the caller that has not ended; the text is copied. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_operation_add_str(operation: i64, text: *const c_char, length: i64) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let text = unsafe { crate::strings::borrowed(text, length) }?;
        pending_of_caller(operation, |operation| {
            operation.outcome.items.push(Item::text(text));
            Ok(())
        })
    })
}

/// Adds an item of `length` bytes to the result of an operation of the caller that has not ended;
/// the bytes are copied. `NULL` with a length of `0` adds an empty item. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_operation_add_bytes(operation: i64, data: *const u8, length: i64) -> FerroStatus {
    status(|| {
        let length =
            usize::try_from(length).map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "the length is negative"))?;
        let bytes = if length == 0 {
            Vec::new()
        } else if data.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "the data is NULL"));
        } else {
            // SAFETY: the caller passes `length` readable bytes.
            unsafe { std::slice::from_raw_parts(data, length) }.to_vec()
        };
        pending_of_caller(operation, |operation| {
            operation.outcome.items.push(Item::bytes(bytes));
            Ok(())
        })
    })
}

/// Ends an operation of the caller ([`ferro_operation_new`]) with `code`: [`FERRO_OK`] with the
/// result set before, [`FERRO_CANCELED`], or a negative status with `message` (UTF-8, `length`
/// bytes, negative for NUL-terminated; `NULL` with `0` for none) for [`ferro_operation_error`].
/// The completion callback is called from the dispatcher. [`FERRO_INVALID_ARGUMENT`] for a positive
/// code. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_operation_complete(
    operation: i64,
    code: FerroStatus,
    message: *const c_char,
    length: i64,
) -> FerroStatus {
    status(|| {
        if code > 0 {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{code} is not a status an operation ends with")));
        }
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let message = unsafe { crate::strings::borrowed(message, length) }?.to_owned();
        pending_of_caller(operation, |_| Ok(()))?;
        let outcome = OPERATIONS.with_borrow_mut(|operations| {
            operations.map.get_mut(&operation).map(|entry| std::mem::take(&mut entry.outcome)).unwrap_or_default()
        });
        let result = if code == FERRO_OK {
            Ok(outcome)
        } else if message.is_empty() && code == FERRO_CANCELED {
            Err(Error::new(code, "the operation was canceled"))
        } else {
            Err(Error::new(code, message))
        };
        finish(operation, result);
        Ok(())
    })
}
