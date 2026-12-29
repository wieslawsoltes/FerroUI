use crate::combined_geometry_impl::CombinedGeometryImpl;
use crate::helpers::{pen_helper, sk_path_helper};
use crate::skia_sharp_extensions::{to_rect, to_sk_point};
use crate::simple_geometry_impl::SimpleGeometryImpl;
use crate::transformed_geometry_impl::TransformedGeometryImpl;
use ferroui_rendering_contracts::media::{GeometryCombineMode, IPen, IntersectionResult, PenLineCap, PenLineJoin};
use ferroui_rendering_contracts::platform::{IGeometryImpl, ITransformedGeometryImpl};
use ferroui_rendering_contracts::{Matrix, Point, Rect};
use skia_safe::{Path, PathBuilder, PathMeasure, PathSegmentMask, PathVerb, Region, RoundOut};
use std::sync::{Arc, Mutex, Weak};

/// Reads the bounds of `path`, which Skia caches lazily, even for read-only calls such as
/// `contains`: done before the path is shared with the render thread, so that the two threads
/// never compute them at the same time.
pub(crate) fn cache_path_bounds(path: Path) -> Path {
    let _ = path.bounds();
    path
}

/// The fill path of a geometry in relation to its stroke path.
///
/// Many geometries fill exactly what they stroke; keeping that fact explicit
/// (rather than comparing paths) lets combined and transformed geometries
/// reuse one path for both.
#[derive(Clone, Debug, Default)]
pub enum FillPath {
    /// The geometry has no fill.
    #[default]
    None,
    /// The fill path is the stroke path.
    SameAsStroke,
    /// The fill path differs from the stroke path.
    Separate(Path),
}

/// A geometry of this backend: something with a stroke path and a fill path.
///
/// The members of the platform contract are implemented once, by the
/// functions of this module, on top of the two paths; every geometry type
/// forwards to them through [`impl_geometry_impl`].
pub trait GeometryImpl: IGeometryImpl {
    /// The caches shared by all geometry kinds.
    fn base(&self) -> &GeometryImplBase;

    /// The path that is stroked.
    fn stroke_path(&self) -> Option<Path>;

    /// The fill of the geometry in relation to its stroke path.
    fn fill(&self) -> FillPath;

    /// The path that is filled.
    fn fill_path(&self) -> Option<Path> {
        match self.fill() {
            FillPath::None => None,
            FillPath::SameAsStroke => self.stroke_path(),
            FillPath::Separate(path) => Some(path),
        }
    }

    /// Whether the fill path is the very same path as the stroke path.
    fn is_fill_same_as_stroke(&self) -> bool {
        matches!(self.fill(), FillPath::SameAsStroke) && self.stroke_path().is_some()
    }
}

/// State every geometry kind has: the stroke cache, the path measure and a
/// handle to the geometry itself.
#[derive(Default)]
pub struct GeometryImplBase {
    path_cache: Mutex<PathCache>,
    cached_path_measure: Mutex<Option<SendPathMeasure>>,
    weak_self: Mutex<Option<Weak<dyn GeometryImpl>>>,
}

/// A value of a geometry that the UI thread and the render thread both read.
///
/// The values of Skia held this way (paths) can be sent to another thread
/// but not shared by reference, so readers take a copy under a lock; a copy
/// of a path shares its storage.
#[derive(Default)]
pub struct Shared<T>(Mutex<T>);

impl<T: Clone> Shared<T> {
    /// Wraps `value`.
    pub fn new(value: T) -> Self {
        Self(Mutex::new(value))
    }

    /// A copy of the value.
    pub fn get(&self) -> T {
        self.0.lock().unwrap().clone()
    }
}

/// The path measure cached by a geometry.
struct SendPathMeasure(PathMeasure);

// SAFETY: a path measure owns the contours it iterates (they are counted
// with atomic reference counts) and has no affinity to the thread that
// created it; the cache only hands it out under its lock.
unsafe impl Send for SendPathMeasure {}

impl GeometryImplBase {
    /// Creates the state of a new geometry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Invalidates all caches. Call after the paths of the geometry changed.
    pub fn invalidate_caches(&self) {
        *self.path_cache.lock().unwrap() = PathCache::default();
        *self.cached_path_measure.lock().unwrap() = None;
    }

    /// The handle of the geometry this state belongs to.
    fn to_arc(&self) -> Arc<dyn GeometryImpl> {
        self.weak_self
            .lock()
            .unwrap()
            .as_ref()
            .and_then(Weak::upgrade)
            .expect("geometries of the backend are created behind a handle")
    }
}

/// Puts a new geometry behind a handle and lets it find that handle again
/// (a transformed geometry keeps its source alive).
pub(crate) fn register<T: GeometryImpl>(geometry: T) -> Arc<T> {
    let geometry = Arc::new(geometry);
    let weak: Weak<dyn GeometryImpl> = Arc::downgrade(&(geometry.clone() as Arc<dyn GeometryImpl>));
    *geometry.base().weak_self.lock().unwrap() = Some(weak);
    geometry
}

/// Recovers the backend geometry behind a platform geometry.
///
/// Returns `None` for geometries created by another backend.
pub fn try_get_geometry_impl(geometry: &dyn IGeometryImpl) -> Option<&dyn GeometryImpl> {
    use crate::ellipse_geometry_impl::EllipseGeometryImpl;
    use crate::geometry_group_impl::GeometryGroupImpl;
    use crate::line_geometry_impl::LineGeometryImpl;
    use crate::rectangle_geometry_impl::RectangleGeometryImpl;

    let any = geometry.as_any();

    if let Some(geometry) = any.downcast_ref::<SimpleGeometryImpl>() {
        return Some(geometry);
    }
    if let Some(geometry) = any.downcast_ref::<TransformedGeometryImpl>() {
        return Some(geometry);
    }
    if let Some(geometry) = any.downcast_ref::<RectangleGeometryImpl>() {
        return Some(geometry);
    }
    if let Some(geometry) = any.downcast_ref::<EllipseGeometryImpl>() {
        return Some(geometry);
    }
    if let Some(geometry) = any.downcast_ref::<LineGeometryImpl>() {
        return Some(geometry);
    }
    if let Some(geometry) = any.downcast_ref::<GeometryGroupImpl>() {
        return Some(geometry);
    }
    if let Some(geometry) = any.downcast_ref::<CombinedGeometryImpl>() {
        return Some(geometry);
    }

    None
}

fn with_path_measure<R>(geometry: &dyn GeometryImpl, f: impl FnOnce(&mut PathMeasure) -> R) -> Option<R> {
    let stroke_path = geometry.stroke_path()?;
    let mut measure = geometry.base().cached_path_measure.lock().unwrap();
    let measure = measure.get_or_insert_with(|| SendPathMeasure(PathMeasure::new(&stroke_path, false, None)));
    Some(f(&mut measure.0))
}

pub(crate) fn contour_length(geometry: &dyn GeometryImpl) -> f64 {
    with_path_measure(geometry, |measure| measure.length() as f64).unwrap_or(0.0)
}

pub(crate) fn fill_contains(geometry: &dyn GeometryImpl, point: Point) -> bool {
    path_contains_core(geometry.fill_path().as_ref(), point)
}

pub(crate) fn stroke_contains(geometry: &dyn GeometryImpl, pen: Option<&dyn IPen>, point: Point) -> bool {
    let mut cache = geometry.base().path_cache.lock().unwrap();
    cache.update_if_needed(geometry.stroke_path().as_ref(), pen);
    path_contains_core(cache.expanded_path(), point)
}

fn path_contains_core(path: Option<&Path>, point: Point) -> bool {
    path.is_some_and(|path| path.contains(to_sk_point(point)))
}

pub(crate) fn intersect(geometry: &dyn GeometryImpl, other: &dyn IGeometryImpl) -> Option<Arc<dyn IGeometryImpl>> {
    let other = try_get_geometry_impl(other)?;
    CombinedGeometryImpl::try_create(GeometryCombineMode::Intersect, geometry, other)
        .map(|geometry| geometry as Arc<dyn IGeometryImpl>)
}

pub(crate) fn get_render_bounds(geometry: &dyn GeometryImpl, pen: Option<&dyn IPen>) -> Rect {
    let mut cache = geometry.base().path_cache.lock().unwrap();
    let mut bounds = cache.render_bounds_for(geometry.stroke_path().as_ref(), pen);

    if let FillPath::Separate(fill_path) = geometry.fill() {
        bounds = bounds.union(to_rect(crate::skia_sharp_extensions::tight_bounds(&fill_path)));
    }

    bounds
}

pub(crate) fn get_widened_geometry(geometry: &dyn GeometryImpl, pen: &dyn IPen) -> Arc<dyn IGeometryImpl> {
    if let Some(stroke_path) = geometry.stroke_path() {
        if let Some(path) = sk_path_helper::create_stroked_path(&stroke_path, pen) {
            // The path returned by Skia here does not have closed figures.
            // Fix that by re-creating it closed.
            let closed = sk_path_helper::create_closed_path(&path);
            return SimpleGeometryImpl::new(closed, FillPath::SameAsStroke, None);
        }
    }

    SimpleGeometryImpl::new(Path::new(), FillPath::None, None)
}

pub(crate) fn with_transform(geometry: &dyn GeometryImpl, transform: Matrix) -> Arc<dyn ITransformedGeometryImpl> {
    TransformedGeometryImpl::new(geometry.base().to_arc(), transform)
}

pub(crate) fn try_get_point_at_distance(geometry: &dyn GeometryImpl, distance: f64) -> Option<Point> {
    try_get_point_and_tangent_at_distance(geometry, distance).map(|(point, _)| point)
}

pub(crate) fn try_get_point_and_tangent_at_distance(
    geometry: &dyn GeometryImpl,
    distance: f64,
) -> Option<(Point, Point)> {
    let (point, tangent) = with_path_measure(geometry, |measure| measure.pos_tan(distance as f32))??;
    Some((Point::new(point.x as f64, point.y as f64), Point::new(tangent.x as f64, tangent.y as f64)))
}

pub(crate) fn try_get_segment(
    geometry: &dyn GeometryImpl,
    start_distance: f64,
    stop_distance: f64,
    start_on_begin_figure: bool,
) -> Option<Arc<dyn IGeometryImpl>> {
    let mut segment = PathBuilder::new();
    let res = with_path_measure(geometry, |measure| {
        measure.get_segment(start_distance as f32, stop_distance as f32, &mut segment, start_on_begin_figure)
    })?;

    if res {
        Some(SimpleGeometryImpl::new(segment.detach(), FillPath::None, None))
    } else {
        None
    }
}

/// The path data of a geometry: its fill and stroke paths as backend-neutral Bezier paths (the
/// vector output of printing reads them). A conic becomes the cubic that approximates it. With the
/// feature `printing` only, so that an application that does not print links none of it.
#[cfg(feature = "printing")]
pub(crate) fn path_data(geometry: &dyn GeometryImpl) -> ferroui_rendering_contracts::media::GeometryPathData {
    ferroui_rendering_contracts::media::GeometryPathData {
        fill: geometry.fill_path().as_ref().map(geometry_path),
        stroke: geometry.stroke_path().as_ref().map(geometry_path),
    }
}

#[cfg(feature = "printing")]
fn geometry_path(path: &Path) -> ferroui_rendering_contracts::media::GeometryPath {
    use ferroui_rendering_contracts::media::{FillRule, GeometryPathSegment};

    let point = |p: skia_safe::Point| Point::new(f64::from(p.x), f64::from(p.y));
    let fill_rule = match path.fill_type() {
        skia_safe::PathFillType::EvenOdd | skia_safe::PathFillType::InverseEvenOdd => FillRule::EvenOdd,
        _ => FillRule::NonZero,
    };
    let mut segments = Vec::new();
    sk_path_helper::for_each_segment(path, false, |verb, points, weight| {
        match verb {
            PathVerb::Move => segments.push(GeometryPathSegment::MoveTo(point(points[0]))),
            PathVerb::Line => segments.push(GeometryPathSegment::LineTo(point(points[1]))),
            PathVerb::Quad => segments.push(GeometryPathSegment::QuadraticTo { control: point(points[1]), point: point(points[2]) }),
            PathVerb::Conic => {
                let weight = f64::from(weight);
                let (p0, p1, p2) = (point(points[0]), point(points[1]), point(points[2]));
                // The cubic through the ends whose handles point at the control point: exact for a
                // weight of 1 (a quadratic), within a fraction of a pixel for the arcs of
                // circles and ellipses Skia makes conics of.
                let k = 4.0 * weight / (3.0 * (1.0 + weight));
                segments.push(GeometryPathSegment::CubicTo {
                    control1: Point::new(p0.x + k * (p1.x - p0.x), p0.y + k * (p1.y - p0.y)),
                    control2: Point::new(p2.x + k * (p1.x - p2.x), p2.y + k * (p1.y - p2.y)),
                    point: p2,
                });
            }
            PathVerb::Cubic => segments.push(GeometryPathSegment::CubicTo {
                control1: point(points[1]),
                control2: point(points[2]),
                point: point(points[3]),
            }),
            PathVerb::Close => segments.push(GeometryPathSegment::Close),
        }
    });
    ferroui_rendering_contracts::media::GeometryPath { fill_rule, segments }
}

pub(crate) fn get_fill_intersection_result(
    geometry: &dyn GeometryImpl,
    other: &dyn IGeometryImpl,
) -> IntersectionResult {
    let Some(other) = try_get_geometry_impl(other) else {
        return IntersectionResult::Empty;
    };

    hit_test_path(geometry.fill_path().as_ref(), other.fill_path().as_ref())
}

fn region_from_path(path: &Path) -> Region {
    let mut clip = Region::new();
    let rect: skia_safe::IRect = path.bounds().round_out();
    if !rect.is_empty() {
        clip.set_rect(rect);
    }

    let mut region = Region::new();
    region.set_path(path, &clip);
    region
}

fn hit_test_path(path1: Option<&Path>, path2: Option<&Path>) -> IntersectionResult {
    let (Some(path1), Some(path2)) = (path1, path2) else {
        return IntersectionResult::Empty;
    };

    let region = region_from_path(path1);
    let other_region = region_from_path(path2);

    if region.intersects_region(&other_region) {
        if region.contains_region(&other_region) {
            return IntersectionResult::FullyInside;
        }

        if other_region.contains_region(&region) {
            return IntersectionResult::FullyContains;
        }

        return IntersectionResult::Intersects;
    }

    IntersectionResult::Empty
}

/// Exact analytical stroke bounding box for non-dashed straight-line Skia paths (`Move`, `Line`,
/// `Close` with non-zero-length segments), avoiding full `SkStroke` widening when computing
/// render bounds for polylines such as sparklines.
fn fast_skia_line_stroke_bounds(path: &Path, pen: &dyn IPen) -> Option<Rect> {
    let thickness = pen.thickness();
    if !(thickness > 0.0 && thickness.is_finite()) {
        return None;
    }
    let has_dashes = pen.dash_style().and_then(|s| s.dashes()).is_some_and(|d| d.iter().any(|&v| v > 0.0));
    if has_dashes {
        return None;
    }
    if path.count_verbs() == 0 || path.segment_masks() != PathSegmentMask::LINE {
        return None;
    }
    let h = thickness * 0.5;
    let miter_limit = pen.miter_limit().max(1.0);
    if !miter_limit.is_finite() {
        return None;
    }
    let cap = pen.line_cap();
    let join = pen.line_join();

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

    let include_cap = |acc: &mut BoundsAcc, px: f64, py: f64, dx: f64, dy: f64, nx: f64, ny: f64| match cap {
        PenLineCap::Flat => {}
        PenLineCap::Square => {
            let tip_x = px + h * dx;
            let tip_y = py + h * dy;
            acc.include(tip_x + h * nx, tip_y + h * ny);
            acc.include(tip_x - h * nx, tip_y - h * ny);
        }
        PenLineCap::Round => {
            if dx >= 0.0 { acc.include(px + h, py); }
            if dx <= 0.0 { acc.include(px - h, py); }
            if dy >= 0.0 { acc.include(px, py + h); }
            if dy <= 0.0 { acc.include(px, py - h); }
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
                let s = if cross > 0.0 { -1.0 } else { 1.0 };
                let o_in = (-s * t_in.1, s * t_in.0);
                let o_out = (-s * t_out.1, s * t_out.0);
                let o_cross = o_in.0 * o_out.1 - o_in.1 * o_out.0;
                if o_cross.abs() < 1e-12 {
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

    let mut first_tangent: Option<(f64, f64, f64, f64)> = None;
    let mut prev_tangent: Option<(f64, f64, f64, f64)> = None;
    let mut start_pt: Option<(f64, f64)> = None;
    let mut end_pt: Option<(f64, f64)> = None;
    let mut contour_open = false;

    let push_segment = |acc: &mut BoundsAcc, ax: f64, ay: f64, bx: f64, by: f64, first_t: &mut Option<(f64, f64, f64, f64)>, prev_t: &mut Option<(f64, f64, f64, f64)>, s_pt: &mut Option<(f64, f64)>, e_pt: &mut Option<(f64, f64)>| -> bool {
        if !(ax.is_finite() && ay.is_finite() && bx.is_finite() && by.is_finite()) {
            return false;
        }
        let dx = bx - ax;
        let dy = by - ay;
        let len_sq = dx * dx + dy * dy;
        if len_sq <= 1e-12 {
            return false;
        }
        let inv_len = len_sq.sqrt().recip();
        let tx = dx * inv_len;
        let ty = dy * inv_len;
        let nx = -ty;
        let ny = tx;
        acc.include(ax + h * nx, ay + h * ny);
        acc.include(ax - h * nx, ay - h * ny);
        acc.include(bx + h * nx, by + h * ny);
        acc.include(bx - h * nx, by - h * ny);
        if let Some((ptx, pty, _, _)) = *prev_t {
            include_join(acc, ax, ay, (ptx, pty), (tx, ty));
        } else {
            *first_t = Some((tx, ty, nx, ny));
            *s_pt = Some((ax, ay));
        }
        *prev_t = Some((tx, ty, nx, ny));
        *e_pt = Some((bx, by));
        true
    };

    let finish_open = |acc: &mut BoundsAcc, first_t: &mut Option<(f64, f64, f64, f64)>, prev_t: &mut Option<(f64, f64, f64, f64)>, s_pt: &mut Option<(f64, f64)>, e_pt: &mut Option<(f64, f64)>| -> bool {
        if let (Some((ftx, fty, fnx, fny)), Some((ltx, lty, lnx, lny)), Some((sx, sy)), Some((ex, ey))) =
            (first_t.take(), prev_t.take(), s_pt.take(), e_pt.take())
        {
            include_cap(acc, sx, sy, -ftx, -fty, fnx, fny);
            include_cap(acc, ex, ey, ltx, lty, lnx, lny);
            true
        } else {
            false
        }
    };

    // A path of lines has one point for each move and each line, in their order, and they are read where they are: this is asked for every line that
    // changed in a frame, and `skia_safe::path::Iter` makes a list of the points of each segment.
    let verbs = match path.verbs() {
        // A move that nothing follows is not a part of the stroke.
        [verbs @ .., PathVerb::Move] => verbs,
        verbs => verbs,
    };
    let mut points = path.points().iter().map(|point| (f64::from(point.x), f64::from(point.y)));
    let (mut contour_start, mut last) = ((0.0, 0.0), (0.0, 0.0));
    for verb in verbs {
        match verb {
            PathVerb::Move => {
                if contour_open && !finish_open(&mut acc, &mut first_tangent, &mut prev_tangent, &mut start_pt, &mut end_pt) {
                    return None;
                }
                contour_open = true;
                contour_start = points.next()?;
                last = contour_start;
            }
            PathVerb::Line => {
                let ((ax, ay), (bx, by)) = (last, points.next()?);
                last = (bx, by);
                if !push_segment(&mut acc, ax, ay, bx, by, &mut first_tangent, &mut prev_tangent, &mut start_pt, &mut end_pt) {
                    return None;
                }
            }
            PathVerb::Close => {
                // A contour that does not end where it began has a line to there.
                let ((ex, ey), (sx, sy)) = (last, contour_start);
                if last != contour_start
                    && !push_segment(&mut acc, ex, ey, sx, sy, &mut first_tangent, &mut prev_tangent, &mut start_pt, &mut end_pt)
                {
                    return None;
                }
                last = contour_start;
                if let Some((sx, sy)) = start_pt {
                    if let (Some((ftx, fty, _, _)), Some((ltx, lty, _, _))) = (first_tangent.take(), prev_tangent.take()) {
                        include_join(&mut acc, sx, sy, (ltx, lty), (ftx, fty));
                    }
                } else {
                    return None;
                }
                start_pt = None;
                end_pt = None;
                contour_open = false;
            }
            PathVerb::Quad | PathVerb::Conic | PathVerb::Cubic => return None,
        }
    }
    if contour_open && !finish_open(&mut acc, &mut first_tangent, &mut prev_tangent, &mut start_pt, &mut end_pt) {
        return None;
    }

    if !acc.any {
        return None;
    }
    let width = acc.max_x - acc.min_x;
    let height = acc.max_y - acc.min_y;
    if acc.min_x.is_finite() && acc.min_y.is_finite() && width.is_finite() && height.is_finite() && width >= 0.0 && height >= 0.0 {
        Some(Rect::new(acc.min_x, acc.min_y, width, height))
    } else {
        None
    }
}

/// The stroke of a geometry expanded with a pen, kept for hit testing and
/// render bounds until the pen or the stroke path changes.
#[derive(Default)]
struct PathCache {
    pen_hash: u64,
    path: Option<Path>,
    /// True when `path` has been expanded for `(pen_hash, cached_for)`.
    path_expanded: bool,
    /// Generation of the stroke path the cache was computed for.
    cached_for: Option<(u32, Path)>,
    render_bounds: Option<Rect>,
}

impl PathCache {
    fn render_bounds_for(&mut self, stroke_path: Option<&Path>, pen: Option<&dyn IPen>) -> Rect {
        let pen_hash = pen_helper::get_hash_code(pen, false);
        let stroke_generation = stroke_path.map(Path::generation_id);
        if pen_hash == self.pen_hash && stroke_generation == self.cached_for.as_ref().map(|(generation, _)| *generation) {
            if let Some(bounds) = self.render_bounds {
                return bounds;
            }
        } else {
            self.render_bounds = None;
            self.path = None;
            self.path_expanded = false;
            self.cached_for = stroke_path.map(|path| (path.generation_id(), path.clone()));
            self.pen_hash = pen_hash;
        }

        let bounds = match (stroke_path, pen) {
            (Some(stroke_path), Some(pen)) => {
                if let Some(fast) = fast_skia_line_stroke_bounds(stroke_path, pen) {
                    fast
                } else {
                    self.path = sk_path_helper::create_stroked_path(stroke_path, pen);
                    self.path_expanded = true;
                    match &self.path {
                        Some(path) => to_rect(crate::skia_sharp_extensions::tight_bounds(path)),
                        None => to_rect(crate::skia_sharp_extensions::tight_bounds(stroke_path)),
                    }
                }
            }
            (Some(stroke_path), None) => to_rect(crate::skia_sharp_extensions::tight_bounds(stroke_path)),
            (None, _) => Rect::default(),
        };
        self.render_bounds = Some(bounds);
        bounds
    }

    fn expanded_path(&self) -> Option<&Path> {
        self.path.as_ref()
    }

    fn update_if_needed(&mut self, stroke_path: Option<&Path>, pen: Option<&dyn IPen>) {
        let pen_hash = pen_helper::get_hash_code(pen, false);
        let stroke_generation = stroke_path.map(Path::generation_id);

        if pen_hash == self.pen_hash
            && stroke_generation == self.cached_for.as_ref().map(|(generation, _)| *generation)
            && self.path_expanded
        {
            // We are up to date.
            return;
        }

        self.render_bounds = None;
        self.cached_for = stroke_path.map(|path| (path.generation_id(), path.clone()));
        self.pen_hash = pen_hash;
        self.path_expanded = true;

        self.path = match (stroke_path, pen) {
            (Some(stroke_path), Some(pen)) => sk_path_helper::create_stroked_path(stroke_path, pen),
            _ => None,
        };
    }
}

/// Implements the platform geometry contract for a [`GeometryImpl`] type by
/// forwarding to the shared implementation.
///
/// The second form adds overrides of the contract's default members (the
/// `as_*` views).
macro_rules! impl_geometry_impl {
    ($ty:ty) => {
        $crate::geometry_impl::impl_geometry_impl!($ty, {});
    };
    ($ty:ty, { $($extra:tt)* }) => {
        impl ferroui_rendering_contracts::platform::IGeometryImpl for $ty {
            fn bounds(&self) -> ferroui_rendering_contracts::Rect {
                self.geometry_bounds()
            }

            fn as_any(&self) -> &dyn std::any::Any {
                self
            }

            #[cfg(feature = "printing")]
            fn try_get_path_data(&self) -> Option<ferroui_rendering_contracts::media::GeometryPathData> {
                Some($crate::geometry_impl::path_data(self))
            }

            fn contour_length(&self) -> f64 {
                $crate::geometry_impl::contour_length(self)
            }

            fn get_render_bounds(&self, pen: Option<&dyn ferroui_rendering_contracts::media::IPen>) -> ferroui_rendering_contracts::Rect {
                $crate::geometry_impl::get_render_bounds(self, pen)
            }

            fn get_widened_geometry(
                &self,
                pen: &dyn ferroui_rendering_contracts::media::IPen,
            ) -> std::sync::Arc<dyn ferroui_rendering_contracts::platform::IGeometryImpl> {
                $crate::geometry_impl::get_widened_geometry(self, pen)
            }

            fn fill_contains(&self, point: ferroui_rendering_contracts::Point) -> bool {
                $crate::geometry_impl::fill_contains(self, point)
            }

            fn get_fill_intersection_result(
                &self,
                geometry: &dyn ferroui_rendering_contracts::platform::IGeometryImpl,
            ) -> ferroui_rendering_contracts::media::IntersectionResult {
                $crate::geometry_impl::get_fill_intersection_result(self, geometry)
            }

            fn intersect(
                &self,
                geometry: &dyn ferroui_rendering_contracts::platform::IGeometryImpl,
            ) -> Option<std::sync::Arc<dyn ferroui_rendering_contracts::platform::IGeometryImpl>> {
                $crate::geometry_impl::intersect(self, geometry)
            }

            fn stroke_contains(
                &self,
                pen: Option<&dyn ferroui_rendering_contracts::media::IPen>,
                point: ferroui_rendering_contracts::Point,
            ) -> bool {
                $crate::geometry_impl::stroke_contains(self, pen, point)
            }

            fn with_transform(
                &self,
                transform: ferroui_rendering_contracts::Matrix,
            ) -> std::sync::Arc<dyn ferroui_rendering_contracts::platform::ITransformedGeometryImpl> {
                $crate::geometry_impl::with_transform(self, transform)
            }

            fn try_get_point_at_distance(&self, distance: f64) -> Option<ferroui_rendering_contracts::Point> {
                $crate::geometry_impl::try_get_point_at_distance(self, distance)
            }

            fn try_get_point_and_tangent_at_distance(
                &self,
                distance: f64,
            ) -> Option<(ferroui_rendering_contracts::Point, ferroui_rendering_contracts::Point)> {
                $crate::geometry_impl::try_get_point_and_tangent_at_distance(self, distance)
            }

            fn try_get_segment(
                &self,
                start_distance: f64,
                stop_distance: f64,
                start_on_begin_figure: bool,
            ) -> Option<std::sync::Arc<dyn ferroui_rendering_contracts::platform::IGeometryImpl>> {
                $crate::geometry_impl::try_get_segment(self, start_distance, stop_distance, start_on_begin_figure)
            }

            $($extra)*
        }
    };
}

pub(crate) use impl_geometry_impl;
