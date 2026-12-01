//! Extended Position-Based Dynamics (XPBD) for real-time tearable cloth meshes and
//! pressure-inflated deformable 2D soft bodies (jelly, cushions, membranes).

use crate::body::{BodyHandle, RigidBody};
use crate::material::CollisionFilter;
use crate::math::{Aabb2, Transform2D, Vec2};
use crate::narrowphase::{collide_shapes, swept_contact_relative, SweepStatus};
use crate::shapes::Shape2D;
use std::f32::consts::TAU;

/// A single simulated vertex/node in an XPBD cloth or soft body.
#[derive(Clone, Copy, Debug)]
pub struct SoftNode {
    pub pos: Vec2,
    pub prev_pos: Vec2,
    pub vel: Vec2,
    /// `0.0` = pinned/infinite mass.
    pub inv_mass: f32,
}

/// An XPBD distance constraint connecting two nodes with compliance and optional tear limit.
#[derive(Clone, Copy, Debug)]
pub struct DistanceConstraint {
    pub a: usize,
    pub b: usize,
    pub rest_length: f32,
    /// XPBD inverse stiffness (`0.0` = infinitely stiff).
    pub compliance: f32,
    /// Optional stretch ratio above which the link tears (e.g. `2.1` = tears at 210% rest length).
    pub tear_ratio: Option<f32>,
    pub broken: bool,
    /// Current stretch ratio (`length / rest_length`), useful for visual stress heatmaps.
    pub stretch_ratio: f32,
}

/// Tearable 2D XPBD cloth grid with structural, shear, and bending constraints, wind forces,
/// pointer dragging/slicing, and rigid-body collision response.
#[derive(Clone, Debug)]
pub struct ClothMesh {
    pub cols: usize,
    pub rows: usize,
    pub nodes: Vec<SoftNode>,
    pub constraints: Vec<DistanceConstraint>,
    /// Velocity retention over 1/60 second; independent of frame and substep count.
    pub damping: f32,
    pub substeps: u32,
    pub bounds: Aabb2,
    pub grab_node: Option<(usize, Vec2)>,
    /// Radius of each node's rigid-body collision disk (default `0.04`).
    pub collision_radius: f32,
    pub collision_filter: CollisionFilter,
}

impl ClothMesh {
    /// Creates a rectangular hanging cloth grid with top-edge pins and structural + shear + bending links.
    pub fn grid(
        origin: Vec2,
        cols: usize,
        rows: usize,
        spacing: f32,
        compliance: f32,
        tear_ratio: Option<f32>,
        bounds: Aabb2,
    ) -> Self {
        let cols = cols.max(2);
        let rows = rows.max(2);
        let mut nodes = Vec::with_capacity(cols * rows);

        for r in 0..rows {
            for c in 0..cols {
                let p = origin + Vec2::new(c as f32 * spacing, r as f32 * spacing);
                // Pin top corners and evenly spaced top grommets
                let pinned = r == 0 && (c == 0 || c == cols - 1 || c % 3 == 0);
                nodes.push(SoftNode {
                    pos: p,
                    prev_pos: p,
                    vel: Vec2::ZERO,
                    inv_mass: if pinned { 0.0 } else { 1.0 },
                });
            }
        }

        let mut constraints = Vec::new();
        let idx = |c: usize, r: usize| r * cols + c;

        for r in 0..rows {
            for c in 0..cols {
                let i = idx(c, r);
                // Structural horizontal & vertical
                if c + 1 < cols {
                    constraints.push(DistanceConstraint {
                        a: i,
                        b: idx(c + 1, r),
                        rest_length: spacing,
                        compliance,
                        tear_ratio,
                        broken: false,
                        stretch_ratio: 1.0,
                    });
                }
                if r + 1 < rows {
                    constraints.push(DistanceConstraint {
                        a: i,
                        b: idx(c, r + 1),
                        rest_length: spacing,
                        compliance,
                        tear_ratio,
                        broken: false,
                        stretch_ratio: 1.0,
                    });
                }
                // Diagonal shear constraints (softer)
                if c + 1 < cols && r + 1 < rows {
                    let diag = spacing * std::f32::consts::SQRT_2;
                    constraints.push(DistanceConstraint {
                        a: i,
                        b: idx(c + 1, r + 1),
                        rest_length: diag,
                        compliance: compliance * 4.0 + 0.0005,
                        tear_ratio: tear_ratio.map(|t| t * 1.15),
                        broken: false,
                        stretch_ratio: 1.0,
                    });
                    constraints.push(DistanceConstraint {
                        a: idx(c + 1, r),
                        b: idx(c, r + 1),
                        rest_length: diag,
                        compliance: compliance * 4.0 + 0.0005,
                        tear_ratio: tear_ratio.map(|t| t * 1.15),
                        broken: false,
                        stretch_ratio: 1.0,
                    });
                }
                // 2-hop bending constraints (soft resistance to creasing)
                if c + 2 < cols {
                    constraints.push(DistanceConstraint {
                        a: i,
                        b: idx(c + 2, r),
                        rest_length: spacing * 2.0,
                        compliance: compliance * 12.0 + 0.004,
                        tear_ratio: None,
                        broken: false,
                        stretch_ratio: 1.0,
                    });
                }
                if r + 2 < rows {
                    constraints.push(DistanceConstraint {
                        a: i,
                        b: idx(c, r + 2),
                        rest_length: spacing * 2.0,
                        compliance: compliance * 12.0 + 0.004,
                        tear_ratio: None,
                        broken: false,
                        stretch_ratio: 1.0,
                    });
                }
            }
        }

        Self {
            cols,
            rows,
            nodes,
            constraints,
            damping: 0.994,
            substeps: 6,
            bounds,
            grab_node: None,
            collision_radius: 0.04,
            collision_filter: CollisionFilter::ALL,
        }
    }

    /// Finds the nearest dynamic node within `max_radius` to grab interactively.
    pub fn pick_node(&self, world_pos: Vec2, max_radius: f32) -> Option<usize> {
        let r2 = max_radius * max_radius;
        let mut best = None;
        let mut best_d2 = r2;
        for (i, n) in self.nodes.iter().enumerate() {
            if n.inv_mass <= 0.0 {
                continue;
            }
            let d2 = n.pos.distance_squared(world_pos);
            if d2 < best_d2 {
                best_d2 = d2;
                best = Some(i);
            }
        }
        best
    }

    /// Tears all cloth links intersecting a circular brush around `world_pos`.
    pub fn tear_at(&mut self, world_pos: Vec2, radius: f32) -> usize {
        if !world_pos.is_finite() || !radius.is_finite() || radius < 0.0 {
            return 0;
        }
        let r2 = radius * radius;
        let mut torn = 0;
        for c in &mut self.constraints {
            if c.broken {
                continue;
            }
            let (Some(a), Some(b)) = (self.nodes.get(c.a), self.nodes.get(c.b)) else {
                continue;
            };
            let nearest = closest_on_segment(world_pos, a.pos, b.pos);
            if nearest.distance_squared(world_pos) <= r2 {
                c.broken = true;
                torn += 1;
            }
        }
        torn
    }

    /// Advances the XPBD cloth simulation with gravity, dynamic wind, and swept
    /// rigid-body collisions. Obstacles use their supplied poses and surface
    /// velocities; this one-way coupling does not apply impulses to the bodies.
    pub fn step(&mut self, dt: f32, gravity: Vec2, wind: Vec2, time: f32, bodies: &[&RigidBody]) {
        if !dt.is_finite()
            || dt <= 0.0
            || !gravity.is_finite()
            || !wind.is_finite()
            || !time.is_finite()
            || self.nodes.is_empty()
        {
            return;
        }
        let substeps = self.substeps.max(1);
        let h = dt / substeps as f32;
        if h <= 0.0 {
            return;
        }
        let damp = damping_factor(self.damping, h);

        for _ in 0..substeps {
            // 1. Predict positions
            for (i, node) in self.nodes.iter_mut().enumerate() {
                node.prev_pos = node.pos;
                if node.inv_mass <= 0.0 {
                    continue;
                }
                let gust = 1.0 + 0.45 * (time * 3.1 + node.pos.y * 1.4 + i as f32 * 0.13).sin();
                let accel = gravity + wind * gust;
                node.vel = (node.vel + accel * h) * damp;
                node.pos += node.vel * h;
            }

            if let Some((idx, target)) = self.grab_node {
                if let Some(n) = self.nodes.get_mut(idx) {
                    if n.inv_mass > 0.0 && target.is_finite() {
                        n.pos = n.pos.lerp(target, 0.55);
                    }
                }
            }

            // Small-step XPBD uses one projection per constraint in each substep.
            solve_distances(&mut self.nodes, &mut self.constraints, h);

            // 3. Collide with rigid bodies & arena bounds
            for node in &mut self.nodes {
                if node.inv_mass <= 0.0 {
                    continue;
                }
                collide_soft_node_with_bodies(
                    node,
                    bodies,
                    self.collision_radius,
                    self.collision_filter,
                    h,
                );
                collide_soft_node_with_bounds(node, self.bounds, 1.0);
            }
        }
    }

    pub fn active_constraint_count(&self) -> usize {
        self.constraints.iter().filter(|c| !c.broken).count()
    }
}

/// Pressure-inflated 2D deformable XPBD soft body (jelly blob / cushion).
///
/// Combines perimeter/cross distance constraints with a global 2D signed-area preservation
/// constraint `C(p) = Area(p) - pressure * rest_area`, giving realistic squishing and bounce.
#[derive(Clone, Debug)]
pub struct SoftBody2D {
    pub nodes: Vec<SoftNode>,
    pub constraints: Vec<DistanceConstraint>,
    pub rest_area: f32,
    /// Target internal pressure multiplier (`1.0` = neutral, `1.2` = firm inflated ball).
    pub pressure: f32,
    pub area_compliance: f32,
    /// Velocity retention over 1/60 second; independent of frame and substep count.
    pub damping: f32,
    pub substeps: u32,
    pub bounds: Aabb2,
    pub color_argb: u32,
    /// Radius of each node's rigid-body collision disk (default `0.05`).
    pub collision_radius: f32,
    pub collision_filter: CollisionFilter,
}

impl SoftBody2D {
    /// Creates a circular ring jelly soft body with `segments` perimeter nodes and cross-bracing.
    pub fn circle_blob(
        center: Vec2,
        radius: f32,
        segments: usize,
        pressure: f32,
        edge_compliance: f32,
        bounds: Aabb2,
        color_argb: u32,
    ) -> Self {
        let n = segments.clamp(8, 32);
        let mut nodes = Vec::with_capacity(n);
        for i in 0..n {
            let ang = (i as f32 / n as f32) * TAU;
            let p = center + Vec2::new(ang.cos() * radius, ang.sin() * radius);
            nodes.push(SoftNode {
                pos: p,
                prev_pos: p,
                vel: Vec2::ZERO,
                inv_mass: 1.0,
            });
        }

        let mut constraints = Vec::new();
        for i in 0..n {
            let next = (i + 1) % n;
            let len = nodes[i].pos.distance(nodes[next].pos);
            constraints.push(DistanceConstraint {
                a: i,
                b: next,
                rest_length: len,
                compliance: edge_compliance,
                tear_ratio: None,
                broken: false,
                stretch_ratio: 1.0,
            });
            // 2-step bending brace for smooth curvature
            let next2 = (i + 2) % n;
            let len2 = nodes[i].pos.distance(nodes[next2].pos);
            constraints.push(DistanceConstraint {
                a: i,
                b: next2,
                rest_length: len2,
                compliance: edge_compliance * 6.0 + 0.002,
                tear_ratio: None,
                broken: false,
                stretch_ratio: 1.0,
            });
        }

        let rest_area = signed_polygon_area(&nodes).abs().max(1e-4);
        Self {
            nodes,
            constraints,
            rest_area,
            pressure: pressure.max(0.2),
            area_compliance: 0.0005,
            damping: 0.992,
            substeps: 6,
            bounds,
            color_argb,
            collision_radius: 0.05,
            collision_filter: CollisionFilter::ALL,
        }
    }

    pub fn center(&self) -> Vec2 {
        if self.nodes.is_empty() {
            return Vec2::ZERO;
        }
        let sum = self.nodes.iter().fold(Vec2::ZERO, |acc, n| acc + n.pos);
        sum / self.nodes.len() as f32
    }

    pub fn current_area(&self) -> f32 {
        signed_polygon_area(&self.nodes).abs()
    }

    /// Applies a total translational impulse, distributed by the mass of the
    /// unpinned nodes. Mesh resolution does not multiply the requested momentum.
    pub fn apply_impulse(&mut self, impulse: Vec2) {
        if !impulse.is_finite() {
            return;
        }
        let mass: f64 = self
            .nodes
            .iter()
            .filter(|n| n.inv_mass.is_finite() && n.inv_mass > 0.0)
            .map(|n| 1.0 / n.inv_mass as f64)
            .sum();
        if mass > 0.0 {
            let delta = impulse / mass as f32;
            for node in &mut self.nodes {
                if node.inv_mass.is_finite() && node.inv_mass > 0.0 {
                    node.vel += delta;
                }
            }
        }
    }

    /// Applies a localized impulse to an unpinned node. Returns false for an
    /// invalid index, pinned node, or non-finite impulse.
    pub fn apply_impulse_at_node(&mut self, index: usize, impulse: Vec2) -> bool {
        let Some(node) = self.nodes.get_mut(index) else {
            return false;
        };
        if !impulse.is_finite() || !node.inv_mass.is_finite() || node.inv_mass <= 0.0 {
            return false;
        }
        node.vel += impulse * node.inv_mass;
        true
    }

    /// Advances the deformable body with one-way swept collision response.
    /// Supplied rigid-body poses are fixed during this call; their point
    /// velocities, friction and restitution determine each node's response.
    pub fn step(&mut self, dt: f32, gravity: Vec2, bodies: &[&RigidBody]) {
        if !dt.is_finite()
            || dt <= 0.0
            || !gravity.is_finite()
            || !self.rest_area.is_finite()
            || !self.pressure.is_finite()
            || !self.area_compliance.is_finite()
            || self.nodes.len() < 3
        {
            return;
        }
        let substeps = self.substeps.max(1);
        let h = dt / substeps as f32;
        if h <= 0.0 {
            return;
        }
        let damp = damping_factor(self.damping, h);
        let n_len = self.nodes.len();
        let floor_retention = damping_factor(0.92, h);

        for _ in 0..substeps {
            // 1. Predict
            for node in &mut self.nodes {
                node.prev_pos = node.pos;
                if node.inv_mass > 0.0 {
                    node.vel = (node.vel + gravity * h) * damp;
                    node.pos += node.vel * h;
                }
            }

            // 2. Perimeter and bending links share compliance, stress and tearing semantics.
            solve_distances(&mut self.nodes, &mut self.constraints, h);

            // 3. Global pressure projection. Winding only changes the constraint
            // sign, never its physical target area. Keep both passes on the same
            // position state without allocating a gradient array each frame.
            let cur_area = signed_polygon_area(&self.nodes);
            let orientation = if cur_area < 0.0 { -1.0 } else { 1.0 };
            let target_area = self.rest_area.abs() * self.pressure.max(0.0) * orientation;
            let c_area = cur_area - target_area;
            let mut denom = self.area_compliance.max(0.0) as f64 / (h as f64 * h as f64);
            let first = self.nodes[0].pos;
            let last = self.nodes[n_len - 1].pos;
            let mut previous = last;
            for i in 0..n_len {
                let next = if i + 1 == n_len {
                    first
                } else {
                    self.nodes[i + 1].pos
                };
                let gradient = (next - previous).perp_cw() * 0.5;
                let weight = self.nodes[i].inv_mass.max(0.0);
                denom += weight as f64 * gradient.length_squared() as f64;
                previous = self.nodes[i].pos;
            }
            if denom.is_finite() && denom > 1e-12 {
                let lambda = (-c_area as f64 / denom) as f32;
                let mut previous = last;
                for i in 0..n_len {
                    let current = self.nodes[i].pos;
                    let next = if i + 1 == n_len {
                        first
                    } else {
                        self.nodes[i + 1].pos
                    };
                    let gradient = (next - previous).perp_cw() * 0.5;
                    let weight = self.nodes[i].inv_mass;
                    if weight > 0.0 {
                        self.nodes[i].pos += gradient * (lambda * weight);
                    }
                    previous = current;
                }
            }

            // 4. Collide with rigid bodies & bounds + velocity recovery
            for node in &mut self.nodes {
                if node.inv_mass <= 0.0 {
                    continue;
                }
                collide_soft_node_with_bodies(
                    node,
                    bodies,
                    self.collision_radius,
                    self.collision_filter,
                    h,
                );
                collide_soft_node_with_bounds(node, self.bounds, floor_retention);
            }
        }
    }
}

fn signed_polygon_area(nodes: &[SoftNode]) -> f32 {
    let Some(first) = nodes.first() else {
        return 0.0;
    };
    // Translate before multiplying to avoid catastrophic cancellation when a
    // small mesh lives far from the world origin; accumulate in double precision.
    let origin = first.pos;
    let mut sum = 0.0_f64;
    for pair in nodes[1..].windows(2) {
        let a = pair[0].pos - origin;
        let b = pair[1].pos - origin;
        sum += a.x as f64 * b.y as f64 - a.y as f64 * b.x as f64;
    }
    (sum * 0.5) as f32
}

fn damping_factor(retention: f32, dt: f32) -> f32 {
    let retention = if retention.is_finite() {
        retention.clamp(0.0, 1.0)
    } else {
        1.0
    };
    retention.powf(dt * 60.0)
}

fn solve_distances(nodes: &mut [SoftNode], constraints: &mut [DistanceConstraint], dt: f32) {
    let inverse_dt_squared = 1.0 / (dt as f64 * dt as f64);
    for constraint in constraints {
        if constraint.broken
            || constraint.a == constraint.b
            || !constraint.rest_length.is_finite()
            || !constraint.compliance.is_finite()
        {
            continue;
        }
        let (Some(a), Some(b)) = (nodes.get(constraint.a), nodes.get(constraint.b)) else {
            continue;
        };
        let (w1, w2) = (a.inv_mass.max(0.0), b.inv_mass.max(0.0));
        let delta = b.pos - a.pos;
        let length = delta.length();
        if !length.is_finite() {
            continue;
        }
        constraint.stretch_ratio = length / constraint.rest_length.max(1e-8);
        if constraint
            .tear_ratio
            .is_some_and(|limit| constraint.stretch_ratio > limit)
        {
            constraint.broken = true;
            continue;
        }
        let weight_sum = w1 + w2;
        if !weight_sum.is_finite() || weight_sum <= 0.0 {
            continue;
        }
        let axis = if length > 1e-8 {
            delta / length
        } else {
            let previous = (b.prev_pos - a.prev_pos).normalize_or_zero();
            if previous.length_squared() > 0.0 {
                previous
            } else {
                Vec2::X
            }
        };
        let alpha = constraint.compliance.max(0.0) as f64 * inverse_dt_squared;
        let lambda = (-(length - constraint.rest_length.max(0.0)) as f64
            / (weight_sum as f64 + alpha)) as f32;
        let correction = axis * lambda;
        nodes[constraint.a].pos -= correction * w1;
        nodes[constraint.b].pos += correction * w2;
    }
}

fn closest_on_segment(point: Vec2, a: Vec2, b: Vec2) -> Vec2 {
    let edge = b - a;
    let length_squared = edge.length_squared();
    if length_squared > 1e-12 {
        a + edge * ((point - a).dot(edge) / length_squared).clamp(0.0, 1.0)
    } else {
        a
    }
}

/// Recover constraint velocity before positional contact correction. This
/// preserves deformation impulses without turning depenetration into kinetic energy.
fn collide_soft_node_with_bodies(
    node: &mut SoftNode,
    bodies: &[&RigidBody],
    radius: f32,
    filter: CollisionFilter,
    dt: f32,
) {
    node.vel = (node.pos - node.prev_pos) / dt;
    if bodies.is_empty() || !node.pos.is_finite() || !node.vel.is_finite() {
        return;
    }
    let radius = if radius.is_finite() {
        radius.max(0.0)
    } else {
        0.0
    };
    let shape = Shape2D::Circle { radius };
    node.pos = node.prev_pos;

    // An obstacle may have moved over a node before this call. Correct that
    // overlap without imparting the correction distance / dt as a launch speed.
    for _ in 0..4 {
        let mut corrected = false;
        for &body in bodies {
            if body.is_sensor || !filter.should_collide(body.filter) {
                continue;
            }
            let transform = body.transform();
            if !body
                .shape
                .compute_aabb(transform)
                .expanded(radius)
                .contains_point(node.pos)
            {
                continue;
            }
            let Some(contact) = collide_shapes(
                BodyHandle::INVALID,
                &shape,
                Transform2D::from_position(node.pos),
                body.handle,
                &body.shape,
                transform,
            ) else {
                continue;
            };
            let depth = contact
                .points
                .iter()
                .map(|point| point.depth)
                .fold(0.0_f32, f32::max);
            if depth > 0.0 {
                node.pos -= contact.normal * depth;
                corrected |= depth > 1e-6;
            }
            let point = contact
                .points
                .first()
                .map_or(node.pos, |point| point.position);
            resolve_soft_contact_velocity(&mut node.vel, -contact.normal, point, body);
        }
        if !corrected {
            break;
        }
    }

    // Every solid primitive uses the same convex-disk sweep. Selecting the
    // earliest hit globally keeps obstacle input order from changing tunneling.
    let mut remaining_time = dt;
    for _ in 0..4 {
        let displacement = node.vel * remaining_time;
        if displacement == Vec2::ZERO || !displacement.is_finite() {
            return;
        }
        let end = node.pos + displacement;
        if !end.is_finite() {
            return;
        }
        let swept_bounds = Aabb2::new(node.pos.min(end), node.pos.max(end)).expanded(radius);
        let mut nearest = None;
        for &body in bodies {
            if body.is_sensor || !filter.should_collide(body.filter) {
                continue;
            }
            let transform = body.transform();
            if !swept_bounds.intersects(body.shape.compute_aabb(transform)) {
                continue;
            }
            if let Some(hit) = swept_contact_relative(
                &shape,
                Transform2D::from_position(node.pos),
                Transform2D::from_position(end),
                &body.shape,
                transform,
                transform,
            ) {
                if nearest.as_ref().is_none_or(
                    |(old, previous): &(crate::narrowphase::SweepHit, &RigidBody)| {
                        hit.fraction < old.fraction
                            || hit.fraction == old.fraction && body.handle < previous.handle
                    },
                ) {
                    nearest = Some((hit, body));
                }
            }
        }
        let Some((hit, body)) = nearest else {
            node.pos = end;
            return;
        };
        node.pos += displacement * hit.fraction;
        if hit.status == SweepStatus::ConservativeLimit {
            // An unresolved numeric bound is not a physical contact impulse.
            // Retain velocity for the next substep and stop at the safe pose.
            return;
        }
        remaining_time *= 1.0 - hit.fraction;
        resolve_soft_contact_velocity(&mut node.vel, -hit.normal, hit.point, body);
        if remaining_time <= 0.0 {
            return;
        }
    }
    // The collision budget is bounded; never integrate an unchecked remainder.
}

fn resolve_soft_contact_velocity(
    velocity: &mut Vec2,
    outward: Vec2,
    point: Vec2,
    body: &RigidBody,
) {
    let surface_velocity = if body.is_static() {
        Vec2::ZERO
    } else {
        body.velocity_at_world_point(point)
    };
    let relative = *velocity - surface_velocity;
    let normal_speed = relative.dot(outward);
    if normal_speed >= 0.0 || !normal_speed.is_finite() {
        return;
    }
    let restitution = if body.material.restitution.is_finite() {
        body.material.restitution.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let friction = if body.material.friction.is_finite() {
        body.material.friction.max(0.0)
    } else {
        0.0
    };
    let normal_change = -(1.0 + restitution) * normal_speed;
    let tangent = relative - outward * normal_speed;
    let tangent_speed = tangent.x.hypot(tangent.y);
    let friction_change = if tangent_speed > 0.0 {
        tangent * ((friction * normal_change).min(tangent_speed) / tangent_speed)
    } else {
        Vec2::ZERO
    };
    *velocity += outward * normal_change - friction_change;
}

fn collide_soft_node_with_bounds(node: &mut SoftNode, bounds: Aabb2, floor_retention: f32) {
    if node.pos.x < bounds.min.x {
        node.pos.x = bounds.min.x;
        node.vel.x = node.vel.x.max(0.0);
    } else if node.pos.x > bounds.max.x {
        node.pos.x = bounds.max.x;
        node.vel.x = node.vel.x.min(0.0);
    }
    if node.pos.y < bounds.min.y {
        node.pos.y = bounds.min.y;
        node.vel.y = node.vel.y.max(0.0);
        node.vel.x *= floor_retention;
    } else if node.pos.y > bounds.max.y {
        node.pos.y = bounds.max.y;
        node.vel.y = node.vel.y.min(0.0);
        node.vel.x *= floor_retention;
    }
}

#[cfg(test)]
#[path = "softbody_tests.rs"]
mod tests;
