//! Narrowphase collision detection: analytic primitives, SAT + Sutherland-Hodgman 2-point
//! manifold clipping, GJK/EPA general convex fallback, and swept conservative-advancement CCD.

use crate::body::BodyHandle;
use crate::math::{Transform2D, Vec2};
use crate::shapes::{ConvexPolygon, Shape2D};
use smallvec::SmallVec;

/// Maximum contact points per 2D manifold (a face-face contact has up to 2 points).
pub const MAX_MANIFOLD_POINTS: usize = 2;

/// Persistent geometric feature identifier used to match contact points across frames for warm-starting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FeatureId {
    pub reference_edge: u8,
    pub incident_edge: u8,
    pub vertex: u8,
    pub flipped: u8,
}

/// A single contact point in a [`ContactManifold`].
#[derive(Clone, Copy, Debug)]
pub struct ContactPoint {
    /// World-space contact location.
    pub position: Vec2,
    /// Penetration depth (`> 0` when overlapping).
    pub depth: f32,
    /// Feature ID for warm-start impulse caching.
    pub feature_id: FeatureId,
    /// Warm-started / accumulated normal impulse.
    pub normal_impulse: f32,
    /// Warm-started / accumulated tangent (friction) impulse.
    pub tangent_impulse: f32,
}

/// Complete contact manifold between two bodies `body_a` and `body_b`.
///
/// The contact `normal` always points **from `body_a` toward `body_b`**.
#[derive(Clone, Debug)]
pub struct ContactManifold {
    pub body_a: BodyHandle,
    pub body_b: BodyHandle,
    pub normal: Vec2,
    pub points: SmallVec<[ContactPoint; MAX_MANIFOLD_POINTS]>,
    pub friction: f32,
    pub restitution: f32,
    pub is_sensor: bool,
}

impl ContactManifold {
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
}

/// Computes a contact manifold between `shape_a` (at `tf_a`) and `shape_b` (at `tf_b`).
/// Returns `None` if separated.
pub fn collide_shapes(
    body_a: BodyHandle,
    shape_a: &Shape2D,
    tf_a: Transform2D,
    body_b: BodyHandle,
    shape_b: &Shape2D,
    tf_b: Transform2D,
) -> Option<ContactManifold> {
    let mut manifold = match (shape_a, shape_b) {
        (Shape2D::Circle { radius: ra }, Shape2D::Circle { radius: rb }) => {
            collide_circle_circle(tf_a.position, *ra, tf_b.position, *rb)
        }
        (Shape2D::Circle { radius }, Shape2D::Box { half_extents }) => {
            collide_circle_box(tf_a.position, *radius, *half_extents, tf_b)
        }
        (Shape2D::Box { half_extents }, Shape2D::Circle { radius }) => {
            collide_circle_box(tf_b.position, *radius, *half_extents, tf_a).map(flip_manifold)
        }
        (Shape2D::Circle { radius }, Shape2D::Polygon(poly)) => {
            collide_circle_polygon(tf_a.position, *radius, poly, tf_b)
        }
        (Shape2D::Polygon(poly), Shape2D::Circle { radius }) => {
            collide_circle_polygon(tf_b.position, *radius, poly, tf_a).map(flip_manifold)
        }
        (Shape2D::Circle { radius }, Shape2D::Segment { a, b }) => collide_circle_segment(
            tf_a.position,
            *radius,
            tf_b.transform_point(*a),
            tf_b.transform_point(*b),
        ),
        (Shape2D::Segment { a, b }, Shape2D::Circle { radius }) => collide_circle_segment(
            tf_b.position,
            *radius,
            tf_a.transform_point(*a),
            tf_a.transform_point(*b),
        )
        .map(flip_manifold),
        (
            Shape2D::Circle { radius },
            Shape2D::Capsule {
                half_height,
                radius: cap_radius,
            },
        ) => collide_circle_capsule(tf_a.position, *radius, *half_height, *cap_radius, tf_b),
        (
            Shape2D::Capsule {
                half_height,
                radius: cap_radius,
            },
            Shape2D::Circle { radius },
        ) => collide_circle_capsule(tf_b.position, *radius, *half_height, *cap_radius, tf_a)
            .map(flip_manifold),
        (
            Shape2D::Capsule {
                half_height: ha,
                radius: ra,
            },
            Shape2D::Capsule {
                half_height: hb,
                radius: rb,
            },
        ) => collide_capsule_capsule(*ha, *ra, tf_a, *hb, *rb, tf_b),
        (Shape2D::Box { half_extents: ha }, Shape2D::Box { half_extents: hb }) => {
            let pa = ConvexPolygon::rectangle_exact(ha.x, ha.y);
            let pb = ConvexPolygon::rectangle_exact(hb.x, hb.y);
            collide_polygon_polygon(&pa, tf_a, &pb, tf_b)
        }
        (Shape2D::Box { half_extents }, Shape2D::Polygon(poly)) => {
            let pa = ConvexPolygon::rectangle_exact(half_extents.x, half_extents.y);
            collide_polygon_polygon(&pa, tf_a, poly, tf_b)
        }
        (Shape2D::Polygon(poly), Shape2D::Box { half_extents }) => {
            let pb = ConvexPolygon::rectangle_exact(half_extents.x, half_extents.y);
            collide_polygon_polygon(poly, tf_a, &pb, tf_b)
        }
        (Shape2D::Polygon(pa), Shape2D::Polygon(pb)) => collide_polygon_polygon(pa, tf_a, pb, tf_b),
        (
            Shape2D::Capsule {
                half_height,
                radius,
            },
            Shape2D::Box { half_extents },
        ) => collide_capsule_box(*half_height, *radius, tf_a, *half_extents, tf_b),
        (
            Shape2D::Box { half_extents },
            Shape2D::Capsule {
                half_height,
                radius,
            },
        ) => {
            collide_capsule_box(*half_height, *radius, tf_b, *half_extents, tf_a).map(flip_manifold)
        }
        (
            Shape2D::Capsule {
                half_height,
                radius,
            },
            Shape2D::Polygon(poly),
        ) => collide_capsule_polygon(*half_height, *radius, tf_a, poly, tf_b),
        (
            Shape2D::Polygon(poly),
            Shape2D::Capsule {
                half_height,
                radius,
            },
        ) => collide_capsule_polygon(*half_height, *radius, tf_b, poly, tf_a).map(flip_manifold),
        (Shape2D::Segment { a, b }, other) => {
            let wa = tf_a.transform_point(*a);
            let wb = tf_a.transform_point(*b);
            collide_segment_general(wa, wb, other, tf_b)
        }
        (other, Shape2D::Segment { a, b }) => {
            let wa = tf_b.transform_point(*a);
            let wb = tf_b.transform_point(*b);
            collide_segment_general(wa, wb, other, tf_a).map(flip_manifold)
        }
    }?;

    manifold.body_a = body_a;
    manifold.body_b = body_b;
    Some(manifold)
}

fn flip_manifold(mut m: ContactManifold) -> ContactManifold {
    m.normal = -m.normal;
    for pt in &mut m.points {
        pt.feature_id.flipped ^= 1;
    }
    m
}

fn make_single_manifold(
    normal: Vec2,
    position: Vec2,
    depth: f32,
    feature_id: FeatureId,
) -> ContactManifold {
    let mut points = SmallVec::new();
    points.push(ContactPoint {
        position,
        depth,
        feature_id,
        normal_impulse: 0.0,
        tangent_impulse: 0.0,
    });
    ContactManifold {
        body_a: BodyHandle::INVALID,
        body_b: BodyHandle::INVALID,
        normal,
        points,
        friction: 0.0,
        restitution: 0.0,
        is_sensor: false,
    }
}

/// Circle vs Circle exact contact.
fn collide_circle_circle(pos_a: Vec2, ra: f32, pos_b: Vec2, rb: f32) -> Option<ContactManifold> {
    let delta = pos_b - pos_a;
    let dist = delta.x.hypot(delta.y);
    let r_sum = ra + rb;
    if dist > r_sum {
        return None;
    }
    let (normal, depth, contact_pos) = if dist > 0.0 {
        let n = delta * (1.0 / dist);
        let depth = r_sum - dist;
        let p = pos_a + n * (ra - 0.5 * depth);
        (n, depth, p)
    } else {
        (Vec2::Y, r_sum, pos_a)
    };
    Some(make_single_manifold(
        normal,
        contact_pos,
        depth,
        FeatureId::default(),
    ))
}

/// A circle whose center lies on the capsule core must leave through its side,
/// not travel along the core by an insufficient radius-only penetration depth.
fn collide_circle_capsule(
    circle_pos: Vec2,
    circle_radius: f32,
    half_height: f32,
    radius: f32,
    tf: Transform2D,
) -> Option<ContactManifold> {
    let p0 = tf.transform_point(Vec2::new(0.0, -half_height));
    let p1 = tf.transform_point(Vec2::new(0.0, half_height));
    let closest = closest_point_on_segment(circle_pos, p0, p1);
    if closest != circle_pos {
        return collide_circle_circle(circle_pos, circle_radius, closest, radius);
    }
    let normal = -tf.transform_vector(Vec2::X);
    Some(make_single_manifold(
        normal,
        circle_pos + normal * (0.5 * (circle_radius - radius)),
        circle_radius + radius,
        FeatureId::default(),
    ))
}

fn collide_capsule_capsule(
    ha: f32,
    ra: f32,
    ta: Transform2D,
    hb: f32,
    rb: f32,
    tb: Transform2D,
) -> Option<ContactManifold> {
    if ha == 0.0 {
        return collide_circle_capsule(ta.position, ra, hb, rb, tb);
    }
    if hb == 0.0 {
        return collide_circle_capsule(tb.position, rb, ha, ra, ta).map(flip_manifold);
    }
    let a0 = ta.transform_point(Vec2::new(0.0, -ha));
    let a1 = ta.transform_point(Vec2::new(0.0, ha));
    let b0 = tb.transform_point(Vec2::new(0.0, -hb));
    let b1 = tb.transform_point(Vec2::new(0.0, hb));
    let (ca, cb) = closest_points_between_segments(a0, a1, b0, b1);
    if ca.distance_squared(cb) <= 1e-12 {
        return gjk_epa_fallback(
            &Shape2D::Capsule {
                half_height: ha,
                radius: ra,
            },
            ta,
            &Shape2D::Capsule {
                half_height: hb,
                radius: rb,
            },
            tb,
        );
    }
    let mut manifold = collide_circle_circle(ca, ra, cb, rb)?;
    let axis_a = ta.transform_vector(Vec2::Y);
    let axis_b = tb.transform_vector(Vec2::Y);
    // Parallel side contacts have a line of equally close witnesses. Keep both
    // ends of its overlap to avoid artificial torque from a single cap contact.
    if ha > 1e-6 && hb > 1e-6 && axis_a.cross(axis_b).abs() <= 1e-6 {
        let t0 = (b0 - a0).dot(axis_a);
        let t1 = (b1 - a0).dot(axis_a);
        let lo = t0.min(t1).max(0.0);
        let hi = t0.max(t1).min(2.0 * ha);
        if hi - lo > 1e-5 {
            manifold.points.clear();
            for (index, t) in [lo, hi].into_iter().enumerate() {
                let pa = a0 + axis_a * t;
                let pb = closest_point_on_segment(pa, b0, b1);
                let distance = pa.distance(pb);
                if distance <= ra + rb {
                    manifold.points.push(ContactPoint {
                        position: (pa + pb + manifold.normal * (ra - rb)) * 0.5,
                        depth: (ra + rb - distance).max(0.0),
                        feature_id: FeatureId {
                            vertex: index as u8,
                            ..Default::default()
                        },
                        normal_impulse: 0.0,
                        tangent_impulse: 0.0,
                    });
                }
            }
        }
    }
    Some(manifold)
}

/// Circle (A) vs Oriented Box (B) exact closest-point contact.
fn collide_circle_box(
    circle_pos: Vec2,
    radius: f32,
    half_extents: Vec2,
    box_tf: Transform2D,
) -> Option<ContactManifold> {
    let local_center = box_tf.inv_transform_point(circle_pos);
    let clamped = local_center.clamp(-half_extents, half_extents);
    let diff = local_center - clamped;
    let dist = diff.x.hypot(diff.y);

    if dist > radius {
        return None;
    }

    if dist > 0.0 {
        // Normal from circle (A) toward box (B)
        let local_normal = -diff * (1.0 / dist);
        let world_normal = box_tf.transform_vector(local_normal);
        let world_contact = box_tf.transform_point(clamped);
        return Some(make_single_manifold(
            world_normal,
            world_contact,
            radius - dist,
            FeatureId {
                reference_edge: 1,
                ..Default::default()
            },
        ));
    }

    // Circle center is inside the box: push out along shallowest axis
    let dx = half_extents.x - local_center.x.abs();
    let dy = half_extents.y - local_center.y.abs();
    let (local_normal, depth, local_contact) = if dx < dy {
        let sign = if local_center.x >= 0.0 { 1.0 } else { -1.0 };
        // Outward from box is +sign X, so normal from circle -> box is -sign X
        (
            Vec2::new(-sign, 0.0),
            dx + radius,
            Vec2::new(sign * half_extents.x, local_center.y),
        )
    } else {
        let sign = if local_center.y >= 0.0 { 1.0 } else { -1.0 };
        (
            Vec2::new(0.0, -sign),
            dy + radius,
            Vec2::new(local_center.x, sign * half_extents.y),
        )
    };

    Some(make_single_manifold(
        box_tf.transform_vector(local_normal),
        box_tf.transform_point(local_contact),
        depth,
        FeatureId {
            reference_edge: 2,
            ..Default::default()
        },
    ))
}

/// Circle (A) vs ConvexPolygon (B) using Voronoi edge projection.
fn collide_circle_polygon(
    circle_pos: Vec2,
    radius: f32,
    poly: &ConvexPolygon,
    poly_tf: Transform2D,
) -> Option<ContactManifold> {
    let c = poly_tf.inv_transform_point(circle_pos);
    let n = poly.vertices.len();

    let mut max_sep = f32::NEG_INFINITY;
    let mut best_edge = 0usize;

    for i in 0..n {
        let sep = poly.normals[i].dot(c - poly.vertices[i]);
        if sep > radius {
            return None;
        }
        if sep > max_sep {
            max_sep = sep;
            best_edge = i;
        }
    }

    let v1 = poly.vertices[best_edge];
    let v2 = poly.vertices[(best_edge + 1) % n];

    // Inside polygon
    if max_sep <= 0.0 {
        let world_normal = -poly_tf.transform_vector(poly.normals[best_edge]);
        let world_pos = poly_tf.transform_point(c - poly.normals[best_edge] * max_sep);
        return Some(make_single_manifold(
            world_normal,
            world_pos,
            radius - max_sep,
            FeatureId {
                reference_edge: best_edge as u8,
                ..Default::default()
            },
        ));
    }

    // Voronoi region test on best edge
    let edge = v2 - v1;
    let u1 = (c - v1).dot(edge);
    let u2 = (c - v2).dot(-edge);

    let closest = if u1 <= 0.0 {
        v1
    } else if u2 <= 0.0 {
        v2
    } else {
        closest_point_on_segment(c, v1, v2)
    };

    let diff = c - closest;
    let dist = diff.x.hypot(diff.y);
    if dist > radius {
        return None;
    }

    let local_normal = if dist > 0.0 {
        -diff * (1.0 / dist)
    } else {
        -poly.normals[best_edge]
    };
    Some(make_single_manifold(
        poly_tf.transform_vector(local_normal),
        poly_tf.transform_point(closest),
        radius - dist,
        FeatureId {
            reference_edge: best_edge as u8,
            ..Default::default()
        },
    ))
}

fn collide_circle_segment(
    circle_pos: Vec2,
    radius: f32,
    a: Vec2,
    b: Vec2,
) -> Option<ContactManifold> {
    let closest = closest_point_on_segment(circle_pos, a, b);
    let diff = closest - circle_pos;
    let dist = diff.x.hypot(diff.y);
    if dist > radius {
        return None;
    }
    let normal = if dist > 0.0 {
        diff * (1.0 / dist)
    } else {
        let edge = b - a;
        let length = edge.x.hypot(edge.y);
        if length > 0.0 {
            edge.perp() / length
        } else {
            Vec2::X
        }
    };
    Some(make_single_manifold(
        normal,
        closest,
        radius - dist,
        FeatureId::default(),
    ))
}

/// SAT + Sutherland-Hodgman 2-point contact manifold clipping for Polygon vs Polygon (and Box vs Box).
fn collide_polygon_polygon(
    poly_a: &ConvexPolygon,
    tf_a: Transform2D,
    poly_b: &ConvexPolygon,
    tf_b: Transform2D,
) -> Option<ContactManifold> {
    let (sep_a, edge_a) = find_max_separation(poly_a, tf_a, poly_b, tf_b);
    if sep_a > 0.0 {
        return None;
    }
    let (sep_b, edge_b) = find_max_separation(poly_b, tf_b, poly_a, tf_a);
    if sep_b > 0.0 {
        return None;
    }

    // Small bias toward A to reduce axis flipping jitter on near-tied edges
    const RELATIVE_TOL: f32 = 0.98;
    const ABSOLUTE_TOL: f32 = 0.001;
    let flip = sep_b > RELATIVE_TOL * sep_a + ABSOLUTE_TOL;

    let (ref_poly, ref_tf, inc_poly, inc_tf, ref_edge) = if !flip {
        (poly_a, tf_a, poly_b, tf_b, edge_a)
    } else {
        (poly_b, tf_b, poly_a, tf_a, edge_b)
    };

    let ref_normal_world = ref_tf.transform_vector(ref_poly.normals[ref_edge]);
    let ref_v1 = ref_tf.transform_point(ref_poly.vertices[ref_edge]);
    let ref_v2 =
        ref_tf.transform_point(ref_poly.vertices[(ref_edge + 1) % ref_poly.vertices.len()]);

    // Find most anti-parallel incident face on inc_poly
    let ref_normal_in_inc = inc_tf.inv_transform_vector(ref_normal_world);
    let mut inc_edge = 0usize;
    let mut min_dot = f32::INFINITY;
    for i in 0..inc_poly.normals.len() {
        let d = ref_normal_in_inc.dot(inc_poly.normals[i]);
        if d < min_dot {
            min_dot = d;
            inc_edge = i;
        }
    }

    let inc_i1 = inc_edge;
    let inc_i2 = (inc_edge + 1) % inc_poly.vertices.len();
    let clip_in = [
        ClipVertex {
            pos: inc_tf.transform_point(inc_poly.vertices[inc_i1]),
            vertex: inc_i1 as u8,
        },
        ClipVertex {
            pos: inc_tf.transform_point(inc_poly.vertices[inc_i2]),
            vertex: inc_i2 as u8,
        },
    ];

    let tangent = (ref_v2 - ref_v1).normalize_or_zero();
    let neg_offset = -tangent.dot(ref_v1);
    let pos_offset = tangent.dot(ref_v2);

    let clip1 = clip_segment_to_line(&clip_in, -tangent, neg_offset)?;
    let clip2 = clip_segment_to_line(&clip1, tangent, pos_offset)?;

    let ref_plane_offset = ref_normal_world.dot(ref_v1);
    let mut points = SmallVec::new();
    for cv in clip2 {
        let separation = ref_normal_world.dot(cv.pos) - ref_plane_offset;
        if separation <= 1e-4 {
            let depth = (-separation).max(0.0);
            points.push(ContactPoint {
                position: cv.pos,
                depth,
                feature_id: FeatureId {
                    reference_edge: ref_edge as u8,
                    incident_edge: inc_edge as u8,
                    vertex: cv.vertex,
                    flipped: u8::from(flip),
                },
                normal_impulse: 0.0,
                tangent_impulse: 0.0,
            });
        }
    }

    if points.is_empty() {
        return None;
    }

    let normal = if flip {
        -ref_normal_world
    } else {
        ref_normal_world
    };
    Some(ContactManifold {
        body_a: BodyHandle::INVALID,
        body_b: BodyHandle::INVALID,
        normal,
        points,
        friction: 0.0,
        restitution: 0.0,
        is_sensor: false,
    })
}

fn find_max_separation(
    poly_a: &ConvexPolygon,
    tf_a: Transform2D,
    poly_b: &ConvexPolygon,
    tf_b: Transform2D,
) -> (f32, usize) {
    let mut max_sep = f32::NEG_INFINITY;
    let mut best_edge = 0usize;
    let mut support_index = 0usize;
    for i in 0..poly_a.vertices.len() {
        let n_world = tf_a.transform_vector(poly_a.normals[i]);
        let v_world = tf_a.transform_point(poly_a.vertices[i]);
        let direction = tf_b.inv_transform_vector(-n_world);
        let mut best_dot = poly_b.vertices[support_index].dot(direction);
        if i == 0 {
            for (index, vertex) in poly_b.vertices.iter().enumerate().skip(1) {
                let dot = vertex.dot(direction);
                if dot > best_dot {
                    best_dot = dot;
                    support_index = index;
                }
            }
        } else {
            // CCW face normals rotate monotonically. The support vertex of a
            // convex CCW polygon advances in the same order, amortizing SAT
            // support search to a single traversal instead of N×M dot products.
            for _ in 0..poly_b.vertices.len() {
                let next = (support_index + 1) % poly_b.vertices.len();
                let dot = poly_b.vertices[next].dot(direction);
                if dot <= best_dot {
                    break;
                }
                best_dot = dot;
                support_index = next;
            }
        }
        let support_b = tf_b.transform_point(poly_b.vertices[support_index]);
        let sep = (support_b - v_world).dot(n_world);
        if sep > max_sep {
            max_sep = sep;
            best_edge = i;
        }
    }
    (max_sep, best_edge)
}

#[derive(Clone, Copy)]
struct ClipVertex {
    pos: Vec2,
    vertex: u8,
}

fn clip_segment_to_line(
    v_in: &[ClipVertex; 2],
    normal: Vec2,
    offset: f32,
) -> Option<[ClipVertex; 2]> {
    let d0 = normal.dot(v_in[0].pos) - offset;
    let d1 = normal.dot(v_in[1].pos) - offset;
    let mut out = [v_in[0]; 2];
    let mut count = 0usize;

    if d0 <= 0.0 {
        out[count] = v_in[0];
        count += 1;
    }
    if d1 <= 0.0 {
        out[count] = v_in[1];
        count += 1;
    }
    if d0 * d1 < 0.0 && count < 2 {
        let alpha = d0 / (d0 - d1);
        out[count] = ClipVertex {
            pos: v_in[0].pos + (v_in[1].pos - v_in[0].pos) * alpha,
            vertex: if d0 > 0.0 {
                v_in[0].vertex
            } else {
                v_in[1].vertex
            },
        };
        count += 1;
    }
    if count < 2 {
        None
    } else {
        Some(out)
    }
}

/// Capsule (A) vs Box (B), using valid endpoint/face features or full convex penetration.
fn collide_capsule_box(
    half_height: f32,
    radius: f32,
    cap_tf: Transform2D,
    half_extents: Vec2,
    box_tf: Transform2D,
) -> Option<ContactManifold> {
    if half_height == 0.0 {
        return collide_circle_box(cap_tf.position, radius, half_extents, box_tf);
    }
    let p0 = cap_tf.transform_point(Vec2::new(0.0, -half_height));
    let p1 = cap_tf.transform_point(Vec2::new(0.0, half_height));
    let m0 = collide_circle_box(p0, radius, half_extents, box_tf);
    let m1 = collide_circle_box(p1, radius, half_extents, box_tf);
    capsule_endpoint_manifold(m0, m1, p1 - p0).or_else(|| {
        gjk_epa_fallback(
            &Shape2D::Capsule {
                half_height,
                radius,
            },
            cap_tf,
            &Shape2D::Box { half_extents },
            box_tf,
        )
    })
}

fn collide_capsule_polygon(
    half_height: f32,
    radius: f32,
    cap_tf: Transform2D,
    poly: &ConvexPolygon,
    poly_tf: Transform2D,
) -> Option<ContactManifold> {
    if half_height == 0.0 {
        return collide_circle_polygon(cap_tf.position, radius, poly, poly_tf);
    }
    let p0 = cap_tf.transform_point(Vec2::new(0.0, -half_height));
    let p1 = cap_tf.transform_point(Vec2::new(0.0, half_height));
    let m0 = collide_circle_polygon(p0, radius, poly, poly_tf);
    let m1 = collide_circle_polygon(p1, radius, poly, poly_tf);
    capsule_endpoint_manifold(m0, m1, p1 - p0).or_else(|| {
        let capsule = Shape2D::Capsule {
            half_height,
            radius,
        };
        gjk_epa_support(
            |dir| {
                let a = capsule.support_world(cap_tf, dir);
                let b = poly_tf.transform_point(poly.support(poly_tf.inv_transform_vector(-dir)));
                (a - b, a, b)
            },
            poly_tf.position - cap_tf.position,
        )
    })
}

fn capsule_endpoint_manifold(
    first: Option<ContactManifold>,
    second: Option<ContactManifold>,
    axis: Vec2,
) -> Option<ContactManifold> {
    match (first, second) {
        (Some(mut a), Some(b)) if a.normal.dot(b.normal) > 0.999999 => {
            let mut point = b.points[0];
            point.feature_id.vertex = 1;
            a.points.push(point);
            Some(a)
        }
        // An endpoint circle is a valid capsule support feature only when the
        // core extends away from its contact normal. Otherwise it understates
        // penetration of the complete capsule (including a core crossing a wall).
        (Some(a), None) if a.normal.dot(axis) <= 0.0 => Some(a),
        (None, Some(mut b)) if b.normal.dot(axis) >= 0.0 => {
            b.points[0].feature_id.vertex = 1;
            Some(b)
        }
        _ => None,
    }
}

fn collide_segment_general(
    wa: Vec2,
    wb: Vec2,
    other: &Shape2D,
    other_tf: Transform2D,
) -> Option<ContactManifold> {
    let mid = (wa + wb) * 0.5;
    let dir = wb - wa;
    let len = dir.length();
    if len == 0.0 {
        return collide_shapes(
            BodyHandle::INVALID,
            &Shape2D::Circle { radius: 0.0 },
            Transform2D::from_position(wa),
            BodyHandle::INVALID,
            other,
            other_tf,
        );
    }
    let angle = dir.y.atan2(dir.x) - std::f32::consts::FRAC_PI_2;
    let seg_tf = Transform2D::new(mid, angle);
    let segment_capsule = Shape2D::Capsule {
        half_height: len * 0.5,
        radius: 0.0,
    };
    match other {
        Shape2D::Box { half_extents } => {
            collide_capsule_box(len * 0.5, 0.0, seg_tf, *half_extents, other_tf)
        }
        Shape2D::Polygon(poly) => collide_capsule_polygon(len * 0.5, 0.0, seg_tf, poly, other_tf),
        Shape2D::Capsule {
            half_height,
            radius,
        } => collide_capsule_capsule(len * 0.5, 0.0, seg_tf, *half_height, *radius, other_tf),
        _ => gjk_epa_fallback(&segment_capsule, seg_tf, other, other_tf),
    }
}

/// General convex GJK intersection + EPA penetration depth & normal fallback.
pub fn gjk_epa_fallback(
    shape_a: &Shape2D,
    tf_a: Transform2D,
    shape_b: &Shape2D,
    tf_b: Transform2D,
) -> Option<ContactManifold> {
    gjk_epa_support(
        |dir| {
            let sa = shape_a.support_world(tf_a, dir);
            let sb = shape_b.support_world(tf_b, -dir);
            (sa - sb, sa, sb)
        },
        tf_b.position - tf_a.position,
    )
}

fn gjk_epa_support(
    support: impl Fn(Vec2) -> (Vec2, Vec2, Vec2),
    mut dir: Vec2,
) -> Option<ContactManifold> {
    if dir.length_squared() < 1e-8 {
        dir = Vec2::X;
    }

    let mut simplex: SmallVec<[(Vec2, Vec2, Vec2); 4]> = SmallVec::new();
    let p0 = support(dir);
    simplex.push(p0);
    dir = -p0.0;

    let mut hit = false;
    for _ in 0..24 {
        if dir.length_squared() < 1e-10 {
            hit = true;
            break;
        }
        let a = support(dir);
        if a.0.dot(dir) < 0.0 {
            return None;
        }
        simplex.push(a);
        if update_gjk_simplex(&mut simplex, &mut dir) {
            hit = true;
            break;
        }
    }

    if !hit || simplex.len() < 3 {
        return None;
    }

    // Ensure CCW winding for EPA polytope
    let mut poly: SmallVec<[(Vec2, Vec2, Vec2); 32]> = simplex.into_iter().collect();
    let cross = (poly[1].0 - poly[0].0).cross(poly[2].0 - poly[0].0);
    if cross < 0.0 {
        poly.swap(1, 2);
    }

    for _ in 0..32 {
        let mut best_dist = f32::INFINITY;
        let mut best_normal = Vec2::Y;
        let mut best_idx = 0usize;

        for i in 0..poly.len() {
            let a = poly[i].0;
            let b = poly[(i + 1) % poly.len()].0;
            let e = b - a;
            if e.length_squared() < 1e-20 {
                continue;
            }
            let n = e.perp_cw().normalize_or_zero();
            let d = n.dot(a);
            if d < best_dist {
                best_dist = d;
                best_normal = n;
                best_idx = i;
            }
        }

        if !best_dist.is_finite() {
            return None;
        }
        let sup = support(best_normal);
        let s_dist = sup.0.dot(best_normal);
        if (s_dist - best_dist) < 1e-4 || poly.len() >= 32 {
            let a = poly[best_idx];
            let b = poly[(best_idx + 1) % poly.len()];
            let edge = b.0 - a.0;
            let weight = (-a.0.dot(edge) / edge.length_squared().max(1e-20)).clamp(0.0, 1.0);
            let contact_pos = (a.1.lerp(b.1, weight) + a.2.lerp(b.2, weight)) * 0.5;
            return Some(make_single_manifold(
                best_normal,
                contact_pos,
                best_dist.max(0.0),
                FeatureId::default(),
            ));
        }
        poly.insert(best_idx + 1, sup);
    }

    None
}

fn update_gjk_simplex(simplex: &mut SmallVec<[(Vec2, Vec2, Vec2); 4]>, dir: &mut Vec2) -> bool {
    if simplex.len() == 2 {
        let b = simplex[0].0;
        let a = simplex[1].0;
        let ab = b - a;
        let ao = -a;
        let perp = triple_product(ab, ao, ab);
        *dir = if perp.length_squared() > 1e-10 {
            perp
        } else {
            ab.perp()
        };
        return false;
    }

    let c = simplex[0].0;
    let b = simplex[1].0;
    let a = simplex[2].0;
    let ab = b - a;
    let ac = c - a;
    let ao = -a;

    let ab_perp = triple_product(ac, ab, ab);
    let ac_perp = triple_product(ab, ac, ac);

    if ab_perp.dot(ao) > 0.0 {
        simplex.remove(0);
        *dir = ab_perp;
        false
    } else if ac_perp.dot(ao) > 0.0 {
        simplex.remove(1);
        *dir = ac_perp;
        false
    } else {
        true
    }
}

#[inline]
fn triple_product(a: Vec2, b: Vec2, c: Vec2) -> Vec2 {
    // (a x b) x c = b*(a.c) - a*(b.c)
    b * a.dot(c) - a * b.dot(c)
}

#[inline]
pub fn closest_point_on_segment(p: Vec2, a: Vec2, b: Vec2) -> Vec2 {
    let dx = b.x as f64 - a.x as f64;
    let dy = b.y as f64 - a.y as f64;
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return a;
    }
    let t =
        (((p.x as f64 - a.x as f64) * dx + (p.y as f64 - a.y as f64) * dy) / len2).clamp(0.0, 1.0);
    Vec2::new((a.x as f64 + dx * t) as f32, (a.y as f64 + dy * t) as f32)
}

pub fn closest_points_between_segments(a0: Vec2, a1: Vec2, b0: Vec2, b1: Vec2) -> (Vec2, Vec2) {
    let d1 = a1 - a0;
    let d2 = b1 - b0;
    let r = a0 - b0;
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);

    let (s, t) = if a <= 1e-10 && e <= 1e-10 {
        (0.0, 0.0)
    } else if a <= 1e-10 {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= 1e-10 {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom.abs() > 1e-10 {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };

    (a0 + d1 * s, b0 + d2 * t)
}

/// Closest surface witnesses between two convex shapes. Overlapping shapes have
/// zero distance and coincident witnesses; a penetration normal requires a contact manifold.
#[derive(Clone, Copy, Debug)]
pub struct ShapeDistance {
    pub distance: f32,
    /// Unit direction from A toward B when separated, zero when overlapping.
    pub normal: Vec2,
    pub point_a: Vec2,
    pub point_b: Vec2,
}

#[derive(Clone, Copy)]
struct DistanceVertex {
    difference: Vec2,
    point_a: Vec2,
    point_b: Vec2,
}

impl DistanceVertex {
    fn blend(self, other: Self, t: f64) -> Self {
        let blend = |a: Vec2, b: Vec2| {
            Vec2::new(
                (a.x as f64 + (b.x as f64 - a.x as f64) * t) as f32,
                (a.y as f64 + (b.y as f64 - a.y as f64) * t) as f32,
            )
        };
        Self {
            difference: blend(self.difference, other.difference),
            point_a: blend(self.point_a, other.point_a),
            point_b: blend(self.point_b, other.point_b),
        }
    }
}

/// Reduces the distance simplex and preserves its barycentric surface witnesses.
fn reduce_distance_simplex(simplex: &mut SmallVec<[DistanceVertex; 3]>) -> DistanceVertex {
    if simplex.len() == 1 {
        return simplex[0];
    }
    if simplex.len() == 3 {
        let a = simplex[0];
        let b = simplex[1];
        let c = simplex[2];
        let area = (b.difference - a.difference).cross(c.difference - a.difference);
        let wa = b.difference.cross(c.difference);
        let wb = c.difference.cross(a.difference);
        let wc = a.difference.cross(b.difference);
        if area.abs() > 1e-20
            && ((wa >= 0.0 && wb >= 0.0 && wc >= 0.0) || (wa <= 0.0 && wb <= 0.0 && wc <= 0.0))
        {
            let wa = wa / area;
            let wb = wb / area;
            let wc = wc / area;
            let point_a = a.point_a * wa + b.point_a * wb + c.point_a * wc;
            let point_b = a.point_b * wa + b.point_b * wb + c.point_b * wc;
            let point = (point_a + point_b) * 0.5;
            return DistanceVertex {
                difference: Vec2::ZERO,
                point_a: point,
                point_b: point,
            };
        }
    }

    let count = simplex.len();
    let mut best = simplex[0];
    let mut best_d2 = f32::INFINITY;
    let mut best_a = simplex[0];
    let mut best_b = simplex[1];
    let mut best_t = 0.0;
    let edges = if count == 2 { 1 } else { 3 };
    for i in 0..edges {
        let a = simplex[i];
        let b = simplex[(i + 1) % count];
        // Near contact, a tiny tangential rounding residual can tilt the normal
        // enough to lose the separating plane over a long face. Compute the
        // barycentric projection before rounding back to the public f32 vectors.
        let edge_x = b.difference.x as f64 - a.difference.x as f64;
        let edge_y = b.difference.y as f64 - a.difference.y as f64;
        let edge_length_squared = edge_x * edge_x + edge_y * edge_y;
        let t = (-(a.difference.x as f64 * edge_x + a.difference.y as f64 * edge_y)
            / edge_length_squared.max(1e-60))
        .clamp(0.0, 1.0);
        let closest = a.blend(b, t);
        let d2 = closest.difference.length_squared();
        if d2 < best_d2 {
            best_d2 = d2;
            best = closest;
            best_a = a;
            best_b = b;
            best_t = t;
        }
    }
    simplex.clear();
    if best_t < 1.0 {
        simplex.push(best_a);
    }
    if best_t > 0.0 {
        simplex.push(best_b);
    }
    best
}

fn finite_transform(transform: Transform2D) -> bool {
    transform.position.x.is_finite()
        && transform.position.y.is_finite()
        && transform.rotation.sin.is_finite()
        && transform.rotation.cos.is_finite()
}

/// Computes convex separation and closest surface witnesses with allocation-free GJK.
/// Returns `None` for non-finite geometry/transforms. The normal is zero for touching
/// or overlapping shapes; use [`collide_shapes`] for penetration and depenetration.
pub fn shape_distance(
    shape_a: &Shape2D,
    tf_a: Transform2D,
    shape_b: &Shape2D,
    tf_b: Transform2D,
) -> Option<ShapeDistance> {
    shape_distance_with_normal(shape_a, tf_a, shape_b, tf_b).map(|result| result.0)
}

fn shape_distance_with_normal(
    shape_a: &Shape2D,
    tf_a: Transform2D,
    shape_b: &Shape2D,
    tf_b: Transform2D,
) -> Option<(ShapeDistance, Vec2)> {
    if !finite_transform(tf_a)
        || !finite_transform(tf_b)
        || !shape_a.bounding_radius().is_finite()
        || !shape_b.bounding_radius().is_finite()
    {
        return None;
    }
    // Solve against the finite convex cores, then add their round skins to the
    // witnesses. Iterating on a circle/capsule's curved support map loses both
    // distance and normal accuracy near a face contact: two almost coincident
    // rounded support points can converge before the true closest face does.
    let radius_a = distance_skin_radius(shape_a);
    let radius_b = distance_skin_radius(shape_b);
    let support = |direction| {
        let point_a = distance_core_support(shape_a, tf_a, direction);
        let point_b = distance_core_support(shape_b, tf_b, -direction);
        DistanceVertex {
            difference: point_a - point_b,
            point_a,
            point_b,
        }
    };
    let mut direction = tf_b.position - tf_a.position;
    if direction.length_squared() < 1e-12 {
        direction = Vec2::X;
    }
    let mut simplex = SmallVec::<[DistanceVertex; 3]>::new();
    let mut closest = support(direction);
    simplex.push(closest);
    let mut last_normal = direction.normalize_or_zero();
    for _ in 0..32 {
        let distance_squared = closest.difference.length_squared();
        if distance_squared < 1e-14 {
            break;
        }
        last_normal = -closest.difference / distance_squared.sqrt();
        let next = support(-closest.difference);
        if distance_squared - closest.difference.dot(next.difference)
            <= 1e-7 * distance_squared.max(1e-8)
            || simplex
                .iter()
                .any(|point| point.difference.distance_squared(next.difference) < 1e-16)
        {
            break;
        }
        simplex.push(next);
        closest = reduce_distance_simplex(&mut simplex);
    }
    let core_distance = closest.difference.length();
    if !core_distance.is_finite() {
        return None;
    }
    let normal = if core_distance > 1e-7 {
        -closest.difference / core_distance
    } else {
        last_normal
    };
    let point_a = closest.point_a + normal * radius_a;
    let point_b = closest.point_b - normal * radius_b;
    let distance = (core_distance - radius_a - radius_b).max(0.0);
    if distance < 1e-7 {
        // Choose a point inside both skins, including containment (where the
        // midpoint of the two outer surface witnesses can lie outside one shape).
        let overlap_start = (core_distance - radius_b).max(0.0);
        let overlap_end = radius_a.min(core_distance);
        let point = closest.point_a + normal * (0.5 * (overlap_start + overlap_end));
        Some((
            ShapeDistance {
                distance: 0.0,
                normal: Vec2::ZERO,
                point_a: point,
                point_b: point,
            },
            normal,
        ))
    } else {
        Some((
            ShapeDistance {
                distance,
                normal,
                point_a,
                point_b,
            },
            normal,
        ))
    }
}

fn distance_skin_radius(shape: &Shape2D) -> f32 {
    match shape {
        Shape2D::Circle { radius } | Shape2D::Capsule { radius, .. } => *radius,
        _ => 0.0,
    }
}

fn distance_core_support(shape: &Shape2D, transform: Transform2D, direction: Vec2) -> Vec2 {
    match shape {
        Shape2D::Circle { .. } => transform.position,
        Shape2D::Capsule { half_height, .. } => {
            let local = transform.inv_transform_vector(direction);
            transform.transform_point(Vec2::new(
                0.0,
                if local.y >= 0.0 {
                    *half_height
                } else {
                    -*half_height
                },
            ))
        }
        _ => shape.support_world(transform, direction),
    }
}

/// Whether a sweep reached a contact or conservatively exhausted its numeric budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SweepStatus {
    Impact,
    /// `fraction` is the last safe time, not a proven contact. Do not integrate
    /// the remaining motion unchecked; a host can diagnose or subdivide it.
    ConservativeLimit,
}

/// Conservative impact witnesses for two moving convex shapes.
#[derive(Clone, Copy, Debug)]
pub struct SweepHit {
    /// Fraction of the complete pair of sweeps in `[0, 1]`.
    pub fraction: f32,
    /// Unit contact direction from shape A toward shape B.
    pub normal: Vec2,
    /// Midpoint of the two closest surface witnesses at the impact fraction.
    pub point: Vec2,
    pub status: SweepStatus,
}

/// Motion of a convex shape about an arbitrary local center. Unlike endpoint
/// rotations, the angular displacement is unwrapped and can represent full turns.
#[derive(Clone, Copy, Debug)]
pub struct ShapeSweep {
    pub start: Transform2D,
    /// World-space displacement of `local_center` across the sweep.
    pub linear_displacement: Vec2,
    /// Signed angular displacement in radians, without shortest-arc wrapping.
    pub angular_displacement: f32,
    pub local_center: Vec2,
}

impl ShapeSweep {
    /// Endpoint convenience form: linear origin motion and shortest-arc rotation.
    pub fn between(start: Transform2D, end: Transform2D) -> Self {
        Self {
            start,
            linear_displacement: end.position - start.position,
            angular_displacement: sweep_angle(start, end),
            local_center: Vec2::ZERO,
        }
    }

    /// Evaluates the pose at a normalized fraction of this motion.
    pub fn transform_at(&self, fraction: f32) -> Transform2D {
        if fraction == 0.0 {
            return self.start;
        }
        if self.angular_displacement == 0.0 {
            return Transform2D {
                position: self.start.position + self.linear_displacement * fraction,
                rotation: self.start.rotation,
            };
        }
        let mut transform = Transform2D::new(
            self.start.transform_point(self.local_center) + self.linear_displacement * fraction,
            self.start.rotation.radians() + self.angular_displacement * fraction,
        );
        transform.position -= transform.transform_vector(self.local_center);
        transform
    }

    fn is_finite(&self) -> bool {
        finite_transform(self.start)
            && self.linear_displacement.x.is_finite()
            && self.linear_displacement.y.is_finite()
            && self.angular_displacement.is_finite()
            && self.local_center.x.is_finite()
            && self.local_center.y.is_finite()
    }
}

/// Sweeps two convex shapes with center-aware translation and unwrapped angular
/// motion, preserving offset centers of mass and complete revolutions.
/// Initially penetrating shapes are left to the discrete solver. Departing
/// rotational contacts are advanced within the contact tolerance before searching
/// for re-entry. Exhausted/no-progress casts return [`SweepStatus::ConservativeLimit`].
pub fn swept_contact_motion(
    shape_a: &Shape2D,
    motion_a: ShapeSweep,
    shape_b: &Shape2D,
    motion_b: ShapeSweep,
) -> Option<SweepHit> {
    const CONTACT_TOLERANCE: f32 = 1e-5;
    const CLOSING_TOLERANCE: f32 = 1e-8;
    if !motion_a.is_finite() || !motion_b.is_finite() {
        return None;
    }
    let displacement = motion_a.linear_displacement - motion_b.linear_displacement;
    let angular_bound = motion_a.angular_displacement.abs()
        * angular_support_radius(shape_a, motion_a.local_center)
        + motion_b.angular_displacement.abs()
            * angular_support_radius(shape_b, motion_b.local_center);
    let speed_bound = displacement.x.hypot(displacement.y) + angular_bound;
    if !speed_bound.is_finite() || speed_bound < 1e-8 {
        return None;
    }

    let mut time = 0.0_f32;
    let (mut distance, mut last_normal) =
        shape_distance_with_normal(shape_a, motion_a.start, shape_b, motion_b.start)?;
    if distance.distance <= CONTACT_TOLERANCE {
        let manifold = collide_shapes(
            BodyHandle::INVALID,
            shape_a,
            motion_a.start,
            BodyHandle::INVALID,
            shape_b,
            motion_b.start,
        );
        if manifold
            .as_ref()
            .is_some_and(|m| m.points.iter().any(|p| p.depth > CONTACT_TOLERANCE))
        {
            return None;
        }
        let (normal, point, closing) = sweep_contact_frame(
            &distance,
            manifold.as_ref(),
            motion_a,
            motion_b,
            time,
            last_normal,
        );
        last_normal = normal;
        if closing > CLOSING_TOLERANCE {
            return Some(SweepHit {
                fraction: time,
                normal,
                point,
                status: SweepStatus::Impact,
            });
        }
        if angular_bound == 0.0 {
            return None;
        }

        // A nonclosing touch does not exclude a later rotational collision.
        // Limit each probe by the global geometric speed bound, so its entire
        // interval moves by at most half the contact tolerance. A transient
        // collision between probes cannot penetrate beyond that tolerance.
        let probe_step = 0.5 * CONTACT_TOLERANCE / speed_bound;
        let mut departed = false;
        for _ in 0..64 {
            let next = (time + probe_step).min(1.0);
            if next <= time {
                break;
            }
            let ta = motion_a.transform_at(next);
            let tb = motion_b.transform_at(next);
            let next_distance = shape_distance(shape_a, ta, shape_b, tb)?;
            if next_distance.distance > CONTACT_TOLERANCE {
                time = next;
                distance = next_distance;
                last_normal = distance.normal;
                departed = true;
                break;
            }
            let contact = collide_shapes(
                BodyHandle::INVALID,
                shape_a,
                ta,
                BodyHandle::INVALID,
                shape_b,
                tb,
            );
            let (normal, point, closing) = sweep_contact_frame(
                &next_distance,
                contact.as_ref(),
                motion_a,
                motion_b,
                next,
                last_normal,
            );
            if closing > CLOSING_TOLERANCE
                || contact
                    .as_ref()
                    .is_some_and(|m| m.points.iter().any(|p| p.depth > CONTACT_TOLERANCE))
            {
                return Some(SweepHit {
                    fraction: time,
                    normal,
                    point,
                    status: SweepStatus::Impact,
                });
            }
            time = next;
            distance = next_distance;
            last_normal = normal;
            if time == 1.0 {
                return None;
            }
        }
        if !departed {
            return Some(SweepHit {
                fraction: time,
                normal: last_normal,
                point: (distance.point_a + distance.point_b) * 0.5,
                status: SweepStatus::ConservativeLimit,
            });
        }
    }

    let mut last_hit = SweepHit {
        fraction: time,
        normal: last_normal,
        point: (distance.point_a + distance.point_b) * 0.5,
        status: SweepStatus::ConservativeLimit,
    };
    for iteration in 0..128 {
        let transform_a = motion_a.transform_at(time);
        let transform_b = motion_b.transform_at(time);
        if iteration > 0 {
            distance = shape_distance(shape_a, transform_a, shape_b, transform_b)?;
        }
        if distance.normal.length_squared() > 0.5 {
            last_normal = distance.normal;
        }
        last_hit = SweepHit {
            fraction: time,
            normal: last_normal,
            point: (distance.point_a + distance.point_b) * 0.5,
            status: SweepStatus::ConservativeLimit,
        };
        if distance.distance <= CONTACT_TOLERANCE {
            last_hit.status = SweepStatus::Impact;
            return Some(last_hit);
        }
        let support_a = shape_a.support_world(transform_a, last_normal);
        let support_b = shape_b.support_world(transform_b, -last_normal);
        let separation = (support_b - support_a).dot(last_normal);
        let closing_bound = displacement.dot(last_normal) + angular_bound;
        if closing_bound <= CLOSING_TOLERANCE {
            return None;
        }
        // The witness distance is an upper bound; this supporting plane is a
        // lower bound. A positive plane gap still permits conservative progress
        // when only the lower bound is within the contact tolerance.
        if separation <= 0.0 {
            return Some(last_hit);
        }
        let next = time + separation / closing_bound;
        if next > 1.0 + 1e-6 {
            return None;
        }
        if next <= time {
            return Some(last_hit);
        }
        time = next.min(1.0);
    }
    Some(last_hit)
}

// The round Minkowski skin does not rotate. In particular, a circle spinning
// about its own center has no geometric angular motion and cannot create a TOI.
fn angular_support_radius(shape: &Shape2D, local_center: Vec2) -> f32 {
    match shape {
        Shape2D::Circle { .. } => local_center.x.hypot(local_center.y),
        Shape2D::Capsule { half_height, .. } => local_center
            .x
            .hypot(local_center.y - half_height)
            .max(local_center.x.hypot(local_center.y + half_height)),
        _ => shape.bounding_radius_about(local_center),
    }
}

fn sweep_contact_frame(
    distance: &ShapeDistance,
    manifold: Option<&ContactManifold>,
    motion_a: ShapeSweep,
    motion_b: ShapeSweep,
    fraction: f32,
    fallback_normal: Vec2,
) -> (Vec2, Vec2, f32) {
    let mut normal = manifold.map_or(fallback_normal, |m| m.normal);
    if normal.length_squared() < 0.5 {
        normal = distance.normal;
    }
    if normal.length_squared() < 0.5 {
        normal = fallback_normal;
    }
    if normal.length_squared() < 0.5 {
        normal = (motion_b.start.position - motion_a.start.position).normalize_or_zero();
    }
    if normal.length_squared() < 0.5 {
        normal = Vec2::X;
    }
    let center_a = motion_a.start.transform_point(motion_a.local_center)
        + motion_a.linear_displacement * fraction;
    let center_b = motion_b.start.transform_point(motion_b.local_center)
        + motion_b.linear_displacement * fraction;
    let closing_at = |point| {
        let velocity_a = motion_a.linear_displacement
            + Vec2::cross_scalar_left(motion_a.angular_displacement, point - center_a);
        let velocity_b = motion_b.linear_displacement
            + Vec2::cross_scalar_left(motion_b.angular_displacement, point - center_b);
        (velocity_a - velocity_b).dot(normal)
    };
    let mut point = manifold
        .and_then(|m| m.points.first())
        .map_or((distance.point_a + distance.point_b) * 0.5, |p| p.position);
    let mut closing = closing_at(point);
    if let Some(manifold) = manifold {
        // A face can have one departing end and one closing end. Use the active
        // witness rather than averaging their velocities to zero.
        for contact in &manifold.points {
            let candidate = closing_at(contact.position);
            if candidate > closing {
                point = contact.position;
                closing = candidate;
            }
        }
    }
    (normal, point, closing)
}

/// Sweeps both shapes using linear origin motion and shortest-arc rotations.
/// Use [`swept_contact_motion`] for offset centers of mass or full revolutions.
pub fn swept_contact_relative(
    shape_a: &Shape2D,
    start_a: Transform2D,
    end_a: Transform2D,
    shape_b: &Shape2D,
    start_b: Transform2D,
    end_b: Transform2D,
) -> Option<SweepHit> {
    swept_contact_motion(
        shape_a,
        ShapeSweep::between(start_a, end_a),
        shape_b,
        ShapeSweep::between(start_b, end_b),
    )
}

/// Normalized conservative time of impact for two moving convex shapes.
pub fn swept_toi_relative(
    shape_a: &Shape2D,
    start_a: Transform2D,
    end_a: Transform2D,
    shape_b: &Shape2D,
    start_b: Transform2D,
    end_b: Transform2D,
) -> Option<f32> {
    swept_contact_relative(shape_a, start_a, end_a, shape_b, start_b, end_b).map(|hit| hit.fraction)
}

/// Swept CCD against a stationary convex shape. See [`swept_toi_relative`] for
/// moving targets and [`swept_contact_relative`] for contact witnesses.
pub fn swept_toi(
    shape_a: &Shape2D,
    tf_a0: Transform2D,
    tf_a1: Transform2D,
    shape_b: &Shape2D,
    tf_b: Transform2D,
) -> Option<f32> {
    swept_toi_relative(shape_a, tf_a0, tf_a1, shape_b, tf_b, tf_b)
}

fn sweep_angle(start: Transform2D, end: Transform2D) -> f32 {
    (end.rotation.radians() - start.rotation.radians() + std::f32::consts::PI)
        .rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI
}

#[cfg(test)]
#[path = "collision_regression_tests.rs"]
mod collision_regression_tests;
