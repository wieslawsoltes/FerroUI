use crate::combined_geometry_impl::CombinedGeometryImpl;
use crate::helpers::path_measure::PathMeasure;
use crate::helpers::{path_helper, pen_helper};
use crate::simple_geometry_impl::SimpleGeometryImpl;
use crate::transformed_geometry_impl::TransformedGeometryImpl;
use crate::vello_extensions::{closed_path, to_kurbo_point, to_point, to_rect};
use ferroui_base::media::{FillRule, GeometryCombineMode, IPen, IntersectionResult, PenLineCap, PenLineJoin};
use ferroui_base::platform::{IGeometryImpl, ITransformedGeometryImpl};
use ferroui_base::{Matrix, Point, Rect};
use kurbo::{BezPath, PathEl, Shape};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

static NEXT_VELLO_PATH_ID: AtomicU64 = AtomicU64::new(1);

/// A path of a geometry with the rule it is filled by.
///
/// A path of kurbo is a list of elements; the fill rule, which a path of
/// Skia carries itself, travels beside it. The elements are shared: a copy
/// of the value is a counted reference.
#[derive(Clone, Debug)]
pub struct VelloPath {
    id: u64,
    elements: Arc<BezPath>,
    fill_rule: FillRule,
}

impl VelloPath {
    /// Wraps a path that is filled by `fill_rule`.
    pub fn new(path: BezPath, fill_rule: FillRule) -> Self {
        let id = NEXT_VELLO_PATH_ID.fetch_add(1, Ordering::Relaxed);
        Self { id, elements: Arc::new(path), fill_rule }
    }

    /// Unique monotonic identifier of the underlying immutable [`BezPath`] elements.
    #[inline]
    pub fn id(&self) -> u64 {
        self.id
    }

    /// An empty path with the fill rule of a new stream geometry.
    pub fn empty() -> Self {
        Self::new(BezPath::new(), FillRule::EvenOdd)
    }

    /// The elements of the path.
    pub fn path(&self) -> &BezPath {
        &self.elements
    }

    /// The rule the path is filled by.
    pub fn fill_rule(&self) -> FillRule {
        self.fill_rule
    }

    /// The same elements with another fill rule.
    pub fn with_fill_rule(&self, fill_rule: FillRule) -> Self {
        Self { id: self.id, elements: self.elements.clone(), fill_rule }
    }

    /// The path with a transform applied.
    pub fn transformed(&self, transform: kurbo::Affine) -> Self {
        let mut path = (*self.elements).clone();
        path.apply_affine(transform);
        Self::new(path, self.fill_rule)
    }

    /// The tight bounds of the path: of its curves, not of their control
    /// points, and of the points of its moves. A path without an element
    /// has empty bounds at the origin.
    ///
    /// The point of a move counts whether or not a segment follows it, as
    /// in the tight bounds of the Skia backend (`SkPath::computeTightBounds`
    /// and its `tight_bounds` for a path of lines), which are upstream's.
    /// Upstream's render tests have paths that end in moves to give a shape
    /// its extent (`M 10,190 L 190,10 M0,0M200,200`).
    pub fn tight_bounds(&self) -> Rect {
        let mut bounds: Option<kurbo::Rect> = None;
        let mut add = |rect: kurbo::Rect| bounds = Some(bounds.map_or(rect, |bounds| bounds.union(rect)));

        for element in self.elements.elements() {
            if let kurbo::PathEl::MoveTo(point) = element {
                add(kurbo::Rect::from_points(*point, *point));
            }
        }
        for segment in self.elements.segments() {
            add(kurbo::Shape::bounding_box(&segment));
        }

        bounds.map(to_rect).unwrap_or_default()
    }

    /// Whether `other` is this very path: the same elements, not equal ones.
    pub fn is_same(&self, other: &VelloPath) -> bool {
        Arc::ptr_eq(&self.elements, &other.elements) && self.fill_rule == other.fill_rule
    }

    /// Whether the fill of the path contains the point. Open figures are
    /// filled as if they were closed.
    pub fn contains(&self, point: Point) -> bool {
        let winding = closed_path(&self.elements).winding(to_kurbo_point(point));
        if self.fill_rule == FillRule::EvenOdd {
            winding & 1 != 0
        } else {
            winding != 0
        }
    }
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
    Separate(VelloPath),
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
    fn stroke_path(&self) -> Option<VelloPath>;

    /// The fill of the geometry in relation to its stroke path.
    fn fill(&self) -> FillPath;

    /// The path that is filled.
    fn fill_path(&self) -> Option<VelloPath> {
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
    cached_path_measure: Mutex<Option<PathMeasure>>,
    weak_self: Mutex<Option<Weak<dyn GeometryImpl>>>,
}

/// A value of a geometry that the UI thread and the render thread both read:
/// readers take a copy under a lock; a copy of a path shares its elements.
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

    /// Replaces the value.
    pub fn set(&self, value: T) {
        *self.0.lock().unwrap() = value;
    }
}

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

fn with_path_measure<R>(geometry: &dyn GeometryImpl, f: impl FnOnce(&PathMeasure) -> R) -> Option<R> {
    let stroke_path = geometry.stroke_path()?;
    let mut measure = geometry.base().cached_path_measure.lock().unwrap();
    let measure = measure.get_or_insert_with(|| PathMeasure::new(stroke_path.path()));
    Some(f(measure))
}

pub(crate) fn path_data(geometry: &dyn GeometryImpl) -> ferroui_base::media::GeometryPathData {
    use ferroui_base::media::{GeometryPath, GeometryPathData, GeometryPathSegment};
    let export = |path: VelloPath| GeometryPath {
        fill_rule: path.fill_rule(),
        segments: path.path().elements().iter().map(|element| match *element {
            kurbo::PathEl::MoveTo(p) => GeometryPathSegment::MoveTo(to_point(p)),
            kurbo::PathEl::LineTo(p) => GeometryPathSegment::LineTo(to_point(p)),
            kurbo::PathEl::QuadTo(c, p) => GeometryPathSegment::QuadraticTo { control: to_point(c), point: to_point(p) },
            kurbo::PathEl::CurveTo(a, b, p) => GeometryPathSegment::CubicTo { control1: to_point(a), control2: to_point(b), point: to_point(p) },
            kurbo::PathEl::ClosePath => GeometryPathSegment::Close,
        }).collect(),
    };
    GeometryPathData {
        fill: geometry.fill_path().map(export),
        stroke: geometry.stroke_path().map(export),
    }
}

pub(crate) fn contour_length(geometry: &dyn GeometryImpl) -> f64 {
    with_path_measure(geometry, |measure| measure.length()).unwrap_or(0.0)
}

pub(crate) fn fill_contains(geometry: &dyn GeometryImpl, point: Point) -> bool {
    geometry.fill_path().is_some_and(|path| path.contains(point))
}

pub(crate) fn stroke_contains(geometry: &dyn GeometryImpl, pen: Option<&dyn IPen>, point: Point) -> bool {
    let mut cache = geometry.base().path_cache.lock().unwrap();
    cache.update_if_needed(geometry.stroke_path().as_ref(), pen);
    cache.expanded_path().is_some_and(|path| path.contains(point))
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
        bounds = bounds.union(fill_path.tight_bounds());
    }

    bounds
}

pub(crate) fn get_widened_geometry(geometry: &dyn GeometryImpl, pen: &dyn IPen) -> Arc<dyn IGeometryImpl> {
    if let Some(stroke_path) = geometry.stroke_path() {
        if let Some(path) = path_helper::create_stroked_path(stroke_path.path(), pen) {
            // The outline of a stroke is filled by the non-zero rule: where
            // the stroke crosses itself its figures overlap.
            return SimpleGeometryImpl::new(
                VelloPath::new(path, FillRule::NonZero),
                FillPath::SameAsStroke,
                None,
            );
        }
    }

    SimpleGeometryImpl::new(VelloPath::empty(), FillPath::None, None)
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
    let (point, tangent) = with_path_measure(geometry, |measure| measure.pos_tan(distance))??;
    Some((to_point(point), Point::new(tangent.x, tangent.y)))
}

pub(crate) fn try_get_segment(
    geometry: &dyn GeometryImpl,
    start_distance: f64,
    stop_distance: f64,
    start_on_begin_figure: bool,
) -> Option<Arc<dyn IGeometryImpl>> {
    let segment = with_path_measure(geometry, |measure| {
        measure.get_segment(start_distance, stop_distance, start_on_begin_figure)
    })??;

    Some(SimpleGeometryImpl::new(VelloPath::new(segment, FillRule::EvenOdd), FillPath::None, None))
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

/// The relation of the areas two paths fill.
///
/// The Skia backend compares the regions of the two paths, which are the
/// pixels they cover; here the areas themselves are compared: they
/// intersect when their intersection has an area, and one contains the
/// other when nothing of the other is left outside it.
fn hit_test_path(path1: Option<&VelloPath>, path2: Option<&VelloPath>) -> IntersectionResult {
    use crate::combined_geometry_impl::{combine_paths, path_area};

    let (Some(path1), Some(path2)) = (path1, path2) else {
        return IntersectionResult::Empty;
    };

    /// Areas below this are the noise of the boolean operations.
    const MINIMUM_AREA: f64 = 1e-6;

    let has_area = |mode| {
        combine_paths(mode, path1, path2).is_some_and(|path| path_area(path.path()) > MINIMUM_AREA)
    };

    if has_area(GeometryCombineMode::Intersect) {
        let other_outside = combine_paths(GeometryCombineMode::Exclude, path2, path1)
            .is_some_and(|path| path_area(path.path()) > MINIMUM_AREA);
        if !other_outside {
            return IntersectionResult::FullyInside;
        }

        if !has_area(GeometryCombineMode::Exclude) {
            return IntersectionResult::FullyContains;
        }

        return IntersectionResult::Intersects;
    }

    IntersectionResult::Empty
}

/// Exact analytical stroke bounding box for non-dashed straight-line `BezPath`s (`MoveTo`,
/// `LineTo`, `ClosePath` with non-zero-length segments), avoiding full `kurbo::stroke` widening
/// when computing render bounds for polylines such as sparklines.
fn fast_bezpath_line_stroke_bounds(path: &BezPath, pen: &dyn IPen) -> Option<Rect> {
    let thickness = pen.thickness();
    if !(thickness > 0.0 && thickness.is_finite()) {
        return None;
    }
    let has_dashes = pen.dash_style().and_then(|s| s.dashes()).is_some_and(|d| d.iter().any(|&v| v > 0.0));
    if has_dashes {
        return None;
    }
    let elems = path.elements();
    if elems.is_empty() {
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
    let mut cur_pt: Option<(f64, f64)> = None;
    let mut contour_open = false;

    let push_segment = |acc: &mut BoundsAcc, ax: f64, ay: f64, bx: f64, by: f64, first_t: &mut Option<(f64, f64, f64, f64)>, prev_t: &mut Option<(f64, f64, f64, f64)>| -> bool {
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
        }
        *prev_t = Some((tx, ty, nx, ny));
        true
    };

    let finish_open = |acc: &mut BoundsAcc, first_t: &mut Option<(f64, f64, f64, f64)>, prev_t: &mut Option<(f64, f64, f64, f64)>, s_pt: &mut Option<(f64, f64)>, c_pt: &mut Option<(f64, f64)>| -> bool {
        if let (Some((ftx, fty, fnx, fny)), Some((ltx, lty, lnx, lny)), Some((sx, sy)), Some((ex, ey))) =
            (first_t.take(), prev_t.take(), s_pt.take(), c_pt.take())
        {
            include_cap(acc, sx, sy, -ftx, -fty, fnx, fny);
            include_cap(acc, ex, ey, ltx, lty, lnx, lny);
            true
        } else {
            false
        }
    };

    for &el in elems {
        match el {
            PathEl::MoveTo(p) => {
                if contour_open && !finish_open(&mut acc, &mut first_tangent, &mut prev_tangent, &mut start_pt, &mut cur_pt) {
                    return None;
                }
                start_pt = Some((p.x, p.y));
                cur_pt = Some((p.x, p.y));
                contour_open = true;
            }
            PathEl::LineTo(p) => {
                let (ax, ay) = cur_pt?;
                if !push_segment(&mut acc, ax, ay, p.x, p.y, &mut first_tangent, &mut prev_tangent) {
                    return None;
                }
                cur_pt = Some((p.x, p.y));
            }
            PathEl::ClosePath => {
                let (sx, sy) = start_pt?;
                let (ex, ey) = cur_pt?;
                if (ex - sx).abs() > 1e-4 || (ey - sy).abs() > 1e-4 {
                    if !push_segment(&mut acc, ex, ey, sx, sy, &mut first_tangent, &mut prev_tangent) {
                        return None;
                    }
                }
                if let (Some((ftx, fty, _, _)), Some((ltx, lty, _, _))) = (first_tangent.take(), prev_tangent.take()) {
                    include_join(&mut acc, sx, sy, (ltx, lty), (ftx, fty));
                } else {
                    return None;
                }
                start_pt = None;
                cur_pt = None;
                contour_open = false;
            }
            _ => return None,
        }
    }
    if contour_open && !finish_open(&mut acc, &mut first_tangent, &mut prev_tangent, &mut start_pt, &mut cur_pt) {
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
    path: Option<VelloPath>,
    path_expanded: bool,
    /// The stroke path the cache was computed for.
    cached_for: Option<VelloPath>,
    render_bounds: Option<Rect>,
}

impl PathCache {
    fn render_bounds_for(&mut self, stroke_path: Option<&VelloPath>, pen: Option<&dyn IPen>) -> Rect {
        let pen_hash = pen_helper::get_hash_code(pen, false);
        let same_path = match (stroke_path, &self.cached_for) {
            (Some(stroke_path), Some(cached_for)) => stroke_path.is_same(cached_for),
            (None, None) => true,
            _ => false,
        };
        if pen_hash == self.pen_hash && same_path {
            if let Some(bounds) = self.render_bounds {
                return bounds;
            }
        } else {
            self.render_bounds = None;
            self.path = None;
            self.path_expanded = false;
            self.cached_for = stroke_path.cloned();
            self.pen_hash = pen_hash;
        }

        let bounds = match (stroke_path, pen) {
            (Some(stroke_path), Some(pen)) => {
                if let Some(fast) = fast_bezpath_line_stroke_bounds(stroke_path.path(), pen) {
                    fast
                } else {
                    self.path = path_helper::create_stroked_path(stroke_path.path(), pen)
                        .map(|path| VelloPath::new(path, FillRule::NonZero));
                    self.path_expanded = true;
                    match &self.path {
                        Some(path) => path.tight_bounds(),
                        None => stroke_path.tight_bounds(),
                    }
                }
            }
            (Some(stroke_path), None) => stroke_path.tight_bounds(),
            (None, _) => Rect::default(),
        };
        self.render_bounds = Some(bounds);
        bounds
    }

    fn expanded_path(&self) -> Option<&VelloPath> {
        self.path.as_ref()
    }

    fn update_if_needed(&mut self, stroke_path: Option<&VelloPath>, pen: Option<&dyn IPen>) {
        let pen_hash = pen_helper::get_hash_code(pen, false);

        let same_path = match (stroke_path, &self.cached_for) {
            (Some(stroke_path), Some(cached_for)) => stroke_path.is_same(cached_for),
            (None, None) => true,
            _ => false,
        };

        if pen_hash == self.pen_hash && same_path && self.path_expanded {
            // We are up to date.
            return;
        }

        self.render_bounds = None;
        self.cached_for = stroke_path.cloned();
        self.pen_hash = pen_hash;
        self.path_expanded = true;

        self.path = match (stroke_path, pen) {
            (Some(stroke_path), Some(pen)) => path_helper::create_stroked_path(stroke_path.path(), pen)
                .map(|path| VelloPath::new(path, FillRule::NonZero)),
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
        impl ferroui_base::platform::IGeometryImpl for $ty {
            fn bounds(&self) -> ferroui_base::Rect {
                self.geometry_bounds()
            }

            fn try_get_path_data(&self) -> Option<ferroui_base::media::GeometryPathData> {
                Some($crate::geometry_impl::path_data(self))
            }

            fn as_any(&self) -> &dyn std::any::Any {
                self
            }

            fn contour_length(&self) -> f64 {
                $crate::geometry_impl::contour_length(self)
            }

            fn get_render_bounds(&self, pen: Option<&dyn ferroui_base::media::IPen>) -> ferroui_base::Rect {
                $crate::geometry_impl::get_render_bounds(self, pen)
            }

            fn get_widened_geometry(
                &self,
                pen: &dyn ferroui_base::media::IPen,
            ) -> std::sync::Arc<dyn ferroui_base::platform::IGeometryImpl> {
                $crate::geometry_impl::get_widened_geometry(self, pen)
            }

            fn fill_contains(&self, point: ferroui_base::Point) -> bool {
                $crate::geometry_impl::fill_contains(self, point)
            }

            fn get_fill_intersection_result(
                &self,
                geometry: &dyn ferroui_base::platform::IGeometryImpl,
            ) -> ferroui_base::media::IntersectionResult {
                $crate::geometry_impl::get_fill_intersection_result(self, geometry)
            }

            fn intersect(
                &self,
                geometry: &dyn ferroui_base::platform::IGeometryImpl,
            ) -> Option<std::sync::Arc<dyn ferroui_base::platform::IGeometryImpl>> {
                $crate::geometry_impl::intersect(self, geometry)
            }

            fn stroke_contains(
                &self,
                pen: Option<&dyn ferroui_base::media::IPen>,
                point: ferroui_base::Point,
            ) -> bool {
                $crate::geometry_impl::stroke_contains(self, pen, point)
            }

            fn with_transform(
                &self,
                transform: ferroui_base::Matrix,
            ) -> std::sync::Arc<dyn ferroui_base::platform::ITransformedGeometryImpl> {
                $crate::geometry_impl::with_transform(self, transform)
            }

            fn try_get_point_at_distance(&self, distance: f64) -> Option<ferroui_base::Point> {
                $crate::geometry_impl::try_get_point_at_distance(self, distance)
            }

            fn try_get_point_and_tangent_at_distance(
                &self,
                distance: f64,
            ) -> Option<(ferroui_base::Point, ferroui_base::Point)> {
                $crate::geometry_impl::try_get_point_and_tangent_at_distance(self, distance)
            }

            fn try_get_segment(
                &self,
                start_distance: f64,
                stop_distance: f64,
                start_on_begin_figure: bool,
            ) -> Option<std::sync::Arc<dyn ferroui_base::platform::IGeometryImpl>> {
                $crate::geometry_impl::try_get_segment(self, start_distance, stop_distance, start_on_begin_figure)
            }

            $($extra)*
        }
    };
}

pub(crate) use impl_geometry_impl;
