//! A thin safe wrapper over the HarfBuzz objects the shaper uses.
//!
//! Every `unsafe` block of the crate lives here. The wrappers own one
//! reference to their HarfBuzz object and release it when dropped.

use ferroui_base::media::FontVariation;
use ferroui_base::utilities::ReadOnlyMemory;
use harfbuzz_sys as sys;
use std::ffi::{c_char, c_void};
use std::os::raw::c_uint;

pub use sys::{hb_feature_t as Feature, hb_glyph_info_t as GlyphInfo, hb_glyph_position_t as GlyphPosition};

/// `HB_BUFFER_FLAG_PRODUCE_UNSAFE_TO_CONCAT` (HarfBuzz 4.0 and later; the generated bindings predate it).
const BUFFER_FLAG_PRODUCE_UNSAFE_TO_CONCAT: sys::hb_buffer_flags_t = 0x0000_0040;
/// `HB_GLYPH_FLAG_UNSAFE_TO_BREAK`: cutting the text at the start of the cluster of the glyph and
/// shaping the two sides apart may give other glyphs.
pub const GLYPH_FLAG_UNSAFE_TO_BREAK: u32 = 0x0000_0001;
/// `HB_GLYPH_FLAG_UNSAFE_TO_CONCAT`: changing the text on one side of the start of the cluster of
/// the glyph may change the shaping of the other side.
pub const GLYPH_FLAG_UNSAFE_TO_CONCAT: u32 = 0x0000_0002;

/// The flags of a shaped glyph (`hb_glyph_info_get_glyph_flags`): [`GLYPH_FLAG_UNSAFE_TO_BREAK`] and
/// [`GLYPH_FLAG_UNSAFE_TO_CONCAT`].
pub fn glyph_flags(info: &GlyphInfo) -> u32 {
    // SAFETY: reads the mask of a valid glyph info.
    unsafe { sys::hb_glyph_info_get_glyph_flags(info) as u32 }
}

/// The direction of a run of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    LeftToRight,
    RightToLeft,
}

/// Provides the data of a font table, or `None` when the font has no such
/// table.
pub type TableProvider = Box<dyn Fn(u32) -> Option<ReadOnlyMemory<u8>>>;

/// A HarfBuzz face whose tables come from a [`TableProvider`].
pub struct Face {
    raw: *mut sys::hb_face_t,
}

unsafe extern "C" fn reference_table(
    _face: *mut sys::hb_face_t,
    tag: sys::hb_tag_t,
    user_data: *mut c_void,
) -> *mut sys::hb_blob_t {
    // SAFETY: `user_data` is the `TableProvider` leaked by `Face::new`; it
    // stays alive until HarfBuzz calls `destroy_table_provider`.
    let provider = unsafe { &*(user_data as *const TableProvider) };

    let Some(table) = provider(tag) else {
        return std::ptr::null_mut();
    };

    // The blob keeps the table memory alive: the handle moves into the
    // blob's user data and is dropped by `destroy_table`.
    let table = Box::new(table);
    let (data, length) = {
        let span = table.span();
        (span.as_ptr(), span.len())
    };

    // SAFETY: `data` points to `length` bytes owned by the boxed handle,
    // which is immutable and outlives the blob.
    unsafe {
        sys::hb_blob_create(
            data as *const c_char,
            length as c_uint,
            sys::HB_MEMORY_MODE_READONLY,
            Box::into_raw(table) as *mut c_void,
            Some(destroy_table),
        )
    }
}

unsafe extern "C" fn destroy_table(user_data: *mut c_void) {
    // SAFETY: `user_data` is the box leaked in `reference_table`; HarfBuzz
    // calls the destroy function exactly once.
    drop(unsafe { Box::from_raw(user_data as *mut ReadOnlyMemory<u8>) });
}

unsafe extern "C" fn destroy_table_provider(user_data: *mut c_void) {
    // SAFETY: `user_data` is the box leaked in `Face::new`; HarfBuzz calls
    // the destroy function exactly once, when the face is released.
    drop(unsafe { Box::from_raw(user_data as *mut TableProvider) });
}

impl Face {
    /// Creates a face that reads its tables through `provider`.
    pub fn new(provider: TableProvider, units_per_em: u32) -> Self {
        let user_data = Box::into_raw(Box::new(provider)) as *mut c_void;

        // SAFETY: the callbacks match the signatures HarfBuzz expects and
        // `user_data` stays valid until `destroy_table_provider` runs.
        let raw = unsafe {
            let raw = sys::hb_face_create_for_tables(Some(reference_table), user_data, Some(destroy_table_provider));
            sys::hb_face_set_upem(raw, units_per_em);
            raw
        };

        Self { raw }
    }
}

impl Drop for Face {
    fn drop(&mut self) {
        // SAFETY: releases the reference taken at creation.
        unsafe { sys::hb_face_destroy(self.raw) };
    }
}

/// A HarfBuzz font using the OpenType font functions.
pub struct Font {
    raw: *mut sys::hb_font_t,
}

impl Font {
    /// Creates the font of a face, with the OpenType font functions set.
    pub fn new(face: &Face) -> Self {
        // SAFETY: `face.raw` is a valid face; the font takes its own
        // reference to it.
        let raw = unsafe {
            let raw = sys::hb_font_create(face.raw);
            sys::hb_ot_font_set_funcs(raw);
            raw
        };

        Self { raw }
    }

    /// Sets the point size of the font (`hb_font_set_ptem`), which selects the tracking of the
    /// `trak` table of the font; `0` applies no tracking. HarfBuzz stores the value: setting the
    /// size the font has costs a comparison, and no cache of the font depends on it.
    pub fn set_ptem(&mut self, ptem: f32) {
        // SAFETY: valid font; the font is not shared with another thread.
        unsafe { sys::hb_font_set_ptem(self.raw, ptem) };
    }

    /// The point size of the font (`hb_font_get_ptem`).
    #[cfg(test)]
    pub fn ptem(&self) -> f32 {
        // SAFETY: valid font.
        unsafe { sys::hb_font_get_ptem(self.raw) }
    }

    /// Sets the position of the font in the variation space of a variable font
    /// (`hb_font_set_variations`): the values of axes in their own units (a weight of 700 for
    /// `wght`). HarfBuzz normalizes them with the `fvar` and `avar` tables of the font; an axis
    /// the font does not have is ignored and an axis that is not named keeps its default.
    pub fn set_variations(&mut self, variations: &[FontVariation]) {
        let variations: Vec<sys::hb_variation_t> = variations
            .iter()
            .map(|variation| sys::hb_variation_t { tag: variation.tag.value(), value: variation.value as f32 })
            .collect();

        // SAFETY: valid font; `variations` is a slice of `variations.len()` initialized
        // variations, which HarfBuzz reads before returning.
        unsafe { sys::hb_font_set_variations(self.raw, variations.as_ptr(), variations.len() as c_uint) };

        // A position at the default of every axis is the default instance (a backend may report
        // every axis of a font that is not varied): the font then keeps no coordinates, and
        // HarfBuzz the paths of a font that is not varied.
        if self.var_coords_normalized().iter().all(|coord| *coord == 0) {
            // SAFETY: valid font; no variations clear the coordinates.
            unsafe { sys::hb_font_set_variations(self.raw, std::ptr::null(), 0) };
        }
    }

    /// The normalized coordinates of the font in its variation space, one for each axis in the
    /// order of the `fvar` table (`hb_font_get_var_coords_normalized`), as 2.14 fixed-point
    /// numbers; empty for the default instance.
    pub fn var_coords_normalized(&self) -> &[i32] {
        let mut length = 0;
        // SAFETY: HarfBuzz returns a pointer to `length` coordinates owned by the font, which
        // stay valid until the font is changed, which needs `&mut self`.
        unsafe {
            let coords = sys::hb_font_get_var_coords_normalized(self.raw, &mut length);
            if coords.is_null() || length == 0 {
                &[]
            } else {
                std::slice::from_raw_parts(coords, length as usize)
            }
        }
    }

    /// The horizontal and vertical scale of the font.
    pub fn scale(&self) -> (i32, i32) {
        let (mut x, mut y) = (0, 0);
        // SAFETY: valid font and out-pointers.
        unsafe { sys::hb_font_get_scale(self.raw, &mut x, &mut y) };
        (x, y)
    }

    /// Shapes the contents of `buffer` with this font.
    pub fn shape(&self, buffer: &mut Buffer, features: &[Feature]) {
        // SAFETY: valid font and buffer; `features` is a slice of
        // `features.len()` initialized features (or null when empty).
        unsafe {
            sys::hb_shape(
                self.raw,
                buffer.raw,
                if features.is_empty() { std::ptr::null() } else { features.as_ptr() },
                features.len() as c_uint,
            )
        };
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: releases the reference taken at creation.
        unsafe { sys::hb_font_destroy(self.raw) };
    }
}

/// A language as HarfBuzz interns it: one value per language for the life of the process.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Language(sys::hb_language_t);

impl Language {
    /// The interned language as a number, for hashing: one value per language.
    pub fn key(self) -> u64 {
        self.0 as usize as u64
    }

    /// The language of a BCP 47 language tag.
    pub fn from_tag(tag: &str) -> Self {
        Self::from_bytes(tag.as_bytes())
    }

    /// The language of a BCP 47 language tag given as its ASCII bytes.
    pub fn from_bytes(tag: &[u8]) -> Self {
        // SAFETY: the tag is passed with its length; HarfBuzz interns the language and does not
        // keep the pointer.
        Self(unsafe { sys::hb_language_from_string(tag.as_ptr() as *const c_char, tag.len() as i32) })
    }
}

/// A HarfBuzz buffer: the text going into the shaper and the glyphs coming
/// out of it.
pub struct Buffer {
    raw: *mut sys::hb_buffer_t,
}

impl Buffer {
    pub fn new() -> Self {
        // SAFETY: creating a buffer has no preconditions.
        Self { raw: unsafe { sys::hb_buffer_create() } }
    }

    /// Clears the contents and the properties of the buffer.
    pub fn reset(&mut self) {
        // SAFETY: valid buffer.
        unsafe { sys::hb_buffer_reset(self.raw) };
    }

    /// Adds `item_length` UTF-16 code units of `text` starting at
    /// `item_offset`; the rest of `text` is context. Clusters are code unit
    /// offsets into `text`.
    pub fn add_utf16(&mut self, text: &[u16], item_offset: usize, item_length: usize) {
        assert!(item_offset + item_length <= text.len());

        // SAFETY: the item range lies inside `text`, as asserted; HarfBuzz
        // copies what it needs before returning.
        unsafe {
            sys::hb_buffer_add_utf16(
                self.raw,
                text.as_ptr(),
                text.len() as i32,
                item_offset as c_uint,
                item_length as i32,
            )
        };
    }

    /// The number of items in the buffer.
    pub fn len(&self) -> usize {
        // SAFETY: valid buffer.
        unsafe { sys::hb_buffer_get_length(self.raw) as usize }
    }

    /// Asks the shaper to mark the glyphs at which the text may not be changed on one side
    /// without changing the shaping of the other (`HB_BUFFER_FLAG_PRODUCE_UNSAFE_TO_CONCAT`):
    /// [`glyph_flags`] then reports [`GLYPH_FLAG_UNSAFE_TO_CONCAT`]. The other flags of the buffer
    /// are kept; [`reset`](Self::reset) clears them.
    pub fn produce_unsafe_to_concat(&mut self) {
        // SAFETY: valid buffer.
        unsafe {
            let flags = sys::hb_buffer_get_flags(self.raw);
            sys::hb_buffer_set_flags(self.raw, flags | BUFFER_FLAG_PRODUCE_UNSAFE_TO_CONCAT);
        }
    }

    /// Sets unset segment properties from the contents of the buffer.
    pub fn guess_segment_properties(&mut self) {
        // SAFETY: valid buffer.
        unsafe { sys::hb_buffer_guess_segment_properties(self.raw) };
    }

    pub fn set_direction(&mut self, direction: Direction) {
        let direction = match direction {
            Direction::LeftToRight => sys::HB_DIRECTION_LTR,
            Direction::RightToLeft => sys::HB_DIRECTION_RTL,
        };
        // SAFETY: valid buffer.
        unsafe { sys::hb_buffer_set_direction(self.raw, direction) };
    }

    /// Sets the language of the text, one HarfBuzz has already interned.
    pub fn set_language(&mut self, language: Language) {
        // SAFETY: the buffer is valid, and a language lives as long as the process.
        unsafe { sys::hb_buffer_set_language(self.raw, language.0) }
    }

    /// The items of the buffer: codepoints before shaping, glyphs after.
    pub fn glyph_infos(&self) -> &[GlyphInfo] {
        let mut length = 0;
        // SAFETY: HarfBuzz returns a pointer to `length` items that stays
        // valid until the buffer is modified, which needs `&mut self`.
        unsafe {
            let infos = sys::hb_buffer_get_glyph_infos(self.raw, &mut length);
            if infos.is_null() || length == 0 {
                &[]
            } else {
                std::slice::from_raw_parts(infos, length as usize)
            }
        }
    }

    /// The items of the buffer, for modification before shaping.
    pub fn glyph_infos_mut(&mut self) -> &mut [GlyphInfo] {
        let mut length = 0;
        // SAFETY: as in `glyph_infos`; the exclusive borrow of the buffer
        // guarantees unique access to the items.
        unsafe {
            let infos = sys::hb_buffer_get_glyph_infos(self.raw, &mut length);
            if infos.is_null() || length == 0 {
                &mut []
            } else {
                std::slice::from_raw_parts_mut(infos, length as usize)
            }
        }
    }

    /// The positions of the glyphs after shaping.
    pub fn glyph_positions(&self) -> &[GlyphPosition] {
        let mut length = 0;
        // SAFETY: as in `glyph_infos`.
        unsafe {
            let positions = sys::hb_buffer_get_glyph_positions(self.raw, &mut length);
            if positions.is_null() || length == 0 {
                &[]
            } else {
                std::slice::from_raw_parts(positions, length as usize)
            }
        }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: releases the reference taken at creation.
        unsafe { sys::hb_buffer_destroy(self.raw) };
    }
}
