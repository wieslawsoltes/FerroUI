//! Status codes, the message of the last failure of a thread, and the boundary every exported
//! function goes through: a framework error becomes a status, and a panic never unwinds into the
//! caller.

use crate::{FerroStatus, FERRO_ERROR, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_NOT_SUPPORTED, FERRO_OK, FERRO_PANIC};
use ferroui_base::refusal::{self, RefusalKind};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::ffi::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::NonNull;

ferroui_base::ferro_thread_local! {
    /// The code of the last failure on this thread ([`ferro_last_error_code`]).
    static LAST_CODE: Cell<FerroStatus> = const { Cell::new(FERRO_OK) };
    /// Whether the framework said of it that an argument lies outside of what is taken ([`last_error_is_range`]).
    static LAST_IS_RANGE: Cell<bool> = const { Cell::new(false) };
    /// The message of the last failure on this thread ([`ferro_last_error`]) with its NUL, in a
    /// buffer kept from one failure to the next: clearing it allocates nothing.
    static LAST_MESSAGE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[cfg(feature = "error-locations")]
ferroui_base::ferro_thread_local! {
    /// Where the last error of this thread was made (`Error::new`), until it is recorded.
    static PENDING_LOCATION: Cell<Option<&'static std::panic::Location<'static>>> = const { Cell::new(None) };
    /// Where the last failure of this thread was detected (`ferro_last_error_location`), with its NUL.
    static LAST_LOCATION: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// What a failure says: its status code and a message for [`ferro_last_error`].
#[derive(Debug)]
pub(crate) struct Failure {
    pub(crate) code: FerroStatus,
    pub(crate) message: Cow<'static, str>,
}

impl Failure {
    /// A failure that is known where the library is built.
    pub(crate) const fn known(code: FerroStatus, message: &'static str) -> Self {
        Self { code, message: Cow::Borrowed(message) }
    }
}

/// A failure of a call, as one pointer: an exported function returns its status, and an object, a handle or a number beside an `Error` fits in
/// two registers (docs/binary-size.md, section 4.40). It points to a static, or to a box of its own; the lowest bit tells which.
pub(crate) struct Error(NonNull<Failure>);

// SAFETY: a `Failure` is `Send` and `Sync`, and a box has one owner.
unsafe impl Send for Error {}
// SAFETY: as above.
unsafe impl Sync for Error {}

/// The bit of an [`Error`] with a box of its own. A `Failure` starts at an even address.
const OWNED: usize = 1;

impl Error {
    /// A failure with its code and message. With the feature `error-locations` it also remembers
    /// where in the library it was made, for [`ferro_last_error_location`](crate::ferro_last_error_location);
    /// without it nothing is added to any call site.
    #[cold]
    #[inline(never)]
    #[cfg_attr(feature = "error-locations", track_caller)]
    pub(crate) fn new(code: FerroStatus, message: impl Into<Cow<'static, str>>) -> Self {
        #[cfg(feature = "error-locations")]
        let _ = PENDING_LOCATION.try_with(|pending| pending.set(Some(std::panic::Location::caller())));
        let failure = NonNull::from(Box::leak(Box::new(Failure { code, message: message.into() })));
        Self(failure.map_addr(|address| address | OWNED))
    }

    /// A [known](Failure::known) failure, for which nothing is allocated. With `error-locations` as [`new`](Self::new).
    #[inline]
    #[cfg_attr(feature = "error-locations", track_caller)]
    pub(crate) fn known(failure: &'static Failure) -> Self {
        #[cfg(feature = "error-locations")]
        let _ = PENDING_LOCATION.try_with(|pending| pending.set(Some(std::panic::Location::caller())));
        Self(NonNull::from(failure))
    }

    /// Records the failure as the last one of the thread and returns its code.
    #[cold]
    pub(crate) fn record(self) -> FerroStatus {
        record(self.code, &self.message);
        self.code
    }
}

impl std::ops::Deref for Error {
    type Target = Failure;

    #[inline]
    fn deref(&self) -> &Failure {
        // SAFETY: a static, or the box, which is there as long as `self`; without the bit it is the address of either.
        unsafe { &*self.0.as_ptr().map_addr(|address| address & !OWNED) }
    }
}

impl std::fmt::Debug for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(f)
    }
}

impl Drop for Error {
    #[inline]
    fn drop(&mut self) {
        /// # Safety
        /// `failure` is that of a box nobody else has.
        #[cold]
        #[inline(never)]
        unsafe fn free(failure: *mut Failure) {
            // SAFETY: the caller's.
            drop(unsafe { Box::from_raw(failure) });
        }
        if self.0.addr().get() & OWNED != 0 {
            // SAFETY: `new` made the box for this error alone.
            unsafe { free(self.0.as_ptr().map_addr(|address| address & !OWNED)) };
        }
    }
}

pub(crate) type Result<T> = std::result::Result<T, Error>;

/// Records `code` and `message` as the last failure of the thread.
#[cold]
fn record(code: FerroStatus, message: &str) {
    // A message cannot hold a NUL in C: one inside the text ends it there.
    let text = message.split('\0').next().unwrap_or_default();
    let _ = LAST_CODE.try_with(|last| last.set(code));
    let _ = LAST_IS_RANGE.try_with(|last| last.set(false));
    let _ = LAST_MESSAGE.try_with(|last| {
        let mut last = last.borrow_mut();
        last.clear();
        last.extend_from_slice(text.as_bytes());
        last.push(0);
    });
    #[cfg(feature = "error-locations")]
    {
        // A panic has no location of the library: it is recorded with none.
        let location =
            if code == FERRO_PANIC { None } else { PENDING_LOCATION.try_with(|pending| pending.take()).ok().flatten() };
        let _ = LAST_LOCATION.try_with(|last| {
            let mut last = last.borrow_mut();
            last.clear();
            if let Some(location) = location {
                // The file name without its folders: no path of the machine that built the library.
                let file = location.file().rsplit(['/', '\\']).next().unwrap_or_default();
                let _ = std::io::Write::write_fmt(&mut *last, format_args!("{file}:{}", location.line()));
            }
            last.push(0);
        });
    }
}

/// Where the last failure of the calling thread was detected, NUL-terminated (empty without the
/// feature `error-locations`).
#[cfg(feature = "diagnostics")]
pub(crate) fn last_location() -> *const c_char {
    static EMPTY: &[u8] = b"\0";
    #[cfg(feature = "error-locations")]
    {
        LAST_LOCATION
            .try_with(|last| {
                let last = last.borrow();
                if last.is_empty() {
                    EMPTY.as_ptr()
                } else {
                    last.as_ptr()
                }
            })
            .unwrap_or(EMPTY.as_ptr())
            .cast()
    }
    #[cfg(not(feature = "error-locations"))]
    {
        EMPTY.as_ptr().cast()
    }
}

/// The text of a panic payload.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        format!("the framework panicked: {text}")
    } else if let Some(text) = payload.downcast_ref::<String>() {
        format!("the framework panicked: {text}")
    } else {
        "the framework panicked".to_string()
    }
}

/// Records a caught panic as [`FERRO_PANIC`].
#[cold]
pub(crate) fn record_panic(payload: &(dyn std::any::Any + Send)) {
    record(FERRO_PANIC, &panic_message(payload));
}

/// Records any refusal recorded since `before`.
#[cold]
pub(crate) fn record_refusal_since(before: u64) {
    let _ = record_refusal(before);
}

/// Records what the framework refused since the counter was at `before`, the first of it, and returns its status; `None` where it was refused on
/// another thread.
#[cold]
fn record_refusal(before: u64) -> Option<FerroStatus> {
    let refusal = refusal::take(before)?;
    let code = match refusal.kind {
        RefusalKind::State => FERRO_INVALID_STATE,
        RefusalKind::Argument | RefusalKind::Range => FERRO_INVALID_ARGUMENT,
        RefusalKind::NotSupported => FERRO_NOT_SUPPORTED,
        RefusalKind::Failure => FERRO_ERROR,
    };
    record(code, &refusal.text);
    let _ = LAST_IS_RANGE.try_with(|last| last.set(refusal.kind == RefusalKind::Range));
    Some(code)
}

/// What a body that failed gives: what was refused in it, which came before what the function made of it, its own error, or its panic. Once for all
/// exported functions, which hold only the question whether there is one.
#[cold]
#[inline(never)]
fn failed(before: u64, result: std::thread::Result<Result<()>>) -> FerroStatus {
    if let Some(status) = record_refusal(before) {
        return status;
    }
    match result {
        Ok(Ok(())) => FERRO_OK,
        Ok(Err(error)) => error.record(),
        Err(payload) => {
            record(FERRO_PANIC, &panic_message(&*payload));
            FERRO_PANIC
        }
    }
}

/// Runs the body of an exported function: what the framework refuses is recorded with its status, a panic of a build that unwinds as
/// [`FERRO_PANIC`], and `on_failure` is returned in place of the result, so nothing unwinds across the boundary.
#[inline]
pub fn guard<R>(on_failure: R, body: impl FnOnce() -> R) -> R {
    let before = refusal::count();
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(result) if refusal::count() == before || failed(before, Ok(Ok(()))) == FERRO_OK => result,
        Ok(_) => on_failure,
        Err(payload) => {
            failed(before, Err(payload));
            on_failure
        }
    }
}

/// [`guard`] for a function that returns a status: `Ok` is [`FERRO_OK`], an error is recorded and
/// its code returned.
#[inline]
pub(crate) fn status(body: impl FnOnce() -> Result<()>) -> FerroStatus {
    let before = refusal::count();
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(())) if refusal::count() == before => FERRO_OK,
        result => failed(before, result),
    }
}

/// Runs `body`, which calls code that may panic, for an exported function of another crate: a panic is
/// recorded for [`ferro_last_error`] and its status returned.
pub fn call(body: impl FnOnce()) -> FerroStatus {
    status(|| {
        body();
        Ok(())
    })
}

/// [`guard`] for a function that returns a positive integer (an ID, a token) or a negative status.
#[inline]
pub(crate) fn status_or_value(body: impl FnOnce() -> Result<i64>) -> i64 {
    let mut value = 0;
    match status(|| body().map(|result| value = result)) {
        FERRO_OK => value,
        status => i64::from(status),
    }
}

/// The message of the last failure of the calling thread.
pub(crate) fn last_message() -> String {
    LAST_MESSAGE
        .try_with(|last| String::from_utf8_lossy(last.borrow().strip_suffix(&[0]).unwrap_or_default()).into_owned())
        .unwrap_or_default()
}

/// The message of the last call that failed on the calling thread, as UTF-8 with a NUL at the end;
/// an empty string when none has failed. Successful calls leave it as it is (as `errno`). The text
/// stays valid until the next failure on the thread. Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_last_error() -> *const c_char {
    static EMPTY: &[u8] = b"\0";
    LAST_MESSAGE
        .try_with(|last| {
            let last = last.borrow();
            if last.is_empty() {
                EMPTY.as_ptr()
            } else {
                last.as_ptr()
            }
        })
        .unwrap_or(EMPTY.as_ptr())
        .cast()
}

/// The status code of the last call that failed on the calling thread ([`FERRO_OK`] when none has
/// failed): the code of a function that returns a handle, which is `0` on a failure. Any thread.
#[no_mangle]
pub extern "C" fn ferro_last_error_code() -> FerroStatus {
    LAST_CODE.try_with(Cell::get).unwrap_or(FERRO_OK)
}

/// Whether the last failure of the calling thread is an argument that lies outside of what is taken, which a language can have an error of its own
/// for.
#[doc(hidden)]
pub fn last_error_is_range() -> bool {
    LAST_IS_RANGE.try_with(Cell::get).unwrap_or(false)
}

/// Forgets the last failure of the calling thread: [`ferro_last_error_code`] is [`FERRO_OK`] and
/// [`ferro_last_error`] empty until the next failure. A binding whose language reports errors as
/// values (Osprey's `Result`) clears it before a call whose result does not tell a failure apart
/// (a getter with a fallback) and reads the code after it. Any thread.
#[no_mangle]
pub extern "C" fn ferro_clear_error() {
    let _ = LAST_CODE.try_with(|last| last.set(FERRO_OK));
    let _ = LAST_MESSAGE.try_with(|last| last.borrow_mut().clear());
    #[cfg(feature = "error-locations")]
    let _ = LAST_LOCATION.try_with(|last| last.borrow_mut().clear());
}
