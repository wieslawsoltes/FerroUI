//! Double-precision world-space and screen-space spatial geometry primitives.
//!
//! World coordinates stay in `f64` across infinite domains (`-1e12..=1e12`) so PCB editors,
//! CAD drawings, Figma-scale design canvases, and node graphs never suffer from `f32`
//! precision jitter far from the origin. Camera-relative projection converts visible
//! coordinates to `f32` only at GPU batch upload time.

use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// Unique identifier for an item hosted on a spatial canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct SpatialId(pub u64);

impl SpatialId {
    /// Sentinel value representing no item.
    pub const INVALID: Self = Self(0);

    #[inline]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }

    #[inline]
    pub const fn is_valid(self) -> bool {
        self.0 != 0
    }
}

/// Logical layer identifier for z-ordering and per-layer visibility/locking (e.g. PCB copper
/// layers, silkscreen, Figma artboards, NodeGraph groups/wires/nodes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct LayerId(pub u32);

impl LayerId {
    /// Default primary content layer.
    pub const DEFAULT: Self = Self(0);

    #[inline]
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }
}

/// Straight 8-bit RGBA color used by backend-independent proxy styles, grid configs, and themes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ColorRgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl ColorRgba {
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    pub const BLACK: Self = Self::rgb(0, 0, 0);

    #[inline]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    #[inline]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Constructs from a `0xAARRGGBB` packed integer.
    #[inline]
    pub const fn from_argb(argb: u32) -> Self {
        Self {
            a: ((argb >> 24) & 0xFF) as u8,
            r: ((argb >> 16) & 0xFF) as u8,
            g: ((argb >> 8) & 0xFF) as u8,
            b: (argb & 0xFF) as u8,
        }
    }

    /// Packs into a `0xAARRGGBB` integer.
    #[inline]
    pub const fn to_argb(self) -> u32 {
        ((self.a as u32) << 24)
            | ((self.r as u32) << 16)
            | ((self.g as u32) << 8)
            | (self.b as u32)
    }

    #[inline]
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    #[inline]
    pub fn with_alpha_factor(self, factor: f64) -> Self {
        let a = ((self.a as f64) * factor.clamp(0.0, 1.0)).round() as u8;
        Self { a, ..self }
    }

    /// Converts to straight `[r, g, b, a]` floats in `0.0..=1.0` for GPU `UiQuad` submission.
    #[inline]
    pub fn to_rgba_f32(self, opacity: f64) -> [f32; 4] {
        let alpha = (f64::from(self.a) / 255.0) * opacity.clamp(0.0, 1.0);
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            alpha as f32,
        ]
    }

    #[cfg(feature = "ferroui")]
    #[inline]
    pub const fn to_ferro_color(self) -> ferroui_base::media::Color {
        ferroui_base::media::Color::from_argb(self.a, self.r, self.g, self.b)
    }

    #[cfg(feature = "ferroui")]
    #[inline]
    pub const fn from_ferro_color(color: ferroui_base::media::Color) -> Self {
        Self {
            r: color.r,
            g: color.g,
            b: color.b,
            a: color.a,
        }
    }
}

/// A 2D point in infinite double-precision world space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldPoint {
    pub x: f64,
    pub y: f64,
}

impl WorldPoint {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    #[inline]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[inline]
    pub const fn from_array(v: [f64; 2]) -> Self {
        Self { x: v[0], y: v[1] }
    }

    #[inline]
    pub const fn to_array(self) -> [f64; 2] {
        [self.x, self.y]
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    #[inline]
    pub fn distance_squared(self, other: Self) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        dx * dx + dy * dy
    }

    #[inline]
    pub fn distance(self, other: Self) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f64) -> Self {
        Self {
            x: self.x + (other.x - self.x) * t,
            y: self.y + (other.y - self.y) * t,
        }
    }

    #[cfg(feature = "ferroui")]
    #[inline]
    pub const fn to_ferro_point(self) -> ferroui_base::Point {
        ferroui_base::Point::new(self.x, self.y)
    }

    #[cfg(feature = "ferroui")]
    #[inline]
    pub const fn from_ferro_point(p: ferroui_base::Point) -> Self {
        Self { x: p.x, y: p.y }
    }
}

/// A 2D displacement or velocity vector in world space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldVec {
    pub x: f64,
    pub y: f64,
}

impl WorldVec {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    #[inline]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn length_squared(self) -> f64 {
        self.x * self.x + self.y * self.y
    }

    #[inline]
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    #[inline]
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    #[inline]
    pub fn normalized(self) -> Self {
        let len = self.length();
        if len > 1e-12 {
            Self {
                x: self.x / len,
                y: self.y / len,
            }
        } else {
            Self::ZERO
        }
    }
}

impl Add<WorldVec> for WorldPoint {
    type Output = WorldPoint;
    #[inline]
    fn add(self, rhs: WorldVec) -> WorldPoint {
        WorldPoint::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl AddAssign<WorldVec> for WorldPoint {
    #[inline]
    fn add_assign(&mut self, rhs: WorldVec) {
        self.x += rhs.x;
        self.y += rhs.y;
    }
}

impl Sub<WorldPoint> for WorldPoint {
    type Output = WorldVec;
    #[inline]
    fn sub(self, rhs: WorldPoint) -> WorldVec {
        WorldVec::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Sub<WorldVec> for WorldPoint {
    type Output = WorldPoint;
    #[inline]
    fn sub(self, rhs: WorldVec) -> WorldPoint {
        WorldPoint::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Add for WorldVec {
    type Output = WorldVec;
    #[inline]
    fn add(self, rhs: WorldVec) -> WorldVec {
        WorldVec::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl AddAssign for WorldVec {
    #[inline]
    fn add_assign(&mut self, rhs: WorldVec) {
        self.x += rhs.x;
        self.y += rhs.y;
    }
}

impl Sub for WorldVec {
    type Output = WorldVec;
    #[inline]
    fn sub(self, rhs: WorldVec) -> WorldVec {
        WorldVec::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl SubAssign for WorldVec {
    #[inline]
    fn sub_assign(&mut self, rhs: WorldVec) {
        self.x -= rhs.x;
        self.y -= rhs.y;
    }
}

impl Mul<f64> for WorldVec {
    type Output = WorldVec;
    #[inline]
    fn mul(self, rhs: f64) -> WorldVec {
        WorldVec::new(self.x * rhs, self.y * rhs)
    }
}

impl Div<f64> for WorldVec {
    type Output = WorldVec;
    #[inline]
    fn div(self, rhs: f64) -> WorldVec {
        WorldVec::new(self.x / rhs, self.y / rhs)
    }
}

impl Neg for WorldVec {
    type Output = WorldVec;
    #[inline]
    fn neg(self) -> WorldVec {
        WorldVec::new(-self.x, -self.y)
    }
}

/// 2D size in world units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldSize {
    pub width: f64,
    pub height: f64,
}

impl WorldSize {
    pub const ZERO: Self = Self {
        width: 0.0,
        height: 0.0,
    };

    #[inline]
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

/// Axis-aligned bounding rectangle in infinite double-precision world space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl WorldRect {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    };

    #[inline]
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width: width.max(0.0),
            height: height.max(0.0),
        }
    }

    #[inline]
    pub fn from_min_max(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Self {
        let x0 = min_x.min(max_x);
        let y0 = min_y.min(max_y);
        let x1 = min_x.max(max_x);
        let y1 = min_y.max(max_y);
        Self {
            x: x0,
            y: y0,
            width: (x1 - x0).max(0.0),
            height: (y1 - y0).max(0.0),
        }
    }

    #[inline]
    pub fn from_points(a: WorldPoint, b: WorldPoint) -> Self {
        Self::from_min_max(a.x, a.y, b.x, b.y)
    }

    #[inline]
    pub fn from_origin_size(origin: WorldPoint, size: WorldSize) -> Self {
        Self::new(origin.x, origin.y, size.width, size.height)
    }

    /// Creates from `[min_x, min_y, max_x, max_y]` (compatible with `ferroui-nodegraph` bounds).
    #[inline]
    pub fn from_ltrb(ltrb: [f64; 4]) -> Self {
        Self::from_min_max(ltrb[0], ltrb[1], ltrb[2], ltrb[3])
    }

    /// Returns `[min_x, min_y, max_x, max_y]`.
    #[inline]
    pub fn to_ltrb(self) -> [f64; 4] {
        [self.x, self.y, self.max_x(), self.max_y()]
    }

    #[inline]
    pub const fn min_x(self) -> f64 {
        self.x
    }

    #[inline]
    pub const fn min_y(self) -> f64 {
        self.y
    }

    #[inline]
    pub fn max_x(self) -> f64 {
        self.x + self.width
    }

    #[inline]
    pub fn max_y(self) -> f64 {
        self.y + self.height
    }

    #[inline]
    pub const fn origin(self) -> WorldPoint {
        WorldPoint::new(self.x, self.y)
    }

    #[inline]
    pub const fn size(self) -> WorldSize {
        WorldSize::new(self.width, self.height)
    }

    #[inline]
    pub fn center(self) -> WorldPoint {
        WorldPoint::new(self.x + self.width * 0.5, self.y + self.height * 0.5)
    }

    #[inline]
    pub fn area(self) -> f64 {
        self.width * self.height
    }

    #[inline]
    pub fn perimeter(self) -> f64 {
        2.0 * (self.width + self.height)
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
    }

    #[inline]
    pub fn contains_point(self, p: WorldPoint) -> bool {
        p.x >= self.x && p.x <= self.max_x() && p.y >= self.y && p.y <= self.max_y()
    }

    #[inline]
    pub fn contains_rect(self, other: Self) -> bool {
        other.x >= self.x
            && other.max_x() <= self.max_x()
            && other.y >= self.y
            && other.max_y() <= self.max_y()
    }

    #[inline]
    pub fn intersects(self, other: Self) -> bool {
        self.x <= other.max_x()
            && other.x <= self.max_x()
            && self.y <= other.max_y()
            && other.y <= self.max_y()
    }

    #[inline]
    pub fn union(self, other: Self) -> Self {
        let min_x = self.x.min(other.x);
        let min_y = self.y.min(other.y);
        let max_x = self.max_x().max(other.max_x());
        let max_y = self.max_y().max(other.max_y());
        Self::from_min_max(min_x, min_y, max_x, max_y)
    }

    #[inline]
    pub fn intersection(self, other: Self) -> Option<Self> {
        let min_x = self.x.max(other.x);
        let min_y = self.y.max(other.y);
        let max_x = self.max_x().min(other.max_x());
        let max_y = self.max_y().min(other.max_y());
        if max_x >= min_x && max_y >= min_y {
            Some(Self::from_min_max(min_x, min_y, max_x, max_y))
        } else {
            None
        }
    }

    #[inline]
    pub fn inflate(self, dx: f64, dy: f64) -> Self {
        Self::new(
            self.x - dx,
            self.y - dy,
            (self.width + dx * 2.0).max(0.0),
            (self.height + dy * 2.0).max(0.0),
        )
    }

    #[inline]
    pub fn translate(self, delta: WorldVec) -> Self {
        Self {
            x: self.x + delta.x,
            y: self.y + delta.y,
            width: self.width,
            height: self.height,
        }
    }

    #[inline]
    pub fn corners(self) -> [WorldPoint; 4] {
        [
            WorldPoint::new(self.x, self.y),
            WorldPoint::new(self.max_x(), self.y),
            WorldPoint::new(self.max_x(), self.max_y()),
            WorldPoint::new(self.x, self.max_y()),
        ]
    }

    #[cfg(feature = "ferroui")]
    #[inline]
    pub const fn to_ferro_rect(self) -> ferroui_base::Rect {
        ferroui_base::Rect::new(self.x, self.y, self.width, self.height)
    }

    #[cfg(feature = "ferroui")]
    #[inline]
    pub fn from_ferro_rect(r: ferroui_base::Rect) -> Self {
        Self::new(r.x, r.y, r.width, r.height)
    }
}

/// A 2D point in viewport device-independent pixels (DIPs), with `(0, 0)` at top-left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreenPoint {
    pub x: f64,
    pub y: f64,
}

impl ScreenPoint {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    #[inline]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn distance_squared(self, other: Self) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        dx * dx + dy * dy
    }

    #[inline]
    pub fn distance(self, other: Self) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    #[cfg(feature = "ferroui")]
    #[inline]
    pub const fn to_ferro_point(self) -> ferroui_base::Point {
        ferroui_base::Point::new(self.x, self.y)
    }

    #[cfg(feature = "ferroui")]
    #[inline]
    pub const fn from_ferro_point(p: ferroui_base::Point) -> Self {
        Self { x: p.x, y: p.y }
    }
}

/// Viewport dimensions in device-independent pixels (DIPs).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreenSize {
    pub width: f64,
    pub height: f64,
}

impl ScreenSize {
    pub const ZERO: Self = Self {
        width: 0.0,
        height: 0.0,
    };

    #[inline]
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            width: width.max(0.0),
            height: height.max(0.0),
        }
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    #[inline]
    pub fn center(self) -> ScreenPoint {
        ScreenPoint::new(self.width * 0.5, self.height * 0.5)
    }

    #[cfg(feature = "ferroui")]
    #[inline]
    pub fn from_ferro_size(s: ferroui_base::Size) -> Self {
        Self::new(s.width, s.height)
    }

    #[cfg(feature = "ferroui")]
    #[inline]
    pub const fn to_ferro_size(self) -> ferroui_base::Size {
        ferroui_base::Size::new(self.width, self.height)
    }
}

/// Axis-aligned rectangle in viewport DIPs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreenRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl ScreenRect {
    #[inline]
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width: width.max(0.0),
            height: height.max(0.0),
        }
    }

    #[inline]
    pub fn from_points(a: ScreenPoint, b: ScreenPoint) -> Self {
        let x0 = a.x.min(b.x);
        let y0 = a.y.min(b.y);
        Self {
            x: x0,
            y: y0,
            width: (a.x - b.x).abs(),
            height: (a.y - b.y).abs(),
        }
    }

    #[inline]
    pub fn max_x(self) -> f64 {
        self.x + self.width
    }

    #[inline]
    pub fn max_y(self) -> f64 {
        self.y + self.height
    }

    #[inline]
    pub fn contains_point(self, p: ScreenPoint) -> bool {
        p.x >= self.x && p.x <= self.max_x() && p.y >= self.y && p.y <= self.max_y()
    }

    #[cfg(feature = "ferroui")]
    #[inline]
    pub const fn to_ferro_rect(self) -> ferroui_base::Rect {
        ferroui_base::Rect::new(self.x, self.y, self.width, self.height)
    }
}

/// 2D affine matrix in row-vector convention `[m11, m12, m21, m22, m31, m32]`
/// matching `ferroui_geometry::Matrix` and `UiQuad::transform`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine2D {
    pub m11: f64,
    pub m12: f64,
    pub m21: f64,
    pub m22: f64,
    pub m31: f64,
    pub m32: f64,
}

impl Default for Affine2D {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Affine2D {
    pub const IDENTITY: Self = Self {
        m11: 1.0,
        m12: 0.0,
        m21: 0.0,
        m22: 1.0,
        m31: 0.0,
        m32: 0.0,
    };

    #[inline]
    pub const fn new(m11: f64, m12: f64, m21: f64, m22: f64, m31: f64, m32: f64) -> Self {
        Self {
            m11,
            m12,
            m21,
            m22,
            m31,
            m32,
        }
    }

    #[inline]
    pub fn transform_point(self, x: f64, y: f64) -> (f64, f64) {
        (
            x * self.m11 + y * self.m21 + self.m31,
            x * self.m12 + y * self.m22 + self.m32,
        )
    }

    #[inline]
    pub fn inverse(self) -> Option<Self> {
        let det = self.m11 * self.m22 - self.m12 * self.m21;
        if det.abs() <= 1e-15 || !det.is_finite() {
            return None;
        }
        let inv = 1.0 / det;
        let m11 = self.m22 * inv;
        let m12 = -self.m12 * inv;
        let m21 = -self.m21 * inv;
        let m22 = self.m11 * inv;
        let m31 = -(self.m31 * m11 + self.m32 * m21);
        let m32 = -(self.m31 * m12 + self.m32 * m22);
        Some(Self {
            m11,
            m12,
            m21,
            m22,
            m31,
            m32,
        })
    }

    #[inline]
    pub fn to_f32_array(self) -> [f32; 6] {
        [
            self.m11 as f32,
            self.m12 as f32,
            self.m21 as f32,
            self.m22 as f32,
            self.m31 as f32,
            self.m32 as f32,
        ]
    }

    #[cfg(feature = "ferroui")]
    #[inline]
    pub fn to_ferro_matrix(self) -> ferroui_base::Matrix {
        ferroui_base::Matrix::new(self.m11, self.m12, self.m21, self.m22, self.m31, self.m32)
    }
}
