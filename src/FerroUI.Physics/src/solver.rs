//! Substepped Sequential Impulse / Soft-Step contact & constraint solver with warm-starting,
//! split/Baumgarte positional stabilization, sleeping, and fixed-timestep accumulator.

use crate::body::{BodyHandle, RigidBody};
use crate::joints::{
    finalize_joint_velocity, prepare_joint, Joint, JointKind, JointRowArena, PreparedJoint,
};
use crate::math::Vec2;
use crate::narrowphase::{ContactManifold, FeatureId};
use rustc_hash::FxHashMap;

/// Configuration for the rigid-body solver.
#[derive(Clone, Copy, Debug)]
pub struct SolverConfig {
    /// Substeps per `step(dt)` call (Box2D v3 / XPBD style substepping dramatically improves stack & joint stability).
    pub substeps: u32,
    /// Velocity constraint iterations per substep.
    pub velocity_iterations: u32,
    /// Positional penetration correction iterations per substep.
    pub position_iterations: u32,
    /// Allowed overlap slop before positional stabilization activates (meters).
    pub penetration_slop: f32,
    /// Baumgarte positional correction stiffness factor (`0.15..=0.4`).
    pub baumgarte: f32,
    /// Minimum relative closing speed (m/s) required to trigger elastic bounce (prevents micro-bounce jitter).
    pub restitution_threshold: f32,
    /// Fraction of the previous solve's impulse reused to warm-start contacts and joints (`0.0..=1.0`).
    pub warm_start_factor: f32,
    /// Linear speed below which a body accumulates sleep time.
    pub sleep_linear_threshold: f32,
    /// Angular speed (rad/s) below which a body accumulates sleep time.
    pub sleep_angular_threshold: f32,
    /// Seconds of stillness before a body sleeps.
    pub sleep_time_threshold: f32,
    /// Enables swept Continuous Collision Detection for `is_bullet` bodies.
    pub enable_ccd: bool,
}

impl Default for SolverConfig {
    fn default() -> Self {
        Self::game_default()
    }
}

impl SolverConfig {
    /// Balanced high-stability preset for 2D games (60Hz/120Hz).
    pub const fn game_default() -> Self {
        Self {
            substeps: 4,
            velocity_iterations: 6,
            position_iterations: 2,
            penetration_slop: 0.005,
            baumgarte: 0.25,
            restitution_threshold: 0.65,
            warm_start_factor: 0.85,
            sleep_linear_threshold: 0.06,
            sleep_angular_threshold: 0.08,
            sleep_time_threshold: 0.6,
            enable_ccd: true,
        }
    }

    /// Extra-stiff preset for tall stacks, ragdolls, and robotic chains.
    pub const fn high_precision() -> Self {
        Self {
            substeps: 8,
            velocity_iterations: 10,
            position_iterations: 4,
            penetration_slop: 0.002,
            baumgarte: 0.3,
            restitution_threshold: 0.5,
            warm_start_factor: 0.9,
            sleep_linear_threshold: 0.04,
            sleep_angular_threshold: 0.05,
            sleep_time_threshold: 0.75,
            enable_ccd: true,
        }
    }

    /// Ultra-low-latency preset tuned for responsive UI interactions.
    pub const fn ui_realtime() -> Self {
        Self {
            substeps: 2,
            velocity_iterations: 4,
            position_iterations: 2,
            penetration_slop: 0.01,
            baumgarte: 0.28,
            restitution_threshold: 0.8,
            warm_start_factor: 0.8,
            sleep_linear_threshold: 0.1,
            sleep_angular_threshold: 0.1,
            sleep_time_threshold: 0.4,
            enable_ccd: false,
        }
    }
}

/// Persistent warm-start impulse cache keyed by `(body_a, body_b, feature_id)`.
#[derive(Clone, Debug, Default)]
pub(crate) struct WarmStartCache {
    impulses: FxHashMap<(BodyHandle, BodyHandle, FeatureId), (f32, f32)>,
}

impl WarmStartCache {
    pub fn apply_to(&self, manifolds: &mut [ContactManifold], factor: f32) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        for m in manifolds {
            for pt in &mut m.points {
                if let Some(&(jn, jt)) = self.impulses.get(&(m.body_a, m.body_b, pt.feature_id)) {
                    pt.normal_impulse = jn * factor;
                    pt.tangent_impulse = jt * factor;
                }
            }
        }
    }

    pub fn store_from(&mut self, manifolds: &[ContactManifold]) {
        self.impulses.clear();
        for m in manifolds {
            if m.is_sensor {
                continue;
            }
            for pt in &m.points {
                self.impulses.insert(
                    (m.body_a, m.body_b, pt.feature_id),
                    (pt.normal_impulse, pt.tangent_impulse),
                );
            }
        }
    }

    pub fn clear(&mut self) {
        self.impulses.clear();
    }
}

/// Precomputed per-contact-point constraint data for cache-friendly inner solver loops.
struct PreparedPoint {
    ra: Vec2,
    rb: Vec2,
    normal_mass: f32,
    tangent_mass: f32,
    velocity_bias: f32,
}

struct PreparedManifold {
    manifold_index: usize,
    idx_a: usize,
    idx_b: usize,
    normal: Vec2,
    tangent: Vec2,
    friction: f32,
    initial_separation: f32,
    penetration_depth: f32,
    points: smallvec::SmallVec<[PreparedPoint; 2]>,
    normal_block: Option<NormalBlock>,
}

/// Coupled two-point normal constraint. The active-set solve enforces nonnegative
/// loads and permits either contact to separate instead of pulling it back.
struct NormalBlock {
    k11: f32,
    k12: f32,
    k22: f32,
    inverse11: f32,
    inverse12: f32,
    inverse22: f32,
}

struct PreparedJointEntry {
    joint_index: usize,
    idx_a: usize,
    idx_b: Option<usize>,
    constraint: PreparedJoint,
}

/// Per-world scratch storage retained across substeps and frames.
#[derive(Default)]
pub(crate) struct SolverScratch {
    prepared: Vec<PreparedManifold>,
    joints: Vec<PreparedJointEntry>,
    joint_rows: JointRowArena,
}

/// Solves all active contact manifolds and joints for one substep `dt`.
pub(crate) fn solve_constraints(
    bodies: &mut [Option<RigidBody>],
    manifolds: &mut [ContactManifold],
    joints: &mut [Option<Joint>],
    config: &SolverConfig,
    dt: f32,
    scratch: &mut SolverScratch,
) {
    let prepared = &mut scratch.prepared;
    prepared.clear();
    let prepared_joints = &mut scratch.joints;
    prepared_joints.clear();
    let joint_rows = &mut scratch.joint_rows;
    joint_rows.clear();

    // 1. Prepare every contact from the incoming velocities, before any warm start.
    for (manifold_index, m) in manifolds.iter_mut().enumerate() {
        if m.is_sensor || m.points.is_empty() {
            continue;
        }
        let idx_a = m.body_a.index();
        let idx_b = m.body_b.index();
        if idx_a == idx_b || idx_a >= bodies.len() || idx_b >= bodies.len() {
            continue;
        }
        let (Some(a), Some(b)) = get_pair_mut(bodies, idx_a, idx_b) else {
            continue;
        };
        if a.handle != m.body_a
            || b.handle != m.body_b
            || ((!a.is_dynamic() || a.is_sleeping) && (!b.is_dynamic() || b.is_sleeping))
        {
            continue;
        }

        let normal = m.normal;
        let tangent = normal.perp();
        let mut pts: smallvec::SmallVec<[PreparedPoint; 2]> = smallvec::SmallVec::new();
        let center_a = a.world_center_of_mass();
        let center_b = b.world_center_of_mass();

        for pt in &m.points {
            let ra = pt.position - center_a;
            let rb = pt.position - center_b;

            let rxa_n = ra.cross(normal);
            let rxb_n = rb.cross(normal);
            let k_n = a.inv_mass
                + b.inv_mass
                + a.inv_inertia * rxa_n * rxa_n
                + b.inv_inertia * rxb_n * rxb_n;
            let normal_mass = if k_n > 0.0 && k_n.is_finite() {
                1.0 / k_n
            } else {
                0.0
            };

            let rxa_t = ra.cross(tangent);
            let rxb_t = rb.cross(tangent);
            let k_t = a.inv_mass
                + b.inv_mass
                + a.inv_inertia * rxa_t * rxa_t
                + b.inv_inertia * rxb_t * rxb_t;
            let tangent_mass = if k_t > 0.0 && k_t.is_finite() {
                1.0 / k_t
            } else {
                0.0
            };

            // Relative velocity at contact point for restitution bias
            let va = a.linear_velocity + Vec2::cross_scalar_left(a.angular_velocity, ra);
            let vb = b.linear_velocity + Vec2::cross_scalar_left(b.angular_velocity, rb);
            let vn = (vb - va).dot(normal);
            let velocity_bias = if vn < -config.restitution_threshold {
                -m.restitution * vn
            } else {
                0.0
            };

            pts.push(PreparedPoint {
                ra,
                rb,
                normal_mass,
                tangent_mass,
                velocity_bias,
            });
        }

        let normal_block = NormalBlock::prepare(a, b, normal, &pts);
        prepared.push(PreparedManifold {
            manifold_index,
            idx_a,
            idx_b,
            normal,
            tangent,
            friction: m.friction.max(0.0),
            initial_separation: (b.position - a.position).dot(normal),
            penetration_depth: m.points.iter().map(|p| p.depth).fold(0.0_f32, f32::max),
            points: pts,
            normal_block,
        });
    }

    // Validate handles and prepare only active joints. Sleeping and broken joints
    // retain the impulses and duration of their last actual solve for diagnostics.
    for (joint_index, slot) in joints.iter_mut().enumerate() {
        let Some(joint) = slot.as_mut().filter(|joint| !joint.broken) else {
            continue;
        };
        let idx_a = joint.body_a.index();
        let Some(a) = bodies
            .get(idx_a)
            .and_then(Option::as_ref)
            .filter(|a| a.handle == joint.body_a)
        else {
            joint.clear_cached_impulses();
            continue;
        };
        let idx_b = if matches!(joint.kind, JointKind::Target { .. }) {
            None
        } else {
            Some(joint.body_b.index())
        };
        let b = if let Some(idx_b) = idx_b {
            let Some(b) = bodies
                .get(idx_b)
                .and_then(Option::as_ref)
                .filter(|b| b.handle == joint.body_b && idx_a != idx_b)
            else {
                joint.clear_cached_impulses();
                continue;
            };
            Some(b)
        } else {
            None
        };
        if !a.is_dynamic() && b.is_none_or(|b| !b.is_dynamic()) {
            joint.clear_cached_impulses();
            continue;
        }
        if (!a.is_dynamic() || a.is_sleeping) && b.is_none_or(|b| !b.is_dynamic() || b.is_sleeping)
        {
            continue;
        }
        if let Some(constraint) =
            prepare_joint(joint, a, b, dt, config.warm_start_factor, joint_rows)
        {
            prepared_joints.push(PreparedJointEntry {
                joint_index,
                idx_a,
                idx_b,
                constraint,
            });
        }
    }

    // Warm-start only after all restitution biases have been captured. Bodies
    // can occur in several manifolds, e.g. a box landing across two floor tiles;
    // one cached impulse must not alter another manifold's incoming impact speed.
    for constraint in prepared.iter() {
        let manifold = &mut manifolds[constraint.manifold_index];
        let (Some(a), Some(b)) = get_pair_mut(bodies, constraint.idx_a, constraint.idx_b) else {
            continue;
        };
        for (point, prepared_point) in manifold.points.iter_mut().zip(constraint.points.iter()) {
            point.normal_impulse = point.normal_impulse.max(0.0);
            let limit = constraint.friction * point.normal_impulse;
            point.tangent_impulse = point.tangent_impulse.clamp(-limit, limit);
            let warm = constraint.normal * point.normal_impulse
                + constraint.tangent * point.tangent_impulse;
            a.linear_velocity -= warm * a.inv_mass;
            a.angular_velocity -= prepared_point.ra.cross(warm) * a.inv_inertia;
            b.linear_velocity += warm * b.inv_mass;
            b.angular_velocity += prepared_point.rb.cross(warm) * b.inv_inertia;
        }
    }

    for prepared in prepared_joints.iter() {
        let joint = joints[prepared.joint_index].as_mut().unwrap();
        if let Some(idx_b) = prepared.idx_b {
            let (Some(a), Some(b)) = get_pair_mut(bodies, prepared.idx_a, idx_b) else {
                continue;
            };
            prepared
                .constraint
                .warm_start(joint, a, Some(b), joint_rows);
        } else if let Some(a) = bodies[prepared.idx_a].as_mut() {
            prepared.constraint.warm_start(joint, a, None, joint_rows);
        }
    }

    // 2. Iterative velocity solver (joints + contacts). Geometry, matrix inverses
    // and handle validation are shared by every iteration of this substep.
    for _ in 0..config.velocity_iterations {
        for prepared in prepared_joints.iter() {
            let joint = joints[prepared.joint_index].as_mut().unwrap();
            if let Some(idx_b) = prepared.idx_b {
                let (Some(a), Some(b)) = get_pair_mut(bodies, prepared.idx_a, idx_b) else {
                    continue;
                };
                prepared.constraint.solve(joint, a, Some(b), joint_rows);
            } else if let Some(a) = bodies[prepared.idx_a].as_mut() {
                prepared.constraint.solve(joint, a, None, joint_rows);
            }
        }

        // Solve contacts
        for pm in prepared.iter() {
            let m = &mut manifolds[pm.manifold_index];
            let (Some(a), Some(b)) = get_pair_mut(bodies, pm.idx_a, pm.idx_b) else {
                continue;
            };

            let solved_block = pm
                .normal_block
                .as_ref()
                .is_some_and(|block| block.solve(a, b, m, &pm.points, pm.normal));
            if !solved_block {
                for (cp, pp) in m.points.iter_mut().zip(&pm.points) {
                    let va = a.linear_velocity + Vec2::cross_scalar_left(a.angular_velocity, pp.ra);
                    let vb = b.linear_velocity + Vec2::cross_scalar_left(b.angular_velocity, pp.rb);
                    let speed = (vb - va).dot(pm.normal);
                    let old = cp.normal_impulse;
                    cp.normal_impulse =
                        (old + (pp.velocity_bias - speed) * pp.normal_mass).max(0.0);
                    apply_contact_impulse(a, b, pp, pm.normal * (cp.normal_impulse - old));
                }
            }

            // Friction uses the current normal load, including the first iteration
            // of a new contact and any unloading of cached normal impulses.
            for (cp, pp) in m.points.iter_mut().zip(&pm.points) {
                let va = a.linear_velocity + Vec2::cross_scalar_left(a.angular_velocity, pp.ra);
                let vb = b.linear_velocity + Vec2::cross_scalar_left(b.angular_velocity, pp.rb);
                let speed = (vb - va).dot(pm.tangent);
                let limit = pm.friction * cp.normal_impulse;
                let old = cp.tangent_impulse;
                cp.tangent_impulse = (old - speed * pp.tangent_mass).clamp(-limit, limit);
                apply_contact_impulse(a, b, pp, pm.tangent * (cp.tangent_impulse - old));
            }
        }
    }

    // Break only from the final accumulated reactions. In a coupled constraint,
    // early linear/angular impulses may cancel as the velocity solve converges.
    // Finalize before CCD so a broken joint releases its collision exclusion.
    for prepared in prepared_joints.iter() {
        finalize_joint_velocity(joints[prepared.joint_index].as_mut().unwrap(), dt);
    }

    // 3. Direct positional stabilization (eliminates residual overlap without injecting phantom bounce velocity)
    for _ in 0..config.position_iterations {
        for pm in prepared.iter() {
            let (Some(a), Some(b)) = get_pair_mut(bodies, pm.idx_a, pm.idx_b) else {
                continue;
            };
            let inv_mass_sum = a.inv_mass + b.inv_mass;
            if inv_mass_sum <= 1e-8 {
                continue;
            }
            // Account for corrections already applied in this solve. Reusing the
            // original depth each iteration can push bodies completely apart.
            let separation_change =
                (b.position - a.position).dot(pm.normal) - pm.initial_separation;
            let depth = pm.penetration_depth - separation_change;
            let correction_mag = ((depth - config.penetration_slop).max(0.0)
                * config.baumgarte.clamp(0.0, 1.0))
                / inv_mass_sum;
            if correction_mag > 0.0 {
                let corr = pm.normal * correction_mag;
                a.position -= corr * a.inv_mass;
                b.position += corr * b.inv_mass;
            }
        }
    }
}

impl NormalBlock {
    fn prepare(
        a: &RigidBody,
        b: &RigidBody,
        normal: Vec2,
        points: &[PreparedPoint],
    ) -> Option<Self> {
        if points.len() != 2 {
            return None;
        }
        let (p, q) = (&points[0], &points[1]);
        let (pa, pb) = (p.ra.cross(normal), p.rb.cross(normal));
        let (qa, qb) = (q.ra.cross(normal), q.rb.cross(normal));
        let mass = a.inv_mass + b.inv_mass;
        let k11 = mass + a.inv_inertia * pa * pa + b.inv_inertia * pb * pb;
        let k12 = mass + a.inv_inertia * pa * qa + b.inv_inertia * pb * qb;
        let k22 = mass + a.inv_inertia * qa * qa + b.inv_inertia * qb * qb;
        let determinant = k11 as f64 * k22 as f64 - (k12 as f64).powi(2);
        // Fixed-rotation bodies and almost-coincident points produce dependent
        // rows. Use scalar projections rather than amplify an ill-conditioned inverse.
        if !determinant.is_finite()
            || determinant <= 1e-4 * k11 as f64 * k22 as f64
            || k11 <= 0.0
            || k22 <= 0.0
        {
            return None;
        }
        Some(Self {
            k11,
            k12,
            k22,
            inverse11: (k22 as f64 / determinant) as f32,
            inverse12: (-k12 as f64 / determinant) as f32,
            inverse22: (k11 as f64 / determinant) as f32,
        })
    }

    fn solve(
        &self,
        a: &mut RigidBody,
        b: &mut RigidBody,
        manifold: &mut ContactManifold,
        points: &[PreparedPoint],
        normal: Vec2,
    ) -> bool {
        let old = Vec2::new(
            manifold.points[0].normal_impulse,
            manifold.points[1].normal_impulse,
        );
        let speed = |point: &PreparedPoint| {
            let va = a.linear_velocity + Vec2::cross_scalar_left(a.angular_velocity, point.ra);
            let vb = b.linear_velocity + Vec2::cross_scalar_left(b.angular_velocity, point.rb);
            (vb - va).dot(normal) - point.velocity_bias
        };
        let free = Vec2::new(
            speed(&points[0]) - self.k11 * old.x - self.k12 * old.y,
            speed(&points[1]) - self.k12 * old.x - self.k22 * old.y,
        );
        let both = Vec2::new(
            -self.inverse11 * free.x - self.inverse12 * free.y,
            -self.inverse12 * free.x - self.inverse22 * free.y,
        );
        let first = -free.x * points[0].normal_mass;
        let second = -free.y * points[1].normal_mass;
        let accumulated = if both.x >= 0.0 && both.y >= 0.0 {
            both
        } else if first >= 0.0 && self.k12 * first + free.y >= 0.0 {
            Vec2::new(first, 0.0)
        } else if second >= 0.0 && self.k12 * second + free.x >= 0.0 {
            Vec2::new(0.0, second)
        } else if free.x >= 0.0 && free.y >= 0.0 {
            Vec2::ZERO
        } else {
            return false;
        };
        if !accumulated.is_finite() {
            return false;
        }
        apply_contact_impulse(a, b, &points[0], normal * (accumulated.x - old.x));
        apply_contact_impulse(a, b, &points[1], normal * (accumulated.y - old.y));
        manifold.points[0].normal_impulse = accumulated.x;
        manifold.points[1].normal_impulse = accumulated.y;
        true
    }
}

#[inline]
fn apply_contact_impulse(
    a: &mut RigidBody,
    b: &mut RigidBody,
    point: &PreparedPoint,
    impulse: Vec2,
) {
    a.linear_velocity -= impulse * a.inv_mass;
    a.angular_velocity -= point.ra.cross(impulse) * a.inv_inertia;
    b.linear_velocity += impulse * b.inv_mass;
    b.angular_velocity += point.rb.cross(impulse) * b.inv_inertia;
}

/// Safe mutable borrow of two distinct indices in a slice.
#[inline]
pub(crate) fn get_pair_mut<T>(
    slice: &mut [Option<T>],
    i: usize,
    j: usize,
) -> (Option<&mut T>, Option<&mut T>) {
    if i < j {
        let (left, right) = slice.split_at_mut(j);
        (left[i].as_mut(), right[0].as_mut())
    } else if j < i {
        let (left, right) = slice.split_at_mut(i);
        (right[0].as_mut(), left[j].as_mut())
    } else {
        (None, None)
    }
}

/// Deterministic fixed-timestep accumulator for frame-rate independent simulation and smooth interpolation.
#[derive(Clone, Copy, Debug)]
pub struct FixedTimestep {
    /// Fixed simulation step duration in seconds (default `1.0 / 60.0`).
    pub dt: f32,
    /// Maximum accumulated frame time per update to prevent spiral of death (default `0.1` s).
    pub max_frame_time: f32,
    accumulator: f32,
}

impl Default for FixedTimestep {
    fn default() -> Self {
        Self::new(1.0 / 60.0)
    }
}

impl FixedTimestep {
    pub const fn new(dt: f32) -> Self {
        Self {
            dt,
            max_frame_time: 0.1,
            accumulator: 0.0,
        }
    }

    /// Advances the accumulator by `frame_dt`, invoking `step_fn(self.dt)` zero or more times,
    /// and returns the interpolation factor `alpha` in `[0.0, 1.0)` for rendering.
    /// At most 1024 catch-up steps run per call; excess backlog is discarded while
    /// retaining its fractional remainder. This also bounds pathological tiny `dt` values.
    pub fn advance(&mut self, frame_dt: f32, mut step_fn: impl FnMut(f32)) -> f32 {
        if !self.dt.is_finite()
            || self.dt <= 0.0
            || !self.max_frame_time.is_finite()
            || self.max_frame_time < 0.0
        {
            self.reset();
            return 0.0;
        }
        if !frame_dt.is_finite() {
            return (self.accumulator / self.dt).clamp(0.0, 1.0);
        }
        let clamped = frame_dt.clamp(0.0, self.max_frame_time);
        self.accumulator += clamped;
        let mut steps = 0;
        while self.accumulator >= self.dt && steps < 1024 {
            step_fn(self.dt);
            self.accumulator -= self.dt;
            steps += 1;
        }
        if self.accumulator >= self.dt {
            self.accumulator %= self.dt;
        }
        (self.accumulator / self.dt).clamp(0.0, 1.0)
    }

    pub fn reset(&mut self) {
        self.accumulator = 0.0;
    }
}

#[cfg(test)]
#[path = "solver_regression_tests.rs"]
mod regression_tests;
