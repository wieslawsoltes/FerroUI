//! Convex radial fracturing with complete geometric partitioning and inherited
//! rigid-body momentum, mass properties, material and simulation settings.

use crate::body::{BodyBuilder, BodyHandle};
use crate::math::Vec2;
use crate::shapes::{ConvexPolygon, Shape2D};
use crate::world::PhysicsWorld;
use smallvec::SmallVec;

struct Shard {
    shape: Shape2D,
    position: Vec2,
    center: Vec2,
    area: f64,
    mass: f32,
    inertia: f32,
}

/// Partitions a dynamic box or convex polygon into triangular debris.
///
/// An impact outside the shape is projected into its interior. Every triangle
/// is prepared before changing the world, so invalid input leaves the original
/// body intact. At zero blast speed, fragments inherit the parent's rigid
/// velocity field and conserve mass and linear/angular momentum, including a
/// mass override. A nonzero speed adds an external radial blast velocity.
pub fn fracture_body(
    world: &mut PhysicsWorld,
    handle: BodyHandle,
    impact_world: Vec2,
    blast_speed: f32,
) -> Vec<BodyHandle> {
    if !impact_world.is_finite() || !blast_speed.is_finite() {
        return Vec::new();
    }
    let Some(body) = world.body(handle).cloned() else {
        return Vec::new();
    };
    if !body.is_dynamic() || !body.mass.is_finite() || body.mass <= 0.0 {
        return Vec::new();
    }
    let Some(vertices) = body.shape.as_polygon_vertices() else {
        return Vec::new();
    };
    if vertices.len() < 3 {
        return Vec::new();
    }

    let transform = body.transform();
    let centroid = body.local_center_of_mass;
    let requested_hub = transform.inv_transform_point(impact_world);
    if !requested_hub.is_finite() {
        return Vec::new();
    }
    // Intersect the ray from the centroid with every convex half-plane. A
    // small inward offset avoids degenerate fan triangles at an edge/vertex.
    let direction = requested_hub - centroid;
    if !direction.is_finite() {
        return Vec::new();
    }
    let mut max_fraction = f64::INFINITY;
    for i in 0..vertices.len() {
        let edge = vertices[(i + 1) % vertices.len()] - vertices[i];
        let normal = edge.perp_cw();
        let offset = centroid - vertices[i];
        let denominator =
            normal.x as f64 * direction.x as f64 + normal.y as f64 * direction.y as f64;
        if denominator > 0.0 {
            let separation = normal.x as f64 * offset.x as f64 + normal.y as f64 * offset.y as f64;
            max_fraction = max_fraction.min(-separation / denominator);
        }
    }
    let fraction = (max_fraction * 0.9).clamp(0.0, 1.0) as f32;
    let hub = centroid + direction * fraction;

    let mut ring: SmallVec<[Vec2; 16]> = SmallVec::new();
    for i in 0..vertices.len() {
        let a = vertices[i];
        let b = vertices[(i + 1) % vertices.len()];
        ring.push(a);
        if a.distance_squared(b) > 0.38 * 0.38 {
            ring.push(a.lerp(b, 0.5));
        }
    }

    let mut prepared = Vec::with_capacity(ring.len());
    let mut total_area = 0.0_f64;
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        let da = a - hub;
        let db = b - hub;
        let area = 0.5 * (da.x as f64 * db.y as f64 - da.y as f64 * db.x as f64);
        if !area.is_finite() || area <= 0.0 {
            return Vec::new();
        }
        let center = Vec2::new(
            ((hub.x as f64 + a.x as f64 + b.x as f64) / 3.0) as f32,
            ((hub.y as f64 + a.y as f64 + b.y as f64) / 3.0) as f32,
        );
        let Some(polygon) = ConvexPolygon::from_points(&[hub - center, a - center, b - center])
        else {
            return Vec::new();
        };
        let shape = Shape2D::Polygon(polygon);
        let properties = shape.compute_centered_mass_properties(1.0);
        if properties.mass <= 0.0 || !properties.mass.is_finite() || !properties.inertia.is_finite()
        {
            return Vec::new();
        }
        prepared.push(Shard {
            shape,
            position: transform.transform_point(center),
            center: transform.transform_point(center + properties.center_of_mass),
            area,
            mass: 0.0,
            // Unit-mass centroidal moment, rescaled below after area normalization.
            inertia: properties.inertia / properties.mass,
        });
        total_area += area;
    }

    let parent_center = body.world_center_of_mass();
    let mut total_inertia = 0.0_f64;
    for shard in &mut prepared {
        shard.mass = (body.mass as f64 * shard.area / total_area) as f32;
        shard.inertia *= shard.mass;
        if shard.mass <= 0.0
            || !shard.mass.recip().is_finite()
            || !shard.inertia.is_finite()
            || !shard.position.is_finite()
            || !shard.center.is_finite()
        {
            return Vec::new();
        }
        let radius = shard.center - parent_center;
        total_inertia += shard.inertia as f64 + shard.mass as f64 * radius.length_squared() as f64;
    }
    let angular_acceleration = if !body.fixed_rotation && total_inertia > 0.0 {
        (body.torque as f64 / total_inertia) as f32
    } else {
        0.0
    };
    let mut handles = Vec::with_capacity(prepared.len());
    for shard in prepared {
        let offset = shard.center - parent_center;
        let velocity = body.linear_velocity
            + Vec2::cross_scalar_left(body.angular_velocity, offset)
            + (shard.center - impact_world).normalize_or_zero() * blast_speed;
        let handle = world.add_body(
            BodyBuilder::dynamic(shard.shape)
                .position(shard.position)
                .angle(body.angle)
                .linear_velocity(velocity)
                .angular_velocity(body.angular_velocity)
                .material(body.material)
                .filter(body.filter)
                .linear_damping(body.linear_damping)
                .angular_damping(body.angular_damping)
                .gravity_scale(body.gravity_scale)
                .fixed_rotation(body.fixed_rotation)
                .sensor(body.is_sensor)
                .bullet(body.is_bullet)
                .can_sleep(body.can_sleep)
                .user_data(body.user_data),
        );
        // Partitioning can produce masses below the general builder's fallback
        // threshold. Preserve those valid masses instead of inflating tiny shards.
        let fragment = world.body_mut(handle).expect("new fragment exists");
        fragment.mass = shard.mass;
        fragment.inv_mass = shard.mass.recip();
        fragment.inertia = if body.fixed_rotation {
            0.0
        } else {
            shard.inertia
        };
        fragment.inv_inertia = if fragment.inertia > 0.0 {
            fragment.inertia.recip()
        } else {
            0.0
        };
        fragment.force = body.force * (shard.mass / body.mass)
            + Vec2::cross_scalar_left(angular_acceleration, offset) * shard.mass;
        fragment.torque = fragment.inertia * angular_acceleration;
        handles.push(handle);
    }
    world.remove_body(handle);
    handles
}

#[cfg(test)]
#[path = "fracture_tests.rs"]
mod tests;
