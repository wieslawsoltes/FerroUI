//! Geometries (docs/porting/progpu-backend.md, section 2.5): a geometry is its figures and canonical
//! path segments (`progpu_native_path_segment`, the engine's own records, arcs kept as arcs) with
//! its fill rule; every query is answered by the engine's device-independent geometry ABI:
//! bounds, stroke bounds and hits, fill hits, relations, Boolean combination and widening, and
//! the path measure (lengths, points, tangents and pieces of the first contour, with the contour
//! semantics of the other backends).

use ferroui_rendering_contracts::media::{
    FillRule, GeometryCombineMode, GeometryPath, GeometryPathData, GeometryPathSegment, IPen, IntersectionResult,
    PenLineCap, PenLineJoin, SweepDirection,
};
use ferroui_rendering_contracts::platform::{IGeometryContext, IGeometryImpl, IStreamGeometryBuilder, ITransformedGeometryImpl};
use ferroui_rendering_contracts::{Matrix, Point, Rect, RoundedRect, Size, Vector};
use crate::native_abi::progpu::*;
use std::any::Any;
use std::sync::{Arc, OnceLock};

/// The tolerance of flattening in the queries that flatten, in local units.
const TOLERANCE: f32 = 0.25;

/// Figure flags of the query transport.
const FIGURE_CLOSED: u32 = 1;
const FIGURE_FILLED: u32 = 2;
/// Segment flags of the query transport.
const SEGMENT_STROKED: u8 = 1;

fn point(value: Point) -> progpu_native_point {
    progpu_native_point { x: value.x as f32, y: value.y as f32 }
}

fn segment(kind: u32, p0: progpu_native_point, p1: progpu_native_point) -> progpu_native_path_segment {
    let zero = progpu_native_point { x: 0.0, y: 0.0 };
    progpu_native_path_segment { p0, p1, p2: zero, p3: zero, kind, pad0: 0, pad1: 0, pad2: 0 }
}

/// The end point of a canonical segment.
fn end_point(value: &progpu_native_path_segment) -> progpu_native_point {
    match value.kind as i32 {
        k if k == PROGPU_NATIVE_PATH_SEGMENT_QUADRATIC as i32 || k == PROGPU_NATIVE_PATH_SEGMENT_RATIONAL_QUADRATIC as i32 => value.p2,
        k if k == PROGPU_NATIVE_PATH_SEGMENT_CUBIC as i32 || k == PROGPU_NATIVE_PATH_SEGMENT_RATIONAL_CUBIC as i32 => value.p3,
        _ => value.p1,
    }
}

/// The center parameterization of an endpoint arc, as the engine resolves it (its
/// `geometry::resolve_arc`, in single precision): the center, the radii (scaled up when too small),
/// the start angle and the signed sweep.
fn resolve_arc(
    start: progpu_native_point,
    end: progpu_native_point,
    radii: Size,
    rotation_degrees: f32,
    large_arc: bool,
    clockwise: bool,
) -> Option<(progpu_native_point, f32, f32, f32, f32)> {
    use std::f32::consts::PI;
    const EPSILON: f32 = 0.00001;
    let mut radius_x = (radii.width as f32).abs();
    let mut radius_y = (radii.height as f32).abs();
    let (chord_x, chord_y) = (start.x - end.x, start.y - end.y);
    if chord_x * chord_x + chord_y * chord_y <= EPSILON * EPSILON || radius_x <= EPSILON || radius_y <= EPSILON {
        return None;
    }
    let phi = rotation_degrees * PI / 180.0;
    let (sine_phi, cosine_phi) = phi.sin_cos();
    let (dx, dy) = (chord_x * 0.5, chord_y * 0.5);
    let x1p = cosine_phi * dx + sine_phi * dy;
    let y1p = -sine_phi * dx + cosine_phi * dy;
    let mut rx2 = radius_x * radius_x;
    let mut ry2 = radius_y * radius_y;
    let (x1p2, y1p2) = (x1p * x1p, y1p * y1p);
    let check = x1p2 / rx2 + y1p2 / ry2;
    if !check.is_finite() {
        return None;
    }
    if check > 1.0 {
        let scale = check.sqrt();
        radius_x *= scale;
        radius_y *= scale;
        rx2 = radius_x * radius_x;
        ry2 = radius_y * radius_y;
    }
    let denominator = rx2 * y1p2 + ry2 * x1p2;
    if denominator <= 0.0 || !denominator.is_finite() {
        return None;
    }
    let sign = if large_arc == clockwise { -1.0 } else { 1.0 };
    let square = ((rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2) / denominator).max(0.0);
    if !square.is_finite() {
        return None;
    }
    let coefficient = sign * square.sqrt();
    let cxp = coefficient * (radius_x * y1p / radius_y);
    let cyp = coefficient * -(radius_y * x1p / radius_x);
    let center = progpu_native_point {
        x: cosine_phi * cxp - sine_phi * cyp + (start.x + end.x) * 0.5,
        y: sine_phi * cxp + cosine_phi * cyp + (start.y + end.y) * 0.5,
    };
    let theta1 = ((y1p - cyp) / radius_y).atan2((x1p - cxp) / radius_x);
    let theta2 = ((-y1p - cyp) / radius_y).atan2((-x1p - cxp) / radius_x);
    let mut delta = if square == 0.0 {
        if clockwise {
            PI
        } else {
            -PI
        }
    } else {
        theta2 - theta1
    };
    if clockwise {
        if delta < 0.0 {
            delta += 2.0 * PI;
        }
    } else if delta > 0.0 {
        delta -= 2.0 * PI;
    }
    (center.x.is_finite() && center.y.is_finite() && theta1.is_finite() && delta.is_finite())
        .then_some((center, radius_x, radius_y, theta1, delta))
}

/// The cubic pieces of an arc record (at most a quarter turn each).
fn arc_to_cubics(arc: &progpu_native_path_segment, out: &mut Vec<progpu_native_path_segment>) {
    let center = arc.p2;
    let (rx, ry) = (arc.p3.x as f64, arc.p3.y as f64);
    let theta = f32::from_bits(arc.pad0) as f64;
    let sweep = f32::from_bits(arc.pad1) as f64;
    let (sine_r, cosine_r) = (f32::from_bits(arc.pad2) as f64).sin_cos();
    let pieces = ((sweep.abs() / std::f64::consts::FRAC_PI_2).ceil() as usize).max(1);
    let step = sweep / pieces as f64;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    let at = |angle: f64, scale: f64, tangent: bool| {
        let (s, c) = angle.sin_cos();
        let (ex, ey) = if tangent { (-rx * s * scale, ry * c * scale) } else { (rx * c, ry * s) };
        (ex * cosine_r - ey * sine_r, ex * sine_r + ey * cosine_r)
    };
    let mut start = arc.p0;
    for index in 0..pieces {
        let a0 = theta + step * index as f64;
        let a1 = a0 + step;
        let (x0, y0) = at(a0, 1.0, false);
        let (x1, y1) = at(a1, 1.0, false);
        let (t0x, t0y) = at(a0, k, true);
        let (t1x, t1y) = at(a1, k, true);
        let end = if index + 1 == pieces {
            arc.p1
        } else {
            progpu_native_point { x: (center.x as f64 + x1) as f32, y: (center.y as f64 + y1) as f32 }
        };
        let control1 = progpu_native_point { x: (center.x as f64 + x0 + t0x) as f32, y: (center.y as f64 + y0 + t0y) as f32 };
        let mut cubic = segment(PROGPU_NATIVE_PATH_SEGMENT_CUBIC, start, control1);
        cubic.p2 = progpu_native_point { x: (center.x as f64 + x1 - t1x) as f32, y: (center.y as f64 + y1 - t1y) as f32 };
        cubic.p3 = end;
        out.push(cubic);
        start = end;
    }
}

/// Pre-flattened contiguous stroke polylines cached on an immutable `PathData`:
/// `(flat_points, figure_spans: (point_offset, point_count, closed))`.
pub(crate) struct FlatStrokePolylines {
    pub(crate) points: Vec<progpu_native_point>,
    pub(crate) spans: Vec<(u64, u64, bool)>,
}

/// Cache key for non-dashed stroke bounds queries on an immutable `PathData`.
#[derive(Clone, Copy, PartialEq, Eq)]
struct StrokeBoundsKey {
    thickness_bits: u32,
    miter_limit_bits: u32,
    cap: u8,
    join: u8,
}

/// Analytic partial or full rounded border recognized from `CombinedGeometry(Exclude, outer, inner)`
/// when both operands are axis-aligned `RoundedRect`s with uniform positive border thickness on
/// active sides, sharp open corners on inactive sides, and concentric rounded active corners.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AnalyticRoundedBorder {
    /// Outer border bounds used to clip the extended centerline stroke when `needs_clip` is true.
    pub(crate) clip: Rect,
    /// Centerline rounded rectangle to stroke with `thickness`.
    pub(crate) stroke_rect: RoundedRect,
    /// Uniform stroke thickness of all active sides.
    pub(crate) thickness: f64,
    /// Active border sides `[left, top, right, bottom]`.
    pub(crate) active_sides: [bool; 4],
    /// Outer circular corner radii `[tl, tr, br, bl]` (`0.0` for inactive/sharp corners).
    pub(crate) outer_radii: [f64; 4],
    /// True when all four corners of `stroke_rect` share one uniform circular radius.
    pub(crate) uniform_radius: bool,
    /// True when one or more sides are inactive (zero thickness) and extended past `clip`.
    pub(crate) needs_clip: bool,
}

/// Analytic primitive shape recognized from canonical `PathData` contours so
/// `draw_geometry` and `push_geometry_clip` can bypass the PathAtlas compute rasterizer
/// and render/clip with infinite crispness at any zoom level.
#[derive(Clone, Copy, Debug)]
pub(crate) enum AnalyticShape {
    /// Axis-aligned rectangle or rounded rectangle (all four corners may have distinct radii).
    RoundedRect(RoundedRect),
    /// Axis-aligned ellipse inscribed in `rect`.
    Ellipse(Rect),
    /// Partial or full rounded border produced by `Exclude(outer_rrect, inner_rrect)`.
    RoundedBorder(AnalyticRoundedBorder),
}

/// The figures and segments of a geometry, in the query transport of the engine.
#[derive(Default)]
pub struct PathData {
    figures: Vec<progpu_native_geometry_query_figure>,
    segments: Vec<progpu_native_path_segment>,
    flags: Vec<u8>,
    fill_rule: FillRule,
    bounds_cache: std::sync::OnceLock<Rect>,
    analytic_shape_cache: std::sync::OnceLock<Option<AnalyticShape>>,
    stroke_bounds_cache: std::sync::Mutex<Option<(StrokeBoundsKey, Option<Rect>)>>,
    stroke_cache: std::sync::Mutex<Option<(u32, Option<Arc<FlatStrokePolylines>>)>>,
}

impl Clone for PathData {
    fn clone(&self) -> Self {
        let bounds_cache = std::sync::OnceLock::new();
        if let Some(b) = self.bounds_cache.get() {
            let _ = bounds_cache.set(*b);
        }
        let analytic_shape_cache = std::sync::OnceLock::new();
        if let Some(shape) = self.analytic_shape_cache.get() {
            let _ = analytic_shape_cache.set(*shape);
        }
        Self {
            figures: self.figures.clone(),
            segments: self.segments.clone(),
            flags: self.flags.clone(),
            fill_rule: self.fill_rule,
            bounds_cache,
            analytic_shape_cache,
            stroke_bounds_cache: std::sync::Mutex::new(None),
            stroke_cache: std::sync::Mutex::new(None),
        }
    }
}

impl PathData {
    /// The figures (query-figure layout).
    pub fn figures(&self) -> &[progpu_native_geometry_query_figure] {
        &self.figures
    }

    /// The canonical segments of every figure, in order.
    pub fn segments(&self) -> &[progpu_native_path_segment] {
        &self.segments
    }

    /// The fill rule.
    pub fn fill_rule(&self) -> FillRule {
        self.fill_rule
    }

    fn native_fill_rule(&self) -> u32 {
        match self.fill_rule {
            FillRule::EvenOdd => PROGPU_NATIVE_FILL_RULE_EVEN_ODD,
            FillRule::NonZero => PROGPU_NATIVE_FILL_RULE_NON_ZERO,
        }
    }

    /// The segments of the filled figures (implicitly closed contours of the fill transport).
    pub fn filled_segments(&self) -> Vec<progpu_native_path_segment> {
        let mut result = Vec::with_capacity(self.segments.len());
        for figure in self.figures.iter().filter(|figure| figure.flags & FIGURE_FILLED != 0) {
            let first = figure.first_segment as usize;
            let count = figure.segment_count as usize;
            if count == 0 {
                continue;
            }
            let slice = &self.segments[first..first + count];
            result.extend_from_slice(slice);
            // Open filled figures close implicitly from their last point back to the figure start.
            let last_end = end_point(&slice[count - 1]);
            if last_end.x != figure.start.x || last_end.y != figure.start.y {
                result.push(segment(PROGPU_NATIVE_PATH_SEGMENT_LINE, last_end, figure.start));
            }
        }
        result
    }

    /// Flattens the filled figures into device space under `transform` (`<= tolerance` px error)
    /// and clips each closed contour against `clip` via Sutherland-Hodgman. Preserves exact
    /// NonZero and EvenOdd winding for every point inside `clip`, allowing oversized zoomed paths
    /// and vector clip masks (> 4092 px) to render at full 1:1 resolution with zero atlas failure.
    pub(crate) fn clip_to_device_rect(
        &self,
        transform: &Matrix,
        clip: Rect,
        tolerance: f64,
    ) -> Option<(Vec<progpu_native_path_segment>, Rect)> {
        if !(clip.width.is_finite() && clip.height.is_finite() && clip.width > 0.0 && clip.height > 0.0) {
            return None;
        }
        let tol = tolerance.max(0.125);
        let tol_sq = tol * tol;
        let mut segments = Vec::new();
        let mut expanded = Vec::new();
        let mut contour = Vec::new();
        let mut buf_a = Vec::new();
        let mut buf_b = Vec::new();
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);

        for figure in self.figures.iter().filter(|figure| figure.flags & FIGURE_FILLED != 0) {
            let first = figure.first_segment as usize;
            let count = figure.segment_count as usize;
            if count == 0 {
                continue;
            }
            contour.clear();
            let start = transform_f64(transform, figure.start);
            if !(start.0.is_finite() && start.1.is_finite()) {
                continue;
            }
            contour.push(start);
            for raw in &self.segments[first..first + count] {
                expanded.clear();
                if raw.kind == PROGPU_NATIVE_PATH_SEGMENT_ARC {
                    arc_to_cubics(raw, &mut expanded);
                } else {
                    expanded.push(*raw);
                }
                for seg in &expanded {
                    let p0 = transform_f64(transform, seg.p0);
                    match seg.kind {
                        k if k == PROGPU_NATIVE_PATH_SEGMENT_LINE => {
                            contour.push(transform_f64(transform, seg.p1));
                        }
                        k if k == PROGPU_NATIVE_PATH_SEGMENT_QUADRATIC => {
                            let p1 = transform_f64(transform, seg.p1);
                            let p2 = transform_f64(transform, seg.p2);
                            flatten_quad_clipped(p0, p1, p2, clip, tol_sq, 0, &mut contour);
                        }
                        k if k == PROGPU_NATIVE_PATH_SEGMENT_CUBIC => {
                            let p1 = transform_f64(transform, seg.p1);
                            let p2 = transform_f64(transform, seg.p2);
                            let p3 = transform_f64(transform, seg.p3);
                            flatten_cubic_clipped(p0, p1, p2, p3, clip, tol_sq, 0, &mut contour);
                        }
                        k if k == PROGPU_NATIVE_PATH_SEGMENT_RATIONAL_QUADRATIC => {
                            let p1 = transform_f64(transform, seg.p1);
                            let p2 = transform_f64(transform, seg.p2);
                            let w1 = f64::from(f32::from_bits(seg.pad0));
                            flatten_rational_quad_clipped(p0, p1, p2, w1, clip, tol, &mut contour);
                        }
                        k if k == PROGPU_NATIVE_PATH_SEGMENT_RATIONAL_CUBIC => {
                            let p1 = transform_f64(transform, seg.p1);
                            let p2 = transform_f64(transform, seg.p2);
                            let p3 = transform_f64(transform, seg.p3);
                            let w1 = f64::from(f32::from_bits(seg.pad0));
                            let w2 = f64::from(f32::from_bits(seg.pad1));
                            flatten_rational_cubic_clipped(p0, p1, p2, p3, w1, w2, clip, tol, &mut contour);
                        }
                        _ => {
                            contour.push(transform_f64(transform, end_point(seg)));
                        }
                    }
                }
            }
            if contour.len() < 3 {
                continue;
            }
            clip_polygon_to_rect(&contour, clip, &mut buf_a, &mut buf_b);
            if buf_a.len() < 3 {
                continue;
            }
            let (mut c_min_x, mut c_min_y, mut c_max_x, mut c_max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for &(x, y) in &buf_a {
                c_min_x = c_min_x.min(x);
                c_min_y = c_min_y.min(y);
                c_max_x = c_max_x.max(x);
                c_max_y = c_max_y.max(y);
            }
            if (c_max_x - c_min_x) <= 1e-5 || (c_max_y - c_min_y) <= 1e-5 {
                continue;
            }
            min_x = min_x.min(c_min_x);
            min_y = min_y.min(c_min_y);
            max_x = max_x.max(c_max_x);
            max_y = max_y.max(c_max_y);
            let n = buf_a.len();
            for i in 0..n {
                let a = buf_a[i];
                let b = buf_a[(i + 1) % n];
                let pa = progpu_native_point { x: a.0 as f32, y: a.1 as f32 };
                let pb = progpu_native_point { x: b.0 as f32, y: b.1 as f32 };
                if pa.x != pb.x || pa.y != pb.y {
                    segments.push(segment(PROGPU_NATIVE_PATH_SEGMENT_LINE, pa, pb));
                }
            }
        }
        if segments.is_empty() || !(min_x.is_finite() && min_y.is_finite() && max_x > min_x && max_y > min_y) {
            return None;
        }
        Some((segments, Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)))
    }

    /// The data of a rectangle (one closed, filled figure).
    pub fn rectangle(rect: Rect) -> Self {
        let mut builder = PathBuilder::default();
        builder.begin_figure(Point::new(rect.x, rect.y), true);
        builder.line_to(Point::new(rect.x + rect.width, rect.y), true);
        builder.line_to(Point::new(rect.x + rect.width, rect.y + rect.height), true);
        builder.line_to(Point::new(rect.x, rect.y + rect.height), true);
        builder.end_figure(true);
        builder.finish()
    }

    /// The data of the ellipse inscribed in a rectangle (two half-turn arcs, closed and filled).
    pub fn ellipse(rect: Rect) -> Self {
        let (rx, ry) = (rect.width / 2.0, rect.height / 2.0);
        let (cx, cy) = (rect.x + rx, rect.y + ry);
        let mut builder = PathBuilder::default();
        builder.begin_figure(Point::new(cx + rx, cy), true);
        builder.arc_to(Point::new(cx - rx, cy), Size::new(rx, ry), 0.0, false, SweepDirection::Clockwise, true);
        builder.arc_to(Point::new(cx + rx, cy), Size::new(rx, ry), 0.0, false, SweepDirection::Clockwise, true);
        builder.end_figure(true);
        builder.finish()
    }

    /// The data of a line (one open, unfilled figure).
    pub fn line(from: Point, to: Point) -> Self {
        let mut builder = PathBuilder::default();
        builder.begin_figure(from, false);
        builder.line_to(to, true);
        builder.end_figure(false);
        builder.finish()
    }

    /// The figures of several geometries under one fill rule.
    pub fn group(fill_rule: FillRule, children: &[&PathData]) -> Self {
        let mut result = PathData { fill_rule, ..Default::default() };
        for child in children {
            let base = result.segments.len() as u32;
            result.figures.extend(child.figures.iter().map(|figure| progpu_native_geometry_query_figure {
                first_segment: figure.first_segment + base,
                ..*figure
            }));
            result.segments.extend_from_slice(&child.segments);
            result.flags.extend_from_slice(&child.flags);
        }
        result
    }

    /// Closed, filled polygon contours (the output of the engine's Boolean combination).
    fn polygons(points: &[progpu_native_point], offsets: &[u32]) -> Self {
        let mut result = PathData { fill_rule: FillRule::EvenOdd, ..Default::default() };
        for window in offsets.windows(2) {
            let contour = &points[window[0] as usize..window[1] as usize];
            if contour.len() < 3 {
                continue;
            }
            let first = result.segments.len() as u32;
            for (index, start) in contour.iter().enumerate() {
                let end = contour[(index + 1) % contour.len()];
                result.segments.push(segment(PROGPU_NATIVE_PATH_SEGMENT_LINE, *start, end));
                result.flags.push(SEGMENT_STROKED);
            }
            result.figures.push(progpu_native_geometry_query_figure {
                start: contour[0],
                first_segment: first,
                segment_count: contour.len() as u32,
                flags: FIGURE_CLOSED | FIGURE_FILLED,
            });
        }
        result
    }

    /// Filled contours of contiguous segments (a discontinuity begins the next contour), the
    /// output of the engine's widening.
    fn contours(segments: &[progpu_native_path_segment], fill_rule: u32) -> Self {
        let mut result = PathData {
            fill_rule: if fill_rule == PROGPU_NATIVE_FILL_RULE_EVEN_ODD { FillRule::EvenOdd } else { FillRule::NonZero },
            ..Default::default()
        };
        let mut current: Option<progpu_native_point> = None;
        for value in segments {
            let continues = current.is_some_and(|point| point.x == value.p0.x && point.y == value.p0.y);
            if !continues {
                result.figures.push(progpu_native_geometry_query_figure {
                    start: value.p0,
                    first_segment: result.segments.len() as u32,
                    segment_count: 0,
                    flags: FIGURE_CLOSED | FIGURE_FILLED,
                });
            }
            result.segments.push(*value);
            result.flags.push(SEGMENT_STROKED);
            result.figures.last_mut().unwrap().segment_count += 1;
            current = Some(end_point(value));
        }
        result
    }

    /// The data with every point transformed (arcs become cubics: a transformed arc is not in
    /// general one).
    pub fn transformed(&self, matrix: &Matrix) -> Self {
        let map = |value: progpu_native_point| point(matrix.transform(Point::new(value.x as f64, value.y as f64)));
        let mut result = PathData { fill_rule: self.fill_rule, ..Default::default() };
        let mut pieces = Vec::new();
        for figure in &self.figures {
            let first = result.segments.len() as u32;
            let source = &self.segments[figure.first_segment as usize..(figure.first_segment + figure.segment_count) as usize];
            let flags = &self.flags[figure.first_segment as usize..(figure.first_segment + figure.segment_count) as usize];
            for (value, flag) in source.iter().zip(flags) {
                pieces.clear();
                if value.kind == PROGPU_NATIVE_PATH_SEGMENT_ARC {
                    arc_to_cubics(value, &mut pieces);
                } else {
                    pieces.push(*value);
                }
                for piece in &pieces {
                    let mut mapped = *piece;
                    mapped.p0 = map(piece.p0);
                    mapped.p1 = map(piece.p1);
                    if piece.kind != PROGPU_NATIVE_PATH_SEGMENT_LINE {
                        mapped.p2 = map(piece.p2);
                    }
                    if piece.kind == PROGPU_NATIVE_PATH_SEGMENT_CUBIC || piece.kind == PROGPU_NATIVE_PATH_SEGMENT_RATIONAL_CUBIC {
                        mapped.p3 = map(piece.p3);
                    }
                    result.segments.push(mapped);
                    result.flags.push(*flag);
                }
            }
            result.figures.push(progpu_native_geometry_query_figure {
                start: map(figure.start),
                first_segment: first,
                segment_count: result.segments.len() as u32 - first,
                flags: figure.flags,
            });
        }
        result
    }

    /// Pure-Rust exact bounding box when every segment is a finite straight line segment.
    /// Returns `None` when any segment is curved/arc or non-finite so the native engine answers.
    fn fast_line_bounds(&self) -> Option<Rect> {
        if self.figures.is_empty() {
            return Some(Rect::default());
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut include = |p: progpu_native_point| -> bool {
            if !p.x.is_finite() || !p.y.is_finite() {
                return false;
            }
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
            true
        };
        for figure in &self.figures {
            if !include(figure.start) {
                return None;
            }
            let first = figure.first_segment as usize;
            let end = first.checked_add(figure.segment_count as usize)?;
            let segs = self.segments.get(first..end)?;
            for seg in segs {
                if seg.kind != PROGPU_NATIVE_PATH_SEGMENT_LINE {
                    return None;
                }
                if !include(seg.p0) || !include(seg.p1) {
                    return None;
                }
            }
        }
        let width = max_x - min_x;
        let height = max_y - min_y;
        if min_x.is_finite() && min_y.is_finite() && width.is_finite() && height.is_finite() && width >= 0.0 && height >= 0.0 {
            Some(Rect::new(min_x as f64, min_y as f64, width as f64, height as f64))
        } else {
            None
        }
    }

    /// Returns the recognized analytic primitive (axis-aligned rectangle, rounded rectangle,
    /// or ellipse) if this path's single closed filled contour matches one exactly. Cached
    /// once per immutable `PathData`.
    pub(crate) fn analytic_shape(&self) -> Option<AnalyticShape> {
        *self.analytic_shape_cache.get_or_init(|| self.detect_analytic_shape())
    }

    fn detect_analytic_shape(&self) -> Option<AnalyticShape> {
        if self.figures.len() != 1 {
            return None;
        }
        let figure = &self.figures[0];
        if figure.flags & FIGURE_FILLED == 0 || figure.segment_count < 2 || figure.segment_count > 12 {
            return None;
        }
        let first = figure.first_segment as usize;
        let count = figure.segment_count as usize;
        let end = first.checked_add(count)?;
        let segs = self.segments.get(first..end)?;
        let flags = self.flags.get(first..end)?;

        const DEGEN_EPS: f64 = 1e-4;
        const CONT_EPS: f64 = 1e-2;
        const KAPPA: f64 = 0.5522847498307936;

        let finite_pt = |p: progpu_native_point| p.x.is_finite() && p.y.is_finite();
        let dist = |a: progpu_native_point, b: progpu_native_point| ((a.x - b.x) as f64).hypot((a.y - b.y) as f64);

        let mut clean: Vec<progpu_native_path_segment> = Vec::with_capacity(count + 1);
        for (seg, &flag) in segs.iter().zip(flags.iter()) {
            if flag & SEGMENT_STROKED == 0 {
                return None;
            }
            match seg.kind as i32 {
                k if k == PROGPU_NATIVE_PATH_SEGMENT_LINE as i32 => {
                    if !finite_pt(seg.p0) || !finite_pt(seg.p1) {
                        return None;
                    }
                    if dist(seg.p0, seg.p1) > DEGEN_EPS {
                        clean.push(*seg);
                    }
                }
                k if k == PROGPU_NATIVE_PATH_SEGMENT_CUBIC as i32 => {
                    if !finite_pt(seg.p0) || !finite_pt(seg.p1) || !finite_pt(seg.p2) || !finite_pt(seg.p3) {
                        return None;
                    }
                    if dist(seg.p0, seg.p1) > DEGEN_EPS
                        || dist(seg.p0, seg.p2) > DEGEN_EPS
                        || dist(seg.p0, seg.p3) > DEGEN_EPS
                    {
                        clean.push(*seg);
                    }
                }
                k if k == PROGPU_NATIVE_PATH_SEGMENT_ARC as i32 => {
                    if !finite_pt(seg.p0) || !finite_pt(seg.p1) || !finite_pt(seg.p2) || !finite_pt(seg.p3) {
                        return None;
                    }
                    let sweep = f32::from_bits(seg.pad1);
                    if !sweep.is_finite() {
                        return None;
                    }
                    if dist(seg.p0, seg.p1) > DEGEN_EPS || sweep.abs() as f64 > DEGEN_EPS {
                        clean.push(*seg);
                    }
                }
                _ => return None,
            }
        }
        if clean.len() < 2 {
            return None;
        }
        for pair in clean.windows(2) {
            if dist(end_point(&pair[0]), pair[1].p0) > CONT_EPS {
                return None;
            }
        }
        let last_end = end_point(clean.last()?);
        let first_start = clean[0].p0;
        if dist(last_end, first_start) > CONT_EPS {
            clean.push(segment(PROGPU_NATIVE_PATH_SEGMENT_LINE, last_end, first_start));
        }
        if clean.len() < 2 || clean.len() > 8 {
            return None;
        }

        if clean.len() == 2
            && clean[0].kind == PROGPU_NATIVE_PATH_SEGMENT_ARC
            && clean[1].kind == PROGPU_NATIVE_PATH_SEGMENT_ARC
        {
            let arc_axes = |arc: &progpu_native_path_segment| -> Option<(f64, f64, f64, f64, f64)> {
                let rot = f32::from_bits(arc.pad2) as f64;
                let sweep = f32::from_bits(arc.pad1) as f64;
                if !rot.is_finite() || !sweep.is_finite() {
                    return None;
                }
                let (rx, ry) = if rot.sin().abs() <= 1e-3 {
                    (arc.p3.x as f64, arc.p3.y as f64)
                } else if rot.cos().abs() <= 1e-3 {
                    (arc.p3.y as f64, arc.p3.x as f64)
                } else {
                    return None;
                };
                if rx > DEGEN_EPS && ry > DEGEN_EPS {
                    Some((arc.p2.x as f64, arc.p2.y as f64, rx, ry, sweep))
                } else {
                    None
                }
            };
            if let (Some((cx0, cy0, rx0, ry0, s0)), Some((cx1, cy1, rx1, ry1, s1))) =
                (arc_axes(&clean[0]), arc_axes(&clean[1]))
            {
                let tol = (rx0.max(ry0) * 1e-3).max(1e-2);
                if (cx0 - cx1).abs() <= tol
                    && (cy0 - cy1).abs() <= tol
                    && (rx0 - rx1).abs() <= tol
                    && (ry0 - ry1).abs() <= tol
                    && s0 * s1 > 0.0
                    && (s0.abs() - std::f64::consts::PI).abs() <= 2e-2
                    && (s1.abs() - std::f64::consts::PI).abs() <= 2e-2
                {
                    return Some(AnalyticShape::Ellipse(Rect::new(cx0 - rx0, cy0 - ry0, 2.0 * rx0, 2.0 * ry0)));
                }
            }
            return None;
        }

        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for seg in &clean {
            let p0 = seg.p0;
            let p1 = end_point(seg);
            min_x = min_x.min(p0.x as f64).min(p1.x as f64);
            min_y = min_y.min(p0.y as f64).min(p1.y as f64);
            max_x = max_x.max(p0.x as f64).max(p1.x as f64);
            max_y = max_y.max(p0.y as f64).max(p1.y as f64);
        }
        let w = max_x - min_x;
        let h = max_y - min_y;
        if !(w > 1e-3 && h > 1e-3 && w.is_finite() && h.is_finite()) {
            return None;
        }
        let tol = (w.max(h) * 2e-4).max(1e-3);

        let mut line_len = [0.0f64; 4];
        let mut line_seen = [false; 4];
        let mut radii = [Vector::ZERO; 4];
        let mut corner_seen = [false; 4];
        let mut dir: i8 = 0;

        let check_dir = |dir: &mut i8, d: i8| -> bool {
            if *dir == 0 {
                *dir = d;
                true
            } else {
                *dir == d
            }
        };

        for seg in &clean {
            let ax = seg.p0.x as f64;
            let ay = seg.p0.y as f64;
            let ep = end_point(seg);
            let bx = ep.x as f64;
            let by = ep.y as f64;
            if seg.kind == PROGPU_NATIVE_PATH_SEGMENT_LINE {
                let (side, seg_dir, len) = if (ay - min_y).abs() <= tol && (by - min_y).abs() <= tol {
                    (0usize, if bx > ax { 1i8 } else { -1i8 }, (bx - ax).abs())
                } else if (ax - max_x).abs() <= tol && (bx - max_x).abs() <= tol {
                    (1usize, if by > ay { 1i8 } else { -1i8 }, (by - ay).abs())
                } else if (ay - max_y).abs() <= tol && (by - max_y).abs() <= tol {
                    (2usize, if bx < ax { 1i8 } else { -1i8 }, (bx - ax).abs())
                } else if (ax - min_x).abs() <= tol && (bx - min_x).abs() <= tol {
                    (3usize, if by < ay { 1i8 } else { -1i8 }, (by - ay).abs())
                } else {
                    return None;
                };
                if line_seen[side] || !check_dir(&mut dir, seg_dir) {
                    return None;
                }
                line_seen[side] = true;
                line_len[side] = len;
            } else {
                let on_top = |y: f64| (y - min_y).abs() <= tol;
                let on_right = |x: f64| (x - max_x).abs() <= tol;
                let on_bottom = |y: f64| (y - max_y).abs() <= tol;
                let on_left = |x: f64| (x - min_x).abs() <= tol;

                let matched = if on_top(ay) && on_right(bx) && ax < max_x - tol && by > min_y + tol {
                    Some((1usize, max_x, min_y, 1i8))
                } else if on_right(ax) && on_top(by) && ay > min_y + tol && bx < max_x - tol {
                    Some((1usize, max_x, min_y, -1i8))
                } else if on_right(ax) && on_bottom(by) && ay < max_y - tol && bx < max_x - tol {
                    Some((2usize, max_x, max_y, 1i8))
                } else if on_bottom(ay) && on_right(bx) && ax < max_x - tol && by < max_y - tol {
                    Some((2usize, max_x, max_y, -1i8))
                } else if on_bottom(ay) && on_left(bx) && ax > min_x + tol && by < max_y - tol {
                    Some((3usize, min_x, max_y, 1i8))
                } else if on_left(ax) && on_bottom(by) && ay < max_y - tol && bx > min_x + tol {
                    Some((3usize, min_x, max_y, -1i8))
                } else if on_left(ax) && on_top(by) && ay > min_y + tol && bx > min_x + tol {
                    Some((0usize, min_x, min_y, 1i8))
                } else if on_top(ay) && on_left(bx) && ax > min_x + tol && by > min_y + tol {
                    Some((0usize, min_x, min_y, -1i8))
                } else {
                    None
                };
                let (corner, cx_box, cy_box, seg_dir) = matched?;
                if corner_seen[corner] || !check_dir(&mut dir, seg_dir) {
                    return None;
                }
                let rx = (ax - bx).abs();
                let ry = (ay - by).abs();
                if rx <= tol || ry <= tol || rx > w + tol || ry > h + tol {
                    return None;
                }
                let curve_tol = (rx.max(ry) * 5e-3).max(tol * 2.0);
                if seg.kind == PROGPU_NATIVE_PATH_SEGMENT_CUBIC {
                    let exp_p1x = ax + KAPPA * (cx_box - ax);
                    let exp_p1y = ay + KAPPA * (cy_box - ay);
                    let exp_p2x = bx + KAPPA * (cx_box - bx);
                    let exp_p2y = by + KAPPA * (cy_box - by);
                    if (seg.p1.x as f64 - exp_p1x).hypot(seg.p1.y as f64 - exp_p1y) > curve_tol
                        || (seg.p2.x as f64 - exp_p2x).hypot(seg.p2.y as f64 - exp_p2y) > curve_tol
                    {
                        return None;
                    }
                } else {
                    let rot = f32::from_bits(seg.pad2) as f64;
                    let sweep = f32::from_bits(seg.pad1) as f64;
                    if !rot.is_finite() || !sweep.is_finite() {
                        return None;
                    }
                    let (arx, ary) = if rot.sin().abs() <= 1e-3 {
                        (seg.p3.x as f64, seg.p3.y as f64)
                    } else if rot.cos().abs() <= 1e-3 {
                        (seg.p3.y as f64, seg.p3.x as f64)
                    } else {
                        return None;
                    };
                    if (sweep.abs() - std::f64::consts::FRAC_PI_2).abs() > 2e-2
                        || (sweep > 0.0) != (seg_dir > 0)
                        || (arx - rx).abs() > curve_tol
                        || (ary - ry).abs() > curve_tol
                    {
                        return None;
                    }
                    let exp_cx = if cx_box == min_x { min_x + rx } else { max_x - rx };
                    let exp_cy = if cy_box == min_y { min_y + ry } else { max_y - ry };
                    if (seg.p2.x as f64 - exp_cx).hypot(seg.p2.y as f64 - exp_cy) > curve_tol {
                        return None;
                    }
                }
                corner_seen[corner] = true;
                radii[corner] = Vector::new(rx, ry);
            }
        }

        let side_tol = tol * 4.0;
        if (radii[0].x + line_len[0] + radii[1].x - w).abs() > side_tol
            || (radii[1].y + line_len[1] + radii[2].y - h).abs() > side_tol
            || (radii[2].x + line_len[2] + radii[3].x - w).abs() > side_tol
            || (radii[3].y + line_len[3] + radii[0].y - h).abs() > side_tol
        {
            return None;
        }

        let rect = Rect::new(min_x, min_y, w, h);
        if !line_seen.iter().any(|&s| s)
            && corner_seen.iter().all(|&c| c)
            && radii.iter().all(|r| (r.x - w * 0.5).abs() <= side_tol && (r.y - h * 0.5).abs() <= side_tol)
        {
            return Some(AnalyticShape::Ellipse(rect));
        }

        Some(AnalyticShape::RoundedRect(RoundedRect {
            rect,
            radii_top_left: radii[0],
            radii_top_right: radii[1],
            radii_bottom_right: radii[2],
            radii_bottom_left: radii[3],
        }))
    }

    /// Recognizes a concentric partial or full rounded border (`Exclude(outer, inner)`).
    fn detect_rounded_border(outer: RoundedRect, inner: RoundedRect) -> Option<AnalyticRoundedBorder> {
        let o = outer.rect;
        let i = inner.rect;
        if !(o.x.is_finite()
            && o.y.is_finite()
            && o.width.is_finite()
            && o.height.is_finite()
            && i.x.is_finite()
            && i.y.is_finite()
            && i.width.is_finite()
            && i.height.is_finite()
            && o.width > 1e-3
            && o.height > 1e-3
            && i.width > 1e-3
            && i.height > 1e-3)
        {
            return None;
        }
        let side_t = [
            i.x - o.x,
            i.y - o.y,
            (o.x + o.width) - (i.x + i.width),
            (o.y + o.height) - (i.y + i.height),
        ];
        let mut thickness = 0.0f64;
        for &s in &side_t {
            if !s.is_finite() || s < -1e-3 {
                return None;
            }
            if s > 1e-3 {
                thickness = thickness.max(s);
            }
        }
        if thickness <= 1e-3 {
            return None;
        }
        let t_tol = (thickness * 2e-3).max(2e-3);
        let mut active = [false; 4];
        for (idx, &s) in side_t.iter().enumerate() {
            if s <= t_tol {
                active[idx] = false;
            } else if (s - thickness).abs() <= t_tol {
                active[idx] = true;
            } else {
                return None;
            }
        }
        let [al, at, ar, ab] = active;
        if !(al || at || ar || ab) {
            return None;
        }
        let corner_specs = [
            (outer.radii_top_left, inner.radii_top_left, al, at),
            (outer.radii_top_right, inner.radii_top_right, ar, at),
            (outer.radii_bottom_right, inner.radii_bottom_right, ar, ab),
            (outer.radii_bottom_left, inner.radii_bottom_left, al, ab),
        ];
        let half_t = thickness * 0.5;
        let mut active_radii = [None::<f64>; 4];
        let mut max_r = 0.0f64;
        let mut any_rounded = false;
        for (idx, (ov, iv, sx, sy)) in corner_specs.into_iter().enumerate() {
            let r_tol = (ov.x.max(ov.y).max(thickness) * 5e-3).max(5e-3);
            if (ov.x - ov.y).abs() > r_tol || (iv.x - iv.y).abs() > r_tol {
                return None;
            }
            let r_out = 0.5 * (ov.x + ov.y);
            let r_in = 0.5 * (iv.x + iv.y);
            if !sx || !sy {
                if r_out > r_tol || r_in > r_tol {
                    return None;
                }
            } else {
                if r_out <= half_t + 1e-3 {
                    return None;
                }
                let r_mid = r_out - half_t;
                let exp_r_in = (r_mid - half_t).max(0.0);
                if (r_in - exp_r_in).abs() > r_tol {
                    return None;
                }
                active_radii[idx] = Some(r_mid);
                max_r = max_r.max(r_mid);
                any_rounded = true;
            }
        }
        if !any_rounded {
            return None;
        }
        let first_r = active_radii.iter().copied().flatten().next()?;
        let uniform_tol = (first_r * 2e-3).max(2e-3);
        let uniform_radius = active_radii
            .iter()
            .copied()
            .flatten()
            .all(|r| (r - first_r).abs() <= uniform_tol);

        let needs_clip = !(al && at && ar && ab);
        let pad = max_r + thickness + 4.0;
        let left = if al { o.x + half_t } else { o.x - pad };
        let top = if at { o.y + half_t } else { o.y - pad };
        let right = if ar { o.x + o.width - half_t } else { o.x + o.width + pad };
        let bottom = if ab { o.y + o.height - half_t } else { o.y + o.height + pad };
        let sw = right - left;
        let sh = bottom - top;
        if !(sw > 1e-3 && sh > 1e-3 && sw.is_finite() && sh.is_finite()) {
            return None;
        }
        if max_r > sw.min(sh) * 0.5 - 1e-3 {
            return None;
        }
        let corner_r = |idx: usize| -> Vector {
            let r = if uniform_radius {
                first_r
            } else {
                active_radii[idx].unwrap_or(0.0)
            };
            Vector::new(r, r)
        };
        let stroke_rect = RoundedRect {
            rect: Rect::new(left, top, sw, sh),
            radii_top_left: corner_r(0),
            radii_top_right: corner_r(1),
            radii_bottom_right: corner_r(2),
            radii_bottom_left: corner_r(3),
        };
        let outer_radii = [
            active_radii[0].map_or(0.0, |r| r + half_t),
            active_radii[1].map_or(0.0, |r| r + half_t),
            active_radii[2].map_or(0.0, |r| r + half_t),
            active_radii[3].map_or(0.0, |r| r + half_t),
        ];
        Some(AnalyticRoundedBorder {
            clip: o,
            stroke_rect,
            thickness,
            active_sides: active,
            outer_radii,
            uniform_radius,
            needs_clip,
        })
    }

    /// The tight bounds of the geometry (every figure's start point included).
    pub fn bounds(&self) -> Rect {
        *self.bounds_cache.get_or_init(|| {
            if let Some(fast) = self.fast_line_bounds() {
                return fast;
            }
            let figs = ng_figures(&self.figures);
            let segs = ng_segments(&self.segments);
            match progpu::native_geometry::geometry_bounds(&figs, &segs, &self.flags, None) {
                Ok(Some(b)) => Rect::new(b.x as f64, b.y as f64, b.width as f64, b.height as f64),
                _ => Rect::default(),
            }
        })
    }

    /// Pure-Rust exact analytical stroke bounds for non-dashed straight-line polylines
    /// (all stroked segments non-degenerate). Avoids full CPU path widening (`path_widen`)
    /// when computing render/clip bounds for polylines such as sparklines.
    fn fast_line_stroke_bounds(&self, thickness: f64, miter_limit: f64, cap: PenLineCap, join: PenLineJoin) -> Option<Option<Rect>> {
        if !(thickness > 0.0 && thickness.is_finite() && miter_limit.is_finite()) {
            return None;
        }
        if self.figures.is_empty() {
            return Some(None);
        }
        let h = thickness * 0.5;
        let miter_limit = miter_limit.max(1.0);
        struct BoundsAcc {
            min_x: f64,
            min_y: f64,
            max_x: f64,
            max_y: f64,
            any: bool,
        }
        impl BoundsAcc {
            #[inline]
            fn include(&mut self, x: f64, y: f64) {
                self.min_x = self.min_x.min(x);
                self.min_y = self.min_y.min(y);
                self.max_x = self.max_x.max(x);
                self.max_y = self.max_y.max(y);
                self.any = true;
            }
        }
        let mut acc = BoundsAcc {
            min_x: f64::INFINITY,
            min_y: f64::INFINITY,
            max_x: f64::NEG_INFINITY,
            max_y: f64::NEG_INFINITY,
            any: false,
        };

        let include_cap = |acc: &mut BoundsAcc, px: f64, py: f64, dx: f64, dy: f64, nx: f64, ny: f64| {
            match cap {
                PenLineCap::Flat => {}
                PenLineCap::Square => {
                    let tip_x = px + h * dx;
                    let tip_y = py + h * dy;
                    acc.include(tip_x + h * nx, tip_y + h * ny);
                    acc.include(tip_x - h * nx, tip_y - h * ny);
                }
                PenLineCap::Round => {
                    // Exact AABB of the semicircle of radius `h` centered at `(px, py)`
                    // in the half-plane `u · d >= 0`.
                    if dx >= 0.0 {
                        acc.include(px + h, py);
                    }
                    if dx <= 0.0 {
                        acc.include(px - h, py);
                    }
                    if dy >= 0.0 {
                        acc.include(px, py + h);
                    }
                    if dy <= 0.0 {
                        acc.include(px, py - h);
                    }
                }
            }
        };

        let include_join = |acc: &mut BoundsAcc, vx: f64, vy: f64, t_in: (f64, f64), t_out: (f64, f64)| {
            let cross = t_in.0 * t_out.1 - t_in.1 * t_out.0;
            let dot = t_in.0 * t_out.0 + t_in.1 * t_out.1;
            match join {
                PenLineJoin::Bevel => {}
                PenLineJoin::Round => {
                    if cross.abs() < 1e-9 && dot > 0.0 {
                        return;
                    }
                    // Outer normal points away from the bend: `-n` for right turn (`cross > 0`), `+n` for left turn.
                    let s = if cross > 0.0 { -1.0 } else { 1.0 };
                    let o_in = (-s * t_in.1, s * t_in.0);
                    let o_out = (-s * t_out.1, s * t_out.0);
                    let o_cross = o_in.0 * o_out.1 - o_in.1 * o_out.0;
                    // Check the 4 cardinal directions on the circular join arc from `o_in` to `o_out`.
                    if o_cross.abs() < 1e-12 {
                        // 180-degree reversal: semicircular cap in direction `+t_in`.
                        if t_in.0 >= 0.0 { acc.include(vx + h, vy); }
                        if t_in.0 <= 0.0 { acc.include(vx - h, vy); }
                        if t_in.1 >= 0.0 { acc.include(vx, vy + h); }
                        if t_in.1 <= 0.0 { acc.include(vx, vy - h); }
                    } else {
                        let sign = o_cross.signum();
                        for (ex, ey) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                            let c1 = (o_in.0 * ey - o_in.1 * ex) * sign;
                            let c2 = (ex * o_out.1 - ey * o_out.0) * sign;
                            if c1 >= 0.0 && c2 >= 0.0 {
                                acc.include(vx + h * ex, vy + h * ey);
                            }
                        }
                    }
                }
                PenLineJoin::Miter => {
                    if cross.abs() < 1e-9 {
                        return;
                    }
                    let denom = 1.0 + dot;
                    if denom <= 1e-9 {
                        return;
                    }
                    // Miter-or-bevel: emit the miter point iff `miter_length / half_width <= miter_limit`,
                    // i.e. `1 / sqrt(denom / 2) <= miter_limit` <=> `2 <= denom * miter_limit^2`.
                    if 2.0 <= denom * miter_limit * miter_limit {
                        let s = if cross > 0.0 { -1.0 } else { 1.0 };
                        let o_in = (-s * t_in.1, s * t_in.0);
                        let o_out = (-s * t_out.1, s * t_out.0);
                        let scale = h / denom;
                        acc.include(vx + scale * (o_in.0 + o_out.0), vy + scale * (o_in.1 + o_out.1));
                    }
                }
            }
        };

        for figure in &self.figures {
            let first = figure.first_segment as usize;
            let count = figure.segment_count as usize;
            if count == 0 {
                // Degenerate zero-segment figures may emit caps in native widener; fall back safely.
                return None;
            }
            let end = first.checked_add(count)?;
            let segs = self.segments.get(first..end)?;
            let flags = self.flags.get(first..end)?;
            let closed = figure.flags & FIGURE_CLOSED != 0;

            let mut first_tangent: Option<(f64, f64, f64, f64)> = None;
            let mut prev_tangent: Option<(f64, f64, f64, f64)> = None;
            let mut start_pt: Option<(f64, f64)> = None;
            let mut end_pt: Option<(f64, f64)> = None;

            for (seg, &flag) in segs.iter().zip(flags.iter()) {
                if seg.kind != PROGPU_NATIVE_PATH_SEGMENT_LINE {
                    return None;
                }
                if flag & SEGMENT_STROKED == 0 {
                    // Mixed stroked/unstroked figures are rare; fall back to native widener.
                    return None;
                }
                let (ax, ay) = (f64::from(seg.p0.x), f64::from(seg.p0.y));
                let (bx, by) = (f64::from(seg.p1.x), f64::from(seg.p1.y));
                if !(ax.is_finite() && ay.is_finite() && bx.is_finite() && by.is_finite()) {
                    return None;
                }
                let dx = bx - ax;
                let dy = by - ay;
                let len_sq = dx * dx + dy * dy;
                if len_sq <= 1e-12 {
                    // Zero-length segment: fall back to native widener for exact cap/join rules.
                    return None;
                }
                let inv_len = len_sq.sqrt().recip();
                let tx = dx * inv_len;
                let ty = dy * inv_len;
                let nx = -ty;
                let ny = tx;

                // Segment body rectangle corners.
                acc.include(ax + h * nx, ay + h * ny);
                acc.include(ax - h * nx, ay - h * ny);
                acc.include(bx + h * nx, by + h * ny);
                acc.include(bx - h * nx, by - h * ny);

                if let Some((ptx, pty, _, _)) = prev_tangent {
                    // Verify continuity with previous segment endpoint.
                    if let Some((ex, ey)) = end_pt {
                        if (ex - ax).abs() > 1e-4 || (ey - ay).abs() > 1e-4 {
                            return None;
                        }
                    }
                    include_join(&mut acc, ax, ay, (ptx, pty), (tx, ty));
                } else {
                    first_tangent = Some((tx, ty, nx, ny));
                    start_pt = Some((ax, ay));
                }
                prev_tangent = Some((tx, ty, nx, ny));
                end_pt = Some((bx, by));
            }

            if let (Some((ftx, fty, fnx, fny)), Some((ltx, lty, lnx, lny)), Some((sx, sy)), Some((ex, ey))) =
                (first_tangent, prev_tangent, start_pt, end_pt)
            {
                if closed {
                    if (ex - sx).abs() <= 1e-4 && (ey - sy).abs() <= 1e-4 {
                        include_join(&mut acc, sx, sy, (ltx, lty), (ftx, fty));
                    } else {
                        return None;
                    }
                } else {
                    include_cap(&mut acc, sx, sy, -ftx, -fty, fnx, fny);
                    include_cap(&mut acc, ex, ey, ltx, lty, lnx, lny);
                }
            }
        }

        if !acc.any {
            return Some(None);
        }
        let width = acc.max_x - acc.min_x;
        let height = acc.max_y - acc.min_y;
        if acc.min_x.is_finite() && acc.min_y.is_finite() && width.is_finite() && height.is_finite() && width >= 0.0 && height >= 0.0 {
            Some(Some(Rect::new(acc.min_x, acc.min_y, width, height)))
        } else {
            None
        }
    }

    /// Cached stroke render bounds for `pen`, using the pure-Rust analytical fast path when
    /// applicable and caching the result per `(PathData, pen)` so repeated compositor queries
    /// (`computed_properties` + `range_bounds`) never re-run stroke widening.
    pub(crate) fn stroke_bounds(&self, pen: &dyn IPen) -> Option<Rect> {
        let thickness = pen.thickness().max(0.0);
        if thickness <= 0.0 {
            return None;
        }
        let has_dashes = pen
            .dash_style()
            .and_then(|s| s.dashes())
            .is_some_and(|d| d.iter().any(|&v| v > 0.0));
        if has_dashes {
            return self.stroke_query(pen, None).0;
        }
        let cap = pen.line_cap();
        let join = pen.line_join();
        let miter_limit = pen.miter_limit().max(1.0);
        let key = StrokeBoundsKey {
            thickness_bits: (thickness as f32).to_bits(),
            miter_limit_bits: (miter_limit as f32).to_bits(),
            cap: cap as u8,
            join: join as u8,
        };
        if let Ok(guard) = self.stroke_bounds_cache.lock() {
            if let Some((cached_key, cached_rect)) = *guard {
                if cached_key == key {
                    return cached_rect;
                }
            }
        }
        let computed = match self.fast_line_stroke_bounds(thickness, miter_limit, cap, join) {
            Some(rect) => rect,
            None => self.stroke_query(pen, None).0,
        };
        if let Ok(mut guard) = self.stroke_bounds_cache.lock() {
            *guard = Some((key, computed));
        }
        computed
    }

    /// The stroke query of the engine: the bounds of the stroke (`point` none) or whether the
    /// stroke contains a point.
    fn stroke_query(&self, pen: &dyn IPen, point_query: Option<Point>) -> (Option<Rect>, bool) {
        let (npen, dashes) = native_pen(pen);
        let figs = ng_figures(&self.figures);
        let segs = ng_segments(&self.segments);
        let qpt = point_query.map(|p| progpu::native_geometry::Point {
            x: p.x as f32,
            y: p.y as f32,
        });
        match progpu::native_geometry::geometry_stroke_query(
            &figs,
            &segs,
            &self.flags,
            ng_pen(npen),
            &dashes,
            None,
            qpt,
            TOLERANCE,
        ) {
            Ok(progpu::native_geometry::GeometryStrokeQueryResult::Bounds(Some(b))) => (
                Some(Rect::new(b.x as f64, b.y as f64, b.width as f64, b.height as f64)),
                false,
            ),
            Ok(progpu::native_geometry::GeometryStrokeQueryResult::Bounds(None)) => (None, false),
            Ok(progpu::native_geometry::GeometryStrokeQueryResult::Contains(c)) => (None, c),
            Err(_) => (None, false),
        }
    }

    /// Whether the fill contains a point.
    pub fn fill_contains(&self, value: Point) -> bool {
        let filled = ng_segments(&self.filled_segments());
        let query = progpu::native_geometry::Point {
            x: value.x as f32,
            y: value.y as f32,
        };
        progpu::native_geometry::geometry_fill_contains(
            &filled,
            self.native_fill_rule(),
            query,
            TOLERANCE,
        )
        .unwrap_or(false)
    }

    /// The relation of this fill to another.
    pub fn relation(&self, other: &PathData) -> IntersectionResult {
        let first = ng_segments(&self.filled_segments());
        let second = ng_segments(&other.filled_segments());
        match progpu::native_geometry::geometry_compare_fill(
            &first,
            self.native_fill_rule(),
            &second,
            other.native_fill_rule(),
            TOLERANCE,
        ) {
            Ok(progpu::native_geometry::NativeGeometryRelation::Disjoint) => IntersectionResult::Empty,
            Ok(progpu::native_geometry::NativeGeometryRelation::Contains) => {
                IntersectionResult::FullyInside
            }
            Ok(progpu::native_geometry::NativeGeometryRelation::IsContained) => {
                IntersectionResult::FullyContains
            }
            Ok(progpu::native_geometry::NativeGeometryRelation::Overlap) => {
                IntersectionResult::Intersects
            }
            Err(_) => IntersectionResult::NotCalculated,
        }
    }

    /// The Boolean combination of two fills.
    pub fn combine(&self, other: &PathData, mode: GeometryCombineMode) -> Option<PathData> {
        let rounded_border = if mode == GeometryCombineMode::Exclude {
            match (self.analytic_shape(), other.analytic_shape()) {
                (Some(AnalyticShape::RoundedRect(outer)), Some(AnalyticShape::RoundedRect(inner))) => {
                    Self::detect_rounded_border(outer, inner)
                }
                _ => None,
            }
        } else {
            None
        };
        let first = ng_segments(&self.filled_segments());
        let second = ng_segments(&other.filled_segments());
        let Ok(outline) = progpu::native_geometry::geometry_combine(
            &first,
            self.native_fill_rule(),
            &second,
            other.native_fill_rule(),
            mode as u32,
            TOLERANCE,
        ) else {
            return if mode == GeometryCombineMode::Exclude { self.without_nested(other) } else { None };
        };
        let pts: Vec<progpu_native_point> = outline
            .points()
            .iter()
            .map(|p| progpu_native_point { x: p.x, y: p.y })
            .collect();
        let result = PathData::polygons(&pts, outline.contour_offsets());
        if let Some(border) = rounded_border {
            let _ = result.analytic_shape_cache.set(Some(AnalyticShape::RoundedBorder(border)));
        }
        Some(result)
    }

    /// `self` without `other`, where both are rounded rectangles and `other` lies in `self`: the
    /// edges of both, filled by the even-odd rule.
    ///
    /// The engine has no answer for two rounded corners that touch without crossing where the
    /// rectangle is long: with a border of 1 on the left only, the left corners of `(10, 10)` and
    /// `(9, 10)` meet in one point, and from a height of about 1,330 on the combination failed.
    fn without_nested(&self, other: &PathData) -> Option<PathData> {
        match (self.analytic_shape(), other.analytic_shape()) {
            (Some(AnalyticShape::RoundedRect(outer)), Some(AnalyticShape::RoundedRect(inner))) if Self::nests(&outer, &inner) => {
                Some(PathData::group(FillRule::EvenOdd, &[self, other]))
            }
            _ => None,
        }
    }

    /// Whether the rounded rectangle `inner` lies in `outer`. A corner of it does when its radii are
    /// those of the outer one less the gap between them, or larger.
    fn nests(outer: &RoundedRect, inner: &RoundedRect) -> bool {
        const SLACK: f64 = 1e-3;
        let (o, i) = (outer.rect, inner.rect);
        let (left, top) = (i.x - o.x, i.y - o.y);
        let (right, bottom) = (o.x + o.width - i.x - i.width, o.y + o.height - i.y - i.height);
        [left, top, right, bottom].into_iter().all(|gap| gap >= -SLACK)
            && [
                (outer.radii_top_left, inner.radii_top_left, left, top),
                (outer.radii_top_right, inner.radii_top_right, right, top),
                (outer.radii_bottom_right, inner.radii_bottom_right, right, bottom),
                (outer.radii_bottom_left, inner.radii_bottom_left, left, bottom),
            ]
            .into_iter()
            .all(|(out, own, dx, dy)| own.x + SLACK >= out.x - dx && own.y + SLACK >= out.y - dy)
    }

    /// The stroked figures as polylines for the engine's stroke batch (`draw_strokes`): the
    /// points of each figure and whether it is closed (its last point not repeating its first).
    /// Quadratic and cubic segments are flattened to within `tolerance` (in the coordinates of
    /// the data). None where a figure has an arc, a rational segment or a segment that is not
    /// stroked: those are widened (`widen`).
    pub fn stroke_polylines(&self, tolerance: f64) -> Option<Vec<(Vec<progpu_native_point>, bool)>> {
        let tolerance = tolerance.max(1.0e-3);
        let mut result = Vec::with_capacity(self.figures.len());
        for figure in &self.figures {
            let range = figure.first_segment as usize..(figure.first_segment + figure.segment_count) as usize;
            if range.is_empty() {
                continue;
            }
            let mut points = vec![figure.start];
            for index in range {
                if self.flags[index] & SEGMENT_STROKED == 0 {
                    return None;
                }
                let value = &self.segments[index];
                match value.kind {
                    kind if kind == PROGPU_NATIVE_PATH_SEGMENT_LINE => points.push(value.p1),
                    kind if kind == PROGPU_NATIVE_PATH_SEGMENT_QUADRATIC => {
                        flatten(&[value.p0, value.p1, value.p2], tolerance, &mut points)
                    }
                    kind if kind == PROGPU_NATIVE_PATH_SEGMENT_CUBIC => {
                        flatten(&[value.p0, value.p1, value.p2, value.p3], tolerance, &mut points)
                    }
                    _ => return None,
                }
            }
            let closed = figure.flags & FIGURE_CLOSED != 0;
            if closed && points.len() > 2 {
                let (first, last) = (points[0], points[points.len() - 1]);
                if first.x == last.x && first.y == last.y {
                    points.pop();
                }
            }
            if points.len() >= 2 {
                result.push((points, closed));
            }
        }
        Some(result)
    }

    /// Cached flat polyline representation for fast GPU stroke submission without per-frame
    /// curve flattening or point-buffer copying on static geometries.
    pub(crate) fn cached_stroke_polylines(&self, tolerance: f64) -> Option<Arc<FlatStrokePolylines>> {
        let tol = tolerance.max(1.0e-3);
        let key = (tol as f32).to_bits();
        if let Ok(guard) = self.stroke_cache.lock() {
            if let Some((cached_key, cached)) = guard.as_ref() {
                if *cached_key == key {
                    return cached.clone();
                }
            }
        }
        let built = self.stroke_polylines(tol).map(|figures| {
            let total_points: usize = figures.iter().map(|(pts, _)| pts.len()).sum();
            let mut points = Vec::with_capacity(total_points);
            let mut spans = Vec::with_capacity(figures.len());
            for (figure, closed) in figures {
                let offset = points.len() as u64;
                let count = figure.len() as u64;
                points.extend_from_slice(&figure);
                spans.push((offset, count, closed));
            }
            Arc::new(FlatStrokePolylines { points, spans })
        });
        if let Ok(mut guard) = self.stroke_cache.lock() {
            *guard = Some((key, built.clone()));
        }
        built
    }

    /// The area a pen covers, as filled contours.
    pub fn widen(&self, pen: &dyn IPen) -> PathData {
        let (npen, dashes) = native_pen(pen);
        let figs = ng_figures(&self.figures);
        let segs = ng_segments(&self.segments);
        match progpu::native_geometry::geometry_widen(
            &figs,
            &segs,
            &self.flags,
            ng_pen(npen),
            &dashes,
            TOLERANCE,
            None,
        ) {
            Ok(widened) => {
                let outline: Vec<progpu_native_path_segment> =
                    widened.segments().iter().copied().map(abi_segment).collect();
                PathData::contours(&outline, widened.fill_rule())
            }
            Err(_) => PathData::default(),
        }
    }

    /// The fill and stroke paths as Bezier commands (arcs as cubics).
    pub fn to_path_data(&self) -> GeometryPathData {
        let to_point = |value: progpu_native_point| Point::new(value.x as f64, value.y as f64);
        let mut fill = GeometryPath { fill_rule: self.fill_rule, segments: Vec::new() };
        let mut stroke = GeometryPath { fill_rule: self.fill_rule, segments: Vec::new() };
        let mut pieces = Vec::new();
        for figure in &self.figures {
            let range = figure.first_segment as usize..(figure.first_segment + figure.segment_count) as usize;
            let filled = figure.flags & FIGURE_FILLED != 0;
            let closed = figure.flags & FIGURE_CLOSED != 0;
            let mut commands = vec![GeometryPathSegment::MoveTo(to_point(figure.start))];
            for value in &self.segments[range] {
                pieces.clear();
                if value.kind == PROGPU_NATIVE_PATH_SEGMENT_ARC {
                    arc_to_cubics(value, &mut pieces);
                } else {
                    pieces.push(*value);
                }
                for piece in &pieces {
                    commands.push(match piece.kind as i32 {
                        k if k == PROGPU_NATIVE_PATH_SEGMENT_QUADRATIC as i32 => {
                            GeometryPathSegment::QuadraticTo { control: to_point(piece.p1), point: to_point(piece.p2) }
                        }
                        k if k == PROGPU_NATIVE_PATH_SEGMENT_CUBIC as i32 => GeometryPathSegment::CubicTo {
                            control1: to_point(piece.p1),
                            control2: to_point(piece.p2),
                            point: to_point(piece.p3),
                        },
                        _ => GeometryPathSegment::LineTo(to_point(end_point(piece))),
                    });
                }
            }
            if closed {
                commands.push(GeometryPathSegment::Close);
            }
            if filled {
                fill.segments.extend_from_slice(&commands);
            }
            stroke.segments.extend(commands);
        }
        GeometryPathData {
            fill: (!fill.segments.is_empty()).then_some(fill),
            stroke: (!stroke.segments.is_empty()).then_some(stroke),
        }
    }
}

/// The pen of the engine's stroke queries, with its dashes (in thickness units, as the pen has
/// them).
/// Appends the points of a quadratic (three points) or cubic (four) Bezier curve after its start,
/// in as many pieces as Wang's formula asks for `tolerance`.
fn flatten(control: &[progpu_native_point], tolerance: f64, points: &mut Vec<progpu_native_point>) {
    let degree = control.len() - 1;
    let mut second = 0.0f64;
    for index in 0..degree - 1 {
        let (a, b, c) = (control[index], control[index + 1], control[index + 2]);
        let (x, y) = (f64::from(a.x) - 2.0 * f64::from(b.x) + f64::from(c.x), f64::from(a.y) - 2.0 * f64::from(b.y) + f64::from(c.y));
        second = second.max((x * x + y * y).sqrt());
    }
    let factor = (degree * (degree - 1)) as f64 / 8.0;
    let pieces = ((factor * second / tolerance).sqrt().ceil() as usize).clamp(1, 1024);
    for piece in 1..=pieces {
        let t = piece as f64 / pieces as f64;
        let u = 1.0 - t;
        let (x, y) = if degree == 2 {
            let (a, b, c) = (u * u, 2.0 * u * t, t * t);
            (
                a * f64::from(control[0].x) + b * f64::from(control[1].x) + c * f64::from(control[2].x),
                a * f64::from(control[0].y) + b * f64::from(control[1].y) + c * f64::from(control[2].y),
            )
        } else {
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            (
                a * f64::from(control[0].x) + b * f64::from(control[1].x) + c * f64::from(control[2].x) + d * f64::from(control[3].x),
                a * f64::from(control[0].y) + b * f64::from(control[1].y) + c * f64::from(control[2].y) + d * f64::from(control[3].y),
            )
        };
        points.push(progpu_native_point { x: x as f32, y: y as f32 });
    }
}

#[inline]
fn transform_f64(m: &Matrix, p: progpu_native_point) -> (f64, f64) {
    let x = f64::from(p.x);
    let y = f64::from(p.y);
    (x * m.m11 + y * m.m21 + m.m31, x * m.m12 + y * m.m22 + m.m32)
}

#[inline]
fn hull_outside_one_side(pts: &[(f64, f64)], clip: Rect) -> bool {
    let (l, t, r, b) = (clip.x, clip.y, clip.x + clip.width, clip.y + clip.height);
    pts.iter().all(|&(x, _)| x <= l)
        || pts.iter().all(|&(x, _)| x >= r)
        || pts.iter().all(|&(_, y)| y <= t)
        || pts.iter().all(|&(_, y)| y >= b)
}

fn flatten_quad_clipped(
    p0: (f64, f64),
    p1: (f64, f64),
    p2: (f64, f64),
    clip: Rect,
    tol_sq: f64,
    depth: u8,
    out: &mut Vec<(f64, f64)>,
) {
    if depth >= 12 || hull_outside_one_side(&[p0, p1, p2], clip) {
        out.push(p2);
        return;
    }
    let dx = p0.0 - 2.0 * p1.0 + p2.0;
    let dy = p0.1 - 2.0 * p1.1 + p2.1;
    if dx * dx + dy * dy <= 16.0 * tol_sq {
        out.push(p2);
        return;
    }
    let q0 = ((p0.0 + p1.0) * 0.5, (p0.1 + p1.1) * 0.5);
    let q1 = ((p1.0 + p2.0) * 0.5, (p1.1 + p2.1) * 0.5);
    let mid = ((q0.0 + q1.0) * 0.5, (q0.1 + q1.1) * 0.5);
    flatten_quad_clipped(p0, q0, mid, clip, tol_sq, depth + 1, out);
    flatten_quad_clipped(mid, q1, p2, clip, tol_sq, depth + 1, out);
}

#[allow(clippy::too_many_arguments)]
fn flatten_cubic_clipped(
    p0: (f64, f64),
    p1: (f64, f64),
    p2: (f64, f64),
    p3: (f64, f64),
    clip: Rect,
    tol_sq: f64,
    depth: u8,
    out: &mut Vec<(f64, f64)>,
) {
    if depth >= 12 || hull_outside_one_side(&[p0, p1, p2, p3], clip) {
        out.push(p3);
        return;
    }
    let ux = 3.0 * p1.0 - 2.0 * p0.0 - p3.0;
    let uy = 3.0 * p1.1 - 2.0 * p0.1 - p3.1;
    let vx = 3.0 * p2.0 - p0.0 - 2.0 * p3.0;
    let vy = 3.0 * p2.1 - p0.1 - 2.0 * p3.1;
    if (ux * ux + uy * uy).max(vx * vx + vy * vy) <= 16.0 * tol_sq {
        out.push(p3);
        return;
    }
    let m01 = ((p0.0 + p1.0) * 0.5, (p0.1 + p1.1) * 0.5);
    let m12 = ((p1.0 + p2.0) * 0.5, (p1.1 + p2.1) * 0.5);
    let m23 = ((p2.0 + p3.0) * 0.5, (p2.1 + p3.1) * 0.5);
    let m012 = ((m01.0 + m12.0) * 0.5, (m01.1 + m12.1) * 0.5);
    let m123 = ((m12.0 + m23.0) * 0.5, (m12.1 + m23.1) * 0.5);
    let mid = ((m012.0 + m123.0) * 0.5, (m012.1 + m123.1) * 0.5);
    flatten_cubic_clipped(p0, m01, m012, mid, clip, tol_sq, depth + 1, out);
    flatten_cubic_clipped(mid, m123, m23, p3, clip, tol_sq, depth + 1, out);
}

#[allow(clippy::too_many_arguments)]
fn flatten_rational_quad_clipped(
    p0: (f64, f64),
    p1: (f64, f64),
    p2: (f64, f64),
    w1: f64,
    clip: Rect,
    tol: f64,
    out: &mut Vec<(f64, f64)>,
) {
    if !(w1.is_finite() && w1 > 0.0) || hull_outside_one_side(&[p0, p1, p2], clip) {
        out.push(p2);
        return;
    }
    let span = ((p0.0 - p1.0).hypot(p0.1 - p1.1) + (p1.0 - p2.0).hypot(p1.1 - p2.1)).min(clip.width.hypot(clip.height) * 4.0);
    let pieces = ((span / (tol * 2.0)).sqrt().ceil() as usize).clamp(4, 256);
    for i in 1..=pieces {
        let t = i as f64 / pieces as f64;
        let u = 1.0 - t;
        let a = u * u;
        let b = 2.0 * u * t * w1;
        let c = t * t;
        let denom = a + b + c;
        out.push(((a * p0.0 + b * p1.0 + c * p2.0) / denom, (a * p0.1 + b * p1.1 + c * p2.1) / denom));
    }
}

#[allow(clippy::too_many_arguments)]
fn flatten_rational_cubic_clipped(
    p0: (f64, f64),
    p1: (f64, f64),
    p2: (f64, f64),
    p3: (f64, f64),
    w1: f64,
    w2: f64,
    clip: Rect,
    tol: f64,
    out: &mut Vec<(f64, f64)>,
) {
    if !(w1.is_finite() && w1 > 0.0 && w2.is_finite() && w2 > 0.0) || hull_outside_one_side(&[p0, p1, p2, p3], clip) {
        out.push(p3);
        return;
    }
    let span = ((p0.0 - p1.0).hypot(p0.1 - p1.1) + (p1.0 - p2.0).hypot(p1.1 - p2.1) + (p2.0 - p3.0).hypot(p2.1 - p3.1))
        .min(clip.width.hypot(clip.height) * 4.0);
    let pieces = ((span / (tol * 2.0)).sqrt().ceil() as usize).clamp(4, 256);
    for i in 1..=pieces {
        let t = i as f64 / pieces as f64;
        let u = 1.0 - t;
        let a = u * u * u;
        let b = 3.0 * u * u * t * w1;
        let c = 3.0 * u * t * t * w2;
        let d = t * t * t;
        let denom = a + b + c + d;
        out.push((
            (a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0) / denom,
            (a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1) / denom,
        ));
    }
}

/// Sutherland-Hodgman clip of a closed polygon against an axis-aligned rectangle `clip`.
/// Output vertices are placed in `buf_a`.
fn clip_polygon_to_rect(poly: &[(f64, f64)], clip: Rect, buf_a: &mut Vec<(f64, f64)>, buf_b: &mut Vec<(f64, f64)>) {
    let (l, t, r, b) = (clip.x, clip.y, clip.x + clip.width, clip.y + clip.height);
    buf_a.clear();
    buf_a.extend_from_slice(poly);

    let clip_edge = |src: &[(f64, f64)], dst: &mut Vec<(f64, f64)>, inside: fn((f64, f64), f64) -> bool, intersect: fn((f64, f64), (f64, f64), f64) -> (f64, f64), edge: f64| {
        dst.clear();
        if src.is_empty() {
            return;
        }
        let mut prev = src[src.len() - 1];
        let mut prev_in = inside(prev, edge);
        for &curr in src {
            let curr_in = inside(curr, edge);
            if curr_in {
                if !prev_in {
                    dst.push(intersect(prev, curr, edge));
                }
                dst.push(curr);
            } else if prev_in {
                dst.push(intersect(prev, curr, edge));
            }
            prev = curr;
            prev_in = curr_in;
        }
    };

    let ix_x = |a: (f64, f64), c: (f64, f64), x: f64| -> (f64, f64) {
        let dx = c.0 - a.0;
        let y = if dx.abs() > 1e-12 { a.1 + (x - a.0) * (c.1 - a.1) / dx } else { a.1 };
        (x, y)
    };
    let ix_y = |a: (f64, f64), c: (f64, f64), y: f64| -> (f64, f64) {
        let dy = c.1 - a.1;
        let x = if dy.abs() > 1e-12 { a.0 + (y - a.1) * (c.0 - a.0) / dy } else { a.0 };
        (x, y)
    };

    clip_edge(buf_a, buf_b, |p, e| p.0 >= e, ix_x, l);
    clip_edge(buf_b, buf_a, |p, e| p.0 <= e, ix_x, r);
    clip_edge(buf_a, buf_b, |p, e| p.1 >= e, ix_y, t);
    clip_edge(buf_b, buf_a, |p, e| p.1 <= e, ix_y, b);

    // Deduplicate consecutive near-identical vertices (and wrap-around duplicate).
    buf_b.clear();
    for &p in buf_a.iter() {
        if !(p.0.is_finite() && p.1.is_finite()) {
            continue;
        }
        if let Some(&last) = buf_b.last() {
            if (p.0 - last.0).abs() <= 1e-6 && (p.1 - last.1).abs() <= 1e-6 {
                continue;
            }
        }
        buf_b.push(p);
    }
    while buf_b.len() > 1 {
        let first = buf_b[0];
        let last = buf_b[buf_b.len() - 1];
        if (first.0 - last.0).abs() <= 1e-6 && (first.1 - last.1).abs() <= 1e-6 {
            buf_b.pop();
        } else {
            break;
        }
    }
    std::mem::swap(buf_a, buf_b);
}

/// The pen of the engine's stroke batch: thickness, miter limit, caps, join, and the dashes in
/// multiples of the thickness with their offset.
pub(crate) fn stroke_pen(pen: &dyn IPen) -> (progpu_native_geometry_query_pen, Vec<f32>) {
    native_pen(pen)
}

fn native_pen(pen: &dyn IPen) -> (progpu_native_geometry_query_pen, Vec<f32>) {
    let cap = match pen.line_cap() {
        PenLineCap::Flat => PROGPU_NATIVE_STROKE_CAP_FLAT,
        PenLineCap::Round => PROGPU_NATIVE_STROKE_CAP_ROUND,
        PenLineCap::Square => PROGPU_NATIVE_STROKE_CAP_SQUARE,
    };
    // A miter beyond its limit becomes a bevel, as in the other backends.
    let join = match pen.line_join() {
        PenLineJoin::Bevel => PROGPU_NATIVE_STROKE_JOIN_BEVEL,
        PenLineJoin::Miter => PROGPU_NATIVE_STROKE_JOIN_MITER_OR_BEVEL,
        PenLineJoin::Round => PROGPU_NATIVE_STROKE_JOIN_ROUND,
    };
    let (dashes, offset) = match pen.dash_style() {
        Some(style) => (
            style.dashes().unwrap_or_default().iter().map(|value| *value as f32).collect::<Vec<_>>(),
            style.offset() as f32,
        ),
        None => (Vec::new(), 0.0),
    };
    let dashes = if dashes.iter().sum::<f32>() > 0.0 { dashes } else { Vec::new() };
    (
        progpu_native_geometry_query_pen {
            thickness: pen.thickness().max(0.0) as f32,
            miter_limit: pen.miter_limit().max(1.0) as f32,
            dash_offset: offset,
            start_cap: cap,
            end_cap: cap,
            dash_cap: cap,
            line_join: join,
        },
        dashes,
    )
}

/// Records the figures of a path in the query transport of the engine.
pub struct PathBuilder {
    data: PathData,
    figure_open: bool,
    current: progpu_native_point,
}

impl Default for PathBuilder {
    fn default() -> Self {
        PathBuilder { data: PathData::default(), figure_open: false, current: progpu_native_point { x: 0.0, y: 0.0 } }
    }
}

impl PathBuilder {
    fn close_current(&mut self, closed: bool) {
        if !self.figure_open {
            return;
        }
        let figure = self.data.figures.last_mut().unwrap();
        if closed {
            figure.flags |= FIGURE_CLOSED;
            // The transport's closed figures return to their start explicitly.
            if figure.segment_count != 0 && (self.current.x != figure.start.x || self.current.y != figure.start.y) {
                let start = figure.start;
                self.data.segments.push(segment(PROGPU_NATIVE_PATH_SEGMENT_LINE, self.current, start));
                self.data.flags.push(SEGMENT_STROKED);
                self.data.figures.last_mut().unwrap().segment_count += 1;
            }
        }
        self.figure_open = false;
    }

    fn push(&mut self, value: progpu_native_path_segment, stroked: bool) {
        if !self.figure_open {
            // A segment without a figure begins one at the current point.
            self.begin(self.current, true);
        }
        self.data.segments.push(value);
        self.data.flags.push(if stroked { SEGMENT_STROKED } else { 0 });
        self.data.figures.last_mut().unwrap().segment_count += 1;
        self.current = end_point(&value);
    }

    fn begin(&mut self, start: progpu_native_point, filled: bool) {
        self.close_current(false);
        self.data.figures.push(progpu_native_geometry_query_figure {
            start,
            first_segment: self.data.segments.len() as u32,
            segment_count: 0,
            flags: if filled { FIGURE_FILLED } else { 0 },
        });
        self.figure_open = true;
        self.current = start;
    }

    /// The recorded data (an open figure stays open).
    pub fn finish(&mut self) -> PathData {
        self.close_current(false);
        std::mem::take(&mut self.data)
    }
}

impl IGeometryContext for PathBuilder {
    fn arc_to(&mut self, point_to: Point, size: Size, rotation_angle: f64, is_large_arc: bool, sweep_direction: SweepDirection, is_stroked: bool) {
        let end = point(point_to);
        let clockwise = sweep_direction == SweepDirection::Clockwise;
        match resolve_arc(self.current, end, size, rotation_angle as f32, is_large_arc, clockwise) {
            Some((center, rx, ry, theta, delta)) => {
                let mut arc = segment(PROGPU_NATIVE_PATH_SEGMENT_ARC, self.current, end);
                arc.p2 = center;
                arc.p3 = progpu_native_point { x: rx, y: ry };
                arc.pad0 = theta.to_bits();
                arc.pad1 = delta.to_bits();
                arc.pad2 = (rotation_angle as f32 * std::f32::consts::PI / 180.0).to_bits();
                self.push(arc, is_stroked);
            }
            // A degenerate arc (no radius, or coincident ends) is a line.
            None => self.push(segment(PROGPU_NATIVE_PATH_SEGMENT_LINE, self.current, end), is_stroked),
        }
    }

    fn begin_figure(&mut self, start_point: Point, is_filled: bool) {
        self.begin(point(start_point), is_filled);
    }

    fn cubic_bezier_to(&mut self, control_point1: Point, control_point2: Point, end_point: Point, is_stroked: bool) {
        let mut value = segment(PROGPU_NATIVE_PATH_SEGMENT_CUBIC, self.current, point(control_point1));
        value.p2 = point(control_point2);
        value.p3 = point(end_point);
        self.push(value, is_stroked);
    }

    fn quadratic_bezier_to(&mut self, control_point: Point, end_point: Point, is_stroked: bool) {
        let mut value = segment(PROGPU_NATIVE_PATH_SEGMENT_QUADRATIC, self.current, point(control_point));
        value.p2 = point(end_point);
        self.push(value, is_stroked);
    }

    fn line_to(&mut self, point_to: Point, is_stroked: bool) {
        self.push(segment(PROGPU_NATIVE_PATH_SEGMENT_LINE, self.current, point(point_to)), is_stroked);
    }

    fn end_figure(&mut self, is_closed: bool) {
        self.close_current(is_closed);
    }

    fn set_fill_rule(&mut self, fill_rule: FillRule) {
        self.data.fill_rule = fill_rule;
    }

    fn dispose(&mut self) {}
}

fn ng_figures(figs: &[progpu_native_geometry_query_figure]) -> Vec<progpu::native_geometry::GeometryQueryFigure> {
    figs.iter()
        .map(|f| progpu::native_geometry::GeometryQueryFigure {
            start: progpu::native_geometry::Point {
                x: f.start.x,
                y: f.start.y,
            },
            first_segment: f.first_segment,
            segment_count: f.segment_count,
            flags: f.flags,
        })
        .collect()
}

fn ng_segments(segs: &[progpu_native_path_segment]) -> Vec<progpu::native_geometry::PathSegment> {
    segs.iter()
        .map(|s| progpu::native_geometry::PathSegment {
            p0: progpu::native_geometry::Point { x: s.p0.x, y: s.p0.y },
            p1: progpu::native_geometry::Point { x: s.p1.x, y: s.p1.y },
            p2: progpu::native_geometry::Point { x: s.p2.x, y: s.p2.y },
            p3: progpu::native_geometry::Point { x: s.p3.x, y: s.p3.y },
            kind: s.kind,
            pad0: s.pad0,
            pad1: s.pad1,
            pad2: s.pad2,
        })
        .collect()
}

fn abi_segment(s: progpu::native_geometry::PathSegment) -> progpu_native_path_segment {
    progpu_native_path_segment {
        p0: progpu_native_point { x: s.p0.x, y: s.p0.y },
        p1: progpu_native_point { x: s.p1.x, y: s.p1.y },
        p2: progpu_native_point { x: s.p2.x, y: s.p2.y },
        p3: progpu_native_point { x: s.p3.x, y: s.p3.y },
        kind: s.kind,
        pad0: s.pad0,
        pad1: s.pad1,
        pad2: s.pad2,
    }
}

fn ng_pen(p: progpu_native_geometry_query_pen) -> progpu::native_geometry::GeometryQueryPen {
    progpu::native_geometry::GeometryQueryPen {
        thickness: p.thickness,
        miter_limit: p.miter_limit,
        dash_offset: p.dash_offset,
        start_cap: p.start_cap,
        end_cap: p.end_cap,
        dash_cap: p.dash_cap,
        line_join: p.line_join,
    }
}

/// Pure-Rust `NativePathMeasure` wrapper.
struct Measure(progpu::native_geometry::NativePathMeasure);

impl Measure {
    fn new(data: &PathData) -> Option<Measure> {
        let figs = ng_figures(&data.figures);
        let segs = ng_segments(&data.segments);
        progpu::native_geometry::NativePathMeasure::new(&figs, &segs, false, 1.0)
            .ok()
            .map(Measure)
    }

    fn length(&self) -> f64 {
        self.0
            .contour(0)
            .map(|c| c.length as f64)
            .unwrap_or(0.0)
    }

    fn position_tangent(&self, distance: f64) -> Option<(Point, Point)> {
        let (pos, tan) = self.0.position_tangent(0, distance as f32).ok()?;
        Some((
            Point::new(pos.x as f64, pos.y as f64),
            Point::new(tan.x as f64, tan.y as f64),
        ))
    }

    fn segment(&self, start: f64, stop: f64) -> Option<PathData> {
        let segs = self.0.segment(0, start as f32, stop as f32).ok()?;
        if segs.is_empty() {
            return None;
        }
        let pieces: Vec<progpu_native_path_segment> = segs.into_iter().map(abi_segment).collect();
        let count = pieces.len() as u32;
        let mut data = PathData::default();
        data.figures.push(progpu_native_geometry_query_figure {
            start: pieces[0].p0,
            first_segment: 0,
            segment_count: count,
            flags: 0,
        });
        data.flags = vec![SEGMENT_STROKED; pieces.len()];
        data.segments = pieces;
        Some(data)
    }
}

/// A geometry of the backend.
pub struct ProGpuGeometry {
    data: Arc<PathData>,
    measure: OnceLock<Option<Measure>>,
    bounds: OnceLock<Rect>,
}

impl ProGpuGeometry {
    /// A geometry of the data.
    pub fn new(data: PathData) -> Arc<Self> {
        Arc::new(ProGpuGeometry { data: Arc::new(data), measure: OnceLock::new(), bounds: OnceLock::new() })
    }

    /// The figures and segments.
    pub fn data(&self) -> &Arc<PathData> {
        &self.data
    }

    fn measure(&self) -> Option<&Measure> {
        self.measure.get_or_init(|| Measure::new(&self.data)).as_ref()
    }
}

/// The data of a geometry of this backend.
pub fn path_data_of(geometry: &dyn IGeometryImpl) -> Option<Arc<PathData>> {
    if let Some(value) = geometry.as_any().downcast_ref::<ProGpuGeometry>() {
        return Some(value.data.clone());
    }
    geometry.as_any().downcast_ref::<ProGpuTransformedGeometry>().map(|value| value.inner.data.clone())
}

/// If `geometry` is a `ProGpuTransformedGeometry`, returns its untransformed source data and transform.
pub(crate) fn transformed_source_of(geometry: &dyn IGeometryImpl) -> Option<(Arc<PathData>, Matrix)> {
    let tg = geometry.as_any().downcast_ref::<ProGpuTransformedGeometry>()?;
    let source = path_data_of(tg.source.as_ref())?;
    Some((source, tg.transform))
}

fn render_bounds(data: &PathData, bounds: Rect, pen: Option<&dyn IPen>) -> Rect {
    match pen.filter(|pen| pen.thickness() > 0.0) {
        Some(pen) => data.stroke_bounds(pen).unwrap_or(bounds),
        None => bounds,
    }
}

impl IGeometryImpl for ProGpuGeometry {
    fn bounds(&self) -> Rect {
        *self.bounds.get_or_init(|| self.data.bounds())
    }

    fn contour_length(&self) -> f64 {
        self.measure().map_or(0.0, Measure::length)
    }

    fn get_render_bounds(&self, pen: Option<&dyn IPen>) -> Rect {
        render_bounds(&self.data, self.bounds(), pen)
    }

    fn get_widened_geometry(&self, pen: &dyn IPen) -> Arc<dyn IGeometryImpl> {
        ProGpuGeometry::new(self.data.widen(pen))
    }

    fn fill_contains(&self, value: Point) -> bool {
        self.data.fill_contains(value)
    }

    fn get_fill_intersection_result(&self, geometry: &dyn IGeometryImpl) -> IntersectionResult {
        path_data_of(geometry).map_or(IntersectionResult::NotCalculated, |other| self.data.relation(&other))
    }

    fn intersect(&self, geometry: &dyn IGeometryImpl) -> Option<Arc<dyn IGeometryImpl>> {
        let other = path_data_of(geometry)?;
        Some(ProGpuGeometry::new(self.data.combine(&other, GeometryCombineMode::Intersect)?))
    }

    fn stroke_contains(&self, pen: Option<&dyn IPen>, value: Point) -> bool {
        pen.filter(|pen| pen.thickness() > 0.0).is_some_and(|pen| self.data.stroke_query(pen, Some(value)).1)
    }

    fn with_transform(&self, transform: Matrix) -> Arc<dyn ITransformedGeometryImpl> {
        ProGpuTransformedGeometry::new(ProGpuGeometry::new((*self.data).clone()), transform)
    }

    fn try_get_point_at_distance(&self, distance: f64) -> Option<Point> {
        self.measure()?.position_tangent(distance).map(|(position, _)| position)
    }

    fn try_get_point_and_tangent_at_distance(&self, distance: f64) -> Option<(Point, Point)> {
        self.measure()?.position_tangent(distance)
    }

    fn try_get_segment(&self, start_distance: f64, stop_distance: f64, _start_on_begin_figure: bool) -> Option<Arc<dyn IGeometryImpl>> {
        Some(ProGpuGeometry::new(self.measure()?.segment(start_distance, stop_distance)?))
    }

    fn try_get_path_data(&self) -> Option<GeometryPathData> {
        Some(self.data.to_path_data())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A geometry with a transform: the source and the transformed data.
pub struct ProGpuTransformedGeometry {
    source: Arc<dyn IGeometryImpl>,
    transform: Matrix,
    inner: Arc<ProGpuGeometry>,
}

impl ProGpuTransformedGeometry {
    /// The source geometry under a transform.
    pub fn new(source: Arc<dyn IGeometryImpl>, transform: Matrix) -> Arc<Self> {
        let data = path_data_of(source.as_ref()).map(|data| data.transformed(&transform)).unwrap_or_default();
        Arc::new(ProGpuTransformedGeometry { source, transform, inner: ProGpuGeometry::new(data) })
    }
}

impl IGeometryImpl for ProGpuTransformedGeometry {
    fn bounds(&self) -> Rect {
        self.inner.bounds()
    }

    fn contour_length(&self) -> f64 {
        self.inner.contour_length()
    }

    fn get_render_bounds(&self, pen: Option<&dyn IPen>) -> Rect {
        self.inner.get_render_bounds(pen)
    }

    fn get_widened_geometry(&self, pen: &dyn IPen) -> Arc<dyn IGeometryImpl> {
        self.inner.get_widened_geometry(pen)
    }

    fn fill_contains(&self, value: Point) -> bool {
        self.inner.fill_contains(value)
    }

    fn get_fill_intersection_result(&self, geometry: &dyn IGeometryImpl) -> IntersectionResult {
        self.inner.get_fill_intersection_result(geometry)
    }

    fn intersect(&self, geometry: &dyn IGeometryImpl) -> Option<Arc<dyn IGeometryImpl>> {
        self.inner.intersect(geometry)
    }

    fn stroke_contains(&self, pen: Option<&dyn IPen>, value: Point) -> bool {
        self.inner.stroke_contains(pen, value)
    }

    fn with_transform(&self, transform: Matrix) -> Arc<dyn ITransformedGeometryImpl> {
        ProGpuTransformedGeometry::new(self.source.clone(), self.transform * transform)
    }

    fn try_get_point_at_distance(&self, distance: f64) -> Option<Point> {
        self.inner.try_get_point_at_distance(distance)
    }

    fn try_get_point_and_tangent_at_distance(&self, distance: f64) -> Option<(Point, Point)> {
        self.inner.try_get_point_and_tangent_at_distance(distance)
    }

    fn try_get_segment(&self, start_distance: f64, stop_distance: f64, start_on_begin_figure: bool) -> Option<Arc<dyn IGeometryImpl>> {
        self.inner.try_get_segment(start_distance, stop_distance, start_on_begin_figure)
    }

    fn try_get_path_data(&self) -> Option<GeometryPathData> {
        self.inner.try_get_path_data()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_transformed_geometry(&self) -> Option<&dyn ITransformedGeometryImpl> {
        Some(self)
    }
}

impl ITransformedGeometryImpl for ProGpuTransformedGeometry {
    fn source_geometry(&self) -> Arc<dyn IGeometryImpl> {
        self.source.clone()
    }

    fn transform(&self) -> Matrix {
        self.transform
    }
}

/// The stream geometry builder of the backend.
#[derive(Default)]
pub struct ProGpuStreamGeometryBuilder {
    builder: PathBuilder,
}

impl ProGpuStreamGeometryBuilder {
    /// A builder that continues the figures of a geometry, if one is given.
    pub fn new(source: Option<&dyn IGeometryImpl>) -> Self {
        let mut builder = PathBuilder::default();
        if let Some(data) = source.and_then(path_data_of) {
            builder.data = (*data).clone();
        }
        ProGpuStreamGeometryBuilder { builder }
    }
}

impl IGeometryContext for ProGpuStreamGeometryBuilder {
    fn arc_to(&mut self, point_to: Point, size: Size, rotation_angle: f64, is_large_arc: bool, sweep_direction: SweepDirection, is_stroked: bool) {
        self.builder.arc_to(point_to, size, rotation_angle, is_large_arc, sweep_direction, is_stroked);
    }

    fn begin_figure(&mut self, start_point: Point, is_filled: bool) {
        self.builder.begin_figure(start_point, is_filled);
    }

    fn cubic_bezier_to(&mut self, control_point1: Point, control_point2: Point, end_point: Point, is_stroked: bool) {
        self.builder.cubic_bezier_to(control_point1, control_point2, end_point, is_stroked);
    }

    fn quadratic_bezier_to(&mut self, control_point: Point, end_point: Point, is_stroked: bool) {
        self.builder.quadratic_bezier_to(control_point, end_point, is_stroked);
    }

    fn line_to(&mut self, point_to: Point, is_stroked: bool) {
        self.builder.line_to(point_to, is_stroked);
    }

    fn end_figure(&mut self, is_closed: bool) {
        self.builder.end_figure(is_closed);
    }

    fn set_fill_rule(&mut self, fill_rule: FillRule) {
        self.builder.set_fill_rule(fill_rule);
    }

    fn dispose(&mut self) {}
}

impl IStreamGeometryBuilder for ProGpuStreamGeometryBuilder {
    fn to_geometry(&mut self) -> Arc<dyn IGeometryImpl> {
        ProGpuGeometry::new(self.builder.finish())
    }
}
