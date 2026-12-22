//! The text shaper of HarfBuzz for .NET, by the rules of [`crate::members`]: the one an application makes itself. It is there with the first
//! renderer, as HarfBuzz is. A handle has the text shaper of FerroUI over it, so its members are those of `members_shaped.rs`.

use crate::members_shaped::ferro_avalonia_text_shaper_shape_text;
use ferroui_base::media::text_formatting::TextShaper;
use ferroui_base::media::{GlyphTypeface, ITextShaperTypeface};
use ferroui_capi::{shim, FerroHandle, FerroStatus};
use ferroui_capi_base::opaque;
use ferroui_harfbuzz::{HarfBuzzTextShaper, HarfBuzzTypeface};
use std::ffi::c_char;
use std::rc::Rc;

/// Makes a text shaper. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_harf_buzz_text_shaper_new(out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        unsafe { shim::out(out) }?.set(opaque::insert_rc(Rc::new(TextShaper::new(Rc::new(HarfBuzzTextShaper::new())))));
        Ok(())
    })
}

/// Shapes a text with a typeface at a size. The texts of the features have commas between them. The caller owns the glyphs. UI thread only.
///
/// # Safety
/// The texts have the lengths that are said, and `out` can be written.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_avalonia_harf_buzz_text_shaper_shape_text(
    this: FerroHandle,
    text: *const u16,
    text_count: i64,
    glyph_typeface: FerroHandle,
    font_rendering_em_size: f64,
    bidi_level: i8,
    has_culture: bool,
    culture: *const c_char,
    culture_length: i64,
    incremental_tab_width: f64,
    letter_spacing: f64,
    has_font_features: bool,
    font_features: *const c_char,
    font_features_length: i64,
    out: *mut FerroHandle,
) -> FerroStatus {
    // SAFETY: the caller's, for all of them.
    unsafe {
        ferro_avalonia_text_shaper_shape_text(
            this,
            text,
            text_count,
            glyph_typeface,
            font_rendering_em_size,
            bidi_level,
            has_culture,
            culture,
            culture_length,
            incremental_tab_width,
            letter_spacing,
            has_font_features,
            font_features,
            font_features_length,
            out,
        )
    }
}

/// Makes what HarfBuzz knows of a typeface: its face and its font. The caller owns it. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_harf_buzz_text_shaper_create_typeface(this: FerroHandle, glyph_typeface: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        opaque::with::<TextShaper, _>(this, |_| {
            opaque::with::<GlyphTypeface, _>(glyph_typeface, |of| {
                out.set(opaque::insert_rc_dyn::<dyn ITextShaperTypeface>(Rc::new(HarfBuzzTypeface::new(of))));
                Ok(())
            })
        })
    })
}
