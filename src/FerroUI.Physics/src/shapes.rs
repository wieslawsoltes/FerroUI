//! 2D collision shapes, exact mass properties, AABB bounds, and GJK support functions.

use crate::math::{Aabb2, Transform2D, Vec2};
use smallvec::SmallVec;
use std::f32::consts::PI;

/// Number of convex-polygon vertices stored inline without allocation.
pub const MAX_POLYGON_VERTICES: usize = 8;

/// Largest supported hull: contact feature identifiers encode vertex indices in one byte.
pub const MAX_CONVEX_POLYGON_VERTICES: usize = 256;

/// Computed mass, rotational inertia, and local centroid of a shape.
/// Inertia is about the local origin for `compute_mass_properties`, or the
/// centroid for `compute_centered_mass_properties`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MassProperties {
    pub mass: f32,
    pub inertia: f32,
    pub center_of_mass: Vec2,
    pub area: f32,
}

impl MassProperties {
    pub const ZERO: Self = Self {
        mass: 0.0,
        inertia: 0.0,
        center_of_mass: Vec2::ZERO,
        area: 0.0,
    };
}

/// Convex polygon in local coordinates with counter-clockwise winding and precomputed outward edge normals.
#[derive(Clone, Debug, PartialEq)]
pub struct ConvexPolygon {
    pub vertices: SmallVec<[Vec2; MAX_POLYGON_VERTICES]>,
    pub normals: SmallVec<[Vec2; MAX_POLYGON_VERTICES]>,
    pub radius: f32,
}

impl ConvexPolygon {
    /// Constructs a convex polygon from an arbitrary point cloud using Andrew's monotone chain
    /// convex hull algorithm. All hull vertices are retained; this never silently
    /// simplifies collision geometry. Returns `None` for non-finite/degenerate
    /// input or hulls exceeding [`MAX_CONVEX_POLYGON_VERTICES`].
    pub fn from_points(points: &[Vec2]) -> Option<Self> {
        if points.len() < 3 || points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
            return None;
        }
        let mut pts = SmallVec::<[Vec2; MAX_POLYGON_VERTICES]>::from_slice(points);
        // Signed zero is the same geometric coordinate. Ordering -0 before +0
        // can otherwise put an interior point before the true lexicographic
        // extreme and remove a hull corner during monotone-chain construction.
        pts.sort_by(|a, b| {
            if a.x == b.x {
                a.y.total_cmp(&b.y)
            } else {
                a.x.total_cmp(&b.x)
            }
        });
        pts.dedup_by(|a, b| a.x == b.x && a.y == b.y);
        if pts.len() < 3 {
            return None;
        }

        let mut hull = SmallVec::<[Vec2; 16]>::with_capacity(pts.len() * 2);
        // Lower hull
        for &p in &pts {
            while hull.len() >= 2 {
                let a = hull[hull.len() - 2];
                let b = hull[hull.len() - 1];
                if orientation(a, b, p) <= 0.0 {
                    hull.pop();
                } else {
                    break;
                }
            }
            hull.push(p);
        }
        // Upper hull
        let lower_len = hull.len() + 1;
        for &p in pts.iter().rev().skip(1) {
            while hull.len() >= lower_len {
                let a = hull[hull.len() - 2];
                let b = hull[hull.len() - 1];
                if orientation(a, b, p) <= 0.0 {
                    hull.pop();
                } else {
                    break;
                }
            }
            hull.push(p);
        }
        hull.pop();
        if hull.len() < 3 {
            return None;
        }
        if hull.len() > MAX_CONVEX_POLYGON_VERTICES {
            return None;
        }
        Some(Self::from_ccw_unchecked(hull))
    }

    /// Creates a regular convex polygon with `sides` in `3..=256` and circumradius `radius`.
    pub fn regular(sides: usize, radius: f32) -> Self {
        let n = sides.clamp(3, MAX_CONVEX_POLYGON_VERTICES);
        let r = radius.max(1e-3);
        let mut verts = SmallVec::<[Vec2; MAX_POLYGON_VERTICES]>::new();
        for i in 0..n {
            let angle = (i as f32) * (2.0 * PI / n as f32);
            let (s, c) = angle.sin_cos();
            verts.push(Vec2::new(c * r, s * r));
        }
        Self::from_ccw_unchecked(verts)
    }

    /// Creates an axis-aligned box as a 4-vertex convex polygon.
    pub fn rectangle(half_width: f32, half_height: f32) -> Self {
        Self::rectangle_exact(half_width.max(1e-3), half_height.max(1e-3))
    }

    /// Converts existing box geometry without the public constructor's minimum
    /// extent. Collision conversion must not enlarge a valid small collider.
    pub(crate) fn rectangle_exact(hx: f32, hy: f32) -> Self {
        Self {
            vertices: SmallVec::from_slice(&[
                Vec2::new(-hx, -hy),
                Vec2::new(hx, -hy),
                Vec2::new(hx, hy),
                Vec2::new(-hx, hy),
            ]),
            normals: SmallVec::from_slice(&[
                Vec2::new(0.0, -1.0),
                Vec2::X,
                Vec2::Y,
                Vec2::new(-1.0, 0.0),
            ]),
            radius: hx.hypot(hy),
        }
    }

    fn from_ccw_unchecked(verts: impl IntoIterator<Item = Vec2>) -> Self {
        let vertices: SmallVec<[Vec2; MAX_POLYGON_VERTICES]> = verts.into_iter().collect();
        let n = vertices.len();
        let mut normals = SmallVec::with_capacity(n);
        let mut radius = 0.0_f64;
        for i in 0..n {
            let a = vertices[i];
            let b = vertices[(i + 1) % n];
            let dx = b.x as f64 - a.x as f64;
            let dy = b.y as f64 - a.y as f64;
            let length = dx.hypot(dy);
            // The hull is strictly convex; f64 normalization keeps tiny valid
            // edges unit-length instead of treating them as zero vectors.
            normals.push(Vec2::new((dy / length) as f32, (-dx / length) as f32));
            radius = radius.max((a.x as f64).hypot(a.y as f64));
        }
        Self {
            vertices,
            normals,
            radius: radius as f32,
        }
    }

    /// Returns the farthest vertex in local direction `dir`.
    #[inline]
    pub fn support(&self, dir: Vec2) -> Vec2 {
        let mut best_i = 0;
        let mut best_dot = self.vertices[0].dot(dir);
        for i in 1..self.vertices.len() {
            let d = self.vertices[i].dot(dir);
            if d > best_dot {
                best_dot = d;
                best_i = i;
            }
        }
        self.vertices[best_i]
    }
}

/// 2D geometric collision shape.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape2D {
    /// Solid disk centered at the local origin.
    Circle { radius: f32 },
    /// Oriented rectangle centered at the local origin with half-extents `(hx, hy)`.
    Box { half_extents: Vec2 },
    /// Pill shape: Minkowski sum of a vertical segment `[(0, -half_height), (0, +half_height)]` and `radius`.
    Capsule { half_height: f32, radius: f32 },
    /// General convex polygon in local coordinates (up to 8 vertices inline).
    Polygon(ConvexPolygon),
    /// Thin two-sided line segment (ideal for static terrain, walls, platforms).
    Segment { a: Vec2, b: Vec2 },
}

impl Shape2D {
    #[inline]
    pub fn circle(radius: f32) -> Self {
        Self::Circle {
            radius: radius.max(1e-3),
        }
    }

    #[inline]
    pub fn rect(width: f32, height: f32) -> Self {
        Self::Box {
            half_extents: Vec2::new((width * 0.5).max(1e-3), (height * 0.5).max(1e-3)),
        }
    }

    #[inline]
    pub fn box_half_extents(hx: f32, hy: f32) -> Self {
        Self::Box {
            half_extents: Vec2::new(hx.max(1e-3), hy.max(1e-3)),
        }
    }

    #[inline]
    pub fn capsule(half_height: f32, radius: f32) -> Self {
        Self::Capsule {
            half_height: half_height.max(0.0),
            radius: radius.max(1e-3),
        }
    }

    #[inline]
    pub fn regular_polygon(sides: usize, radius: f32) -> Self {
        Self::Polygon(ConvexPolygon::regular(sides, radius))
    }

    #[inline]
    pub fn segment(a: Vec2, b: Vec2) -> Self {
        Self::Segment { a, b }
    }

    /// Exact bounding radius from the local origin (used for CCD & quick cull).
    #[inline]
    pub fn bounding_radius(&self) -> f32 {
        match self {
            Self::Circle { radius } => *radius,
            Self::Box { half_extents } => half_extents.length(),
            Self::Capsule {
                half_height,
                radius,
            } => *half_height + *radius,
            Self::Polygon(p) => p.radius,
            Self::Segment { a, b } => a.length().max(b.length()),
        }
    }

    /// Exact enclosing radius about an arbitrary local point, including a
    /// body's center of mass. Used to bound angular motion without inflating
    /// the bound by a potentially distant modeling origin.
    pub fn bounding_radius_about(&self, local_point: Vec2) -> f32 {
        if local_point == Vec2::ZERO {
            return self.bounding_radius();
        }
        let distance = |point: Vec2| {
            (point.x as f64 - local_point.x as f64).hypot(point.y as f64 - local_point.y as f64)
                as f32
        };
        match self {
            Self::Circle { radius } => distance(Vec2::ZERO) + *radius,
            Self::Box { half_extents } => {
                (local_point.x.abs() + half_extents.x).hypot(local_point.y.abs() + half_extents.y)
            }
            Self::Capsule {
                half_height,
                radius,
            } => {
                distance(Vec2::new(0.0, -*half_height)).max(distance(Vec2::new(0.0, *half_height)))
                    + *radius
            }
            Self::Polygon(polygon) => polygon
                .vertices
                .iter()
                .map(|point| distance(*point))
                .fold(0.0_f32, f32::max),
            Self::Segment { a, b } => distance(*a).max(distance(*b)),
        }
    }

    /// Computes exact world-space AABB for this shape under `transform`.
    pub fn compute_aabb(&self, transform: Transform2D) -> Aabb2 {
        match self {
            Self::Circle { radius } => {
                Aabb2::from_center_half_extents(transform.position, Vec2::splat(*radius))
            }
            Self::Box { half_extents } => {
                let c = transform.rotation.cos.abs();
                let s = transform.rotation.sin.abs();
                let ex = c * half_extents.x + s * half_extents.y;
                let ey = s * half_extents.x + c * half_extents.y;
                Aabb2::from_center_half_extents(transform.position, Vec2::new(ex, ey))
            }
            Self::Capsule {
                half_height,
                radius,
            } => {
                let p0 = transform.transform_point(Vec2::new(0.0, -*half_height));
                let p1 = transform.transform_point(Vec2::new(0.0, *half_height));
                let r = Vec2::splat(*radius);
                Aabb2::new(p0.min(p1) - r, p0.max(p1) + r)
            }
            Self::Polygon(poly) => {
                let first = transform.transform_point(poly.vertices[0]);
                let mut min = first;
                let mut max = first;
                for &v in &poly.vertices[1..] {
                    let w = transform.transform_point(v);
                    min = min.min(w);
                    max = max.max(w);
                }
                Aabb2::new(min, max)
            }
            Self::Segment { a, b } => {
                let wa = transform.transform_point(*a);
                let wb = transform.transform_point(*b);
                // Geometry remains zero-thickness. The broadphase adds its own
                // fat margin; putting padding here makes tight queries report
                // separated parallel segments as overlapping.
                Aabb2::new(wa.min(wb), wa.max(wb))
            }
        }
    }

    /// Computes exact mass, moment of inertia, and centroid for uniform `density`.
    pub fn compute_mass_properties(&self, density: f32) -> MassProperties {
        if !density.is_finite() || density <= 0.0 {
            return MassProperties::ZERO;
        }
        match self {
            Self::Circle { radius } => {
                let r2 = radius * radius;
                let area = PI * r2;
                let mass = density * area;
                let inertia = 0.5 * mass * r2;
                MassProperties {
                    mass,
                    inertia,
                    center_of_mass: Vec2::ZERO,
                    area,
                }
            }
            Self::Box { half_extents } => {
                let w = half_extents.x * 2.0;
                let h = half_extents.y * 2.0;
                let area = w * h;
                let mass = density * area;
                let inertia = mass * (w * w + h * h) / 12.0;
                MassProperties {
                    mass,
                    inertia,
                    center_of_mass: Vec2::ZERO,
                    area,
                }
            }
            Self::Capsule {
                half_height,
                radius,
            } => {
                let h = half_height * 2.0;
                let rect_area = 2.0 * radius * h;
                let circle_area = PI * radius * radius;
                let area = rect_area + circle_area;
                let rect_mass = density * rect_area;
                let circle_mass = density * circle_area;
                let mass = rect_mass + circle_mass;
                let rect_i = rect_mass * (4.0 * radius * radius + h * h) / 12.0;
                // Each semicircle's centroid is 4r/(3pi) beyond its end-cap
                // center. Include the translation cross term for both caps.
                let circle_i = circle_mass
                    * (0.5 * radius * radius
                        + half_height * half_height
                        + 8.0 * half_height * radius / (3.0 * PI));
                MassProperties {
                    mass,
                    inertia: rect_i + circle_i,
                    center_of_mass: Vec2::ZERO,
                    area,
                }
            }
            Self::Polygon(poly) => polygon_mass_properties(poly, density, false),
            Self::Segment { a, b } => segment_mass_properties(*a, *b, density, false),
        }
    }

    /// Computes mass properties with inertia about the centroid, retaining the
    /// centroid in local coordinates. Polygon integration uses translated f64
    /// coordinates; it does not subtract a rounded f32 parallel-axis term.
    pub fn compute_centered_mass_properties(&self, density: f32) -> MassProperties {
        if !density.is_finite() || density <= 0.0 {
            return MassProperties::ZERO;
        }
        match self {
            Self::Polygon(poly) => polygon_mass_properties(poly, density, true),
            Self::Segment { a, b } => segment_mass_properties(*a, *b, density, true),
            _ => self.compute_mass_properties(density),
        }
    }

    /// World-space GJK support point in direction `world_dir`.
    #[inline]
    pub fn support_world(&self, transform: Transform2D, world_dir: Vec2) -> Vec2 {
        let local_dir = transform.inv_transform_vector(world_dir);
        let local_pt = match self {
            Self::Circle { radius } => local_dir.normalize_or_zero() * *radius,
            Self::Box { half_extents } => Vec2::new(
                if local_dir.x >= 0.0 {
                    half_extents.x
                } else {
                    -half_extents.x
                },
                if local_dir.y >= 0.0 {
                    half_extents.y
                } else {
                    -half_extents.y
                },
            ),
            Self::Capsule {
                half_height,
                radius,
            } => {
                let end = Vec2::new(
                    0.0,
                    if local_dir.y >= 0.0 {
                        *half_height
                    } else {
                        -*half_height
                    },
                );
                end + local_dir.normalize_or_zero() * *radius
            }
            Self::Polygon(poly) => poly.support(local_dir),
            Self::Segment { a, b } => {
                if a.dot(local_dir) >= b.dot(local_dir) {
                    *a
                } else {
                    *b
                }
            }
        };
        transform.transform_point(local_pt)
    }

    /// Tests whether a world-space point `p` lies inside (or on) this shape.
    pub fn contains_point(&self, transform: Transform2D, world_point: Vec2) -> bool {
        let local = transform.inv_transform_point(world_point);
        match self {
            Self::Circle { radius } => local.length_squared() <= radius * radius,
            Self::Box { half_extents } => {
                local.x.abs() <= half_extents.x && local.y.abs() <= half_extents.y
            }
            Self::Capsule {
                half_height,
                radius,
            } => {
                let clamped_y = local.y.clamp(-*half_height, *half_height);
                let dx = local.x;
                let dy = local.y - clamped_y;
                dx * dx + dy * dy <= radius * radius
            }
            Self::Polygon(poly) => {
                for i in 0..poly.vertices.len() {
                    if poly.normals[i].dot(local - poly.vertices[i]) > 0.0 {
                        return false;
                    }
                }
                true
            }
            Self::Segment { a, b } => {
                let ab = *b - *a;
                let len2 = ab.length_squared().max(1e-12);
                let t = ((local - *a).dot(ab) / len2).clamp(0.0, 1.0);
                let closest = *a + ab * t;
                local.distance_squared(closest) <= 1e-4
            }
        }
    }

    /// Converts Box into a 4-vertex local polygon representation for unified clipping / rendering.
    pub fn as_polygon_vertices(&self) -> Option<SmallVec<[Vec2; MAX_POLYGON_VERTICES]>> {
        match self {
            Self::Box { half_extents } => {
                let mut v = SmallVec::new();
                v.push(Vec2::new(-half_extents.x, -half_extents.y));
                v.push(Vec2::new(half_extents.x, -half_extents.y));
                v.push(Vec2::new(half_extents.x, half_extents.y));
                v.push(Vec2::new(-half_extents.x, half_extents.y));
                Some(v)
            }
            Self::Polygon(p) => Some(p.vertices.clone()),
            _ => None,
        }
    }
}

/// f64 orientation avoids scale-dependent hull erosion from a fixed area epsilon.
fn orientation(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    (b.x as f64 - a.x as f64) * (c.y as f64 - a.y as f64)
        - (b.y as f64 - a.y as f64) * (c.x as f64 - a.x as f64)
}

fn polygon_mass_properties(poly: &ConvexPolygon, density: f32, centered: bool) -> MassProperties {
    let Some(origin) = poly.vertices.first() else {
        return MassProperties::ZERO;
    };
    let mut area2 = 0.0_f64;
    let mut centroid_x = 0.0_f64;
    let mut centroid_y = 0.0_f64;
    let mut inertia = 0.0_f64;
    for i in 0..poly.vertices.len() {
        let a = poly.vertices[i];
        let b = poly.vertices[(i + 1) % poly.vertices.len()];
        let ax = a.x as f64 - origin.x as f64;
        let ay = a.y as f64 - origin.y as f64;
        let bx = b.x as f64 - origin.x as f64;
        let by = b.y as f64 - origin.y as f64;
        let cross = ax * by - ay * bx;
        area2 += cross;
        centroid_x += (ax + bx) * cross;
        centroid_y += (ay + by) * cross;
        inertia += cross * (ax * ax + ax * bx + bx * bx + ay * ay + ay * by + by * by);
    }
    if !area2.is_finite() || area2 == 0.0 {
        return MassProperties::ZERO;
    }
    let area = area2.abs() * 0.5;
    let mass = area * density as f64;
    let cx = centroid_x / (3.0 * area2);
    let cy = centroid_y / (3.0 * area2);
    let center_x = cx + origin.x as f64;
    let center_y = cy + origin.y as f64;
    let centroidal = (inertia.abs() * density as f64 / 12.0 - mass * (cx * cx + cy * cy)).max(0.0);
    let inertia = if centered {
        centroidal
    } else {
        centroidal + mass * (center_x * center_x + center_y * center_y)
    };
    MassProperties {
        mass: mass as f32,
        inertia: inertia as f32,
        center_of_mass: Vec2::new(center_x as f32, center_y as f32),
        area: area as f32,
    }
}

fn segment_mass_properties(a: Vec2, b: Vec2, density: f32, centered: bool) -> MassProperties {
    let dx = b.x as f64 - a.x as f64;
    let dy = b.y as f64 - a.y as f64;
    let length = dx.hypot(dy).max(1e-3);
    let area = length * 0.05;
    let mass = area * density as f64;
    let cx = (a.x as f64 + b.x as f64) * 0.5;
    let cy = (a.y as f64 + b.y as f64) * 0.5;
    let inertia = mass * (length * length / 12.0 + if centered { 0.0 } else { cx * cx + cy * cy });
    MassProperties {
        mass: mass as f32,
        inertia: inertia as f32,
        center_of_mass: Vec2::new(cx as f32, cy as f32),
        area: area as f32,
    }
}
