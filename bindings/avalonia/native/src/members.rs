//! Members of FerroUI the C ABI has no function for yet, by the rules of the C ABI: a status comes back, and what is asked for goes to `out`, with
//! `present` where it may not be there. The generator of the public API reads the signatures here and binds them as those of the C ABI. A function
//! has the name of the type and of the member in its own; the object comes first, as `object` for one of the object model and as `this` for another.

use crate::custom_draw::begin_drawing;
use crate::managed_media::slice;
use ferroui_base::input::platform::KeyGestureFormatInfo;
use ferroui_base::input::raw::RawPointerPoint;
use ferroui_base::input::{Key, PointerPointProperties};
use ferroui_base::media::fonts::{FontCollectionBase, IFontCollectionBase};
use ferroui_base::media::text_formatting::TextLayout;
use ferroui_base::media::{Drawing, DrawingGroup, FontFamily, Geometry, GlyphTypeface, IPen, Transform};
use ferroui_base::Visual;
use ferroui_capi::images::{invalidate_bitmap, target_of_handle};
use ferroui_capi::{shim, FerroHandle, FerroStatus, FERRO_BAD_HANDLE};
use ferroui_capi_base::{opaque, FerroBaseGlyphMetrics, FerroBaseMatrix, FerroBasePoint, FerroBasePointerPointProperties, FerroBaseRect};
use std::ffi::c_char;

// ---- geometries and drawings --------------------------------------------------------------------

/// Whether a point is on the stroke of a geometry; without a pen, whether it is in its fill. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_geometry_stroke_contains(object: FerroHandle, pen: FerroHandle, point: FerroBasePoint, out: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let (geometry, point) = (shim::object::<Geometry>(object)?, point.into_rust()?);
        let pen = opaque::optional_get_rc_dyn::<dyn IPen>(pen)?;
        out.set(pen.map_or_else(|| geometry.fill_contains(point), |pen| geometry.stroke_contains(&*pen, point)));
        Ok(())
    })
}

/// The point of the outline of a geometry at a distance, and its tangent. UI thread only.
///
/// # Safety
/// `point`, `tangent` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_geometry_try_get_point_and_tangent_at_distance(
    object: FerroHandle,
    distance: f64,
    point: *mut FerroBasePoint,
    tangent: *mut FerroBasePoint,
    present: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for each of them.
        let (point, tangent, present) = unsafe { (shim::out(point)?, shim::out(tangent)?, shim::out(present)?) };
        let found = shim::object::<Geometry>(object)?.try_get_point_and_tangent_at_distance(distance);
        present.set(found.is_some());
        let (at, along) = found.unwrap_or_default();
        point.set(FerroBasePoint::from_rust(&at));
        tangent.set(FerroBasePoint::from_rust(&along));
        Ok(())
    })
}

/// A copy of a geometry. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_geometry_clone(object: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(shim::handle(&shim::object::<Geometry>(object)?.clone_geometry())?);
        Ok(())
    })
}

/// The bounds of what a drawing draws. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drawing_get_bounds(object: FerroHandle, out: *mut FerroBaseRect) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(FerroBaseRect::from_rust(&shim::object::<Drawing>(object)?.get_bounds()));
        Ok(())
    })
}

/// Begins to draw the children of a drawing group: the token of the drawing, until `ferro_avalonia_drawing_end`. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drawing_group_open(object: FerroHandle, out: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(begin_drawing(shim::object::<DrawingGroup>(object)?.open(), || ()));
        Ok(())
    })
}

/// The matrix of all transforms of a group. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_transform_group_value(object: FerroHandle, out: *mut FerroBaseMatrix) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(FerroBaseMatrix::from_rust(&shim::object::<Transform>(object)?.value()));
        Ok(())
    })
}

// ---- bitmaps to draw into -----------------------------------------------------------------------

/// Draws a visual into a bitmap. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_render_target_bitmap_render(this: FerroHandle, visual: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let target = target_of_handle(this).ok_or_else(|| shim::fault(FERRO_BAD_HANDLE, "the handle is not that of a bitmap to draw into"))?;
        target.render(&shim::object::<Visual>(visual)?);
        invalidate_bitmap(this);
        Ok(())
    })
}

/// Begins to draw into a bitmap, which `clear` empties first: the token of the drawing, until `ferro_avalonia_drawing_end`. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_render_target_bitmap_create_drawing_context(this: FerroHandle, clear: bool, out: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let target = target_of_handle(this).ok_or_else(|| shim::fault(FERRO_BAD_HANDLE, "the handle is not that of a bitmap to draw into"))?;
        out.set(begin_drawing(target.create_drawing_context_with_clear(clear), move || invalidate_bitmap(this)));
        Ok(())
    })
}

// ---- texts and fonts ----------------------------------------------------------------------------

/// The distance from the top of the first line of a layout to the bottom of the last one. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_layout_height(this: FerroHandle, out: *mut f64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        opaque::with::<TextLayout, _>(this, |layout| {
            out.set(layout.height());
            Ok(())
        })
    })
}

/// The width of the widest line of a layout without the white space at its end. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_layout_width(this: FerroHandle, out: *mut f64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        opaque::with::<TextLayout, _>(this, |layout| {
            out.set(layout.width());
            Ok(())
        })
    })
}

/// Writes the measures of glyphs to `metrics`: whether there is room for them and the font has them all.
///
/// # Safety
/// `glyph_indices` has `glyph_indices_count` numbers, `metrics` room for `metrics_count` measures, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_glyph_typeface_try_get_glyph_metrics(
    this: FerroHandle,
    glyph_indices: *const u16,
    glyph_indices_count: i64,
    metrics: *mut FerroBaseGlyphMetrics,
    metrics_count: i64,
    out: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for each of them.
        let (glyphs, metrics, out) = unsafe { (shim::slice(glyph_indices, glyph_indices_count)?, shim::slice_mut(metrics, metrics_count)?, shim::out(out)?) };
        let typeface = opaque::get_rc::<GlyphTypeface>(this)?;
        let mut has_all = metrics.len() >= glyphs.len();
        if has_all {
            for (glyph, place) in glyphs.iter().zip(metrics) {
                match typeface.try_get_glyph_metrics(*glyph) {
                    Some(known) => *place = FerroBaseGlyphMetrics::from_rust(&known),
                    None => has_all = false,
                }
            }
        }
        out.set(has_all);
        Ok(())
    })
}

/// Names a family among those of a collection. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_font_collection_base_add_font_family(this: FerroHandle, font_family: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let family = opaque::clone_value::<FontFamily>(font_family)?;
        opaque::with_dyn::<dyn IFontCollectionBase, _>(this, |collection| {
            collection.base().add_font_family(family);
            Ok(())
        })
    })
}

/// Adds the font of a file to a collection: its typeface, no handle where the file has none. UI thread only.
///
/// # Safety
/// `stream` has `stream_count` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_font_collection_base_try_add_glyph_typeface(
    this: FerroHandle,
    stream: *const u8,
    stream_count: i64,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both of them.
        let (mut file, out) = unsafe { (slice(stream, stream_count), shim::out(out)?) };
        opaque::with_dyn::<dyn IFontCollectionBase, _>(this, |collection| {
            out.set(opaque::optional_insert_rc::<GlyphTypeface>(FontCollectionBase::try_add_glyph_typeface_from_stream(collection, &mut file)));
            Ok(())
        })
    })
}

// ---- input --------------------------------------------------------------------------------------

/// The properties of a point between two events: the buttons of the event `based_on`, and the pen of the point.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_pointer_point_properties_based_on(
    based_on: FerroBasePointerPointProperties,
    twist: f32,
    pressure: f32,
    x_tilt: f32,
    y_tilt: f32,
    out: *mut FerroBasePointerPointProperties,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let mut point = RawPointerPoint::new();
        (point.twist, point.pressure, point.x_tilt, point.y_tilt) = (twist, pressure, x_tilt, y_tilt);
        out.set(FerroBasePointerPointProperties::from_rust(&PointerPointProperties::based_on(based_on.into_rust()?, point)));
        Ok(())
    })
}

/// How key gestures are written: with the names of the modifiers, and where `has_platform_key_overrides` with the names of keys: for each the
/// number of the key, a tab, its name and a NUL.
///
/// # Safety
/// The texts have their lengths, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_key_gesture_format_info_new(
    has_platform_key_overrides: bool,
    platform_key_overrides: *const c_char,
    platform_key_overrides_length: i64,
    meta: *const c_char,
    meta_length: i64,
    ctrl: *const c_char,
    ctrl_length: i64,
    alt: *const c_char,
    alt_length: i64,
    shift: *const c_char,
    shift_length: i64,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        // SAFETY: the caller's, for each of the texts.
        let (names, meta, ctrl, alt, shift) = unsafe {
            (
                shim::text(platform_key_overrides, platform_key_overrides_length)?,
                shim::text(meta, meta_length)?,
                shim::text(ctrl, ctrl_length)?,
                shim::text(alt, alt_length)?,
                shim::text(shift, shift_length)?,
            )
        };
        let names = names.split('\0').filter_map(|name| {
            let (key, name) = name.split_once('\t')?;
            Some((Key::from_value(key.parse().ok()?)?, name.to_string()))
        });
        let names = has_platform_key_overrides.then(|| names.collect());
        out.set(opaque::insert(KeyGestureFormatInfo::new(names, meta, ctrl, alt, shift)));
        Ok(())
    })
}
