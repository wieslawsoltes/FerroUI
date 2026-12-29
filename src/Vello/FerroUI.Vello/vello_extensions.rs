//! Conversions between the types of the base library and those of kurbo and
//! peniko: the counterpart of the Skia backend's extensions.

use ferroui_rendering_contracts::media::imaging::{BitmapBlendingMode, BitmapInterpolationMode};
use ferroui_rendering_contracts::media::{Color, FillRule, GradientSpreadMethod, PenLineCap, PenLineJoin};
use ferroui_rendering_contracts::{Matrix, Point, Rect, RoundedRect, Vector};
use kurbo::{Affine, BezPath, PathEl};
use peniko::color::{AlphaColor, Srgb};
use peniko::{BlendMode, Compose, Extend, Fill, ImageQuality, Mix};

/// The tolerance the paths of shapes and strokes are built with, in the
/// units of the shape.
pub const PATH_TOLERANCE: f64 = 1e-3;

/// Converts a point.
pub fn to_kurbo_point(p: Point) -> kurbo::Point {
    kurbo::Point::new(p.x, p.y)
}

/// Converts a point back.
pub fn to_point(p: kurbo::Point) -> Point {
    Point::new(p.x, p.y)
}

/// Converts a rectangle.
pub fn to_kurbo_rect(r: Rect) -> kurbo::Rect {
    kurbo::Rect::new(r.x, r.y, r.x + r.width, r.y + r.height)
}

/// Converts a rectangle back.
pub fn to_rect(r: kurbo::Rect) -> Rect {
    Rect::new(r.x0, r.y0, r.x1 - r.x0, r.y1 - r.y0)
}

/// Converts the affine part of a matrix. The base library multiplies row
/// vectors (`x' = x * m11 + y * m21 + m31`), kurbo column vectors.
///
/// The perspective column of the matrix is dropped: kurbo and the renderers
/// of the Vello project draw affine transforms only (design document, gaps).
pub fn to_affine(m: Matrix) -> Affine {
    Affine::new([m.m11, m.m12, m.m21, m.m22, m.m31, m.m32])
}

/// Converts a color (not premultiplied, sRGB).
pub fn to_color(c: Color) -> AlphaColor<Srgb> {
    AlphaColor::from_rgba8(c.r, c.g, c.b, c.a)
}

/// Converts a color with its alpha multiplied by `opacity`. The alpha is
/// truncated to a byte, as the Skia backend does.
pub fn to_color_with_opacity(c: Color, opacity: f64) -> AlphaColor<Srgb> {
    AlphaColor::from_rgba8(c.r, c.g, c.b, (c.a as f64 * opacity) as u8)
}

/// Converts a fill rule.
pub fn to_fill(rule: FillRule) -> Fill {
    if rule == FillRule::EvenOdd {
        Fill::EvenOdd
    } else {
        Fill::NonZero
    }
}

/// Converts a gradient spread method.
pub fn to_extend(m: GradientSpreadMethod) -> Extend {
    match m {
        GradientSpreadMethod::Reflect => Extend::Reflect,
        GradientSpreadMethod::Repeat => Extend::Repeat,
        _ => Extend::Pad,
    }
}

/// Converts a line cap.
pub fn to_cap(cap: PenLineCap) -> kurbo::Cap {
    match cap {
        PenLineCap::Round => kurbo::Cap::Round,
        PenLineCap::Square => kurbo::Cap::Square,
        _ => kurbo::Cap::Butt,
    }
}

/// Converts a line join.
pub fn to_join(join: PenLineJoin) -> kurbo::Join {
    match join {
        PenLineJoin::Round => kurbo::Join::Round,
        PenLineJoin::Bevel => kurbo::Join::Bevel,
        _ => kurbo::Join::Miter,
    }
}

/// How an image is sampled in an interpolation mode: the filter, and
/// whether the image is averaged first when it is drawn reduced
/// ([`mipmap_helper`](crate::helpers::mipmap_helper)). The modes are those
/// of the Skia backend: the nearest pixel, bilinear, bilinear with mipmaps
/// for medium quality, and for high quality the bicubic filter of Mitchell
/// when the image is enlarged and bilinear with mipmaps when it is not.
/// The default mode samples without mipmaps at any size, as in the Skia
/// backend (#2218): the levels are built on the processor here; a view that
/// draws images well below their size asks for `MediumQuality`.
pub fn to_sampling(interpolation_mode: BitmapInterpolationMode, is_upscaling: bool) -> (ImageQuality, bool) {
    match interpolation_mode {
        BitmapInterpolationMode::None => (ImageQuality::Low, false),
        BitmapInterpolationMode::Unspecified | BitmapInterpolationMode::LowQuality => (ImageQuality::Medium, false),
        BitmapInterpolationMode::MediumQuality => (ImageQuality::Medium, true),
        BitmapInterpolationMode::HighQuality => {
            if is_upscaling {
                (ImageQuality::High, false)
            } else {
                (ImageQuality::Medium, true)
            }
        }
    }
}

/// Converts a bitmap blending mode. Every mode of the contract has a
/// counterpart: the composition modes are Porter-Duff operators, the others
/// mix functions composed source-over.
pub fn to_blend_mode(blending_mode: BitmapBlendingMode) -> BlendMode {
    let compose = |compose| BlendMode::new(Mix::Normal, compose);
    let mix = |mix| BlendMode::new(mix, Compose::SrcOver);

    match blending_mode {
        BitmapBlendingMode::Unspecified | BitmapBlendingMode::SourceOver => compose(Compose::SrcOver),
        BitmapBlendingMode::Source => compose(Compose::Copy),
        BitmapBlendingMode::Destination => compose(Compose::Dest),
        BitmapBlendingMode::DestinationOver => compose(Compose::DestOver),
        BitmapBlendingMode::SourceIn => compose(Compose::SrcIn),
        BitmapBlendingMode::DestinationIn => compose(Compose::DestIn),
        BitmapBlendingMode::SourceOut => compose(Compose::SrcOut),
        BitmapBlendingMode::DestinationOut => compose(Compose::DestOut),
        BitmapBlendingMode::SourceAtop => compose(Compose::SrcAtop),
        BitmapBlendingMode::DestinationAtop => compose(Compose::DestAtop),
        BitmapBlendingMode::Xor => compose(Compose::Xor),
        BitmapBlendingMode::Plus => compose(Compose::Plus),
        BitmapBlendingMode::Screen => mix(Mix::Screen),
        BitmapBlendingMode::Overlay => mix(Mix::Overlay),
        BitmapBlendingMode::Darken => mix(Mix::Darken),
        BitmapBlendingMode::Lighten => mix(Mix::Lighten),
        BitmapBlendingMode::ColorDodge => mix(Mix::ColorDodge),
        BitmapBlendingMode::ColorBurn => mix(Mix::ColorBurn),
        BitmapBlendingMode::HardLight => mix(Mix::HardLight),
        BitmapBlendingMode::SoftLight => mix(Mix::SoftLight),
        BitmapBlendingMode::Difference => mix(Mix::Difference),
        BitmapBlendingMode::Exclusion => mix(Mix::Exclusion),
        BitmapBlendingMode::Multiply => mix(Mix::Multiply),
        BitmapBlendingMode::Hue => mix(Mix::Hue),
        BitmapBlendingMode::Saturation => mix(Mix::Saturation),
        BitmapBlendingMode::Color => mix(Mix::Color),
        BitmapBlendingMode::Luminosity => mix(Mix::Luminosity),
    }
}

/// The cubic Bezier handle ratio for a quarter circle/ellipse: `4 * (sqrt(2) - 1) / 3`.
/// Max radial error is ~0.0002725 * r (< 0.01 px up to r = 36 px).
const QUARTER_CIRCLE_KAPPA: f64 = 0.552_284_749_830_793_6;

/// Maximum corner radius (in local units) using the single-cubic kappa corner approximation
/// before falling back to `kurbo::Arc::to_cubic_beziers`.
const KAPPA_CORNER_MAX_RADIUS: f64 = 36.0;

/// The path of a rectangle: four lines, clockwise from the top left, closed.
pub fn rect_path(r: Rect) -> BezPath {
    let mut path = BezPath::with_capacity(5);
    path.move_to((r.x, r.y));
    path.line_to((r.x + r.width, r.y));
    path.line_to((r.x + r.width, r.y + r.height));
    path.line_to((r.x, r.y + r.height));
    path.close_path();
    path
}

/// The path of the ellipse inscribed in a rectangle.
///
/// The ellipse is four quarter arcs, so the four points where it touches
/// the rectangle are points of the path and the tight bounds of the path
/// are the rectangle (as the bounds of the oval of the Skia backend are):
/// the path kurbo makes of a whole ellipse divides it into as many equal
/// arcs as the tolerance asks for, whose ends need not be those points, and
/// its curves then reach beyond the rectangle by a little (0.002 of 200).
pub fn ellipse_path(r: Rect) -> BezPath {
    let rect = to_kurbo_rect(r);
    let center = rect.center();
    let radii = kurbo::Vec2::new(rect.width() / 2.0, rect.height() / 2.0);

    let mut path = BezPath::with_capacity(10);
    path.move_to((center.x + radii.x, center.y));
    for quarter in 0..4 {
        let arc = kurbo::Arc::new(
            center,
            radii,
            f64::from(quarter) * std::f64::consts::FRAC_PI_2,
            std::f64::consts::FRAC_PI_2,
            0.0,
        );
        path.extend(arc.append_iter(PATH_TOLERANCE));
    }
    path.close_path();
    path
}

/// Appends a clockwise quarter-ellipse corner onto `path`.
#[inline]
fn append_cw_corner(path: &mut BezPath, center: (f64, f64), radii: Vector, quadrant: u8) {
    if radii.x <= 0.0 || radii.y <= 0.0 {
        return;
    }
    let (rx, ry) = (radii.x, radii.y);
    if rx.max(ry) <= KAPPA_CORNER_MAX_RADIUS {
        let (cx, cy) = center;
        let (kx, ky) = (rx * QUARTER_CIRCLE_KAPPA, ry * QUARTER_CIRCLE_KAPPA);
        match quadrant {
            // Top-right: (cx, cy - ry) -> (cx + rx, cy)
            0 => path.curve_to((cx + kx, cy - ry), (cx + rx, cy - ky), (cx + rx, cy)),
            // Bottom-right: (cx + rx, cy) -> (cx, cy + ry)
            1 => path.curve_to((cx + rx, cy + ky), (cx + kx, cy + ry), (cx, cy + ry)),
            // Bottom-left: (cx, cy + ry) -> (cx - rx, cy)
            2 => path.curve_to((cx - kx, cy + ry), (cx - rx, cy + ky), (cx - rx, cy)),
            // Top-left: (cx - rx, cy) -> (cx, cy - ry)
            _ => path.curve_to((cx - rx, cy - ky), (cx - kx, cy - ry), (cx, cy - ry)),
        }
        return;
    }
    use std::f64::consts::{FRAC_PI_2, PI};
    let start_angle = match quadrant {
        0 => -FRAC_PI_2,
        1 => 0.0,
        2 => FRAC_PI_2,
        _ => PI,
    };
    let arc = kurbo::Arc::new(center, (rx, ry), start_angle, FRAC_PI_2, 0.0);
    arc.to_cubic_beziers(PATH_TOLERANCE, |p1, p2, p3| path.curve_to(p1, p2, p3));
}

/// Appends a counter-clockwise quarter-ellipse corner onto `path` (for NonZero inner holes).
#[inline]
fn append_ccw_corner(path: &mut BezPath, center: (f64, f64), radii: Vector, quadrant: u8) {
    if radii.x <= 0.0 || radii.y <= 0.0 {
        return;
    }
    let (rx, ry) = (radii.x, radii.y);
    if rx.max(ry) <= KAPPA_CORNER_MAX_RADIUS {
        let (cx, cy) = center;
        let (kx, ky) = (rx * QUARTER_CIRCLE_KAPPA, ry * QUARTER_CIRCLE_KAPPA);
        match quadrant {
            // Top-left reverse: (cx, cy - ry) -> (cx - rx, cy)
            3 => path.curve_to((cx - kx, cy - ry), (cx - rx, cy - ky), (cx - rx, cy)),
            // Bottom-left reverse: (cx - rx, cy) -> (cx, cy + ry)
            2 => path.curve_to((cx - rx, cy + ky), (cx - kx, cy + ry), (cx, cy + ry)),
            // Bottom-right reverse: (cx, cy + ry) -> (cx + rx, cy)
            1 => path.curve_to((cx + kx, cy + ry), (cx + rx, cy + ky), (cx + rx, cy)),
            // Top-right reverse: (cx + rx, cy) -> (cx, cy - ry)
            _ => path.curve_to((cx + rx, cy - ky), (cx + kx, cy - ry), (cx, cy - ry)),
        }
        return;
    }
    use std::f64::consts::{FRAC_PI_2, PI};
    let start_angle = match quadrant {
        3 => -FRAC_PI_2,
        2 => PI,
        1 => FRAC_PI_2,
        _ => 0.0,
    };
    let arc = kurbo::Arc::new(center, (rx, ry), start_angle, -FRAC_PI_2, 0.0);
    arc.to_cubic_beziers(PATH_TOLERANCE, |p1, p2, p3| path.curve_to(p1, p2, p3));
}

fn normalized_corner_radii(r: RoundedRect) -> (Vector, Vector, Vector, Vector) {
    let rect = r.rect;
    let (mut tl, mut tr, mut br, mut bl) =
        (r.radii_top_left, r.radii_top_right, r.radii_bottom_right, r.radii_bottom_left);

    let mut scale = 1.0f64;
    for (side, sum) in [
        (rect.width, tl.x + tr.x),
        (rect.width, bl.x + br.x),
        (rect.height, tl.y + bl.y),
        (rect.height, tr.y + br.y),
    ] {
        if sum > side && sum > 0.0 {
            scale = scale.min(side / sum);
        }
    }
    if scale < 1.0 {
        let apply = |v: Vector| Vector::new(v.x * scale, v.y * scale);
        (tl, tr, br, bl) = (apply(tl), apply(tr), apply(br), apply(bl));
    }
    (tl, tr, br, bl)
}

/// The path of a rounded rectangle with elliptical corner radii, clockwise
/// from the top left.
///
/// Radii that do not fit the rectangle are scaled down together, by the
/// smallest ratio of a side to the sum of the two radii on it, as Skia does.
pub fn rounded_rect_path(r: RoundedRect) -> BezPath {
    if !r.is_rounded() {
        return rect_path(r.rect);
    }

    let rect = r.rect;
    let (tl, tr, br, bl) = normalized_corner_radii(r);
    let (left, top, right, bottom) = (rect.x, rect.y, rect.x + rect.width, rect.y + rect.height);
    let mut path = BezPath::with_capacity(14);

    path.move_to((left + tl.x, top));
    path.line_to((right - tr.x, top));
    append_cw_corner(&mut path, (right - tr.x, top + tr.y), tr, 0);
    path.line_to((right, bottom - br.y));
    append_cw_corner(&mut path, (right - br.x, bottom - br.y), br, 1);
    path.line_to((left + bl.x, bottom));
    append_cw_corner(&mut path, (left + bl.x, bottom - bl.y), bl, 2);
    path.line_to((left, top + tl.y));
    append_cw_corner(&mut path, (left + tl.x, top + tl.y), tl, 3);
    path.close_path();
    path
}

/// Builds a NonZero-filled ring path (clockwise outer contour + counter-clockwise inner hole)
/// for rectangle and uniform circular rounded-rectangle borders without invoking `kurbo::stroke`.
pub(crate) fn rounded_rect_ring_path(outer: RoundedRect, inner: Option<RoundedRect>) -> BezPath {
    let mut path = rounded_rect_path(outer);
    let Some(inner) = inner else {
        return path;
    };
    let rect = inner.rect;
    let (left, top, right, bottom) = (rect.x, rect.y, rect.x + rect.width, rect.y + rect.height);
    if !inner.is_rounded() {
        path.move_to((left, top));
        path.line_to((left, bottom));
        path.line_to((right, bottom));
        path.line_to((right, top));
        path.close_path();
        return path;
    }

    let (tl, tr, br, bl) = normalized_corner_radii(inner);
    path.move_to((left + tl.x, top));
    append_ccw_corner(&mut path, (left + tl.x, top + tl.y), tl, 3);
    path.line_to((left, bottom - bl.y));
    append_ccw_corner(&mut path, (left + bl.x, bottom - bl.y), bl, 2);
    path.line_to((right - br.x, bottom));
    append_ccw_corner(&mut path, (right - br.x, bottom - br.y), br, 1);
    path.line_to((right, top + tr.y));
    append_ccw_corner(&mut path, (right - tr.x, top + tr.y), tr, 0);
    path.close_path();
    path
}

// Precomputed interior unit-quarter-circle points (cos(k * pi / (2n)), sin(k * pi / (2n)))
// for k = 1..n-1, guaranteeing sagitta <= 0.05 device pixels (matching CURVE_TOLERANCE).
const QUARTER_ARC_2: [(f64, f64); 1] = [(0.70710678118654757, 0.70710678118654746)];
const QUARTER_ARC_3: [(f64, f64); 2] = [
    (0.86602540378443871, 0.49999999999999994),
    (0.50000000000000011, 0.86602540378443860),
];
const QUARTER_ARC_4: [(f64, f64); 3] = [
    (0.92387953251128674, 0.38268343236508978),
    (0.70710678118654757, 0.70710678118654746),
    (0.38268343236508984, 0.92387953251128674),
];
const QUARTER_ARC_5: [(f64, f64); 4] = [
    (0.95105651629515353, 0.30901699437494740),
    (0.80901699437494745, 0.58778525229247314),
    (0.58778525229247314, 0.80901699437494745),
    (0.30901699437494745, 0.95105651629515353),
];
const QUARTER_ARC_6: [(f64, f64); 5] = [
    (0.96592582628906831, 0.25881904510252074),
    (0.86602540378443871, 0.49999999999999994),
    (0.70710678118654757, 0.70710678118654746),
    (0.50000000000000011, 0.86602540378443860),
    (0.25881904510252074, 0.96592582628906831),
];
const QUARTER_ARC_8: [(f64, f64); 7] = [
    (0.98078528040323043, 0.19509032201612825),
    (0.92387953251128674, 0.38268343236508978),
    (0.83146961230254524, 0.55557023301960218),
    (0.70710678118654757, 0.70710678118654746),
    (0.55557023301960229, 0.83146961230254524),
    (0.38268343236508984, 0.92387953251128674),
    (0.19509032201612833, 0.98078528040323043),
];
const QUARTER_ARC_10: [(f64, f64); 9] = [
    (0.98768834059513777, 0.15643446504023087),
    (0.95105651629515353, 0.30901699437494740),
    (0.89100652418836790, 0.45399049973954675),
    (0.80901699437494745, 0.58778525229247314),
    (0.70710678118654757, 0.70710678118654746),
    (0.58778525229247314, 0.80901699437494745),
    (0.45399049973954680, 0.89100652418836779),
    (0.30901699437494745, 0.95105651629515353),
    (0.15643446504023092, 0.98768834059513777),
];
const QUARTER_ARC_12: [(f64, f64); 11] = [
    (0.99144486137381038, 0.13052619222005157),
    (0.96592582628906831, 0.25881904510252074),
    (0.92387953251128674, 0.38268343236508978),
    (0.86602540378443871, 0.49999999999999994),
    (0.79335334029123517, 0.60876142900872066),
    (0.70710678118654757, 0.70710678118654746),
    (0.60876142900872066, 0.79335334029123517),
    (0.50000000000000011, 0.86602540378443860),
    (0.38268343236508984, 0.92387953251128674),
    (0.25881904510252074, 0.96592582628906831),
    (0.13052619222005171, 0.99144486137381038),
];
const QUARTER_ARC_16: [(f64, f64); 15] = [
    (0.99518472667219693, 0.09801714032956060),
    (0.98078528040323043, 0.19509032201612825),
    (0.95694033573220882, 0.29028467725446233),
    (0.92387953251128674, 0.38268343236508978),
    (0.88192126434835505, 0.47139673682599764),
    (0.83146961230254524, 0.55557023301960218),
    (0.77301045336273699, 0.63439328416364549),
    (0.70710678118654757, 0.70710678118654746),
    (0.63439328416364549, 0.77301045336273699),
    (0.55557023301960229, 0.83146961230254524),
    (0.47139673682599781, 0.88192126434835494),
    (0.38268343236508984, 0.92387953251128674),
    (0.29028467725446233, 0.95694033573220894),
    (0.19509032201612833, 0.98078528040323043),
    (0.09801714032956077, 0.99518472667219682),
];
const QUARTER_ARC_24: [(f64, f64); 23] = [
    (0.99785892323860348, 0.06540312923014306),
    (0.99144486137381038, 0.13052619222005157),
    (0.98078528040323043, 0.19509032201612825),
    (0.96592582628906831, 0.25881904510252074),
    (0.94693012949510569, 0.32143946530316159),
    (0.92387953251128674, 0.38268343236508978),
    (0.89687274153268837, 0.44228869021900125),
    (0.86602540378443871, 0.49999999999999994),
    (0.83146961230254524, 0.55557023301960218),
    (0.79335334029123517, 0.60876142900872066),
    (0.75183980747897738, 0.65934581510006884),
    (0.70710678118654757, 0.70710678118654746),
    (0.65934581510006884, 0.75183980747897738),
    (0.60876142900872066, 0.79335334029123517),
    (0.55557023301960240, 0.83146961230254512),
    (0.50000000000000011, 0.86602540378443860),
    (0.44228869021900125, 0.89687274153268837),
    (0.38268343236508984, 0.92387953251128674),
    (0.32143946530316170, 0.94693012949510558),
    (0.25881904510252074, 0.96592582628906831),
    (0.19509032201612833, 0.98078528040323043),
    (0.13052619222005171, 0.99144486137381038),
    (0.06540312923014327, 0.99785892323860348),
];

#[inline]
fn quarter_arc_table(device_radius: f64) -> Option<&'static [(f64, f64)]> {
    if device_radius <= 0.65 {
        Some(&QUARTER_ARC_2)
    } else if device_radius <= 1.46 {
        Some(&QUARTER_ARC_3)
    } else if device_radius <= 2.60 {
        Some(&QUARTER_ARC_4)
    } else if device_radius <= 4.06 {
        Some(&QUARTER_ARC_5)
    } else if device_radius <= 5.84 {
        Some(&QUARTER_ARC_6)
    } else if device_radius <= 10.38 {
        Some(&QUARTER_ARC_8)
    } else if device_radius <= 16.21 {
        Some(&QUARTER_ARC_10)
    } else if device_radius <= 23.35 {
        Some(&QUARTER_ARC_12)
    } else if device_radius <= 41.50 {
        Some(&QUARTER_ARC_16)
    } else if device_radius <= 93.39 {
        Some(&QUARTER_ARC_24)
    } else {
        None
    }
}

ferroui_rendering_contracts::ferro_thread_local! {
    static SCRATCH_ROUNDED_PATH: std::cell::RefCell<BezPath> = std::cell::RefCell::new(BezPath::with_capacity(128));
}

#[inline]
fn append_cw_flattened_rounded_rect(path: &mut BezPath, r: RoundedRect, a: f64, d: f64, tx: f64, ty: f64) -> bool {
    let rect = r.rect;
    let dl = a * rect.x + tx;
    let dt = d * rect.y + ty;
    let dr = a * (rect.x + rect.width) + tx;
    let db = d * (rect.y + rect.height) + ty;

    if !r.is_rounded() {
        path.move_to((dl, dt));
        path.line_to((dr, dt));
        path.line_to((dr, db));
        path.line_to((dl, db));
        path.close_path();
        return true;
    }

    let (tl, tr, br, bl) = normalized_corner_radii(r);
    let (tlx, tly) = (tl.x * a, tl.y * d);
    let (trx, try_) = (tr.x * a, tr.y * d);
    let (brx, bry) = (br.x * a, br.y * d);
    let (blx, bly) = (bl.x * a, bl.y * d);
    let max_r = tlx.max(tly).max(trx).max(try_).max(brx).max(bry).max(blx).max(bly);
    if quarter_arc_table(max_r).is_none() {
        return false;
    }

    path.move_to((dl + tlx, dt));
    path.line_to((dr - trx, dt));
    if trx > 0.0 && try_ > 0.0 {
        let (cx, cy) = (dr - trx, dt + try_);
        for &(c, s) in quarter_arc_table(trx.max(try_)).unwrap() {
            path.line_to((cx + trx * s, cy - try_ * c));
        }
        path.line_to((dr, cy));
    }
    path.line_to((dr, db - bry));
    if brx > 0.0 && bry > 0.0 {
        let (cx, cy) = (dr - brx, db - bry);
        for &(c, s) in quarter_arc_table(brx.max(bry)).unwrap() {
            path.line_to((cx + brx * c, cy + bry * s));
        }
        path.line_to((cx, db));
    }
    path.line_to((dl + blx, db));
    if blx > 0.0 && bly > 0.0 {
        let (cx, cy) = (dl + blx, db - bly);
        for &(c, s) in quarter_arc_table(blx.max(bly)).unwrap() {
            path.line_to((cx - blx * s, cy + bly * c));
        }
        path.line_to((dl, cy));
    }
    path.line_to((dl, dt + tly));
    if tlx > 0.0 && tly > 0.0 {
        let (cx, cy) = (dl + tlx, dt + tly);
        for &(c, s) in quarter_arc_table(tlx.max(tly)).unwrap() {
            path.line_to((cx - tlx * c, cy - tly * s));
        }
    }
    path.close_path();
    true
}

#[inline]
fn append_ccw_flattened_rounded_rect(path: &mut BezPath, r: RoundedRect, a: f64, d: f64, tx: f64, ty: f64) -> bool {
    let rect = r.rect;
    let dl = a * rect.x + tx;
    let dt = d * rect.y + ty;
    let dr = a * (rect.x + rect.width) + tx;
    let db = d * (rect.y + rect.height) + ty;

    if !r.is_rounded() {
        path.move_to((dl, dt));
        path.line_to((dl, db));
        path.line_to((dr, db));
        path.line_to((dr, dt));
        path.close_path();
        return true;
    }

    let (tl, tr, br, bl) = normalized_corner_radii(r);
    let (tlx, tly) = (tl.x * a, tl.y * d);
    let (trx, try_) = (tr.x * a, tr.y * d);
    let (brx, bry) = (br.x * a, br.y * d);
    let (blx, bly) = (bl.x * a, bl.y * d);
    let max_r = tlx.max(tly).max(trx).max(try_).max(brx).max(bry).max(blx).max(bly);
    if quarter_arc_table(max_r).is_none() {
        return false;
    }

    path.move_to((dl + tlx, dt));
    if tlx > 0.0 && tly > 0.0 {
        let (cx, cy) = (dl + tlx, dt + tly);
        for &(c, s) in quarter_arc_table(tlx.max(tly)).unwrap() {
            path.line_to((cx - tlx * s, cy - tly * c));
        }
        path.line_to((dl, cy));
    }
    path.line_to((dl, db - bly));
    if blx > 0.0 && bly > 0.0 {
        let (cx, cy) = (dl + blx, db - bly);
        for &(c, s) in quarter_arc_table(blx.max(bly)).unwrap() {
            path.line_to((cx - blx * c, cy + bly * s));
        }
        path.line_to((cx, db));
    }
    path.line_to((dr - brx, db));
    if brx > 0.0 && bry > 0.0 {
        let (cx, cy) = (dr - brx, db - bry);
        for &(c, s) in quarter_arc_table(brx.max(bry)).unwrap() {
            path.line_to((cx + brx * s, cy + bry * c));
        }
        path.line_to((dr, cy));
    }
    path.line_to((dr, dt + try_));
    if trx > 0.0 && try_ > 0.0 {
        let (cx, cy) = (dr - trx, dt + try_);
        for &(c, s) in quarter_arc_table(trx.max(try_)).unwrap() {
            path.line_to((cx + trx * c, cy - try_ * s));
        }
        path.line_to((cx, dt));
    }
    path.close_path();
    true
}

/// Evaluates `f` with a pre-flattened device-space polygon in a reusable thread-local
/// `BezPath` when `transform` is axis-aligned with positive scale and corner radii fit the
/// lookup tables (`<= 93.39` device pixels), avoiding per-draw `BezPath` heap allocation and
/// `kurbo::flatten` curve subdivision. Falls back to `rounded_rect_path(r)` otherwise.
pub(crate) fn with_flattened_rounded_rect<R>(
    r: RoundedRect,
    transform: Affine,
    allow_pre_flatten: bool,
    f: impl FnOnce(&BezPath, Affine) -> R,
) -> R {
    let mut f = Some(f);
    if allow_pre_flatten {
        let [a, b, c, d, tx, ty] = transform.as_coeffs();
        if b == 0.0 && c == 0.0 && a > 0.0 && d > 0.0 && transform.is_finite() {
            let built = SCRATCH_ROUNDED_PATH.with(|scratch| {
                if let Ok(mut buf) = scratch.try_borrow_mut() {
                    buf.truncate(0);
                    if append_cw_flattened_rounded_rect(&mut buf, r, a, d, tx, ty) {
                        return Some((f.take().unwrap())(&buf, Affine::IDENTITY));
                    }
                }
                None
            });
            if let Some(res) = built {
                return res;
            }
        }
    }
    let path = rounded_rect_path(r);
    (f.unwrap())(&path, transform)
}

/// Like [`with_flattened_rounded_rect`], for a NonZero CW-outer + CCW-inner border ring.
pub(crate) fn with_flattened_rounded_rect_ring<R>(
    outer: RoundedRect,
    inner: Option<RoundedRect>,
    transform: Affine,
    allow_pre_flatten: bool,
    f: impl FnOnce(&BezPath, Affine) -> R,
) -> R {
    let mut f = Some(f);
    if allow_pre_flatten {
        let [a, b, c, d, tx, ty] = transform.as_coeffs();
        if b == 0.0 && c == 0.0 && a > 0.0 && d > 0.0 && transform.is_finite() {
            let built = SCRATCH_ROUNDED_PATH.with(|scratch| {
                if let Ok(mut buf) = scratch.try_borrow_mut() {
                    buf.truncate(0);
                    let ok = append_cw_flattened_rounded_rect(&mut buf, outer, a, d, tx, ty)
                        && match inner {
                            Some(inner) => append_ccw_flattened_rounded_rect(&mut buf, inner, a, d, tx, ty),
                            None => true,
                        };
                    if ok {
                        return Some((f.take().unwrap())(&buf, Affine::IDENTITY));
                    }
                }
                None
            });
            if let Some(res) = built {
                return res;
            }
        }
    }
    let path = rounded_rect_ring_path(outer, inner);
    (f.unwrap())(&path, transform)
}

/// A copy of a path in which every figure is closed: what filling and hit
/// testing a fill see, since an open figure is filled as if it were closed.
pub fn closed_path(path: &BezPath) -> BezPath {
    let mut closed = BezPath::new();
    let mut open = false;

    for element in path.elements() {
        match element {
            PathEl::MoveTo(_) => {
                if open {
                    closed.close_path();
                }
                open = true;
            }
            PathEl::ClosePath => open = false,
            _ => {}
        }
        closed.push(*element);
    }
    if open {
        closed.close_path();
    }

    closed
}
