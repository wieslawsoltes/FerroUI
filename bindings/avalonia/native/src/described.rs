//! Brushes, pens, effects and transforms as numbers: for a value that has no handle .NET could hold (an animated one, which is new in each
//! frame), and for the thread that renders, where handles of the thread of the UI mean nothing.
//!
//! The first number is the kind. 0: none. A solid brush is 1, its opacity and its color; a linear gradient 2, the opacity, the spread, two
//! points, and the stops; a radial one 3, the opacity, the spread, the center, the origin, two radii, and the stops; a conic one 4, the
//! opacity, the spread, the center, the angle, and the stops. The stops are their count, then the place and the color of each. After a brush
//! comes 0, or 1 with the nine numbers of its transform and its origin. A blur is 10 and its radius; a shadow 11, its offset, its blur, its
//! color and its opacity; a transform 20 and nine numbers; a relative point 21, two numbers and its unit. A point is written as a relative
//! one, a relative length as a number and its unit. A pen is 30, its thickness, its caps, its joins, its limit, the offset and the count of
//! its dashes, the dashes, and its brush.

use crate::managed_media::slice;
use ferroui_base::media::immutable::{
    ImmutableConicGradientBrush, ImmutableDashStyle, ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutablePen, ImmutableRadialGradientBrush,
    ImmutableSolidColorBrush, ImmutableTransform,
};
use ferroui_base::media::{Color, GradientSpreadMethod, IBrush, IEffect, IImmutableBrush, ITransform, PenLineCap, PenLineJoin};
use ferroui_base::{Matrix, Point, RelativePoint, RelativeScalar, RelativeUnit};
use ferroui_capi::{object_of, property_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_NOT_FOUND, FERRO_NOT_SUPPORTED, FERRO_OK};
use std::any::TypeId;
use std::ffi::c_void;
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

/// Reads what is described, number after number: those that are not there are 0.
pub(crate) struct Reader<'a>(pub(crate) &'a [f64]);

impl Reader<'_> {
    pub(crate) fn next(&mut self) -> f64 {
        let Some((first, rest)) = self.0.split_first() else { return 0.0 };
        self.0 = rest;
        *first
    }

    fn unit(&mut self) -> RelativeUnit {
        if self.next() == 0.0 { RelativeUnit::Relative } else { RelativeUnit::Absolute }
    }

    fn point(&mut self) -> RelativePoint {
        let (x, y) = (self.next(), self.next());
        RelativePoint { point: Point::new(x, y), unit: self.unit() }
    }

    fn scalar(&mut self) -> RelativeScalar {
        RelativeScalar { scalar: self.next(), unit: self.unit() }
    }

    fn color(&mut self) -> Color {
        Color::from_uint32(self.next() as u32)
    }

    pub(crate) fn matrix(&mut self) -> Matrix {
        let m: [f64; 9] = std::array::from_fn(|_| self.next());
        Matrix::new_3x3(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8])
    }

    /// The brush that comes next; `None` for none.
    pub(crate) fn brush(&mut self) -> Option<Rc<dyn IImmutableBrush>> {
        let kind = self.next() as i32;
        if kind == 0 {
            return None;
        }
        let opacity = self.next();
        if kind == 1 {
            let color = self.color();
            let (transform, _) = self.transform();
            return Some(Rc::new(ImmutableSolidColorBrush::with_transforms(color, opacity, transform, None)));
        }
        let spread = match self.next() as i32 {
            1 => GradientSpreadMethod::Reflect,
            2 => GradientSpreadMethod::Repeat,
            _ => GradientSpreadMethod::Pad,
        };
        let (first, second) = (self.point(), if kind == 4 { RelativePoint::default() } else { self.point() });
        let radii = (kind == 3).then(|| (self.scalar(), self.scalar()));
        let angle = if kind == 4 { self.next() } else { 0.0 };
        let count = self.next() as usize;
        let stops: Vec<_> = (0..count.min(self.0.len() / 2)).map(|_| ImmutableGradientStop::new(self.next(), self.color())).collect();
        let (transform, origin) = self.transform();
        Some(match (kind, radii) {
            (3, Some((x, y))) => {
                Rc::new(ImmutableRadialGradientBrush::new(&stops, opacity, transform, origin, spread, Some(first), Some(second), Some(x), Some(y), None))
            }
            (4, _) => Rc::new(ImmutableConicGradientBrush::new(&stops, opacity, transform, origin, spread, Some(first), angle, None)),
            _ => Rc::new(ImmutableLinearGradientBrush::new(&stops, opacity, transform, origin, spread, Some(first), Some(second), None)),
        })
    }

    fn transform(&mut self) -> (Option<Rc<ImmutableTransform>>, Option<RelativePoint>) {
        if self.next() == 0.0 {
            return (None, None);
        }
        (Some(Rc::new(ImmutableTransform::new(self.matrix()))), Some(self.point()))
    }

    /// The pen that comes next; `None` for none.
    pub(crate) fn pen(&mut self) -> Option<ImmutablePen> {
        if self.next() == 0.0 {
            return None;
        }
        let thickness = self.next();
        let cap = match self.next() as i32 {
            1 => PenLineCap::Round,
            2 => PenLineCap::Square,
            _ => PenLineCap::Flat,
        };
        let join = match self.next() as i32 {
            0 => PenLineJoin::Bevel,
            2 => PenLineJoin::Round,
            _ => PenLineJoin::Miter,
        };
        let (limit, offset, count) = (self.next(), self.next(), self.next() as usize);
        let dashes: Vec<f64> = (0..count.min(self.0.len())).map(|_| self.next()).collect();
        let dashes = (!dashes.is_empty()).then(|| Rc::new(ImmutableDashStyle::new(Some(&dashes), offset)));
        Some(ImmutablePen::new(self.brush(), thickness, dashes, cap, join, limit))
    }
}

fn describe_effect(effect: &dyn IEffect) -> Option<Vec<f64>> {
    if let Some(blur) = effect.as_blur_effect() {
        return Some(vec![10.0, blur.radius()]);
    }
    let shadow = effect.as_drop_shadow_effect()?;
    Some(vec![11.0, shadow.offset_x(), shadow.offset_y(), shadow.blur_radius(), number(shadow.color()), shadow.opacity()])
}

/// Writes the value a property of FerroUI has now as numbers: what an animation gives it, which no handle of .NET stands for. UI thread only.
///
/// # Safety
/// `write` takes the bytes it is given with `state`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_describe(
    object: FerroHandle, property: i64, write: unsafe extern "C" fn(*mut c_void, *const u8, i64), state: *mut c_void,
) -> FerroStatus {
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
    let Some(numbers) = numbers else {
        return FERRO_NOT_SUPPORTED;
    };
    // SAFETY: the caller's; the numbers live through the call.
    unsafe { write(state, numbers.as_ptr().cast(), std::mem::size_of_val(numbers.as_slice()) as i64) };
    FERRO_OK
}

/// The numbers of a caller.
///
/// # Safety
/// `numbers` has `count` of them.
pub(crate) unsafe fn reader<'a>(numbers: *const f64, count: i64) -> Reader<'a> {
    // SAFETY: the caller's.
    Reader(unsafe { slice(numbers, count) })
}
