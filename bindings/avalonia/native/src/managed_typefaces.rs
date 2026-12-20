//! What .NET reads of a text and of a typeface at once: where a text breaks, and what a font says of itself.

use crate::managed_media::{guarded, slice};
use ferroui_base::media::text_formatting::unicode::{GraphemeEnumerator, LineBreakEnumerator, SentenceBreakEnumerator, WordBreakEnumerator};
use ferroui_base::media::{FontVariation, FontVariationSettings, GlyphTypeface};
use ferroui_base::media::fonts::tables::cmap::CharacterToGlyphMap;
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_OK};
use ferroui_capi_base::{opaque, FerroBaseGlyphMetrics};
use std::ffi::c_void;
use std::rc::Rc;

type Write = unsafe extern "C" fn(*mut c_void, *const u8, i64);

/// # Safety
/// `write` takes the bytes it is given with `state`.
unsafe fn give<T>(items: &[T], write: Write, state: *mut c_void) -> FerroStatus {
    // SAFETY: the caller's; the items live through the call.
    unsafe { write(state, items.as_ptr().cast(), std::mem::size_of_val(items) as i64) };
    FERRO_OK
}

/// Writes the parts of a text as numbers. `kind` is 0 for graphemes (the first code point, the place and the length of each), 1 for words
/// (the place and the length in units, then in code points), 2 for sentences (the place and the length) and 3 for the places a line may
/// break (where it is measured to, where the next one begins, and 1 where it must break). Any thread.
///
/// # Safety
/// `text` has `length` units, and `write` takes the bytes it is given with `state`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_breaks(
    text: *const u16, length: i64, kind: i32, write: unsafe extern "C" fn(*mut c_void, *const u8, i64), state: *mut c_void,
) -> FerroStatus {
    // SAFETY: the caller's.
    let text = unsafe { slice(text, length) };
    let mut parts: Vec<i32> = Vec::new();
    let mut add = |values: &[usize]| parts.extend(values.iter().map(|value| *value as i32));
    match kind {
        0 => {
            let mut graphemes = GraphemeEnumerator::new(text);
            while let Some(part) = graphemes.move_next() {
                add(&[part.first_codepoint().value() as usize, part.offset(), part.length()]);
            }
        }
        1 => {
            let mut words = WordBreakEnumerator::new(text);
            while let Some(part) = words.move_next() {
                add(&[part.offset(), part.length(), part.codepoint_offset(), part.codepoint_length()]);
            }
        }
        2 => {
            let mut sentences = SentenceBreakEnumerator::new(text);
            while let Some(part) = sentences.move_next() {
                add(&[part.offset(), part.text().len()]);
            }
        }
        _ => {
            let mut breaks = LineBreakEnumerator::new(text);
            while let Some(part) = breaks.move_next() {
                add(&[part.position_measure(), part.position_wrap(), usize::from(part.required())]);
            }
        }
    }
    // SAFETY: the caller's.
    unsafe { give(&parts, write, state) }
}

/// Writes the first and the last code point of each range a font has glyphs for, by the handle of its map.
///
/// # Safety
/// `write` takes the bytes it is given with `state`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_glyph_ranges(map: FerroHandle, write: unsafe extern "C" fn(*mut c_void, *const u8, i64), state: *mut c_void) -> FerroStatus {
    let ranges = opaque::with::<CharacterToGlyphMap, _>(map, |map| {
        let mut all = Vec::new();
        let mut ranges = map.get_mapped_ranges();
        while ranges.move_next() {
            all.extend([ranges.current().start, ranges.current().end]);
        }
        Ok(all)
    });
    // SAFETY: the caller's.
    ranges.map_or(FERRO_BAD_HANDLE, |ranges| unsafe { give(&ranges, write, state) })
}

/// Writes what a font says of itself, a line for each item: with 0 for `what` the languages it is designed for, with 1 those it supports;
/// with 2 its axes (the tag, the name, the least, the usual and the greatest value, and 1 for a hidden one, with tabs between); with 3 its
/// named instances (the name, a tab, and `tag=value` for each axis with commas between).
///
/// # Safety
/// `write` takes the bytes it is given with `state`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_typeface_text(
    typeface: FerroHandle, what: i32, write: unsafe extern "C" fn(*mut c_void, *const u8, i64), state: *mut c_void,
) -> FerroStatus {
    let Ok(typeface) = opaque::get_rc::<GlyphTypeface>(typeface) else {
        return FERRO_BAD_HANDLE;
    };
    let lines: Vec<String> = match what {
        0 => typeface.design_languages().to_vec(),
        1 => typeface.supported_languages().to_vec(),
        2 => typeface
            .variation_axes()
            .iter()
            .map(|axis| {
                let name = axis.name.as_deref().unwrap_or_default();
                format!("{}\t{name}\t{}\t{}\t{}\t{}", axis.tag, axis.min_value, axis.default_value, axis.max_value, u8::from(axis.is_hidden))
            })
            .collect(),
        _ => typeface
            .named_instances()
            .iter()
            .map(|instance| {
                let values: Vec<_> = instance.coordinates.variations().iter().map(|at| format!("{}={}", at.tag, at.value)).collect();
                format!("{}\t{}", instance.name.as_deref().unwrap_or_default(), values.join(","))
            })
            .collect(),
    };
    // SAFETY: the caller's.
    unsafe { give(lines.join("\n").as_bytes(), write, state) }
}

/// The typeface with other values of its axes: those of the named instance `instance` (-1 for none) and over them those of `settings` (0 for
/// none). `0` where it stays the one it is.
#[no_mangle]
pub extern "C" fn ferro_avalonia_typeface_varied(typeface: FerroHandle, settings: FerroHandle, instance: i32) -> FerroHandle {
    let Ok(typeface) = opaque::get_rc::<GlyphTypeface>(typeface) else {
        return 0;
    };
    guarded(0, || {
        let mut values: Vec<FontVariation> = Vec::new();
        if let Some(known) = usize::try_from(instance).ok().and_then(|at| typeface.named_instances().into_iter().nth(at)) {
            values.extend_from_slice(known.coordinates.variations());
        }
        for given in opaque::clone_value::<FontVariationSettings>(settings).map(|settings| settings.variations().to_vec()).unwrap_or_default() {
            values.retain(|known| known.tag != given.tag);
            values.push(given);
        }
        let varied: Option<Rc<GlyphTypeface>> = typeface.with_variation(&FontVariationSettings::new(values));
        opaque::optional_insert_rc::<GlyphTypeface>(varied)
    })
}

/// Writes the measures of glyphs to `metrics`: whether the font has them all.
///
/// # Safety
/// `glyphs` has `count` numbers, and `metrics` room for as many measures.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_glyph_metrics(typeface: FerroHandle, glyphs: *const u16, count: i64, metrics: *mut c_void) -> bool {
    let Ok(typeface) = opaque::get_rc::<GlyphTypeface>(typeface) else {
        return false;
    };
    // SAFETY: the caller's.
    let glyphs = unsafe { slice(glyphs, count) };
    let mut has_all = true;
    for (at, glyph) in glyphs.iter().enumerate() {
        match typeface.try_get_glyph_metrics(*glyph) {
            // SAFETY: the caller's.
            Some(known) => unsafe { metrics.cast::<FerroBaseGlyphMetrics>().add(at).write(FerroBaseGlyphMetrics::from_rust(&known)) },
            None => has_all = false,
        }
    }
    has_all
}
