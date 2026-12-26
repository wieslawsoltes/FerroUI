//! Members of FerroUI the C ABI has no function for yet, by the rules of the C ABI: a status comes back, and what is asked for goes to `out`, with
//! `present` where it may not be there. The generator of the public API reads the signatures here and binds them as those of the C ABI. A function
//! has the name of the type and of the member in its own; the object comes first, as `object` for one of the object model and as `this` for another.

use crate::custom_draw::begin_drawing;
use crate::managed::original;
use crate::managed_media::{slice, Figures};
use ferroui_base::animation::easings::{
    BackEaseInOut, BounceEaseIn, BounceEaseInOut, BounceEaseOut, CircularEaseInOut, CubicEaseInOut, ElasticEaseInOut, ExponentialEaseIn, ExponentialEaseInOut,
    ExponentialEaseOut, IEasing, QuadraticEaseInOut, QuarticEaseInOut, QuinticEaseInOut, QuinticEaseOut, SpringEasing,
};
use ferroui_base::animation::{Cue, KeySplineSolver};
use ferroui_base::input::platform::KeyGestureFormatInfo;
use ferroui_base::input::raw::RawPointerPoint;
use ferroui_base::input::{Key, PointerPointProperties};
use ferroui_base::media::fonts::tables::cmap::CharacterToGlyphMap;
use ferroui_base::media::fonts::{FontCollectionBase, IFontCollection, IFontCollectionBase};
use ferroui_base::media::text_formatting::TextLayout;
use ferroui_base::media::{
    Brush, Color, Drawing, DrawingGroup, ExperimentalAcrylicMaterial, FontFamily, FontFeature, Geometry, GlyphTypeface, IExperimentalAcrylicMaterial, IPen, PathMarkupParser,
    PathSegment, StreamGeometryContext, SweepDirection, TextDecorationCollection, Transform, Typeface,
};
use ferroui_base::platform::{IGeometryContext, IGeometryImpl, ITransformedGeometryImpl};
use ferroui_base::utilities::number_format::try_parse_double_float;
use ferroui_base::utilities::{CultureInfo, FormatError, SpanStringTokenizer, UriRef};
use ferroui_base::Visual;
use ferroui_capi::{shim, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_INVALID_VALUE};
use ferroui_capi_base::{enums, memory, opaque, FerroBaseColor, FerroBaseCue, FerroBaseFontWeight, FerroBaseGlyphMetrics, FerroBaseMatrix, FerroBasePoint, FerroBasePointerPointProperties, FerroBaseRect, FerroBaseSize, FerroSlice};
use ferroui_controls::shapes::Shape;
use std::ffi::c_char;
use std::rc::Rc;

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

/// The point of the outline of a geometry of the renderer at a distance, and its tangent. UI thread only.
///
/// # Safety
/// `point`, `tangent` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_geometry_impl_try_get_point_and_tangent_at_distance(
    this: FerroHandle,
    distance: f64,
    point: *mut FerroBasePoint,
    tangent: *mut FerroBasePoint,
    present: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for each of them.
        let (point, tangent, present) = unsafe { (shim::out(point)?, shim::out(tangent)?, shim::out(present)?) };
        let found = opaque::with_dyn::<dyn IGeometryImpl, _>(this, |geometry| Ok(geometry.try_get_point_and_tangent_at_distance(distance)))?;
        present.set(found.is_some());
        let (at, along) = found.unwrap_or_default();
        point.set(FerroBasePoint::from_rust(&at));
        tangent.set(FerroBasePoint::from_rust(&along));
        Ok(())
    })
}

/// A geometry of the renderer, transformed. The handle is that of a geometry too, unlike the one of `ferro_i_geometry_impl_with_transform`: it can be
/// asked, transformed again and drawn. UI thread only.
///
/// # Safety
/// `out` can be written; the caller releases the handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_geometry_impl_with_transform(this: FerroHandle, transform: FerroBaseMatrix, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let transform = transform.into_rust()?;
        let made = opaque::with_dyn::<dyn IGeometryImpl, _>(this, |geometry| Ok(geometry.with_transform(transform)))?;
        out.set(opaque::insert_arc_dyn_as::<dyn ITransformedGeometryImpl, dyn IGeometryImpl>(made, |geometry| geometry));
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

/// Makes a typeface of another style, weight or stretch from one of a collection, as the base class of it does. No handle for one it cannot make. UI
/// thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_font_collection_try_create_synthetic_glyph_typeface(
    this: FerroHandle,
    glyph_typeface: FerroHandle,
    style: i32,
    weight: FerroBaseFontWeight,
    stretch: i32,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let typeface = opaque::get_rc::<GlyphTypeface>(glyph_typeface)?;
        let (style, weight, stretch) = (enums::font_style_from(style)?, weight.into_rust()?, enums::font_stretch_from(stretch)?);
        opaque::with_dyn::<dyn IFontCollection, _>(this, |collection| {
            out.set(opaque::optional_insert_rc::<GlyphTypeface>(crate::managed_fonts::synthetic(collection, &typeface, style, weight, stretch)));
            Ok(())
        })
    })
}

/// The typefaces of a family of a collection: `present` is false for a family it does not have. The handles are the caller's. UI thread only.
///
/// # Safety
/// `family_name` has `family_name_length` bytes, `buffer` has room for `capacity` handles, and `count` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_font_collection_try_get_family_typefaces(
    this: FerroHandle,
    family_name: *const c_char,
    family_name_length: i64,
    buffer: *mut FerroHandle,
    capacity: i64,
    count: *mut i64,
    present: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for all of them.
        let (family_name, buffer, present) = unsafe { (shim::text(family_name, family_name_length)?, shim::slice_out(buffer, capacity, count)?, shim::out(present)?) };
        let found = opaque::with_dyn::<dyn IFontCollection, _>(this, |collection| Ok(collection.try_get_family_typefaces(family_name)))?;
        present.set(found.is_some());
        buffer.set(found.unwrap_or_default().into_iter().map(opaque::insert::<Typeface>))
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

// ---- curves: functions of numbers alone, which work on every thread ------------------------------

/// The functions of the curves the original computes in more than one step.
macro_rules! curves {
    ($($function:ident $curve:ident;)*) => {$(
        #[doc = concat!("The progress `", stringify!($curve), "` makes of a linear one.")]
        ///
        /// # Safety
        /// `out` can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $function(progress: f64, out: *mut f64) -> FerroStatus {
            let _leaf = crate::managed::leaf();
            shim::run(|| {
                // SAFETY: the caller's.
                unsafe { shim::out(out) }?.set(IEasing::ease(&$curve, progress));
                Ok(())
            })
        }
    )*};
}

curves! {
    ferro_avalonia_back_ease_in_out_ease BackEaseInOut;
    ferro_avalonia_bounce_ease_in_ease BounceEaseIn;
    ferro_avalonia_bounce_ease_in_out_ease BounceEaseInOut;
    ferro_avalonia_bounce_ease_out_ease BounceEaseOut;
    ferro_avalonia_circular_ease_in_out_ease CircularEaseInOut;
    ferro_avalonia_cubic_ease_in_out_ease CubicEaseInOut;
    ferro_avalonia_elastic_ease_in_out_ease ElasticEaseInOut;
    ferro_avalonia_exponential_ease_in_ease ExponentialEaseIn;
    ferro_avalonia_exponential_ease_in_out_ease ExponentialEaseInOut;
    ferro_avalonia_exponential_ease_out_ease ExponentialEaseOut;
    ferro_avalonia_quadratic_ease_in_out_ease QuadraticEaseInOut;
    ferro_avalonia_quartic_ease_in_out_ease QuarticEaseInOut;
    ferro_avalonia_quintic_ease_in_out_ease QuinticEaseInOut;
    ferro_avalonia_quintic_ease_out_ease QuinticEaseOut;
}

/// The progress of a spring.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_spring_easing_ease(
    mass: f64,
    stiffness: f64,
    damping: f64,
    initial_velocity: f64,
    progress: f64,
    out: *mut f64,
) -> FerroStatus {
    let _leaf = crate::managed::leaf();
    shim::run(|| {
        // SAFETY: the caller's.
        unsafe { shim::out(out) }?.set(IEasing::ease(&SpringEasing::with_values(mass, stiffness, damping, initial_velocity), progress));
        Ok(())
    })
}

/// The progress of a spline that is a curve.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_spline_easing_ease(x1: f64, y1: f64, x2: f64, y2: f64, progress: f64, out: *mut f64) -> FerroStatus {
    let _leaf = crate::managed::leaf();
    shim::run(|| {
        // SAFETY: the caller's.
        unsafe { shim::out(out) }?.set(KeySplineSolver::new(x1, y1, x2, y2).get_spline_progress(progress));
        Ok(())
    })
}

/// The progress of a spline.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_key_spline_get_spline_progress(
    control_point_x1: f64,
    control_point_y1: f64,
    control_point_x2: f64,
    control_point_y2: f64,
    linear_progress: f64,
    out: *mut f64,
) -> FerroStatus {
    let _leaf = crate::managed::leaf();
    // SAFETY: the caller's.
    unsafe { ferro_avalonia_spline_easing_ease(control_point_x1, control_point_y1, control_point_x2, control_point_y2, linear_progress, out) }
}

/// Whether the control points of a spline are ones it can have.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_key_spline_is_valid(control_point_x1: f64, control_point_x2: f64, out: *mut bool) -> FerroStatus {
    let _leaf = crate::managed::leaf();
    shim::run(|| {
        // SAFETY: the caller's.
        unsafe { shim::out(out) }?.set([control_point_x1, control_point_x2].iter().all(|x| (0.0..=1.0).contains(x)));
        Ok(())
    })
}

/// A number by the conventions of a culture, or by those of none for `0`.
fn number_by(text: &str, culture: Option<&CultureInfo>) -> Option<f64> {
    let invariant = CultureInfo::invariant_culture();
    try_parse_double_float(Some(text), &culture.unwrap_or(&invariant).number_format())
}

/// The four numbers of a spline from a text. A culture whose numbers have a comma in them has a semicolon between them.
///
/// # Safety
/// `value` has `value_length` bytes, and the others can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_key_spline_parse(
    value: *const c_char,
    value_length: i64,
    culture: FerroHandle,
    x1: *mut f64,
    y1: *mut f64,
    x2: *mut f64,
    y2: *mut f64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for each of them.
        let (text, places) = unsafe { (shim::text(value, value_length)?, [shim::out(x1)?, shim::out(y1)?, shim::out(x2)?, shim::out(y2)?]) };
        let culture = opaque::optional_clone_value::<CultureInfo>(culture)?;
        let separator = if culture.as_ref().is_some_and(|culture| culture.number_format().number_decimal_separator().starts_with(',')) { ';' } else { ',' };
        let mut tokenizer = SpanStringTokenizer::with_separator(text, separator, None);
        let mut read = || tokenizer.read_span().ok().and_then(|number| number_by(number, culture.as_ref()));
        let numbers = [read(), read(), read(), read()];
        let (true, [Some(a), Some(b), Some(c), Some(d)]) = (tokenizer.finish().is_ok(), numbers) else {
            return Err(shim::failed_display(&FormatError::from_string(format!("Invalid KeySpline string: \"{text}\"."))));
        };
        places.into_iter().zip([a, b, c, d]).for_each(|(place, number)| place.set(number));
        Ok(())
    })
}

/// A cue from a text in percent. Without a culture the numbers are those of the current one.
///
/// # Safety
/// `value` has `value_length` bytes and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_cue_parse(value: *const c_char, value_length: i64, culture: FerroHandle, out: *mut FerroBaseCue) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (text, out) = unsafe { (shim::text(value, value_length)?, shim::out(out)?) };
        let culture = opaque::optional_clone_value::<CultureInfo>(culture)?.unwrap_or_else(CultureInfo::current_formatting);
        let number = number_by(text.trim_end_matches('%'), Some(&culture))
            .ok_or_else(|| shim::failed_display(&FormatError::from_string(format!("Invalid Cue string \"{text}\""))))?;
        let cue = Cue::try_new(number / 100.0)
            .ok_or_else(|| shim::fault(FERRO_INVALID_ARGUMENT, "This cue object's value should be within or equal to 0.0 and 1.0"))?;
        out.set(FerroBaseCue::from_rust(&cue));
        Ok(())
    })
}

/// The element two pages lie in, or the one of them that is there. It is an error of the arguments when they lie in different ones.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_page_slide_get_visual_parent(from: FerroHandle, to: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let parent_of = |page: FerroHandle| -> shim::Outcome<_> { Ok(shim::optional_object::<Visual>(page)?.and_then(|page| page.visual_parent())) };
        let (first, last) = (parent_of(if from == 0 { to } else { from })?, parent_of(if to == 0 { from } else { to })?);
        match (first, last) {
            (Some(first), Some(last)) if first != last => Err(shim::fault(FERRO_INVALID_ARGUMENT, "Controls for PageSlide must have same parent.")),
            (Some(parent), _) => {
                out.set(shim::handle(&parent)?);
                Ok(())
            }
            (None, _) => Err(shim::fault(FERRO_INVALID_STATE, "Cannot determine visual parent.")),
        }
    })
}

// ---- what the classes of FerroUI do for those of .NET over them ------------------------------------

/// The geometry the class of FerroUI makes for a shape: what `base.CreateDefiningGeometry()` is for a class of an application.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_shape_create_defining_geometry(object: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let shape = shim::object::<Shape>(object)?;
        out.set(shim::optional_handle((original::<Shape>(&shape).create_defining_geometry)(&shape).as_ref())?);
        Ok(())
    })
}

/// The path markup of a segment.
///
/// # Safety
/// `buffer` has room for `capacity` bytes and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_path_segment_to_string(object: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::text_out(buffer, capacity, length) }?;
        let segment = shim::object::<PathSegment>(object)?;
        out.set(&(original::<PathSegment>(&segment).to_string)(&segment))
    })
}

/// The text of an address, whose handle is released once the text has room.
///
/// # Safety
/// `buffer` has room for `capacity` bytes and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_address_take(address: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::text_out(buffer, capacity, length) }?;
        opaque::with::<UriRef, _>(address, |address| out.set(&address.to_string()))?;
        opaque::ferro_opaque_release(address);
        Ok(())
    })
}

/// The characters a font has glyphs for, each with its glyph.
///
/// # Safety
/// `pairs` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_character_to_glyph_map_as_read_only_dictionary(object: FerroHandle, pairs: *mut FerroSlice) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let pairs = unsafe { shim::out(pairs) }?;
        let found = opaque::with::<CharacterToGlyphMap, _>(object, |map| Ok(map.as_read_only_dictionary().iter().map(|(character, glyph)| [character, i32::from(glyph)]).collect::<Vec<_>>()))?;
        memory::view(found, pairs)
    })
}

/// The ranges of characters a font has glyphs for: the first and the last of each.
///
/// # Safety
/// `items` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_character_to_glyph_map_get_mapped_ranges(object: FerroHandle, items: *mut FerroSlice) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let items = unsafe { shim::out(items) }?;
        let found = opaque::with::<CharacterToGlyphMap, _>(object, |map| {
            let (mut all, mut ranges) = (Vec::new(), map.get_mapped_ranges());
            while ranges.move_next() {
                all.push([ranges.current().start, ranges.current().end]);
            }
            Ok(all)
        })?;
        memory::view(found, items)
    })
}

// ---- what a class answers through an interface ----------------------------------------------------

/// The tint a material is drawn with: its own one with the opacity in it.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_experimental_acrylic_material_i_experimental_acrylic_material_tint_color(object: FerroHandle, out: *mut FerroBaseColor) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { material_color_of(object, out, |material| material.tint_color()) }
}

/// The colour of the material under its tint.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_experimental_acrylic_material_i_experimental_acrylic_material_material_color(object: FerroHandle, out: *mut FerroBaseColor) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { material_color_of(object, out, |material| material.material_color()) }
}

/// A colour of a material as the interface of a material has it.
///
/// # Safety
/// `out` can be written.
unsafe fn material_color_of(object: FerroHandle, out: *mut FerroBaseColor, color: impl FnOnce(&dyn IExperimentalAcrylicMaterial) -> Color) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let material: Rc<dyn IExperimentalAcrylicMaterial> = (&shim::object::<ExperimentalAcrylicMaterial>(object)?).into();
        out.set(FerroBaseColor::from_rust(&color(&*material)));
        Ok(())
    })
}

// ---- values from texts ----------------------------------------------------------------------------

/// The colour of the brush a text names.
///
/// # Safety
/// `s` has `s_length` bytes and the last parameter can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_brush_parse(s: *const c_char, s_length: i64, immutable_solid_color_brush_color: *mut FerroBaseColor) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { ferro_avalonia_solid_color_brush_parse(s, s_length, immutable_solid_color_brush_color) }
}

/// The colour of the brush a text names.
///
/// # Safety
/// `s` has `s_length` bytes and `color` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_solid_color_brush_parse(s: *const c_char, s_length: i64, color: *mut FerroBaseColor) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (text, color) = unsafe { (shim::text(s, s_length)?, shim::out(color)?) };
        let brush = Brush::parse(text).map_err(|error| shim::failed_display(&error))?;
        let brush = brush.as_solid_color_brush().ok_or_else(|| shim::fault(FERRO_INVALID_VALUE, "the brush has no colour"))?;
        color.set(FerroBaseColor::from_rust(&brush.color()));
        Ok(())
    })
}

// ---- figures ------------------------------------------------------------------------------------

/// The figures of a path as numbers ([`crate::managed_media::figure`]). What comes before an error is there too: the original draws while it reads.
///
/// # Safety
/// `path_data` has `path_data_length` bytes and `drawn` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_path_markup_parser_parse(path_data: *const c_char, path_data_length: i64, drawn: *mut FerroSlice) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (text, drawn) = unsafe { (shim::text(path_data, path_data_length)?, shim::out(drawn)?) };
        let mut figures = Figures::default();
        let read = PathMarkupParser::new(&mut figures).parse(text);
        let figures = figures.take();
        // The caller releases what it is given: nothing after an error that came first.
        if read.is_ok() || !figures.is_empty() {
            memory::view(figures, drawn)?;
        }
        read.map_err(|error| shim::failed_display(&error))
    })
}

/// The curves of an arc from a point to another, as numbers ([`crate::managed_media::figure`]).
///
/// # Safety
/// `drawn` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_stream_geometry_context_precise_arc_to(
    at: FerroBasePoint,
    point: FerroBasePoint,
    size: FerroBaseSize,
    rotation_angle: f64,
    is_large_arc: bool,
    sweep_direction: i32,
    drawn: *mut FerroSlice,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let drawn = unsafe { shim::out(drawn) }?;
        let figures = Figures::default();
        #[allow(deprecated)]
        let mut context = StreamGeometryContext::new(Box::new(figures.clone()));
        context.begin_figure(at.into_rust()?, true);
        figures.take();
        let direction = if sweep_direction != 0 { SweepDirection::Clockwise } else { SweepDirection::CounterClockwise };
        context.precise_arc_to(point.into_rust()?, size.into_rust()?, rotation_angle, is_large_arc, direction);
        memory::view(figures.take(), drawn)
    })
}

// ---- texts --------------------------------------------------------------------------------------

/// A feature of a font from a text; what is none has an empty tag.
///
/// # Safety
/// `s` has `s_length` bytes, `tag` room for `tag_capacity`, and the others can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_font_feature_parse(
    s: *const c_char,
    s_length: i64,
    tag: *mut c_char,
    tag_capacity: i64,
    tag_length: *mut i64,
    value: *mut i32,
    start: *mut i32,
    end: *mut i32,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for each of them.
        let (text, tag) = unsafe { (shim::text(s, s_length)?, shim::text_out(tag, tag_capacity, tag_length)?) };
        // SAFETY: the caller's, for each of them.
        let (value, start, end) = unsafe { (shim::out(value)?, shim::out(start)?, shim::out(end)?) };
        let feature = FontFeature::parse(text);
        value.set(feature.value);
        start.set(feature.start);
        end.set(feature.end);
        tag.set(&feature.tag)
    })
}

/// A feature of a font as the text [`ferro_avalonia_font_feature_parse`] reads.
///
/// # Safety
/// `tag` has `tag_length` bytes, `buffer` room for `capacity`, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_font_feature_to_string(
    tag: *const c_char,
    tag_length: i64,
    value: i32,
    start: i32,
    end: i32,
    buffer: *mut c_char,
    capacity: i64,
    length: *mut i64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (tag, out) = unsafe { (shim::text(tag, tag_length)?, shim::text_out(buffer, capacity, length)?) };
        out.set(&FontFeature { tag: tag.to_owned(), value, start, end }.to_string())
    })
}

/// The places of the lines a text names.
///
/// # Safety
/// `s` has `s_length` bytes, `buffer` room for `capacity` numbers, and `count` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_decoration_collection_parse(
    s: *const c_char,
    s_length: i64,
    buffer: *mut i32,
    capacity: i64,
    count: *mut i64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (text, out) = unsafe { (shim::text(s, s_length)?, shim::slice_out(buffer, capacity, count)?) };
        let lines = TextDecorationCollection::parse(text).map_err(|error| shim::failed_display(&error))?;
        out.set(lines.iter().map(|line| line.location() as i32).collect::<Vec<_>>().into_iter())
    })
}
