//! Brushes, effects and transforms as numbers: for a value that has no handle .NET could hold, as an animated one, which is new in each
//! frame.
//!
//! The first number is the kind. 0: none. A solid brush is 1, its opacity and its color; a linear gradient 2, the opacity, the spread, two
//! points, and the stops; a radial one 3, the opacity, the spread, the center, the origin, two radii, and the stops; a conic one 4, the
//! opacity, the spread, the center, the angle, and the stops. The stops are their count, then the place and the color of each. After a brush
//! comes 0, or 1 with the nine numbers of its transform and its origin. A blur is 10 and its radius; a shadow 11, its offset, its blur, its
//! color and its opacity; a transform 20 and nine numbers; a relative point 21, two numbers and its unit. A point is written as a relative
//! one, a relative length as a number and its unit. What the platform says of itself (`managed_platform.rs`) is written so too: its colors are
//! 30, the theme, the contrast and three colors; a size 31 and two numbers; a time 32 and its milliseconds.

use crate::managed_media::give;
use ferroui_base::media::effects::Effect;
use ferroui_base::media::{Color, IBrush, IEffect, ITransform};
use ferroui_base::{Matrix, RelativePoint, RelativeUnit};
use ferroui_capi::{object_of, property_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_NOT_FOUND};
use ferroui_capi_base::FerroSlice;
use std::any::TypeId;
use std::ffi::c_char;
use std::rc::Rc;

fn number(color: Color) -> f64 {
    f64::from(color.to_uint32())
}

fn unit(unit: RelativeUnit) -> f64 {
    if unit == RelativeUnit::Relative { 0.0 } else { 1.0 }
}

fn add_point(out: &mut Vec<f64>, at: RelativePoint) {
    out.extend([at.point.x, at.point.y, unit(at.unit)]);
}

fn add_matrix(out: &mut Vec<f64>, m: Matrix) {
    out.extend([m.m11, m.m12, m.m13, m.m21, m.m22, m.m23, m.m31, m.m32, m.m33]);
}

/// A brush as numbers; `None` for one with a picture.
pub(crate) fn describe_brush(brush: &dyn IBrush) -> Option<Vec<f64>> {
    let mut out = Vec::new();
    if let Some(solid) = brush.as_solid_color_brush() {
        out.extend([1.0, brush.opacity(), number(solid.color())]);
    } else {
        let gradient = brush.as_gradient_brush()?;
        let spread = f64::from(gradient.spread_method() as i32);
        if let Some(linear) = brush.as_linear_gradient_brush() {
            out.extend([2.0, brush.opacity(), spread]);
            add_point(&mut out, linear.start_point());
            add_point(&mut out, linear.end_point());
        } else if let Some(radial) = brush.as_radial_gradient_brush() {
            out.extend([3.0, brush.opacity(), spread]);
            add_point(&mut out, radial.center());
            add_point(&mut out, radial.gradient_origin());
            let (x, y) = (radial.radius_x(), radial.radius_y());
            out.extend([x.scalar, unit(x.unit), y.scalar, unit(y.unit)]);
        } else {
            let conic = brush.as_conic_gradient_brush()?;
            out.extend([4.0, brush.opacity(), spread]);
            add_point(&mut out, conic.center());
            out.push(conic.angle());
        }
        let stops = gradient.gradient_stops();
        out.push(stops.len() as f64);
        out.extend(stops.iter().flat_map(|stop| [stop.offset(), number(stop.color())]));
    }
    match brush.transform() {
        None => out.push(0.0),
        Some(transform) => {
            out.push(1.0);
            add_matrix(&mut out, transform.value());
            add_point(&mut out, brush.transform_origin());
        }
    }
    Some(out)
}

fn describe_effect(effect: &dyn IEffect) -> Option<Vec<f64>> {
    if let Some(blur) = effect.as_blur_effect() {
        return Some(vec![10.0, blur.radius()]);
    }
    let shadow = effect.as_drop_shadow_effect()?;
    Some(vec![11.0, shadow.offset_x(), shadow.offset_y(), shadow.blur_radius(), number(shadow.color()), shadow.opacity()])
}

/// Gives the value a property of FerroUI has now as numbers: what an animation gives it, which no handle of .NET stands for; none for one that is
/// not among those above. UI thread only.
///
/// # Safety
/// `out` is writable; `ferro_slice_release` gives the numbers back.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_describe(object: FerroHandle, property: i64, out: *mut FerroSlice) -> FerroStatus {
    let Some(object) = object_of(object) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(property) = property_of(&object, property) else {
        return FERRO_NOT_FOUND;
    };
    let value = object.get_value_untyped(property);
    let (value, of) = ((*value).as_any(), property.property_type());
    let numbers = if of == TypeId::of::<Option<Rc<dyn IBrush>>>() {
        value.downcast_ref::<Option<Rc<dyn IBrush>>>().and_then(|brush| brush.as_ref().map_or(Some(vec![0.0]), |brush| describe_brush(&**brush)))
    } else if of == TypeId::of::<Option<Rc<dyn IEffect>>>() {
        value.downcast_ref::<Option<Rc<dyn IEffect>>>().and_then(|effect| effect.as_ref().map_or(Some(vec![0.0]), |effect| describe_effect(&**effect)))
    } else if of == TypeId::of::<Option<Rc<dyn ITransform>>>() {
        value.downcast_ref::<Option<Rc<dyn ITransform>>>().map(|transform| {
            transform.as_ref().map_or(vec![0.0], |transform| {
                let mut out = vec![20.0];
                add_matrix(&mut out, transform.value());
                out
            })
        })
    } else {
        value.downcast_ref::<RelativePoint>().map(|at| {
            let mut out = vec![21.0];
            add_point(&mut out, *at);
            out
        })
    };
    // SAFETY: the caller's.
    unsafe { give(numbers.unwrap_or_default(), out) }
}

/// The effect a text names (`blur(2)`, `drop-shadow(1 2 3 red)`), as numbers; none for a text that names no effect. It calls nobody.
///
/// # Safety
/// `text` has `length` bytes of UTF-8, `out` can be written; `ferro_slice_release` gives the numbers back.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_effect_parse(text: *const c_char, length: i64, out: *mut FerroSlice) -> FerroStatus {
    let (false, Ok(length)) = (text.is_null(), usize::try_from(length)) else {
        return FERRO_INVALID_ARGUMENT;
    };
    // SAFETY: the caller's.
    let text = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(text.cast(), length) });
    let numbers = Effect::parse(&text).ok().and_then(|effect| describe_effect(&*effect));
    // SAFETY: the caller's.
    unsafe { give(numbers.unwrap_or_default(), out) }
}
