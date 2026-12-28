//! What a font says of itself, by the rules of `members.rs`: lists and dictionaries are one text with a zero between their parts. A record in a list
//! is one part for each parameter of its constructor in .NET.

use ferroui_base::utilities::SharedSort;
use ferroui_base::media::{FontVariation, FontVariationSettings, GlyphTypeface};
use ferroui_base::utilities::Locale;
use ferroui_capi::shim;
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_capi_base::opaque;
use std::collections::HashMap;
use std::ffi::c_char;
use std::rc::Rc;

/// Writes texts of a typeface into the buffer of the caller.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
unsafe fn tell(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64, texts: impl FnOnce(&GlyphTypeface) -> Vec<String>) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let buffer = unsafe { shim::text_out(buffer, capacity, length) }?;
        let typeface = opaque::get_rc::<GlyphTypeface>(this)?;
        buffer.set(&texts(&typeface).join("\0"))
    })
}

/// Names by the cultures they are for, in the order of these.
fn by_culture(names: &HashMap<Locale, String>) -> Vec<String> {
    let mut names: Vec<_> = names.iter().map(|(culture, name)| [culture.to_string(), name.clone()]).collect();
    names.sort_shared_by(Ord::cmp);
    names.into_iter().flatten().collect()
}

/// The languages a font is designed for. UI thread only.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_glyph_typeface_design_languages(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { tell(this, buffer, capacity, length, |typeface| typeface.design_languages().to_vec()) }
}

/// The languages a font supports. UI thread only.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_glyph_typeface_supported_languages(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { tell(this, buffer, capacity, length, |typeface| typeface.supported_languages().to_vec()) }
}

/// The names of the family of a font: the culture and the name of each. UI thread only.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_glyph_typeface_family_names(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { tell(this, buffer, capacity, length, |typeface| by_culture(typeface.family_names())) }
}

/// The names of a font in its family: the culture and the name of each. UI thread only.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_glyph_typeface_face_names(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { tell(this, buffer, capacity, length, |typeface| by_culture(typeface.face_names())) }
}

/// The axes of a font: the tag, the name, the least, the usual and the greatest value of each, and 1 for a hidden one. UI thread only.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_glyph_typeface_variation_axes(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    let axes = |typeface: &GlyphTypeface| {
        let axes = typeface.variation_axes();
        axes.iter()
            .flat_map(|axis| {
                let name = axis.name.clone().unwrap_or_default();
                let [least, usual, greatest] = [axis.min_value, axis.default_value, axis.max_value].map(|value| value.to_string());
                [axis.tag.to_string(), name, least, usual, greatest, u8::from(axis.is_hidden).to_string()]
            })
            .collect()
    };
    // SAFETY: the caller's.
    unsafe { tell(this, buffer, capacity, length, axes) }
}

/// The instances a font has names for: the name of each, its number, `tag=value` for each axis with commas between, and the number of its other name, which FerroUI does not read. UI thread only.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_glyph_typeface_named_instances(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    let instances = |typeface: &GlyphTypeface| {
        let instances = typeface.named_instances();
        instances
            .iter()
            .enumerate()
            .flat_map(|(at, instance)| {
                let values: Vec<_> = instance.coordinates.variations().iter().map(|at| format!("{}={}", at.tag, at.value)).collect();
                [instance.name.clone().unwrap_or_default(), at.to_string(), values.join(","), String::new()]
            })
            .collect()
    };
    // SAFETY: the caller's.
    unsafe { tell(this, buffer, capacity, length, instances) }
}

/// The code pages a font has the characters of, a bit for each. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_glyph_typeface_code_page_coverage(this: FerroHandle, out: *mut u64) -> FerroStatus {
    let _leaf = crate::managed::leaf();
    shim::run(|| {
        // SAFETY: the caller's.
        unsafe { shim::out(out) }?.set(opaque::get_rc::<GlyphTypeface>(this)?.code_page_coverage().bits());
        Ok(())
    })
}

/// The typeface with other values of its axes: those of a named instance and over them those of `settings`. `0` where it stays the
/// one it is. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_glyph_typeface_with_variations(
    this: FerroHandle,
    has_settings: bool,
    settings: FerroHandle,
    has_instance_index: bool,
    instance_index: i32,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let typeface = opaque::get_rc::<GlyphTypeface>(this)?;
        let mut values: Vec<FontVariation> = Vec::new();
        if let Some(known) = usize::try_from(instance_index).ok().filter(|_| has_instance_index).and_then(|at| typeface.named_instances().into_iter().nth(at)) {
            values.extend_from_slice(known.coordinates.variations());
        }
        let given = has_settings.then(|| opaque::clone_value::<FontVariationSettings>(settings)).transpose()?;
        for given in given.map(|settings| settings.variations().to_vec()).unwrap_or_default() {
            values.retain(|known| known.tag != given.tag);
            values.push(given);
        }
        let varied: Option<Rc<GlyphTypeface>> = typeface.with_variation(&FontVariationSettings::new(values));
        out.set(opaque::optional_insert_rc::<GlyphTypeface>(varied));
        Ok(())
    })
}
