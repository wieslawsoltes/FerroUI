//! Shaped text by the rules of `members.rs`: the glyphs the characters of a text become, and a run of them in a line. UI thread only.

use crate::members_bitmaps::out_of_range;
use ferroui_base::media::text_formatting::{DrawableTextRun, ShapedBuffer, ShapedTextRun, TextRun, TextShaper, TextShaperOptions};
use ferroui_base::media::{FontFeatureCollection, GlyphRun, GlyphTypeface, IPlatformTypeface};
use ferroui_base::utilities::{Locale, ReadOnlyMemory};
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_NOT_SUPPORTED};
use ferroui_capi_base::{memory, opaque, FerroBaseGlyphInfo, FerroBaseGlyphRunMetrics, FerroBaseOpenTypeTag, FerroBaseSize, FerroSlice};
use std::ffi::c_char;
use std::io::Read;
use std::rc::Rc;

/// Shapes a text with a typeface at a size. The texts of the features have commas between them. The caller owns the glyphs. UI thread only.
///
/// # Safety
/// The texts have the lengths that are said, and `out` can be written.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_avalonia_text_shaper_shape_text(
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
    shim::run(|| {
        // SAFETY: the caller's.
        let (out, text) = unsafe { (shim::out(out)?, shim::slice(text, text_count)?) };
        let (mut locale, mut features) = (None, None);
        if has_culture {
            // SAFETY: the caller's. A culture without a name is that of no language.
            locale = unsafe { shim::text(culture, culture_length) }?.parse::<Locale>().ok();
        }
        if has_font_features {
            // SAFETY: the caller's.
            let all = FontFeatureCollection::parse(unsafe { shim::text(font_features, font_features_length) }?);
            features = Some(Rc::new(all.map_err(|error| shim::failed_display(&error))?.to_vec()));
        }
        let typeface = opaque::get_rc::<GlyphTypeface>(glyph_typeface)?;
        let options = TextShaperOptions::with_all(typeface, font_rendering_em_size, bidi_level, locale, incremental_tab_width, letter_spacing, features);
        let glyphs = opaque::get_rc::<TextShaper>(this)?.shape_text(&ReadOnlyMemory::from_slice(text), &options);
        out.set(opaque::insert_rc(glyphs));
        Ok(())
    })
}

/// The metrics of the glyph run that would be made of this, which .NET only describes until something needs the object: of the glyphs with these
/// indices or, where there are none, of `glyph_infos`. UI thread only.
///
/// # Safety
/// The lists have the lengths that are said, and `out` can be written.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_avalonia_glyph_run_measured(
    glyph_typeface: FerroHandle,
    font_rendering_em_size: f64,
    characters: *const u16,
    characters_count: i64,
    glyph_indices: *const u16,
    glyph_indices_count: i64,
    glyph_infos: *const FerroBaseGlyphInfo,
    glyph_infos_count: i64,
    bidi_level: i32,
    out: *mut FerroBaseGlyphRunMetrics,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (out, characters, indices, glyphs) =
            unsafe { (shim::out(out)?, shim::slice(characters, characters_count)?, shim::slice(glyph_indices, glyph_indices_count)?, shim::slice(glyph_infos, glyph_infos_count)?) };
        let glyphs = glyphs.iter().map(|glyph| glyph.into_rust()).collect::<Outcome<Vec<_>>>()?;
        opaque::with::<GlyphTypeface, _>(glyph_typeface, |typeface| {
            out.set(FerroBaseGlyphRunMetrics::from_rust(&GlyphRun::metrics_of(typeface, font_rendering_em_size, characters, indices, &glyphs, bidi_level)));
            Ok(())
        })
    })
}

/// The place of a glyph, which the caller may have wrong.
fn place(glyphs: &ShapedBuffer, index: i32) -> Outcome<usize> {
    usize::try_from(index).ok().filter(|at| *at < glyphs.length()).ok_or_else(|| out_of_range("The index of the glyph is out of range"))
}

/// A glyph. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_shaped_buffer_get(this: FerroHandle, index: i32, out: *mut FerroBaseGlyphInfo) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        opaque::with::<ShapedBuffer, _>(this, |glyphs| {
            out.set(FerroBaseGlyphInfo::from_rust(&glyphs.get(place(glyphs, index)?)));
            Ok(())
        })
    })
}

/// Puts a glyph in the place of another. The buffers it was split from and into have it too. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_shaped_buffer_set(this: FerroHandle, index: i32, value: FerroBaseGlyphInfo) -> FerroStatus {
    shim::run(|| {
        opaque::with::<ShapedBuffer, _>(this, |glyphs| {
            glyphs.set(place(glyphs, index)?, value.into_rust()?);
            Ok(())
        })
    })
}

/// All the glyphs. UI thread only.
///
/// # Safety
/// `buffer` has room for `capacity` of them, and `count` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_shaped_buffer_glyph_infos(this: FerroHandle, buffer: *mut FerroBaseGlyphInfo, capacity: i64, count: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let buffer = unsafe { shim::slice_out(buffer, capacity, count) }?;
        opaque::with::<ShapedBuffer, _>(this, |glyphs| buffer.set(glyphs.glyph_infos().iter().map(FerroBaseGlyphInfo::from_rust)))
    })
}

/// The numbers of the glyphs in the font. UI thread only.
///
/// # Safety
/// `buffer` has room for `capacity` of them, and `count` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_shaped_buffer_glyph_indices(this: FerroHandle, buffer: *mut u16, capacity: i64, count: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let buffer = unsafe { shim::slice_out(buffer, capacity, count) }?;
        opaque::with::<ShapedBuffer, _>(this, |glyphs| buffer.copy(&glyphs.glyph_indices()))
    })
}

/// The glyphs of the first `text_length` characters and those of the others, `0` for a part that has none. Both have the glyphs of the whole,
/// and the caller owns them. UI thread only.
///
/// # Safety
/// `first` and `second` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_shaped_buffer_split(this: FerroHandle, text_length: i32, first: *mut FerroHandle, second: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (first, second) = unsafe { (shim::out(first)?, shim::out(second)?) };
        let parts = opaque::get_rc::<ShapedBuffer>(this)?.split(text_length);
        first.set(parts.first.map_or(0, opaque::insert_rc));
        second.set(parts.second.map_or(0, opaque::insert_rc));
        Ok(())
    })
}

/// How many characters a run has. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_shaped_text_run_length(this: FerroHandle, out: *mut i32) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { of_run(this, out, ShapedTextRun::length) }
}

/// How far the line the characters stand on is below the top of a run. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_shaped_text_run_baseline(this: FerroHandle, out: *mut f64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { of_run(this, out, ShapedTextRun::baseline) }
}

/// The size of a run. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_shaped_text_run_size(this: FerroHandle, out: *mut FerroBaseSize) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { of_run(this, out, |run| FerroBaseSize::from_rust(&run.size())) }
}

/// Writes a measure of a run.
///
/// # Safety
/// `out` can be written.
unsafe fn of_run<T>(this: FerroHandle, out: *mut T, measure: impl FnOnce(&ShapedTextRun) -> T) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        opaque::with::<ShapedTextRun, _>(this, |run| {
            out.set(measure(run));
            Ok(())
        })
    })
}

// ---- the typefaces of a platform ----------------------------------------------------------------------------------------

/// The bytes of a table of a font, which are the caller's (`ferro_slice_release`): `present` is false for one it does not have. UI thread only.
///
/// # Safety
/// `table` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_platform_typeface_try_get_table(
    this: FerroHandle,
    tag: FerroBaseOpenTypeTag,
    table: *mut FerroSlice,
    present: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (table, present) = unsafe { (shim::out(table)?, shim::out(present)?) };
        let tag = tag.into_rust()?;
        let found = opaque::with_dyn::<dyn IPlatformTypeface, _>(this, |typeface| Ok(typeface.try_get_table(tag)))?;
        present.set(found.is_some());
        found.map_or(Ok(()), |bytes| memory::view(bytes.span().to_vec(), table))
    })
}

/// The bytes of the file of a font, as [`ferro_avalonia_i_platform_typeface_try_get_table`]. UI thread only.
///
/// # Safety
/// `stream` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_platform_typeface_try_get_stream(this: FerroHandle, stream: *mut FerroSlice, present: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (stream, present) = unsafe { (shim::out(stream)?, shim::out(present)?) };
        let found = opaque::with_dyn::<dyn IPlatformTypeface, _>(this, |typeface| Ok(typeface.try_get_stream()))?;
        present.set(found.is_some());
        let Some(mut found) = found else { return Ok(()) };
        let mut bytes = Vec::new();
        found.read_to_end(&mut bytes).map_err(|error| shim::failed_as(FERRO_NOT_SUPPORTED, &error))?;
        memory::view(bytes, stream)
    })
}

/// Releases the data of a font. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_i_platform_typeface_dispose(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        opaque::with_dyn::<dyn IPlatformTypeface, _>(this, |typeface| {
            typeface.dispose();
            Ok(())
        })
    })
}
