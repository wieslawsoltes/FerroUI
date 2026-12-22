//! Members of FerroUI the C ABI has no function for yet, by the rules of the C ABI: a status comes back, and what is asked for goes to `out`, with
//! `present` where it may not be there. The generator of the public API reads the signatures here and binds them as those of the C ABI. A function
//! has the name of the type and of the member in its own; the object comes first, as `object` for one of the object model and as `this` for another.

use crate::custom_draw::begin_drawing;
use crate::managed_media::slice;
use ferroui_base::media::fonts::{FontCollectionBase, IFontCollectionBase};
use ferroui_base::media::text_formatting::TextLayout;
use ferroui_base::media::{Drawing, DrawingGroup, FontFamily, Geometry, GlyphTypeface, IPen, Transform};
use ferroui_base::Visual;
use ferroui_capi::images::{invalidate_bitmap, target_of_handle};
use ferroui_capi::{shim, FerroHandle, FerroStatus, FERRO_BAD_HANDLE};
use ferroui_capi_base::{opaque, FerroBaseGlyphMetrics, FerroBaseMatrix, FerroBasePoint, FerroBaseRect};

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
