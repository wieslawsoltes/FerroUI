//! Brushes, effects and transforms as numbers: for a value that has no handle .NET could hold, as an animated one, which is new in each
//! frame; and the other way, for a brush or a pen of .NET that does not change, which FerroUI has a value for any thread for ([`shared_paint`]).
//!
//! The first number is the kind. 0: none. A solid brush is 1, its opacity and its color; a linear gradient 2, the opacity, the spread, two
//! points, and the stops; a radial one 3, the opacity, the spread, the center, the origin, two radii, and the stops; a conic one 4, the
//! opacity, the spread, the center, the angle, and the stops. The stops are their count, then the place and the color of each. After a brush
//! comes 0, or 1 with the nine numbers of its transform and its origin, and 0, or 1 with those of its relative transform. From .NET come two more: a brush
//! with a picture is 5, its opacity, the two alignments, the place it is drawn to and the part that is drawn, how it is stretched and how it is
//! repeated, then as every brush; a pen 6, its thickness, its cap, its join and its miter limit, and 0, or 1 with its dashes, which are their
//! count and each, and where they begin. A blur is 10 and its radius; a shadow 11, its offset, its blur, its
//! color and its opacity; a transform 20 and nine numbers; a relative point 21, two numbers and its unit. A point is written as a relative
//! one, a relative length as a number and its unit, a relative rectangle as four numbers and its unit. What the platform says of itself (`managed_platform.rs`) is written so too: its colors are
//! 30, the theme, the contrast and three colors; a size 31 and two numbers; a time 32 and its milliseconds.

use crate::managed_media::give;
use ferroui_base::media::effects::Effect;
use ferroui_base::media::immutable::{
    ImmutableConicGradientBrush, ImmutableDashStyle, ImmutableGradientStop, ImmutableImageBrush, ImmutableLinearGradientBrush, ImmutablePen,
    ImmutableRadialGradientBrush, ImmutableSolidColorBrush, ImmutableTransform,
};
use ferroui_base::media::{Color, IBrush, IEffect, IImmutableBrush, ITransform, SharedBrush, SharedPen};
use ferroui_base::{Matrix, RelativePoint, RelativeRect, RelativeScalar, RelativeUnit};
use ferroui_capi::{object_of, property_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_NOT_FOUND};
<<<<<<< HEAD
use ferroui_capi_base::FerroSlice;
use std::any::Any;
=======
use ferroui_capi_base::{enums, opaque, FerroSlice};
use std::any::TypeId;
>>>>>>> avalonia-gen-next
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
    match brush.relative_transform() {
        None => out.push(0.0),
        Some(transform) => {
            out.push(1.0);
            add_matrix(&mut out, transform.value());
        }
    }
    Some(out)
}

/// The numbers of a value, read in their order; `None` where there are too few of them, or one is no member of its enumeration.
struct Numbers<'a>(&'a [f64]);

impl Numbers<'_> {
    fn next(&mut self) -> Option<f64> {
        let (next, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*next)
    }

    fn member<T, E>(&mut self, of: fn(i32) -> Result<T, E>) -> Option<T> {
        of(self.next()? as i32).ok()
    }

    /// As many as the number before them says.
    fn all<T>(&mut self, mut one: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        (0..self.next()? as usize).map(|_| one(self)).collect()
    }

    /// What is there where the number before it says so.
    fn may<T>(&mut self, one: impl FnOnce(&mut Self) -> Option<T>) -> Option<Option<T>> {
        if self.next()? == 0.0 { Some(None) } else { one(self).map(Some) }
    }

    fn color(&mut self) -> Option<Color> {
        Some(Color::from_uint32(self.next()? as u32))
    }

    fn point(&mut self) -> Option<RelativePoint> {
        Some(RelativePoint::new(self.next()?, self.next()?, self.member(enums::relative_unit_from)?))
    }

    fn scalar(&mut self) -> Option<RelativeScalar> {
        Some(RelativeScalar::new(self.next()?, self.member(enums::relative_unit_from)?))
    }

    fn area(&mut self) -> Option<RelativeRect> {
        Some(RelativeRect::new(self.next()?, self.next()?, self.next()?, self.next()?, self.member(enums::relative_unit_from)?))
    }

    fn transform(&mut self) -> Option<Rc<ImmutableTransform>> {
        let (m, rest) = self.0.split_first_chunk::<9>()?;
        self.0 = rest;
        Some(Rc::new(ImmutableTransform::new(Matrix::new_3x3(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8]))))
    }

    fn stops(&mut self) -> Option<Vec<ImmutableGradientStop>> {
        self.all(|numbers| Some(ImmutableGradientStop::new(numbers.next()?, numbers.color()?)))
    }

    /// The transform of a brush, where that begins, and its relative transform.
    fn turned(&mut self) -> Option<(Option<Rc<ImmutableTransform>>, Option<RelativePoint>, Option<Rc<ImmutableTransform>>)> {
        let (transform, origin) = self.may(|numbers| Some((numbers.transform()?, numbers.point()?)))?.unzip();
        Some((transform, origin, self.may(Self::transform)?))
    }
}

/// The handle of a brush or a pen for any thread, from its numbers. `object` is what no number says: the brush of a pen, which is one of these, and the
/// bitmap of a brush with a picture; 0 for none. `None` for numbers that describe neither.
pub(crate) fn shared_paint(numbers: &[f64], object: FerroHandle) -> Option<FerroHandle> {
    let mut numbers = Numbers(numbers);
    let brush = match numbers.next()? as i32 {
        1 => {
            let (opacity, color, (transform, _, relative)) = (numbers.next()?, numbers.color()?, numbers.turned()?);
            ImmutableSolidColorBrush::with_transforms(color, opacity, transform, relative).to_shared()
        }
        2 => {
            let (opacity, spread, start, end) = (numbers.next()?, numbers.member(enums::gradient_spread_method_from)?, numbers.point(), numbers.point());
            let (stops, (transform, origin, relative)) = (numbers.stops()?, numbers.turned()?);
            ImmutableLinearGradientBrush::new(&stops, opacity, transform, origin, spread, start, end, relative).to_shared()
        }
        3 => {
            let (opacity, spread, center, from) = (numbers.next()?, numbers.member(enums::gradient_spread_method_from)?, numbers.point(), numbers.point());
            let (x, y, stops, (transform, origin, relative)) = (numbers.scalar(), numbers.scalar(), numbers.stops()?, numbers.turned()?);
            ImmutableRadialGradientBrush::new(&stops, opacity, transform, origin, spread, center, from, x, y, relative).to_shared()
        }
        4 => {
            let (opacity, spread, center, angle) = (numbers.next()?, numbers.member(enums::gradient_spread_method_from)?, numbers.point(), numbers.next()?);
            let (stops, (transform, origin, relative)) = (numbers.stops()?, numbers.turned()?);
            ImmutableConicGradientBrush::new(&stops, opacity, transform, origin, spread, center, angle, relative).to_shared()
        }
        5 => {
            let opacity = numbers.next()?;
            let (across, down) = (numbers.member(enums::alignment_x_from)?, numbers.member(enums::alignment_y_from)?);
            let (to, from) = (numbers.area(), numbers.area());
            let (stretch, tiles) = (numbers.member(enums::stretch_from)?, numbers.member(enums::tile_mode_from)?);
            let (transform, origin, relative) = numbers.turned()?;
            let bitmap = crate::members_bitmaps::bitmap_of(object).map(Rc::new);
            ImmutableImageBrush::new(bitmap, across, down, to, opacity, transform, origin.unwrap_or_default(), from, stretch, tiles, relative).to_shared()
        }
        6 => {
            let brush = if object == 0 { None } else { Some(Rc::new(opaque::clone_value::<SharedBrush>(object).ok()?) as Rc<dyn IImmutableBrush>) };
            let (thickness, cap) = (numbers.next()?, numbers.member(enums::pen_line_cap_from)?);
            let (join, limit) = (numbers.member(enums::pen_line_join_from)?, numbers.next()?);
            let dashes = numbers.may(|numbers| Some(Rc::new(ImmutableDashStyle::new(Some(&numbers.all(Numbers::next)?), numbers.next()?))))?;
            return SharedPen::from_pen(&ImmutablePen::new(brush, thickness, dashes, cap, join, limit)).map(opaque::insert_value);
        }
        _ => None,
    };
    brush.map(opaque::insert_value)
}

fn describe_effect(effect: &dyn IEffect) -> Option<Vec<f64>> {
    if let Some(blur) = effect.as_blur_effect() {
        return Some(vec![10.0, blur.radius()]);
    }
    let shadow = effect.as_drop_shadow_effect()?;
    Some(vec![11.0, shadow.offset_x(), shadow.offset_y(), shadow.blur_radius(), number(shadow.color()), shadow.opacity()])
}

/// A brush, an effect, a transform or a relative point as numbers; `None` for any other value, and for a brush with a picture.
pub(crate) fn describe(value: &dyn Any) -> Option<Vec<f64>> {
    if let Some(brush) = value.downcast_ref::<Option<Rc<dyn IBrush>>>() {
        brush.as_ref().map_or(Some(vec![0.0]), |brush| describe_brush(&**brush))
    } else if let Some(effect) = value.downcast_ref::<Option<Rc<dyn IEffect>>>() {
        effect.as_ref().map_or(Some(vec![0.0]), |effect| describe_effect(&**effect))
    } else if let Some(transform) = value.downcast_ref::<Option<Rc<dyn ITransform>>>() {
        let Some(transform) = transform else { return Some(vec![0.0]) };
        let mut out = vec![20.0];
        add_matrix(&mut out, transform.value());
        Some(out)
    } else {
        let mut out = vec![21.0];
        add_point(&mut out, *value.downcast_ref::<RelativePoint>()?);
        Some(out)
    }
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
    // SAFETY: the caller's.
    unsafe { give(describe((*value).as_any()).unwrap_or_default(), out) }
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
