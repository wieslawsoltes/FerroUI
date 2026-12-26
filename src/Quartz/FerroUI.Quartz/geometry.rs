use crate::{
    ffi::{self, Command, Owned},
    path_measure::PathMeasure,
};
use ferroui_rendering_contracts::{
    media::{
        FillRule, GeometryCombineMode, GeometryPath, GeometryPathData, GeometryPathSegment, IPen,
        IntersectionResult, PenLineCap, PenLineJoin, SweepDirection,
    },
    platform::{IGeometryContext, IGeometryImpl, IStreamGeometryBuilder, ITransformedGeometryImpl},
    Matrix, Point, Rect, Size,
};
use kurbo::{Affine, BezPath, PathEl, Shape, SvgArc, Vec2};
use std::{any::Any, sync::Arc};
fn point(p: Point) -> kurbo::Point {
    kurbo::Point::new(p.x, p.y)
}
fn rect(r: kurbo::Rect) -> Rect {
    Rect::new(r.x0, r.y0, r.width(), r.height())
}
pub fn affine(m: Matrix) -> Affine {
    Affine::new([m.m11, m.m12, m.m21, m.m22, m.m31, m.m32])
}
#[cfg(feature = "metal")]
#[derive(Default)]
struct NativePaths {
    bytes: usize,
    paths: std::collections::HashMap<Vec<u64>, Owned>,
}
#[cfg(feature = "metal")]
ferroui_rendering_contracts::ferro_thread_local! {
    static NATIVE_PATHS: std::cell::RefCell<NativePaths> = Default::default();
}
#[cfg(feature = "metal")]
pub(crate) fn trim_caches() {
    let _ = NATIVE_PATHS.try_with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.paths.clear();
        cache.bytes = 0;
    });
}
pub fn native(path: &BezPath) -> Owned {
    let commands: Vec<Command> = path
        .elements()
        .iter()
        .map(|p| match *p {
            PathEl::MoveTo(p) => Command {
                kind: 0,
                p: [p.x, p.y, 0., 0., 0., 0.],
            },
            PathEl::LineTo(p) => Command {
                kind: 1,
                p: [p.x, p.y, 0., 0., 0., 0.],
            },
            PathEl::QuadTo(a, b) => Command {
                kind: 2,
                p: [a.x, a.y, b.x, b.y, 0., 0.],
            },
            PathEl::CurveTo(a, b, c) => Command {
                kind: 3,
                p: [a.x, a.y, b.x, b.y, c.x, c.y],
            },
            PathEl::ClosePath => Command {
                kind: 4,
                ..Default::default()
            },
        })
        .collect();
    #[cfg(feature = "metal")]
    {
        let key: Vec<u64> = commands
            .iter()
            .flat_map(|c| std::iter::once(c.kind as u64).chain(c.p.into_iter().map(f64::to_bits)))
            .collect();
        return NATIVE_PATHS.with(|cache| {
            let mut cache = cache.borrow_mut();
            if let Some(path) = cache.paths.get(&key) {
                return unsafe { Owned::new(ffi::q_retain(path.0)) };
            }
            let path = unsafe { Owned::new(ffi::q_path(commands.as_ptr(), commands.len())) };
            let bytes = key.len() * 8;
            if !path.0.is_null() && bytes <= 4 * 1024 * 1024 {
                if cache.paths.len() >= 2048 || cache.bytes + bytes > 4 * 1024 * 1024 {
                    cache.paths.clear();
                    cache.bytes = 0;
                }
                let retained = unsafe { Owned::new(ffi::q_retain(path.0)) };
                cache.paths.insert(key, retained);
                cache.bytes += bytes;
            }
            path
        });
    }
    #[cfg(not(feature = "metal"))]
    unsafe {
        Owned::new(ffi::q_path(commands.as_ptr(), commands.len()))
    }
}
pub fn from_native(p: ffi::Ptr) -> BezPath {
    let mut path = BezPath::new();
    extern "C" fn emit(info: ffi::Ptr, c: Command) {
        unsafe {
            let path = &mut *(info as *mut BezPath);
            let p = c.p;
            match c.kind {
                0 => path.move_to((p[0], p[1])),
                1 => path.line_to((p[0], p[1])),
                2 => path.quad_to((p[0], p[1]), (p[2], p[3])),
                3 => path.curve_to((p[0], p[1]), (p[2], p[3]), (p[4], p[5])),
                _ => path.close_path(),
            }
        }
    }
    if !p.is_null() {
        unsafe { ffi::q_path_elements(p, &mut path as *mut _ as ffi::Ptr, emit) }
    }
    path
}
#[cfg(feature = "metal")]
struct ImmutableNativePath(Owned);
// CGPath instances created here are immutable after construction and Core
// Graphics permits concurrent reads; the owner only performs CFRelease.
#[cfg(feature = "metal")]
unsafe impl Sync for ImmutableNativePath {}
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

#[cfg(feature = "metal")]
#[derive(Clone, PartialEq, Eq)]
struct StrokeCacheKey {
    thickness: u64,
    cap: i32,
    join: i32,
    miter_limit: u64,
    offset: u64,
    dashes: Vec<u64>,
}

#[derive(Clone)]
pub struct Geometry {
    pub stroke: BezPath,
    pub fill: Option<BezPath>,
    pub rule: FillRule,
    source: Option<Arc<dyn IGeometryImpl>>,
    transform: Matrix,
    #[cfg(feature = "metal")]
    native_fill: std::sync::OnceLock<Arc<ImmutableNativePath>>,
    #[cfg(feature = "metal")]
    native_stroke_source: std::sync::OnceLock<Arc<ImmutableNativePath>>,
    #[cfg(feature = "metal")]
    native_stroke: Arc<std::sync::Mutex<Option<(StrokeCacheKey, Arc<ImmutableNativePath>)>>>,
}
impl Geometry {
    #[cfg(feature = "metal")]
    pub fn native_fill(&self) -> Option<ffi::Ptr> {
        let fill = self.fill.as_ref()?;
        Some(
            self.native_fill
                .get_or_init(|| Arc::new(ImmutableNativePath(native(fill))))
                .0
                 .0,
        )
    }
    #[cfg(feature = "metal")]
    pub fn native_stroke(&self, pen: &dyn IPen) -> Option<ffi::Ptr> {
        if self.stroke.is_empty() || pen.thickness() <= 0.0 {
            return None;
        }
        let cap = match pen.line_cap() {
            PenLineCap::Flat => 0,
            PenLineCap::Round => 1,
            PenLineCap::Square => 2,
        };
        let join = match pen.line_join() {
            PenLineJoin::Miter => 0,
            PenLineJoin::Round => 1,
            PenLineJoin::Bevel => 2,
        };
        let dash = pen.dash_style();
        let values: Vec<f64> = dash
            .as_ref()
            .map(|d| d.dashes().unwrap_or_default().iter().map(|v| v * pen.thickness()).collect())
            .unwrap_or_default();
        let offset = dash.as_ref().map_or(0., |d| d.offset() * pen.thickness());
        let key = StrokeCacheKey {
            thickness: pen.thickness().to_bits(),
            cap,
            join,
            miter_limit: pen.miter_limit().to_bits(),
            offset: offset.to_bits(),
            dashes: values.iter().map(|v| v.to_bits()).collect(),
        };
        let mut guard = self.native_stroke.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached_key, cached_path)) = guard.as_ref() {
            if *cached_key == key {
                return Some(cached_path.0 .0);
            }
        }
        let src = self
            .native_stroke_source
            .get_or_init(|| Arc::new(ImmutableNativePath(native(&self.stroke))));
        let stroked = unsafe {
            let p = ffi::q_stroke(
                src.0 .0,
                pen.thickness(),
                cap,
                join,
                pen.miter_limit(),
                values.as_ptr(),
                values.len(),
                offset,
            );
            if p.is_null() {
                return None;
            }
            Arc::new(ImmutableNativePath(Owned::new(p)))
        };
        let ptr = stroked.0 .0;
        *guard = Some((key, stroked));
        Some(ptr)
    }
    pub fn new(path: BezPath, rule: FillRule) -> Arc<Self> {
        Arc::new(Self {
            fill: Some(path.clone()),
            stroke: path,
            rule,
            source: None,
            transform: Matrix::IDENTITY,
            #[cfg(feature = "metal")]
            native_fill: Default::default(),
            #[cfg(feature = "metal")]
            native_stroke_source: Default::default(),
            #[cfg(feature = "metal")]
            native_stroke: Default::default(),
        })
    }
    pub fn paths(stroke: BezPath, fill: Option<BezPath>, rule: FillRule) -> Arc<Self> {
        Arc::new(Self {
            stroke,
            fill,
            rule,
            source: None,
            transform: Matrix::IDENTITY,
            #[cfg(feature = "metal")]
            native_fill: Default::default(),
            #[cfg(feature = "metal")]
            native_stroke_source: Default::default(),
            #[cfg(feature = "metal")]
            native_stroke: Default::default(),
        })
    }
    pub fn rectangle(r: Rect) -> Arc<Self> {
        Self::new(
            kurbo::Rect::new(r.x, r.y, r.right(), r.bottom()).to_path(0.001),
            FillRule::NonZero,
        )
    }
    pub fn ellipse(r: Rect) -> Arc<Self> {
        Self::new(
            kurbo::Ellipse::from_rect(kurbo::Rect::new(r.x, r.y, r.right(), r.bottom()))
                .to_path(0.001),
            FillRule::NonZero,
        )
    }
    pub fn combine(
        a: &dyn IGeometryImpl,
        b: &dyn IGeometryImpl,
        mode: GeometryCombineMode,
    ) -> Arc<Self> {
        let a = a
            .as_any()
            .downcast_ref::<Self>()
            .expect("Quartz geometry required");
        let b = b
            .as_any()
            .downcast_ref::<Self>()
            .expect("Quartz geometry required");
        let empty = BezPath::new();
        let na = native(a.fill.as_ref().unwrap_or(&empty));
        let nb = native(b.fill.as_ref().unwrap_or(&empty));
        let op = match mode {
            GeometryCombineMode::Union => 0,
            GeometryCombineMode::Intersect => 1,
            GeometryCombineMode::Xor => 2,
            GeometryCombineMode::Exclude => 3,
        };
        unsafe {
            let p = ffi::q_combine(
                na.0,
                nb.0,
                op,
                i32::from(a.rule == FillRule::EvenOdd),
                i32::from(b.rule == FillRule::EvenOdd),
            );
            assert!(!p.is_null(), "Core Graphics geometry combination failed");
            let p = Owned::new(p);
            Self::new(from_native(p.0), FillRule::NonZero)
        }
    }
    pub fn stroked(path: &BezPath, pen: &dyn IPen) -> BezPath {
        let p = native(path);
        let cap = match pen.line_cap() {
            PenLineCap::Flat => 0,
            PenLineCap::Round => 1,
            PenLineCap::Square => 2,
        };
        let join = match pen.line_join() {
            PenLineJoin::Miter => 0,
            PenLineJoin::Round => 1,
            PenLineJoin::Bevel => 2,
        };
        let dash = pen.dash_style();
        let values: Vec<f64> = dash
            .as_ref()
            .map(|d| {
                d.dashes()
                    .unwrap_or_default()
                    .iter()
                    .map(|v| v * pen.thickness())
                    .collect()
            })
            .unwrap_or_default();
        let offset = dash.as_ref().map_or(0., |d| d.offset() * pen.thickness());
        unsafe {
            let p = Owned::new(ffi::q_stroke(
                p.0,
                pen.thickness(),
                cap,
                join,
                pen.miter_limit(),
                values.as_ptr(),
                values.len(),
                offset,
            ));
            from_native(p.0)
        }
    }
}
impl IGeometryImpl for Geometry {
    fn bounds(&self) -> Rect {
        match self.fill.as_ref().filter(|p| !p.is_empty()) {
            Some(fill) if self.stroke.is_empty() => rect(fill.bounding_box()),
            Some(fill) => rect(self.stroke.bounding_box().union(fill.bounding_box())),
            None => rect(self.stroke.bounding_box()),
        }
    }
    fn contour_length(&self) -> f64 {
        PathMeasure::new(&self.stroke).length()
    }
    fn get_render_bounds(&self, pen: Option<&dyn IPen>) -> Rect {
        pen.map_or_else(
            || self.bounds(),
            |p| {
                let stroke_rect = if let Some(fast) = fast_bezpath_line_stroke_bounds(&self.stroke, p) {
                    Some(fast)
                } else {
                    let stroke = Self::stroked(&self.stroke, p);
                    (!stroke.is_empty()).then(|| rect(stroke.bounding_box()))
                };
                match (stroke_rect, self.fill.as_ref().filter(|p| !p.is_empty())) {
                    (Some(sr), Some(fill)) => sr.union(rect(fill.bounding_box())),
                    (Some(sr), None) => sr,
                    (None, Some(fill)) => rect(fill.bounding_box()),
                    (None, None) => Rect::default(),
                }
            },
        )
    }
    fn get_widened_geometry(&self, pen: &dyn IPen) -> Arc<dyn IGeometryImpl> {
        Self::new(Self::stroked(&self.stroke, pen), FillRule::NonZero)
    }
    fn fill_contains(&self, p: Point) -> bool {
        self.fill.as_ref().is_some_and(|path| {
            let n = path.winding(point(p));
            if self.rule == FillRule::EvenOdd {
                n % 2 != 0
            } else {
                n != 0
            }
        })
    }
    fn stroke_contains(&self, pen: Option<&dyn IPen>, p: Point) -> bool {
        pen.is_some_and(|pen| Self::stroked(&self.stroke, pen).winding(point(p)) != 0)
    }
    fn get_fill_intersection_result(&self, g: &dyn IGeometryImpl) -> IntersectionResult {
        if !g.as_any().is::<Self>() {
            return IntersectionResult::Empty;
        }
        let combined = Self::combine(self, g, GeometryCombineMode::Intersect);
        let empty = |g: &Self| g.fill.as_ref().is_none_or(|p| p.is_empty());
        if empty(&combined) {
            return IntersectionResult::Empty;
        }
        // Match the established Ferro/Skia orientation: FullyInside means
        // the argument lies inside the receiver. Boolean differences preserve
        // holes and disjoint contours; signed areas can cancel and cannot
        // establish whether a filled path is empty.
        if empty(&Self::combine(g, self, GeometryCombineMode::Exclude)) {
            return IntersectionResult::FullyInside;
        }
        if empty(&Self::combine(self, g, GeometryCombineMode::Exclude)) {
            return IntersectionResult::FullyContains;
        }
        IntersectionResult::Intersects
    }
    fn intersect(&self, g: &dyn IGeometryImpl) -> Option<Arc<dyn IGeometryImpl>> {
        g.as_any().is::<Self>().then(|| {
            Self::combine(self, g, GeometryCombineMode::Intersect) as Arc<dyn IGeometryImpl>
        })
    }
    fn with_transform(&self, m: Matrix) -> Arc<dyn ITransformedGeometryImpl> {
        Arc::new(Self {
            stroke: affine(m) * &self.stroke,
            fill: self.fill.as_ref().map(|p| affine(m) * p),
            rule: self.rule,
            source: Some(Arc::new(self.clone())),
            transform: m,
            #[cfg(feature = "metal")]
            native_fill: Default::default(),
            #[cfg(feature = "metal")]
            native_stroke_source: Default::default(),
            #[cfg(feature = "metal")]
            native_stroke: Default::default(),
        })
    }
    fn try_get_point_at_distance(&self, d: f64) -> Option<Point> {
        self.try_get_point_and_tangent_at_distance(d).map(|p| p.0)
    }
    fn try_get_point_and_tangent_at_distance(&self, d: f64) -> Option<(Point, Point)> {
        PathMeasure::new(&self.stroke)
            .pos_tan(d)
            .map(|(p, v)| (Point::new(p.x, p.y), Point::new(v.x, v.y)))
    }
    fn try_get_segment(&self, start: f64, end: f64, begin: bool) -> Option<Arc<dyn IGeometryImpl>> {
        PathMeasure::new(&self.stroke)
            .get_segment(start, end, begin)
            .map(|p| Self::paths(p, None, self.rule) as Arc<dyn IGeometryImpl>)
    }
    fn try_get_path_data(&self) -> Option<GeometryPathData> {
        let export = |p: &BezPath| GeometryPath {
            fill_rule: self.rule,
            segments: p
                .elements()
                .iter()
                .map(|e| match *e {
                    PathEl::MoveTo(p) => GeometryPathSegment::MoveTo(Point::new(p.x, p.y)),
                    PathEl::LineTo(p) => GeometryPathSegment::LineTo(Point::new(p.x, p.y)),
                    PathEl::QuadTo(a, p) => GeometryPathSegment::QuadraticTo {
                        control: Point::new(a.x, a.y),
                        point: Point::new(p.x, p.y),
                    },
                    PathEl::CurveTo(a, b, p) => GeometryPathSegment::CubicTo {
                        control1: Point::new(a.x, a.y),
                        control2: Point::new(b.x, b.y),
                        point: Point::new(p.x, p.y),
                    },
                    PathEl::ClosePath => GeometryPathSegment::Close,
                })
                .collect(),
        };
        Some(GeometryPathData {
            fill: self.fill.as_ref().map(export),
            stroke: Some(export(&self.stroke)),
        })
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_transformed_geometry(&self) -> Option<&dyn ITransformedGeometryImpl> {
        self.source
            .as_ref()
            .map(|_| self as &dyn ITransformedGeometryImpl)
    }
}
impl ITransformedGeometryImpl for Geometry {
    fn source_geometry(&self) -> Arc<dyn IGeometryImpl> {
        self.source
            .clone()
            .unwrap_or_else(|| Arc::new(self.clone()))
    }
    fn transform(&self) -> Matrix {
        self.transform
    }
}
pub struct Builder {
    stroke: BezPath,
    fill: BezPath,
    rule: FillRule,
    filled: bool,
    start: kurbo::Point,
    broken: bool,
    built: bool,
}
impl Builder {
    pub fn new(source: Option<&dyn IGeometryImpl>) -> Self {
        let g = source.map(|s| {
            s.as_any()
                .downcast_ref::<Geometry>()
                .expect("Quartz geometry required")
        });
        Self {
            stroke: g.map_or_else(BezPath::new, |g| g.stroke.clone()),
            fill: g.and_then(|g| g.fill.clone()).unwrap_or_default(),
            rule: g.map_or(FillRule::EvenOdd, |g| g.rule),
            filled: true,
            start: kurbo::Point::ZERO,
            broken: false,
            built: false,
        }
    }
    fn command(&mut self, e: PathEl, stroked: bool) {
        if stroked {
            self.stroke.push(e)
        } else {
            self.broken = true;
            let p = match e {
                PathEl::LineTo(p) | PathEl::QuadTo(_, p) | PathEl::CurveTo(_, _, p) => p,
                _ => self.start,
            };
            self.stroke.move_to(p)
        }
        if self.filled {
            self.fill.push(e)
        }
    }
}
impl IStreamGeometryBuilder for Builder {
    fn to_geometry(&mut self) -> Arc<dyn IGeometryImpl> {
        assert!(!self.built, "The geometry has already been built");
        self.built = true;
        Geometry::paths(self.stroke.clone(), Some(self.fill.clone()), self.rule)
    }
}
impl IGeometryContext for Builder {
    fn begin_figure(&mut self, p: Point, filled: bool) {
        self.filled = filled;
        self.start = point(p);
        self.broken = false;
        self.stroke.move_to(self.start);
        if filled {
            self.fill.move_to(self.start)
        }
    }
    fn end_figure(&mut self, closed: bool) {
        if closed {
            if self.broken {
                self.stroke.line_to(self.start);
            } else {
                self.stroke.close_path();
            }
            if self.filled {
                self.fill.close_path();
            }
        }
    }
    fn set_fill_rule(&mut self, r: FillRule) {
        self.rule = r
    }
    fn line_to(&mut self, p: Point, s: bool) {
        self.command(PathEl::LineTo(point(p)), s)
    }
    fn cubic_bezier_to(&mut self, a: Point, b: Point, p: Point, s: bool) {
        self.command(PathEl::CurveTo(point(a), point(b), point(p)), s)
    }
    fn quadratic_bezier_to(&mut self, a: Point, p: Point, s: bool) {
        self.command(PathEl::QuadTo(point(a), point(p)), s)
    }
    fn arc_to(
        &mut self,
        p: Point,
        size: Size,
        rotation: f64,
        large: bool,
        sweep: SweepDirection,
        s: bool,
    ) {
        let arc = SvgArc {
            from: self.stroke.current_position().unwrap_or_default(),
            to: point(p),
            radii: Vec2::new(size.width.abs(), size.height.abs()),
            x_rotation: rotation.to_radians(),
            large_arc: large,
            sweep: sweep == SweepDirection::Clockwise,
        };
        if let Some(arc) = kurbo::Arc::from_svg_arc(&arc) {
            arc.to_cubic_beziers(0.001, |a, b, c| self.command(PathEl::CurveTo(a, b, c), s));
        } else {
            self.line_to(p, s)
        }
    }
    fn dispose(&mut self) {}
}
