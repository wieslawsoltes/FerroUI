//! The C types of the areas of #2069-#2078 (images, drawing, input, accessibility,
//! animations), in every library whatever its features: the function table
//! (`api_table.rs`) names them in the signatures of its fields. Types cost no code; the
//! calls that use them are behind the features of their areas.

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
