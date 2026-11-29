//! Spatial queries (raycasting, point picking, AABB queries), collision/trigger events,
//! and programmable force fields (attractors, repulsors, wind, vortex, buoyancy, drag).

use crate::body::{BodyHandle, RigidBody};
use crate::material::CollisionFilter;
use crate::math::{Aabb2, Ray2, Transform2D, Vec2};
use crate::narrowphase::SweepStatus;
use crate::shapes::Shape2D;

/// Result of a raycast hitting a rigid body.
#[derive(Clone, Copy, Debug)]
pub struct RayHit {
    pub body: BodyHandle,
    /// Distance along the normalized ray (`0.0..=max_toi`).
    pub toi: f32,
    /// World-space hit point.
    pub point: Vec2,
    /// Outward surface normal at the hit point.
    pub normal: Vec2,
}

/// Result of a swept [`Shape2D`] cast. Inspect `status` to distinguish a
/// contact from a conservative numeric stopping bound.
#[derive(Clone, Copy, Debug)]
pub struct ShapeCastHit {
    pub body: BodyHandle,
    /// Safe distance traveled along the cast direction (`0.0..=max_toi`).
    pub toi: f32,
    /// Approximate world-space impact point.
    pub point: Vec2,
    /// Outward surface normal of the hit body pointing toward the cast shape.
    pub normal: Vec2,
    /// Whether the cast reached contact or exhausted its numeric progress budget.
    pub status: SweepStatus,
}

/// Result of a nearest-point query against rigid bodies.
#[derive(Clone, Copy, Debug)]
pub struct ClosestPointHit {
    pub body: BodyHandle,
    pub point: Vec2,
    pub distance: f32,
}

/// Lifecycle collision event emitted between two solid bodies.
#[derive(Clone, Copy, Debug)]
pub enum CollisionEvent {
    Started {
        body_a: BodyHandle,
        body_b: BodyHandle,
        normal: Vec2,
        point: Vec2,
        impact_speed: f32,
    },
    Persisted {
        body_a: BodyHandle,
        body_b: BodyHandle,
        normal: Vec2,
        point: Vec2,
    },
    Ended {
        body_a: BodyHandle,
        body_b: BodyHandle,
    },
}

/// Sensor / trigger overlap event emitted when at least one colliding body has `is_sensor = true`.
#[derive(Clone, Copy, Debug)]
pub enum TriggerEvent {
    Entered {
        sensor: BodyHandle,
        other: BodyHandle,
    },
    Exited {
        sensor: BodyHandle,
        other: BodyHandle,
    },
}

/// Programmable spatial force field applied to dynamic bodies each substep.
#[derive(Clone, Debug)]
pub enum ForceField {
    /// Radial point gravity/magnet (`strength > 0` attracts toward `center`, `< 0` repels).
    Radial {
        center: Vec2,
        strength: f32,
        radius: f32,
        falloff_power: f32,
    },
    /// True inverse-square Newtonian orbital gravity (`a = mu / max(r, min_radius)^2`) for stable Keplerian orbits.
    NewtonianGravity {
        center: Vec2,
        mu: f32,
        min_radius: f32,
        max_radius: f32,
    },
    /// Swirl/vortex around `center` combining tangential spin and inward pull.
    Vortex {
        center: Vec2,
        tangent_strength: f32,
        inward_strength: f32,
        radius: f32,
    },
    /// Uniform directional wind/thrust inside an optional AABB (`None` = global).
    Wind {
        acceleration: Vec2,
        region: Option<Aabb2>,
    },
    /// Fluid buoyancy zone applying Archimedes lift + linear/angular drag to bodies inside `region`.
    Buoyancy {
        region: Aabb2,
        fluid_density: f32,
        linear_drag: f32,
        angular_drag: f32,
    },
}

impl ForceField {
    pub fn apply_to_body(&self, body: &mut RigidBody, world_gravity: Vec2) {
        if !body.is_dynamic() || body.is_sleeping {
            return;
        }
        let position = body.world_center_of_mass();
        match *self {
            Self::Radial {
                center,
                strength,
                radius,
                falloff_power,
            } => {
                let delta = center - position;
                let dist = delta.length();
                if dist > 1e-4 && dist < radius {
                    let norm = delta * (1.0 / dist);
                    let falloff = (1.0 - dist / radius).powf(falloff_power.max(0.0));
                    body.force += norm * (strength * falloff * body.mass);
                }
            }
            Self::NewtonianGravity {
                center,
                mu,
                min_radius,
                max_radius,
            } => {
                let delta = center - position;
                let dist = delta.length();
                if dist > 1e-4 && dist < max_radius {
                    let norm = delta * (1.0 / dist);
                    let r_eff = dist.max(min_radius.max(0.1));
                    let accel = mu / (r_eff * r_eff);
                    body.force += norm * (accel * body.mass);
                }
            }
            Self::Vortex {
                center,
                tangent_strength,
                inward_strength,
                radius,
            } => {
                let delta = center - position;
                let dist = delta.length();
                if dist > 1e-4 && dist < radius {
                    let inward = delta * (1.0 / dist);
                    let tangent = inward.perp();
                    let falloff = 1.0 - dist / radius;
                    let accel = (tangent * tangent_strength + inward * inward_strength) * falloff;
                    body.force += accel * body.mass;
                }
            }
            Self::Wind {
                acceleration,
                region,
            } => {
                if region.map_or(true, |r| r.contains_point(position)) {
                    body.force += acceleration * body.mass;
                }
            }
            Self::Buoyancy {
                region,
                fluid_density,
                linear_drag,
                angular_drag,
            } => {
                if !body.aabb.intersects(region) {
                    return;
                }
                // Approximate submerged fraction from vertical AABB overlap
                let overlap_min = body.aabb.min.y.max(region.min.y);
                let overlap_max = body.aabb.max.y.min(region.max.y);
                let h = (body.aabb.max.y - body.aabb.min.y).max(1e-4);
                let submerged = ((overlap_max - overlap_min) / h).clamp(0.0, 1.0);
                if submerged <= 0.0 {
                    return;
                }
                let area = body.mass / body.material.density.max(1e-4);
                let displaced_mass = fluid_density * area * submerged;
                // Buoyancy opposes gravity
                body.force -= world_gravity * displaced_mass;
                body.force -= body.linear_velocity * (linear_drag * submerged * body.mass);
                body.torque -= body.angular_velocity * (angular_drag * submerged * body.inertia);
            }
        }
    }
}

/// Exact analytical raycast against any [`Shape2D`] at `transform`.
/// Solid-shape rays starting inside or on the surface report no entry hit.
/// The result is the ray parameter: it is a world distance for a normalized
/// direction, and still satisfies `ray.point_at(toi)` for a non-unit direction.
pub fn raycast_shape(
    shape: &Shape2D,
    transform: Transform2D,
    ray: Ray2,
    max_toi: f32,
) -> Option<(f32, Vec2)> {
    if max_toi.is_nan()
        || max_toi < 0.0
        || !ray.origin.x.is_finite()
        || !ray.origin.y.is_finite()
        || !ray.direction.x.is_finite()
        || !ray.direction.y.is_finite()
        || ray.direction == Vec2::ZERO
        || !transform.position.is_finite()
        || !transform.rotation.sin.is_finite()
        || !transform.rotation.cos.is_finite()
    {
        return None;
    }
    let local_origin = transform.inv_transform_point(ray.origin);
    let local_dir = transform.inv_transform_vector(ray.direction);

    let (toi, local_normal) = match shape {
        Shape2D::Circle { radius } => raycast_circle(local_origin, local_dir, *radius, max_toi)?,
        Shape2D::Box { half_extents } => raycast_aabb(
            local_origin,
            local_dir,
            -*half_extents,
            *half_extents,
            max_toi,
        )?,
        Shape2D::Polygon(poly) => {
            if poly.vertices.len() < 3 || poly.vertices.len() != poly.normals.len() {
                return None;
            }
            let mut t_enter = 0.0_f64;
            let mut t_exit = max_toi as f64;
            let mut hit_normal = Vec2::ZERO;
            let mut hit = false;

            for i in 0..poly.vertices.len() {
                let n = poly.normals[i];
                let vertex = poly.vertices[i];
                let num = n.x as f64 * (vertex.x as f64 - local_origin.x as f64)
                    + n.y as f64 * (vertex.y as f64 - local_origin.y as f64);
                let den = n.x as f64 * local_dir.x as f64 + n.y as f64 * local_dir.y as f64;
                if den == 0.0 {
                    if num < 0.0 {
                        return None;
                    }
                } else {
                    let t = num / den;
                    if den < 0.0 {
                        if t > t_enter {
                            t_enter = t;
                            hit_normal = n;
                            hit = true;
                        }
                    } else if t < t_exit {
                        t_exit = t;
                    }
                    if t_enter > t_exit {
                        return None;
                    }
                }
            }
            if hit && valid_ray_parameter(t_enter, max_toi) {
                (t_enter as f32, hit_normal)
            } else {
                return None;
            }
        }
        Shape2D::Capsule {
            half_height,
            radius,
        } => {
            // A capsule is one solid union. Testing its parts independently
            // from an interior origin can report an internal disk/slab seam.
            if !half_height.is_finite()
                || *half_height < 0.0
                || !radius.is_finite()
                || *radius < 0.0
            {
                return None;
            }
            let axis_y = local_origin.y.clamp(-*half_height, *half_height);
            if (local_origin.x as f64).hypot(local_origin.y as f64 - axis_y as f64)
                <= *radius as f64
            {
                return None;
            }
            // Test top disk, bottom disk, and center slab
            let mut best: Option<(f32, Vec2)> = None;
            for cy in [-*half_height, *half_height] {
                if let Some(hit) = raycast_circle(
                    local_origin - Vec2::new(0.0, cy),
                    local_dir,
                    *radius,
                    max_toi,
                ) {
                    if best.map_or(true, |b| hit.0 < b.0) {
                        best = Some(hit);
                    }
                }
            }
            if let Some(hit) = raycast_aabb(
                local_origin,
                local_dir,
                Vec2::new(-*radius, -*half_height),
                Vec2::new(*radius, *half_height),
                max_toi,
            ) {
                if best.map_or(true, |b| hit.0 < b.0) {
                    best = Some(hit);
                }
            }
            best?
        }
        Shape2D::Segment { a, b } => {
            let ox = local_origin.x as f64 - a.x as f64;
            let oy = local_origin.y as f64 - a.y as f64;
            let ex = b.x as f64 - a.x as f64;
            let ey = b.y as f64 - a.y as f64;
            let dx = local_dir.x as f64;
            let dy = local_dir.y as f64;
            let denominator = dx * ey - dy * ex;
            if denominator == 0.0 {
                return None;
            }
            let toi = (ex * oy - ey * ox) / denominator;
            let edge_fraction = (dx * oy - dy * ox) / denominator;
            if valid_ray_parameter(toi, max_toi) && (0.0..=1.0).contains(&edge_fraction) {
                let length = ex.hypot(ey);
                let mut normal = Vec2::new((-ey / length) as f32, (ex / length) as f32);
                if normal.x as f64 * dx + normal.y as f64 * dy > 0.0 {
                    normal = -normal;
                }
                (toi as f32, normal)
            } else {
                return None;
            }
        }
    };

    Some((
        toi,
        transform.transform_vector(local_normal).normalize_or_zero(),
    ))
}

fn raycast_circle(origin: Vec2, dir: Vec2, radius: f32, max_toi: f32) -> Option<(f32, Vec2)> {
    if !radius.is_finite() || radius < 0.0 {
        return None;
    }
    let ox = origin.x as f64;
    let oy = origin.y as f64;
    let dx = dir.x as f64;
    let dy = dir.y as f64;
    let radius = radius as f64;
    let length = dx.hypot(dy);
    if length == 0.0 || ox.hypot(oy) <= radius {
        return None;
    }
    let ux = dx / length;
    let uy = dy / length;
    // Project onto the ray's perpendicular instead of subtracting two large
    // longitudinal squares. A small target remains resolvable far down a ray.
    let perpendicular = -ox * uy + oy * ux;
    let discriminant = radius * radius - perpendicular * perpendicular;
    if discriminant < 0.0 {
        return None;
    }
    let offset = discriminant.sqrt();
    let t = (-(ox * ux + oy * uy) - offset) / length;
    if !valid_ray_parameter(t, max_toi) {
        return None;
    }
    // Derive the normal from the same local projections: reconstructing the
    // impact point with origin + direction * t loses the small radial offset.
    let normal = if radius > 0.0 {
        Vec2::new(
            ((-uy * perpendicular - ux * offset) / radius) as f32,
            ((ux * perpendicular - uy * offset) / radius) as f32,
        )
    } else {
        Vec2::new(-ux as f32, -uy as f32)
    };
    Some((t as f32, normal))
}

fn raycast_aabb(
    origin: Vec2,
    dir: Vec2,
    min: Vec2,
    max: Vec2,
    max_toi: f32,
) -> Option<(f32, Vec2)> {
    if !min.is_finite() || !max.is_finite() || min.x > max.x || min.y > max.y {
        return None;
    }
    let mut tmin = 0.0_f64;
    let mut tmax = max_toi as f64;
    let mut normal = Vec2::ZERO;
    for (origin, direction, min, max, axis) in [
        (
            origin.x as f64,
            dir.x as f64,
            min.x as f64,
            max.x as f64,
            Vec2::X,
        ),
        (
            origin.y as f64,
            dir.y as f64,
            min.y as f64,
            max.y as f64,
            Vec2::Y,
        ),
    ] {
        if direction == 0.0 {
            if origin < min || origin > max {
                return None;
            }
            continue;
        }
        let mut near = (min - origin) / direction;
        let mut far = (max - origin) / direction;
        let mut outward = -axis;
        if near > far {
            std::mem::swap(&mut near, &mut far);
            outward = axis;
        }
        if near > tmin {
            tmin = near;
            normal = outward;
        }
        tmax = tmax.min(far);
        if tmin > tmax {
            return None;
        }
    }
    if valid_ray_parameter(tmin, max_toi) && normal.length_squared() > 0.5 {
        Some((tmin as f32, normal))
    } else {
        None
    }
}

fn valid_ray_parameter(toi: f64, max_toi: f32) -> bool {
    toi.is_finite() && toi >= 0.0 && toi <= max_toi as f64 && toi <= f32::MAX as f64
}

/// Filter predicate helper for queries.
#[inline]
pub fn filter_matches(query: CollisionFilter, body: CollisionFilter) -> bool {
    query.should_collide(body)
}
