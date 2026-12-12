//! Geometry, brushes and strokes for custom drawing (docs/c-abi.md, section 22; #2074): paths built
//! figure by figure, shapes and path markup, combined geometries, their bounds and hit testing;
//! linear, radial and conic gradients and brush objects as brushes of the drawing calls; strokes
//! with caps, joins and dashes; shadows and effects of the drawing context.
//!
//! A geometry is an object of the framework (a `StreamGeometry`, a `RectangleGeometry`, a
//! `CombinedGeometry`), so its handle also goes into properties (`Path.Data`, `Clip`). Brushes and
//! strokes are IDs of the drawing calls, as `ferro_draw_brush` and `ferro_draw_pen` give: the same
//! parameters are the same ID, so a control makes them once. Everything is drawn by the renderer
//! of the platform into the retained scene, on the GPU.

use crate::error::{status, status_or_value, Error, Result};
use crate::foreign::{self, DrawingKey};
use crate::handles;
use crate::text::FerroRect;
use crate::thread::UiCell;
use crate::{
    FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_VALUE, FERRO_NOT_FOUND, FERRO_NOT_SUPPORTED, FERRO_NULL_POINTER,
    FERRO_TYPE_MISMATCH,
};
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::media::effects::{IEffect, ImmutableBlurEffect, ImmutableDropShadowEffect};
use ferroui_base::media::immutable::{
    ImmutableConicGradientBrush, ImmutableDashStyle, ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutablePen,
    ImmutableRadialGradientBrush,
};
use ferroui_base::media::{
    BoxShadow, BoxShadows, Color, CombinedGeometry, EllipseGeometry, FillRule, Geometry, GeometryCombineMode,
    GradientSpreadMethod, IBrush, IImmutableBrush, IPen, PathCommand, PenLineCap, PenLineJoin, RectangleGeometry,
    StreamGeometry, SweepDirection,
};
use ferroui_base::platform::IPlatformRenderInterface;
use ferroui_base::{
    BoxedValue, FerroLocator, LocatorExtensions, Point, Rect, Ref, RelativePoint, RelativeScalar, RelativeUnit, RoundedRect,
    Size,
};
use std::ffi::c_char;
use std::rc::Rc;

/// A gradient stop: where it is from `0` to `1`, and its colour `0xAARRGGBB`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroGradientStop {
    pub offset: f64,
    pub argb: i64,
}

/// A gradient repeats its last colour beyond its end.
pub const FERRO_SPREAD_PAD: i32 = 0;
/// A gradient is mirrored beyond its end.
pub const FERRO_SPREAD_REFLECT: i32 = 1;
/// A gradient starts again beyond its end.
pub const FERRO_SPREAD_REPEAT: i32 = 2;

/// [`ferro_draw_stroke`]: the line ends at its end point.
pub const FERRO_CAP_FLAT: i32 = 0;
/// [`ferro_draw_stroke`]: a half circle ends the line.
pub const FERRO_CAP_ROUND: i32 = 1;
/// [`ferro_draw_stroke`]: a half square ends the line.
pub const FERRO_CAP_SQUARE: i32 = 2;
/// [`ferro_draw_stroke`]: corners are cut off.
pub const FERRO_JOIN_BEVEL: i32 = 0;
/// [`ferro_draw_stroke`]: corners are sharp, up to the miter limit.
pub const FERRO_JOIN_MITER: i32 = 1;
/// [`ferro_draw_stroke`]: corners are rounded.
pub const FERRO_JOIN_ROUND: i32 = 2;

/// [`ferro_path_begin`]: a point is inside when a ray from it crosses an odd number of edges.
pub const FERRO_FILL_EVEN_ODD: i32 = 0;
/// [`ferro_path_begin`]: a point is inside when the edges around it do not cancel out.
pub const FERRO_FILL_NONZERO: i32 = 1;

/// [`ferro_geometry_combine`]: the area of either.
pub const FERRO_COMBINE_UNION: i32 = 0;
/// [`ferro_geometry_combine`]: the area of both.
pub const FERRO_COMBINE_INTERSECT: i32 = 1;
/// [`ferro_geometry_combine`]: the area of one of them only.
pub const FERRO_COMBINE_XOR: i32 = 2;
/// [`ferro_geometry_combine`]: the area of the first without the second.
pub const FERRO_COMBINE_EXCLUDE: i32 = 3;

// ---- gradients and strokes ----------------------------------------------------------------------

fn spread(spread: i32) -> Result<GradientSpreadMethod> {
    match spread {
        FERRO_SPREAD_PAD => Ok(GradientSpreadMethod::Pad),
        FERRO_SPREAD_REFLECT => Ok(GradientSpreadMethod::Reflect),
        FERRO_SPREAD_REPEAT => Ok(GradientSpreadMethod::Repeat),
        _ => Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{spread} is not a spread"))),
    }
}

/// The stops of a gradient, and the bits of the key of the brush.
///
/// # Safety
/// `stops` points at `count` stops.
unsafe fn stops(stops: *const FerroGradientStop, count: i32, key: &mut Vec<u64>) -> Result<Vec<ImmutableGradientStop>> {
    if count < 2 {
        return Err(Error::new(FERRO_INVALID_ARGUMENT, "a gradient has two stops or more"));
    }
    if stops.is_null() {
        return Err(Error::new(FERRO_NULL_POINTER, "the stops are NULL"));
    }
    // SAFETY: the caller passes `count` stops.
    let stops = unsafe { std::slice::from_raw_parts(stops, count as usize) };
    let mut made = Vec::with_capacity(stops.len());
    for stop in stops {
        if !stop.offset.is_finite() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the offset of a stop is a number"));
        }
        key.push(stop.offset.to_bits());
        key.push(stop.argb as u64);
        made.push(ImmutableGradientStop::new(stop.offset, Color::from_uint32(stop.argb as u32)));
    }
    Ok(made)
}

fn absolute(x: f64, y: f64) -> Option<RelativePoint> {
    Some(RelativePoint::new(x, y, RelativeUnit::Absolute))
}

fn finite(values: &[f64]) -> Result<()> {
    if values.iter().all(|value| value.is_finite()) {
        Ok(())
    } else {
        Err(Error::new(FERRO_INVALID_ARGUMENT, "the coordinates are numbers"))
    }
}

/// Adds a gradient brush: its ID.
fn gradient<B: IImmutableBrush + IBrush + 'static>(key: Vec<u64>, make: impl FnOnce() -> B) -> Result<i64> {
    foreign::add_brush(DrawingKey::Bits(key), || {
        let brush = Rc::new(make());
        let immutable: Rc<dyn IImmutableBrush> = brush.clone();
        let shown: Rc<dyn IBrush> = brush;
        (shown, Some(immutable))
    })
}

/// A linear gradient from `x1`, `y1` to `x2`, `y2` (in the coordinates of the drawing) through
/// `count` stops (two or more), with the spread `spread` (`FERRO_SPREAD_*`): a brush ID of the
/// drawing calls, the same for the same parameters, or a negative status on a failure. UI thread
/// only.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_draw_linear_gradient(
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    stops: *const FerroGradientStop,
    count: i32,
    spread: i32,
) -> i64 {
    status_or_value(|| {
        finite(&[x1, y1, x2, y2])?;
        let mut key = vec![1, x1.to_bits(), y1.to_bits(), x2.to_bits(), y2.to_bits(), spread as u64];
        // SAFETY: the caller passes `count` stops.
        let made = unsafe { self::stops(stops, count, &mut key) }?;
        let method = self::spread(spread)?;
        gradient(key, || {
            ImmutableLinearGradientBrush::new(&made, 1.0, None, None, method, absolute(x1, y1), absolute(x2, y2), None)
        })
    })
}

/// A radial gradient around `center_x`, `center_y` with the radii `radius_x`, `radius_y`, starting
/// at `origin_x`, `origin_y`, through `count` stops: a brush ID of the drawing calls, or a negative
/// status on a failure. UI thread only.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_draw_radial_gradient(
    center_x: f64,
    center_y: f64,
    radius_x: f64,
    radius_y: f64,
    origin_x: f64,
    origin_y: f64,
    stops: *const FerroGradientStop,
    count: i32,
    spread: i32,
) -> i64 {
    status_or_value(|| {
        finite(&[center_x, center_y, radius_x, radius_y, origin_x, origin_y])?;
        let mut key = vec![2, center_x.to_bits(), center_y.to_bits(), radius_x.to_bits(), radius_y.to_bits()];
        key.extend([origin_x.to_bits(), origin_y.to_bits(), spread as u64]);
        // SAFETY: the caller passes `count` stops.
        let made = unsafe { self::stops(stops, count, &mut key) }?;
        let method = self::spread(spread)?;
        gradient(key, || {
            ImmutableRadialGradientBrush::new(
                &made,
                1.0,
                None,
                None,
                method,
                absolute(center_x, center_y),
                absolute(origin_x, origin_y),
                Some(RelativeScalar::new(radius_x, RelativeUnit::Absolute)),
                Some(RelativeScalar::new(radius_y, RelativeUnit::Absolute)),
                None,
            )
        })
    })
}

/// A conic (sweep) gradient around `center_x`, `center_y`, starting at `angle` degrees (clockwise
/// from the top), through `count` stops: a brush ID of the drawing calls, or a negative status on a
/// failure. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_draw_conic_gradient(
    center_x: f64,
    center_y: f64,
    angle: f64,
    stops: *const FerroGradientStop,
    count: i32,
    spread: i32,
) -> i64 {
    status_or_value(|| {
        finite(&[center_x, center_y, angle])?;
        let mut key = vec![3, center_x.to_bits(), center_y.to_bits(), angle.to_bits(), spread as u64];
        // SAFETY: the caller passes `count` stops.
        let made = unsafe { self::stops(stops, count, &mut key) }?;
        let method = self::spread(spread)?;
        gradient(key, || ImmutableConicGradientBrush::new(&made, 1.0, None, None, method, absolute(center_x, center_y), angle, None))
    })
}

/// A brush object (an `ImageBrush` with a bitmap, a gradient brush made with `ferro_create`) as a
/// brush of the drawing calls: its ID, the same for the same object, which the brush keeps alive,
/// or a negative status on a failure. A stroke takes the brush as it is now. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_draw_brush_object(brush: FerroHandle) -> i64 {
    status_or_value(|| {
        let object = handles::get(brush)?;
        let address = handles::address(&object);
        let boxed: BoxedValue = Rc::new(object);
        let found = ValueTypes::try_convert(Some(&boxed), ValueType::of::<Rc<dyn IBrush>>())
            .flatten()
            .and_then(|value| value.downcast_ref::<Rc<dyn IBrush>>().cloned())
            .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the object is not a brush"))?;
        foreign::add_brush(DrawingKey::Object(address), || {
            let immutable = found.as_mutable_brush().map(|brush| brush.to_immutable());
            (found, immutable)
        })
    })
}

/// A stroke of the brush `brush` (an ID of the drawing calls), `thickness` wide, with the caps
/// `cap` (`FERRO_CAP_*`), the joins `join` (`FERRO_JOIN_*`) and their miter limit, and dashes:
/// `dash_count` lengths of dash and gap in multiples of the thickness (`NULL` with `0`: solid),
/// starting `dash_offset` into the pattern. A pen ID of the drawing calls, the same for the same
/// parameters. UI thread only.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_draw_stroke(
    brush: i64,
    thickness: f64,
    cap: i32,
    join: i32,
    miter_limit: f64,
    dashes: *const f64,
    dash_count: i32,
    dash_offset: f64,
) -> i64 {
    status_or_value(|| {
        if !thickness.is_finite() || thickness < 0.0 || !miter_limit.is_finite() || !dash_offset.is_finite() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "a thickness, a miter limit and an offset are numbers"));
        }
        let cap = match cap {
            FERRO_CAP_FLAT => PenLineCap::Flat,
            FERRO_CAP_ROUND => PenLineCap::Round,
            FERRO_CAP_SQUARE => PenLineCap::Square,
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{cap} is not a cap"))),
        };
        let join = match join {
            FERRO_JOIN_BEVEL => PenLineJoin::Bevel,
            FERRO_JOIN_MITER => PenLineJoin::Miter,
            FERRO_JOIN_ROUND => PenLineJoin::Round,
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{join} is not a join"))),
        };
        if dash_count < 0 || (dash_count > 0 && dashes.is_null()) {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the dashes are a count and their lengths"));
        }
        let dashes: &[f64] = if dash_count == 0 {
            &[]
        } else {
            // SAFETY: the caller passes `dash_count` lengths.
            unsafe { std::slice::from_raw_parts(dashes, dash_count as usize) }
        };
        if dashes.iter().any(|dash| !(dash.is_finite() && *dash >= 0.0)) {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the lengths of the dashes are not negative"));
        }
        let (_, immutable) = foreign::brush_of(brush)?;
        let immutable =
            immutable.ok_or_else(|| Error::new(FERRO_INVALID_ARGUMENT, format!("the brush {brush} cannot stroke")))?;
        let mut key = vec![4, brush as u64, thickness.to_bits(), cap as u64, join as u64, miter_limit.to_bits()];
        key.push(dash_offset.to_bits());
        key.extend(dashes.iter().map(|dash| dash.to_bits()));
        let style = (!dashes.is_empty()).then(|| Rc::new(ImmutableDashStyle::new(Some(dashes), dash_offset)));
        foreign::add_pen(DrawingKey::Bits(key), || {
            Rc::new(ImmutablePen::new(Some(immutable), thickness, style, cap, join, miter_limit)) as Rc<dyn IPen>
        })
    })
}

// ---- paths ------------------------------------------------------------------------------------

/// The paths being built: their commands, by token.
struct Paths {
    slots: Vec<(u32, Option<Vec<PathCommand>>)>,
    free: Vec<u32>,
}

static PATHS: UiCell<Paths> = UiCell::new(Paths { slots: Vec::new(), free: Vec::new() });

#[cold]
fn bad_path(path: i64) -> Error {
    Error::new(FERRO_NOT_FOUND, format!("the path {path:#x} was finished or never begun"))
}

fn split(token: i64) -> Option<(usize, u32)> {
    let token = u64::try_from(token).ok()?;
    let index = (token & 0xFFFF_FFFF) as usize;
    (index != 0).then(|| (index - 1, (token >> 32) as u32))
}

/// Adds a command to the path of `path`.
fn command(path: i64, command: PathCommand, points: &[f64]) -> FerroStatus {
    status(|| {
        finite(points)?;
        PATHS
            .with(|paths| {
                let (index, generation) = split(path)?;
                let (known, commands) = paths.slots.get_mut(index)?;
                if *known != generation {
                    return None;
                }
                commands.as_mut().map(|commands| commands.push(command))
            })?
            .ok_or_else(|| bad_path(path))
    })
}

/// Begins a path with the fill rule `fill_rule` (`FERRO_FILL_*`): a positive path token for the
/// `ferro_path_*` calls, until [`ferro_path_finish`] makes it a geometry, or a negative status on a
/// failure. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_path_begin(fill_rule: i32) -> i64 {
    status_or_value(|| {
        let rule = match fill_rule {
            FERRO_FILL_EVEN_ODD => FillRule::EvenOdd,
            FERRO_FILL_NONZERO => FillRule::NonZero,
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{fill_rule} is not a fill rule"))),
        };
        PATHS.with(|paths| {
            let index = match paths.free.pop() {
                Some(index) => index as usize,
                None => {
                    paths.slots.push((1, None));
                    paths.slots.len() - 1
                }
            };
            let slot = &mut paths.slots[index];
            slot.1 = Some(vec![PathCommand::SetFillRule(rule)]);
            (i64::from(slot.0) << 32) | (index as i64 + 1)
        })
    })
}

/// Begins a figure of a path at `x`, `y`; `filled` makes its inside part of the fill. UI thread
/// only.
#[no_mangle]
pub extern "C" fn ferro_path_figure(path: i64, x: f64, y: f64, filled: bool) -> FerroStatus {
    command(path, PathCommand::BeginFigure(Point::new(x, y), filled), &[x, y])
}

/// A line of the figure to `x`, `y`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_path_line_to(path: i64, x: f64, y: f64) -> FerroStatus {
    command(path, PathCommand::LineTo(Point::new(x, y), true), &[x, y])
}

/// A quadratic Bezier curve of the figure through the control point to `x`, `y`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_path_quadratic_to(path: i64, control_x: f64, control_y: f64, x: f64, y: f64) -> FerroStatus {
    let to = PathCommand::QuadraticBezierTo(Point::new(control_x, control_y), Point::new(x, y), true);
    command(path, to, &[control_x, control_y, x, y])
}

/// A cubic Bezier curve of the figure through the two control points to `x`, `y`. UI thread only.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn ferro_path_cubic_to(
    path: i64,
    control1_x: f64,
    control1_y: f64,
    control2_x: f64,
    control2_y: f64,
    x: f64,
    y: f64,
) -> FerroStatus {
    let to = PathCommand::CubicBezierTo(
        Point::new(control1_x, control1_y),
        Point::new(control2_x, control2_y),
        Point::new(x, y),
        true,
    );
    command(path, to, &[control1_x, control1_y, control2_x, control2_y, x, y])
}

/// An elliptic arc of the figure to `x`, `y` on an ellipse with the radii `radius_x`, `radius_y`
/// turned by `rotation` degrees: the larger of the two arcs with `large_arc`, drawn clockwise with
/// `clockwise`. UI thread only.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn ferro_path_arc_to(
    path: i64,
    x: f64,
    y: f64,
    radius_x: f64,
    radius_y: f64,
    rotation: f64,
    large_arc: bool,
    clockwise: bool,
) -> FerroStatus {
    let sweep = if clockwise { SweepDirection::Clockwise } else { SweepDirection::CounterClockwise };
    let to = PathCommand::ArcTo(Point::new(x, y), Size::new(radius_x, radius_y), rotation, large_arc, sweep, true);
    command(path, to, &[x, y, radius_x, radius_y, rotation])
}

/// Ends the figure of a path; `closed` joins its end to its start. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_path_end_figure(path: i64, closed: bool) -> FerroStatus {
    command(path, PathCommand::EndFigure(closed), &[])
}

/// Makes the path of `path` a geometry and forgets the token: the handle of the geometry (a
/// `StreamGeometry`) with one reference counted, or `0` (the failure recorded). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_path_finish(path: i64) -> FerroHandle {
    issue(|| {
        // The token is forgotten first: a path that cannot become a geometry is gone as well.
        let commands = PATHS
            .with(|paths| {
                let (index, generation) = split(path)?;
                let (known, commands) = paths.slots.get_mut(index)?;
                if *known != generation {
                    return None;
                }
                let taken = commands.take()?;
                *known = known.wrapping_add(1).max(1);
                paths.free.push(index as u32);
                Some(taken)
            })?
            .ok_or_else(|| bad_path(path))?;
        renderer()?;
        Ok(StreamGeometry::from_commands(&commands).upcast())
    })
}

// ---- geometries -------------------------------------------------------------------------------

/// Whether the platform has a renderer, whose geometries these are (a failure without one).
fn renderer() -> Result<()> {
    crate::thread::check()?;
    FerroLocator::current()
        .get_service::<dyn IPlatformRenderInterface>()
        .map(|_| ())
        .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "no renderer: geometries need the platform of an application"))
}

/// A handle of a new geometry, or `0` with the failure recorded.
fn issue(make: impl FnOnce() -> Result<Ref<Geometry>>) -> FerroHandle {
    crate::error::guard(0, || {
        make().and_then(|geometry| handles::insert(geometry.upcast())).unwrap_or_else(|error| {
            error.record();
            0
        })
    })
}

fn geometry_of(geometry: FerroHandle) -> Result<Ref<Geometry>> {
    handles::get(geometry)?
        .cast::<Geometry>()
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the object is not a geometry"))
}

/// A rectangle with the corner radii `radius_x`, `radius_y`: a geometry handle with one reference
/// counted, or `0` on a failure (the failure recorded). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_geometry_rectangle(x: f64, y: f64, width: f64, height: f64, radius_x: f64, radius_y: f64) -> FerroHandle {
    issue(|| {
        finite(&[x, y, width, height, radius_x, radius_y])?;
        renderer()?;
        Ok(RectangleGeometry::with_rect_and_radii(Rect::new(x, y, width, height), radius_x, radius_y).upcast())
    })
}

/// The ellipse in a rectangle: a geometry handle with one reference counted, or `0` on a failure
/// (the failure recorded). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_geometry_ellipse(x: f64, y: f64, width: f64, height: f64) -> FerroHandle {
    issue(|| {
        finite(&[x, y, width, height])?;
        renderer()?;
        Ok(EllipseGeometry::with_rect(Rect::new(x, y, width, height)).upcast())
    })
}

/// The geometry of path markup (`M 0,0 L 10,10 Z`, UTF-8, `length` bytes, negative for
/// NUL-terminated): a handle with one reference counted, or `0` with [`FERRO_INVALID_VALUE`]. UI
/// thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_geometry_parse(data: *const c_char, length: i64) -> FerroHandle {
    issue(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` documents.
        let text = unsafe { crate::strings::borrowed(data, length) }?;
        renderer()?;
        Geometry::parse(text).map_err(|error| Error::new(FERRO_INVALID_VALUE, format!("the path is not valid: {error}")))
    })
}

/// Combines two geometries with `mode` (`FERRO_COMBINE_*`): a new geometry handle with one reference
/// counted, or `0` on a failure (the failure recorded). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_geometry_combine(first: FerroHandle, second: FerroHandle, mode: i32) -> FerroHandle {
    issue(|| {
        let mode = match mode {
            FERRO_COMBINE_UNION => GeometryCombineMode::Union,
            FERRO_COMBINE_INTERSECT => GeometryCombineMode::Intersect,
            FERRO_COMBINE_XOR => GeometryCombineMode::Xor,
            FERRO_COMBINE_EXCLUDE => GeometryCombineMode::Exclude,
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{mode} is not a combination"))),
        };
        let (first, second) = (geometry_of(first)?, geometry_of(second)?);
        Ok(CombinedGeometry::with_mode(mode, Some(first), Some(second)).upcast())
    })
}

fn write_rect(rect: *mut FerroRect, value: Rect) -> Result<()> {
    if rect.is_null() {
        return Err(Error::new(FERRO_NULL_POINTER, "the result pointer is NULL"));
    }
    // SAFETY: checked for NULL; the caller passes a pointer to a `FerroRect`.
    unsafe { rect.write(value.into()) };
    Ok(())
}

/// Writes the bounds of the fill of a geometry into `bounds`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_geometry_bounds(geometry: FerroHandle, bounds: *mut FerroRect) -> FerroStatus {
    status(|| write_rect(bounds, geometry_of(geometry)?.bounds()))
}

/// Writes the bounds of a geometry stroked with the pen `pen` (an ID of the drawing calls) into
/// `bounds`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_geometry_stroke_bounds(geometry: FerroHandle, pen: i64, bounds: *mut FerroRect) -> FerroStatus {
    status(|| {
        let geometry = geometry_of(geometry)?;
        let pen = foreign::pen_of(pen)?;
        write_rect(bounds, geometry.get_render_bounds(&*pen))
    })
}

/// `1` when the point `x`, `y` is inside the fill of a geometry, `0` when it is not, or a negative
/// status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_geometry_contains(geometry: FerroHandle, x: f64, y: f64) -> i32 {
    status_or_value(|| Ok(i64::from(geometry_of(geometry)?.fill_contains(Point::new(x, y))))) as i32
}

/// `1` when the point `x`, `y` is on the stroke of a geometry with the pen `pen`, `0` when it is
/// not, or a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_geometry_stroke_contains(geometry: FerroHandle, pen: i64, x: f64, y: f64) -> i32 {
    status_or_value(|| {
        let geometry = geometry_of(geometry)?;
        let pen = foreign::pen_of(pen)?;
        Ok(i64::from(geometry.stroke_contains(&*pen, Point::new(x, y))))
    }) as i32
}

// ---- drawing ----------------------------------------------------------------------------------

fn drawn(code: FerroStatus) -> Result<()> {
    if code < 0 {
        return Err(Error::new(code, crate::error::last_message()));
    }
    Ok(())
}

/// Fills (`brush`) and strokes (`pen`) a geometry (IDs of the drawing calls, `0` for none). UI
/// thread only, in a render callback.
#[no_mangle]
pub extern "C" fn ferro_draw_geometry(context: i64, geometry: FerroHandle, brush: i64, pen: i64) -> FerroStatus {
    status(|| {
        let geometry = geometry_of(geometry)?;
        drawn(foreign::draw(context, brush, pen, |target, brush, pen, _| target.draw_geometry(brush, pen, &geometry)))
    })
}

/// Clips what is drawn next to a geometry, until `ferro_draw_pop`. UI thread only, in a render
/// callback.
#[no_mangle]
pub extern "C" fn ferro_draw_push_geometry_clip(context: i64, geometry: FerroHandle) -> FerroStatus {
    status(|| {
        let geometry = geometry_of(geometry)?;
        drawn(foreign::draw(context, 0, 0, |target, _, _, pushed| pushed.push(target.push_geometry_clip(&geometry))))
    })
}

/// Draws the box shadow of a rounded rectangle, and the rectangle over it with `brush` (`0`: the
/// shadow alone): the shadow of the colour `argb`, moved by `offset_x`, `offset_y`, blurred by
/// `blur` and grown by `spread`; `inset` draws it inside the rectangle. UI thread only, in a render
/// callback.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn ferro_draw_shadow(
    context: i64,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    radius: f64,
    brush: i64,
    argb: i64,
    offset_x: f64,
    offset_y: f64,
    blur: f64,
    spread: f64,
    inset: bool,
) -> FerroStatus {
    status(|| {
        finite(&[x, y, width, height, radius, offset_x, offset_y, blur, spread])?;
        let shadow = BoxShadow {
            offset_x,
            offset_y,
            blur,
            spread,
            color: Color::from_uint32(argb as u32),
            is_inset: inset,
        };
        let shadows = BoxShadows::new(shadow);
        let rect = RoundedRect::from_radius_xy(Rect::new(x, y, width, height), radius, radius);
        drawn(foreign::draw(context, brush, 0, |target, brush, _, _| target.draw_rounded_rectangle(brush, None, rect, &shadows)))
    })
}

fn push_effect(context: i64, effect: Rc<dyn IEffect>, bounds: Rect) -> Result<()> {
    drawn(foreign::draw(context, 0, 0, |target, _, _, pushed| pushed.push(target.push_effect(&effect, bounds))))
}

/// Blurs what is drawn next in the rectangle by `radius`, until `ferro_draw_pop`: an effect of the
/// renderer on the GPU. UI thread only, in a render callback.
#[no_mangle]
pub extern "C" fn ferro_draw_push_blur(context: i64, radius: f64, x: f64, y: f64, width: f64, height: f64) -> FerroStatus {
    status(|| {
        finite(&[radius, x, y, width, height])?;
        push_effect(context, Rc::new(ImmutableBlurEffect::new(radius)), Rect::new(x, y, width, height))
    })
}

/// Gives what is drawn next in the rectangle a drop shadow of the colour `argb`, moved by
/// `offset_x`, `offset_y` and blurred by `blur`, until `ferro_draw_pop`. UI thread only, in a render
/// callback.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn ferro_draw_push_drop_shadow(
    context: i64,
    offset_x: f64,
    offset_y: f64,
    blur: f64,
    argb: i64,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> FerroStatus {
    status(|| {
        finite(&[offset_x, offset_y, blur, x, y, width, height])?;
        let color = Color::from_uint32(argb as u32);
        let effect = ImmutableDropShadowEffect::new(offset_x, offset_y, blur, color, 1.0);
        push_effect(context, Rc::new(effect), Rect::new(x, y, width, height))
    })
}
