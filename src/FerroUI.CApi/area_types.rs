//! The C types of the areas of #2069-#2078 (images, drawing, input, accessibility,
//! animations), in every library whatever its features: the function table
//! (`api_table.rs`) names them in the signatures of its fields. Types cost no code; the
//! calls that use them are behind the features of their areas.

use crate::{FerroHandle, FerroStatus};
use std::ffi::c_void;

/// The memory of a locked object (`ferro_buffer_lock`): valid until `ferro_buffer_release`.
/// Rows are `stride` bytes apart; the first `width` pixels of a row are the image, what follows
/// up to the stride is padding.
#[repr(C)]
pub struct FerroBuffer {
    /// `FERRO_BUFFER_LAYOUT`.
    pub layout: u32,
    /// The pixel format (`FERRO_PIXEL_*`).
    pub format: i32,
    /// The alpha format (`FERRO_ALPHA_*`).
    pub alpha: i32,
    /// The width in pixels.
    pub width: i32,
    /// The height in pixels.
    pub height: i32,
    /// The bytes from the start of one row to the start of the next.
    pub stride: i32,
    /// The first byte of the first row.
    pub data: *mut u8,
    /// The length of the memory in bytes: `stride * height`.
    pub length: i64,
    /// The generation of the content: raised by every release of a lock that wrote, starting at
    /// `1`. A reader that kept the generation of what it read knows whether anything changed.
    pub generation: u64,
}

/// A gradient stop: where it is from `0` to `1`, and its colour `0xAARRGGBB`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroGradientStop {
    pub offset: f64,
    pub argb: i64,
}

/// The size and the lines of a text layout (`ferro_text_layout_metrics`).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FerroTextMetrics {
    /// The width of the widest line, without its trailing white space.
    pub width: f64,
    /// The height of all the lines.
    pub height: f64,
    /// The width of the widest line with its trailing white space.
    pub width_with_whitespace: f64,
    /// The distance from the top to the baseline of the first line.
    pub baseline: f64,
    /// The distance from the top of the first line to the bottom of the last one's ink.
    pub extent: f64,
    /// The number of lines.
    pub line_count: i32,
    /// `1` when lines were left out because of the maximum height.
    pub truncated: i32,
}

/// One line of a text layout (`ferro_text_layout_line`): where its text starts and how long it
/// is (byte offsets into the UTF-8 text), and its box.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FerroTextLine {
    pub start: i64,
    pub length: i64,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// The distance from the top of the line to its baseline.
    pub baseline: f64,
}

/// The automation callback of a class: `query` is a `FERRO_AUTOMATION_*` question or action,
/// `argument` the number of an action that takes one (`FERRO_AUTOMATION_SET_RANGE_VALUE`). A query
/// answers with `ferro_automation_result*` before it returns; an action returns `0` when it was
/// done, or a negative status (the screen reader is told it failed).
pub type FerroAutomationFn =
    Option<unsafe extern "C" fn(data: *mut c_void, object: FerroHandle, query: i32, argument: f64) -> FerroStatus>;

/// The completion callback of a run (`ferro_animation_start`): called on the UI thread with the
/// token and the run when the animation ended by itself (not when it was stopped).
pub type FerroAnimationFn = Option<unsafe extern "C" fn(token: i64, run: i64) -> i64>;
