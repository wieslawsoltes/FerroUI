//! The shapes of tagged values (#2110, docs/c-abi.md, section 27): [`FerroValue`] and the
//! records of a batch. Types and constants only, in every library (they cost no code); the calls
//! that use them are `tagged.rs`, behind the feature `values`.

use crate::{FerroHandle, FerroStatus};
use std::ffi::c_char;

/// [`FerroValue`]: no value. Written, it writes null (an object property, a text property that can
/// be null). On input to `ferro_get_values` it asks for the value in the kind of the property.
pub const FERRO_VALUE_NULL: i32 = 0;
/// [`FerroValue`]: a boolean in `data.integer` (`0` false, any other value true; the library writes
/// `0` or `1`).
pub const FERRO_VALUE_BOOL: i32 = 1;
/// [`FerroValue`]: an integer in `data.integer`.
pub const FERRO_VALUE_I64: i32 = 2;
/// [`FerroValue`]: a number in `data.number`.
pub const FERRO_VALUE_F64: i32 = 3;
/// [`FerroValue`]: UTF-8 text in `data.text` (a pointer and a length in bytes; a negative length
/// means NUL-terminated). Text the library writes is NUL-terminated as well.
pub const FERRO_VALUE_TEXT: i32 = 4;
/// [`FerroValue`]: an object in `data.handle` (`0` is null).
pub const FERRO_VALUE_HANDLE: i32 = 5;
/// [`FerroValue`]: a colour in `data.integer` as `0xAARRGGBB`.
pub const FERRO_VALUE_COLOR: i32 = 6;
/// [`FerroValue`]: a thickness in `data.thickness` (also the four radii of a corner radius,
/// clockwise from the top left).
pub const FERRO_VALUE_THICKNESS: i32 = 7;
/// [`FerroValue`]: a point in `data.point`.
pub const FERRO_VALUE_POINT: i32 = 8;
/// [`FerroValue`]: a size in `data.size`.
pub const FERRO_VALUE_SIZE: i32 = 9;
/// [`FerroValue`]: a rectangle in `data.rect`.
pub const FERRO_VALUE_RECT: i32 = 10;
/// [`FerroValue`]: the member of an enumeration with the value `data.integer` (the bits of a set
/// of flags).
pub const FERRO_VALUE_ENUM: i32 = 11;
/// [`FerroValue`]: a view of memory in `data.buffer`, the shape of the shared buffers of the ABI
/// (the address, the length in bytes and the lock that maps it). Calls that pass memory use it; no
/// property takes or gives one in this version (`FERRO_TYPE_MISMATCH`).
pub const FERRO_VALUE_BUFFER: i32 = 12;
/// [`FerroValue`]: written, clears the local value of the property (as [`ferro_clear`]), which
/// then has its styled, inherited or default value again.
///
/// [`ferro_clear`]: crate::ferro_clear
pub const FERRO_VALUE_UNSET: i32 = 13;

/// UTF-8 text with its length in bytes, borrowed (a negative length means NUL-terminated).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FerroStr {
    /// The first byte; `NULL` with a length of `0` is the empty text.
    pub data: *const c_char,
    /// The length in bytes, without a NUL.
    pub length: i64,
}

/// A point.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FerroPoint {
    /// The horizontal coordinate.
    pub x: f64,
    /// The vertical coordinate.
    pub y: f64,
}

/// A size.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FerroSize {
    /// The width.
    pub width: f64,
    /// The height.
    pub height: f64,
}

/// A rectangle: its top-left corner and its size.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FerroRect {
    /// The left edge.
    pub x: f64,
    /// The top edge.
    pub y: f64,
    /// The width.
    pub width: f64,
    /// The height.
    pub height: f64,
}

/// The four sides of a thickness (a margin, a padding, a border), or the four radii of a corner
/// radius clockwise from the top left.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FerroThickness {
    /// The left side (the top-left radius).
    pub left: f64,
    /// The top side (the top-right radius).
    pub top: f64,
    /// The right side (the bottom-right radius).
    pub right: f64,
    /// The bottom side (the bottom-left radius).
    pub bottom: f64,
}

/// A view of memory: the shape every shared buffer of the ABI has (the lock, the address and the
/// length of the `FerroBuffer` of a lock).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FerroBufferView {
    /// The first byte.
    pub data: *mut u8,
    /// The length in bytes.
    pub length: i64,
    /// The lock that maps the memory, released by the call that took it; `0` for memory borrowed
    /// for the duration of a call.
    pub lock: i64,
}

/// The value of a [`FerroValue`]: the member its `kind` names.
#[repr(C)]
#[derive(Clone, Copy)]
pub union FerroValueData {
    /// [`FERRO_VALUE_BOOL`], [`FERRO_VALUE_I64`], [`FERRO_VALUE_ENUM`], [`FERRO_VALUE_COLOR`].
    pub integer: i64,
    /// [`FERRO_VALUE_F64`].
    pub number: f64,
    /// [`FERRO_VALUE_HANDLE`].
    pub handle: FerroHandle,
    /// [`FERRO_VALUE_TEXT`].
    pub text: FerroStr,
    /// [`FERRO_VALUE_POINT`].
    pub point: FerroPoint,
    /// [`FERRO_VALUE_SIZE`].
    pub size: FerroSize,
    /// [`FERRO_VALUE_RECT`].
    pub rect: FerroRect,
    /// [`FERRO_VALUE_THICKNESS`].
    pub thickness: FerroThickness,
    /// [`FERRO_VALUE_BUFFER`].
    pub buffer: FerroBufferView,
}

/// A tagged value: `kind` (`FERRO_VALUE_*`) says which member of `data` holds it. 40 bytes, the
/// value at offset 8; a language without unions writes the fields at their offsets (the API model
/// lists them, `values` in `bindings/model/ferroui-api.json`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroValue {
    /// The kind of the value (`FERRO_VALUE_*`).
    pub kind: i32,
    /// Reserved: `0`.
    pub reserved: i32,
    /// The value.
    pub data: FerroValueData,
}

#[cfg(feature = "values")]
impl FerroValue {
    /// No value.
    pub(crate) const NULL: FerroValue =
        FerroValue { kind: FERRO_VALUE_NULL, reserved: 0, data: FerroValueData { integer: 0 } };
}

/// One property of one object and its value: what `ferro_set_values` writes and
/// `ferro_get_values` reads. 64 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroValueRecord {
    /// The object.
    pub object: FerroHandle,
    /// The property ID ([`ferro_property_id`](crate::ferro_property_id)).
    pub property: i64,
    /// The value: given to `ferro_set_values`; to `ferro_get_values` its kind is the kind asked
    /// for ([`FERRO_VALUE_NULL`]: the kind of the property), and the value read is written here.
    pub value: FerroValue,
    /// Written by the call: `FERRO_OK` or the status of the failure of this record.
    pub status: FerroStatus,
    /// Reserved: `0`.
    pub reserved: i32,
}

/// The handler of `ferro_subscribe_values`: called on the UI thread with its token, the sender
/// (borrowed for the call) and `count` tagged values that the event carries (`args`, borrowed for
/// the call, text and handles included). A result other than `0` marks a routed event as handled.
pub type FerroEventValuesFn =
    Option<unsafe extern "C" fn(token: i64, sender: FerroHandle, args: *const FerroValue, count: i64) -> i64>;
