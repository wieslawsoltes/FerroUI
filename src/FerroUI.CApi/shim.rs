//! What the generated functions of the C ABI share (docs/c-abi-generator.md, section 7; #2096):
//! the boundary every exported function goes through, the check of the UI thread, the handle of
//! an object, strings in and out, and out-parameters. The generated functions live in the area
//! crates (`ferroui-capi-base`, `ferroui-capi-controls`, ...), which depend on this crate; each is
//! a small non-generic function over these helpers, so the panic boundary, the thread check and
//! the error messages are compiled with the area, not once per function (#2118).
//!
//! Nothing here is a root: no table names a generated function. The module is compiled only with
//! the feature `shim`, which the area crates turn on: a library without an area is the core alone,
//! the same code as without the generated ABI (a public inline helper makes the internals it calls
//! linkable from other crates, which changes the code of the core).
//!
//! What is inlined into a function is what differs there: the class it asks for and where its result
//! goes. Finding the object of a handle, giving one, writing a text and every failure are one function
//! each for all of them, with arguments and results in registers (docs/binary-size.md, section 4.40).

use crate::error::{status, Error, Failure};
use crate::{handles, strings, thread};
use ferroui_base::{FerroObject, ObjectType, Ref, TypeIdentity};
use std::ffi::c_char;

pub use crate::{
    FerroBuffer, FerroEventDataFn, FerroHandle, FerroReleaseFn, FerroStatus,
    FERRO_BUFFER_TOO_SMALL, FERRO_ERROR, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE,
    FERRO_NOT_FOUND, FERRO_NULL_POINTER, FERRO_OK, FERRO_TYPE_MISMATCH,
};

/// The failure of a generated function: a status and its message.
pub struct Fault(Error);

impl From<Error> for Fault {
    #[inline]
    fn from(error: Error) -> Self {
        Fault(error)
    }
}

/// The result of the body of a generated function.
pub type Outcome<T> = Result<T, Fault>;

/// Runs the body of a generated function: `Ok` is [`FERRO_OK`], a failure is recorded as the
/// last error of the thread and its status returned, and a panic never unwinds into the caller.
#[inline]
pub fn run(body: impl FnOnce() -> Outcome<()>) -> FerroStatus {
    status(|| body().map_err(|fault| fault.0))
}

/// The failures the helpers below make, one function each: a caller has a call without arguments, and nothing is allocated.
macro_rules! known_faults {
    ($($name:ident: $code:ident, $message:literal;)+) => {
        $(
            #[cold]
            #[inline(never)]
            fn $name() -> Fault {
                const FAILURE: &Failure = &Failure::known($code, $message);
                Fault(Error::known(FAILURE))
            }
        )+
    };
}

known_faults! {
    mismatch: FERRO_TYPE_MISMATCH, "the object is not of the class the function is for";
    no_value: FERRO_NULL_POINTER, "a pointer argument is NULL";
    no_out: FERRO_NULL_POINTER, "an out-parameter is NULL";
    no_buffer: FERRO_NULL_POINTER, "the buffer is NULL";
    no_items: FERRO_NULL_POINTER, "the items are NULL";
    no_function: FERRO_NULL_POINTER, "a function argument is NULL";
    negative_index: FERRO_INVALID_ARGUMENT, "a count or an index is negative";
    negative_capacity: FERRO_INVALID_ARGUMENT, "the capacity is negative";
    negative_duration: FERRO_INVALID_ARGUMENT, "a duration is negative";
    offset_out_of_range: FERRO_INVALID_ARGUMENT, "an offset is out of range";
    no_character: FERRO_INVALID_ARGUMENT, "the value is not a Unicode scalar value";
    small_text_buffer: FERRO_BUFFER_TOO_SMALL, "the buffer is too small for the text and its NUL";
    small_buffer: FERRO_BUFFER_TOO_SMALL, "the buffer is too small for the items";
}

/// A failure with a status and a fixed message (no text is formatted).
#[cold]
#[inline(never)]
pub fn fault(code: FerroStatus, message: &'static str) -> Fault {
    Fault(Error::new(code, message))
}

/// A failure of a framework call that returned an error, with the text of the error.
#[cold]
#[inline(never)]
pub fn failed_display(error: &dyn std::fmt::Display) -> Fault {
    Fault(Error::new(FERRO_ERROR, error.to_string()))
}

/// A failure of a framework call that returned an error, with the text of the error and a status that says more than that it failed.
#[cold]
#[inline(never)]
pub fn failed_as(code: FerroStatus, error: &dyn std::fmt::Display) -> Fault {
    Fault(Error::new(code, error.to_string()))
}

/// A failure of a framework call that returned an error that has no text, with its debug form.
#[cold]
#[inline(never)]
pub fn failed_debug(error: &dyn std::fmt::Debug) -> Fault {
    Fault(Error::new(FERRO_ERROR, format!("{error:?}")))
}

/// The value a text of the caller stands for (an address).
#[inline]
pub fn parsed<T: std::str::FromStr>(text: &str) -> Outcome<T> {
    text.parse().map_err(|_| fault(FERRO_INVALID_ARGUMENT, "the text is not what the function takes"))
}

/// The language tag of a culture: the one without a name has the tag of no language.
#[inline]
pub fn tag(name: &str) -> &str {
    if name.is_empty() { "und" } else { name }
}

/// A number that is the same for equal values.
#[inline]
pub fn hash<T: std::hash::Hash>(value: &T) -> i32 {
    use std::hash::Hasher;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    let hash = hasher.finish();
    (hash ^ (hash >> 32)) as i32
}

/// Fails unless the calling thread is the UI thread.
#[inline]
pub fn ui() -> Outcome<()> {
    thread::check().map_err(Fault)
}

/// The object of `handle` as a `T`: the UI thread, a valid handle, an object of the class.
#[inline]
pub fn object<T: ObjectType>(handle: FerroHandle) -> Outcome<Ref<T>> {
    // SAFETY: the two words are an `Outcome` that `object_of` took apart.
    let object = unsafe { std::mem::transmute::<Words, Outcome<Ref<FerroObject>>>(object_of(handle, T::IDENTITY)) }?;
    // SAFETY: `object_of` gives an object of the class it is asked for.
    Ok(unsafe { object.cast_unchecked() })
}

/// An object or a failure as the two pointers they are, which a function returns in registers. The result itself goes through memory.
type Words = (*const (), *const ());

#[inline(never)]
fn object_of(handle: FerroHandle, class: &'static TypeIdentity) -> Words {
    let object: Outcome<Ref<FerroObject>> = handles::get_of(handle, class).map_err(Fault).and_then(|object| object.ok_or_else(mismatch));
    // SAFETY: as large, which is checked here, and all of it is written: an object is two pointers that are not null, a failure is the second
    // one beside a null.
    unsafe { std::mem::transmute::<Outcome<Ref<FerroObject>>, Words>(object) }
}

/// The object of `handle` as a `T`, or `None` for the handle `0`.
#[inline]
pub fn optional_object<T: ObjectType>(handle: FerroHandle) -> Outcome<Option<Ref<T>>> {
    if handle == 0 {
        thread::check()?;
        Ok(None)
    } else {
        object::<T>(handle).map(Some)
    }
}

/// A handle of `object`, with one reference counted (the caller releases it).
#[inline]
pub fn handle<T: ObjectType>(object: &Ref<T>) -> Outcome<FerroHandle> {
    Ok(handles::insert_shared(object.upcast_ref::<FerroObject>())?)
}

/// A handle of `object`, or `0` for `None`.
#[inline]
pub fn optional_handle<T: ObjectType>(object: Option<&Ref<T>>) -> Outcome<FerroHandle> {
    object.map_or(Ok(0), handle)
}

/// UTF-8 text with a length (a negative length: up to the NUL), borrowed for the call.
///
/// # Safety
/// `text` is `NULL` with a length of `0`, or points at the text, as `ferro_set_str` documents.
#[inline]
pub unsafe fn text<'a>(text: *const c_char, length: i64) -> Outcome<&'a str> {
    // SAFETY: the caller's promise.
    Ok(unsafe { strings::borrowed(text, length) }?)
}

/// A value the caller passes by pointer.
///
/// # Safety
/// `value` is `NULL` or points at a `T` that stays valid for `'a`.
#[inline]
pub unsafe fn value<'a, T>(value: *const T) -> Outcome<&'a T> {
    // SAFETY: the caller's promise.
    unsafe { value.as_ref() }.ok_or_else(no_value)
}

/// An index or a count from an `int64_t`.
#[inline]
pub fn index(value: i64) -> Outcome<usize> {
    usize::try_from(value).map_err(|_| negative_index())
}

/// A signed index or offset from an `int64_t`.
#[inline]
pub fn signed_index(value: i64) -> Outcome<isize> {
    isize::try_from(value).map_err(|_| offset_out_of_range())
}

/// An `int64_t` from an index or a count (saturated).
#[inline]
pub fn count(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// A character from its code point.
#[inline]
pub fn character(value: u32) -> Outcome<char> {
    char::from_u32(value).ok_or_else(no_character)
}

/// A duration from microseconds.
#[inline]
pub fn duration(microseconds: i64) -> Outcome<std::time::Duration> {
    u64::try_from(microseconds)
        .map(std::time::Duration::from_micros)
        .map_err(|_| negative_duration())
}

/// Microseconds from a duration (saturated).
#[inline]
pub fn microseconds(duration: std::time::Duration) -> i64 {
    i64::try_from(duration.as_micros()).unwrap_or(i64::MAX)
}

/// An out-parameter the function writes: checked for `NULL` before the call it reports on.
pub struct Out<T>(*mut T);

impl<T> Out<T> {
    /// Writes the value.
    #[inline]
    pub fn set(self, value: T) {
        // SAFETY: checked for NULL when it was made; the caller passed a pointer to a `T`.
        unsafe { self.0.write(value) }
    }
}

/// An out-parameter that must not be `NULL`.
///
/// # Safety
/// `pointer` is `NULL` or points at a writable `T`.
#[inline]
pub unsafe fn out<T>(pointer: *mut T) -> Outcome<Out<T>> {
    if pointer.is_null() {
        Err(no_out())
    } else {
        Ok(Out(pointer))
    }
}

/// An out-parameter that may be `NULL` (then nothing is written).
///
/// # Safety
/// `pointer` is `NULL` or points at a writable `T`.
#[inline]
pub unsafe fn optional_out<T>(pointer: *mut T) -> Option<Out<T>> {
    (!pointer.is_null()).then_some(Out(pointer))
}

/// A caller-provided buffer for text (the two-call form of `ferro_get_str`): `buffer` has
/// `capacity` bytes (`NULL` with `0` asks for the length only), `length` (may be `NULL`) gets the
/// length in bytes without the NUL.
pub struct TextOut {
    buffer: *mut c_char,
    capacity: usize,
    length: *mut i64,
}

/// Checks a caller-provided text buffer before the call.
///
/// # Safety
/// `buffer` is `NULL` or points at `capacity` writable bytes; `length` is `NULL` or points at a
/// writable `int64_t`.
#[inline]
pub unsafe fn text_out(buffer: *mut c_char, capacity: i64, length: *mut i64) -> Outcome<TextOut> {
    let capacity = usize::try_from(capacity).map_err(|_| negative_capacity())?;
    if buffer.is_null() && capacity > 0 {
        return Err(no_buffer());
    }
    Ok(TextOut {
        buffer,
        capacity,
        length,
    })
}

impl TextOut {
    /// Writes the text with a NUL, and its length; [`FERRO_BUFFER_TOO_SMALL`] (with the length
    /// written) when the text and its NUL do not fit.
    #[inline(never)]
    pub fn set(self, text: &str) -> Outcome<()> {
        if !self.length.is_null() {
            // SAFETY: checked for NULL; the caller passes a pointer to an `int64_t`.
            unsafe { self.length.write(count(text.len())) };
        }
        if text.len() + 1 > self.capacity {
            return Err(small_text_buffer());
        }
        // SAFETY: the buffer has `capacity` bytes, and the text and its NUL fit in them.
        unsafe {
            std::ptr::copy_nonoverlapping(text.as_ptr(), self.buffer.cast::<u8>(), text.len());
            self.buffer.add(text.len()).write(0);
        }
        Ok(())
    }

    /// Writes optional text: `present` (may be `NULL`) says whether there is any; no text writes
    /// a length of `0` and an empty string where the buffer has room.
    #[inline]
    pub fn set_optional(self, text: Option<&str>, present: Option<Out<bool>>) -> Outcome<()> {
        if let Some(present) = present {
            present.set(text.is_some());
        }
        self.set(text.unwrap_or_default())
    }
}

/// A sequence the caller passes as a pointer and a count, borrowed for the call with no copy
/// (`NULL` with a count of `0` is the empty sequence).
///
/// # Safety
/// `data` is `NULL` with a count of `0`, or points at `count` items that stay unchanged for `'a`.
#[inline]
pub unsafe fn slice<'a, T>(data: *const T, count: i64) -> Outcome<&'a [T]> {
    let count = index(count)?;
    if count == 0 {
        return Ok(&[]);
    }
    if data.is_null() {
        return Err(no_items());
    }
    // SAFETY: the caller's promise.
    Ok(unsafe { std::slice::from_raw_parts(data, count) })
}

/// A sequence of the caller the function changes in place, with no copy.
///
/// # Safety
/// `data` is `NULL` with a count of `0`, or points at `count` writable items no one else reads
/// or writes during the call.
#[inline]
pub unsafe fn slice_mut<'a, T>(data: *mut T, count: i64) -> Outcome<&'a mut [T]> {
    let count = index(count)?;
    if count == 0 {
        return Ok(&mut []);
    }
    if data.is_null() {
        return Err(no_items());
    }
    // SAFETY: the caller's promise.
    Ok(unsafe { std::slice::from_raw_parts_mut(data, count) })
}

/// A caller-provided buffer for a sequence (the two-call form): `buffer` has room for `capacity`
/// items (`NULL` with `0` asks for the count only), `count` (may be `NULL`) gets the number of
/// items.
pub struct SliceOut<T> {
    buffer: *mut T,
    capacity: usize,
    count: *mut i64,
}

/// Checks a caller-provided sequence buffer before the call.
///
/// # Safety
/// `buffer` is `NULL` or points at `capacity` writable items; `count` is `NULL` or points at a
/// writable `int64_t`.
#[inline]
pub unsafe fn slice_out<T>(buffer: *mut T, capacity: i64, count: *mut i64) -> Outcome<SliceOut<T>> {
    let capacity = usize::try_from(capacity).map_err(|_| negative_capacity())?;
    if buffer.is_null() && capacity > 0 {
        return Err(no_buffer());
    }
    Ok(SliceOut {
        buffer,
        capacity,
        count,
    })
}

impl<T> SliceOut<T> {
    /// Writes the items and their number; [`FERRO_BUFFER_TOO_SMALL`] (with the number written)
    /// when they do not fit.
    #[inline]
    pub fn set(self, items: impl ExactSizeIterator<Item = T>) -> Outcome<()> {
        let length = items.len();
        if !self.count.is_null() {
            // SAFETY: checked for NULL; the caller passes a pointer to an `int64_t`.
            unsafe { self.count.write(count(length)) };
        }
        if length > self.capacity {
            return Err(small_buffer());
        }
        for (position, item) in items.enumerate() {
            // SAFETY: the buffer has `capacity` items, and `position < length <= capacity`.
            unsafe { self.buffer.add(position).write(item) };
        }
        Ok(())
    }

    /// Writes items that are already in the form of the buffer, with one copy.
    #[inline]
    pub fn copy(self, items: &[T]) -> Outcome<()>
    where
        T: Copy,
    {
        if !self.count.is_null() {
            // SAFETY: checked for NULL; the caller passes a pointer to an `int64_t`.
            unsafe { self.count.write(count(items.len())) };
        }
        if items.len() > self.capacity {
            return Err(small_buffer());
        }
        // SAFETY: the buffer has room for the items, and they do not overlap the caller's buffer.
        unsafe { std::ptr::copy_nonoverlapping(items.as_ptr(), self.buffer, items.len()) };
        Ok(())
    }
}

/// Calls `read` with the arguments of the routed event being handled as a `T` (the typed
/// accessors of event arguments): [`FERRO_INVALID_STATE`](crate::FERRO_INVALID_STATE) outside a
/// handler, [`FERRO_TYPE_MISMATCH`] for an event whose arguments are of another kind.
#[inline]
pub fn event_args<T: 'static, R>(read: impl FnOnce(&T) -> R) -> Outcome<R> {
    Ok(crate::event_data::with_args(read)?)
}

/// The failure a hand-written call of the ABI reported with `code`: its message is the one that
/// call recorded.
#[cold]
#[inline(never)]
pub fn reported(code: i64) -> Fault {
    let code = FerroStatus::try_from(code).unwrap_or(FERRO_ERROR);
    Fault(Error::new(code, crate::error::last_message()))
}

/// A function of the caller with its user data (a closure parameter of the framework): the user
/// data is released with `release` when the framework drops the closure, or at once when the
/// function is `NULL`.
pub struct Callback<F: Copy> {
    function: F,
    user_data: *mut std::ffi::c_void,
    release: crate::FerroReleaseFn,
}

/// The callback of a function pointer, its user data and its release function.
///
/// # Safety
/// `release` (when not `NULL`) may be called with `user_data` once, on the UI thread.
#[inline]
pub unsafe fn callback<F: Copy>(
    function: Option<F>,
    user_data: *mut std::ffi::c_void,
    release: crate::FerroReleaseFn,
) -> Outcome<Callback<F>> {
    match function {
        Some(function) => Ok(Callback {
            function,
            user_data,
            release,
        }),
        None => {
            if let Some(release) = release {
                // SAFETY: the caller gave the release function for this user data.
                unsafe { release(user_data) };
            }
            Err(no_function())
        }
    }
}

impl<F: Copy> Callback<F> {
    /// The function.
    #[inline]
    pub fn function(&self) -> F {
        self.function
    }

    /// The user data the function is called with.
    #[inline]
    pub fn user_data(&self) -> *mut std::ffi::c_void {
        self.user_data
    }
}

impl<F: Copy> Drop for Callback<F> {
    fn drop(&mut self) {
        if let Some(release) = self.release {
            // SAFETY: the caller gave the release function for this user data; it runs once.
            unsafe { release(self.user_data) };
        }
    }
}

/// Describes a locked framebuffer in a [`FerroBuffer`] without copying pixels (#2069, #2097).
#[inline]
pub fn framebuffer_descriptor(
    framebuffer: &dyn ferroui_base::platform::ILockedFramebuffer,
    generation: u64,
) -> FerroBuffer {
    use ferroui_base::platform::{AlphaFormat, PixelFormats};
    let size = framebuffer.size();
    let stride = framebuffer.row_bytes();
    let format = match framebuffer.format() {
        f if f == PixelFormats::BGRA8888 => 1,
        f if f == PixelFormats::RGBA8888 => 2,
        f if f == PixelFormats::RGB565 => 3,
        f if f == PixelFormats::GRAY8 => 4,
        _ => 0,
    };
    let alpha = match framebuffer.alpha_format() {
        AlphaFormat::Premul => 0,
        AlphaFormat::Unpremul => 1,
        AlphaFormat::Opaque => 2,
    };
    let length = i64::from(stride)
        .saturating_mul(i64::from(size.height))
        .max(0);
    FerroBuffer {
        layout: 1,
        format,
        alpha,
        width: size.width,
        height: size.height,
        stride,
        data: framebuffer.address(),
        length,
        generation,
    }
}

/// The completed payload of a generated asynchronous operation (`ferro_operation_*`, #2073, #2098).
pub struct OperationOutcome(crate::operation::Outcome);

impl OperationOutcome {
    /// An operation that succeeded with no value (`()`).
    #[inline]
    pub fn unit() -> Self {
        Self(crate::operation::Outcome::default())
    }

    /// An operation that succeeded with an integer result (flag, count, enum, handle).
    #[inline]
    pub fn value(value: i64) -> Self {
        Self(crate::operation::Outcome::value(value))
    }

    /// An operation that succeeded with a UTF-8 text item (`ferro_operation_str`, index `0`).
    #[inline]
    pub fn text(text: impl Into<String>) -> Self {
        Self(crate::operation::Outcome::items(vec![
            crate::operation::Item::text(text),
        ]))
    }

    /// An operation that succeeded with a byte-buffer item (`ferro_operation_bytes`, index `0`).
    #[inline]
    pub fn bytes(bytes: Vec<u8>) -> Self {
        Self(crate::operation::Outcome::items(vec![
            crate::operation::Item::bytes(bytes),
        ]))
    }

    /// An operation that succeeded with a list of UTF-8 text items (`ferro_operation_count` / `ferro_operation_str`).
    #[inline]
    pub fn texts(items: impl IntoIterator<Item = String>) -> Self {
        Self(crate::operation::Outcome::items(
            items.into_iter().map(crate::operation::Item::text).collect(),
        ))
    }
}

/// Spawns `work` on the UI thread dispatcher as a `ferro_operation_*` operation and returns its
/// positive operation ID (#2073, #2098). UI thread only.
#[inline]
pub fn spawn_operation(
    work: impl std::future::Future<Output = Outcome<OperationOutcome>> + 'static,
) -> Outcome<i64> {
    crate::operation::spawn(async move {
        work.await
            .map(|outcome| outcome.0)
            .map_err(|fault| fault.0)
    })
    .map_err(Fault)
}
