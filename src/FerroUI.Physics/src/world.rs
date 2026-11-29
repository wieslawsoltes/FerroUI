//! High-level [`PhysicsWorld`] combining rigid bodies, joints, force fields, BVH broadphase,
//! narrowphase + warm-starting, CCD anti-tunneling, SIMD velocity integration, spatial queries,
//! collision events, and real-time step profiling telemetry.

use crate::body::{BodyBuilder, BodyHandle, RigidBody};
use crate::broadphase::DynamicBvh;
use crate::clock::Instant;
use crate::islands::IslandScratch;
use crate::joints::{Joint, JointHandle, JointKind};
use crate::material::{CollisionFilter, PhysicsMaterial};
use crate::math::{Aabb2, Ray2, Rot2, Transform2D, Vec2};
use crate::narrowphase::{
    closest_point_on_segment, collide_shapes, swept_contact_motion, swept_contact_relative,
    ContactManifold, ShapeSweep, SweepStatus,
};
use crate::queries::{
    raycast_shape, ClosestPointHit, CollisionEvent, ForceField, RayHit, ShapeCastHit, TriggerEvent,
};
use crate::shapes::Shape2D;
use crate::simd::{integrate_rigid_velocities_soa, SimdBackend};
use crate::solver::{solve_constraints, SolverConfig, SolverScratch, WarmStartCache};
use rustc_hash::FxHashSet;

/// Per-step performance and diagnostic telemetry returned by [`PhysicsWorld::step`].
#[derive(Clone, Copy, Debug, Default)]
pub struct StepStats {
    pub total_us: u64,
    pub broadphase_us: u64,
    pub narrowphase_us: u64,
    pub solver_us: u64,
    pub integrate_us: u64,
    pub total_bodies: usize,
    pub active_bodies: usize,
    pub sleeping_bodies: usize,
    pub contact_manifolds: usize,
    pub contact_points: usize,
    pub active_joints: usize,
    pub broadphase_pairs: usize,
    pub ccd_events: usize,
    /// Substeps stopped by the CCD event budget or a conservative numeric limit.
    pub ccd_clamped_substeps: usize,
    /// Time left unadvanced to avoid unchecked tunneling after CCD budget exhaustion.
    pub ccd_unadvanced_seconds: f32,
    pub simd_backend: Option<SimdBackend>,
}

/// Authoritative simulation state for rollback. Acceleration structures and
/// reusable scratch buffers are deliberately excluded and rebuilt on restore.
#[derive(Clone, Debug)]
pub(crate) struct WorldSnapshotState {
    gravity: Vec2,
    config: SolverConfig,
    bodies: Vec<Option<RigidBody>>,
    body_generations: Vec<u32>,
    free_body_slots: Vec<u32>,
    joints: Vec<Option<Joint>>,
    joint_generations: Vec<u32>,
    free_joint_slots: Vec<u32>,
    force_fields: Vec<ForceField>,
    manifolds: Vec<ContactManifold>,
    warm_start: WarmStartCache,
    contact_pairs: FxHashSet<(BodyHandle, BodyHandle)>,
    sensor_pairs: FxHashSet<(BodyHandle, BodyHandle)>,
    edited_bodies: Vec<bool>,
    edited_joints: Vec<JointHandle>,
    previous_sub_dt: f32,
}

/// Complete 2D rigid-body physics world suitable for games, UI interactions, robotics, and tools.
pub struct PhysicsWorld {
    /// Global gravity vector in m/s^2 (default `(0.0, 9.81)` for screen/UI Y-down or configurable to `(0.0, -9.81)` for Y-up).
    pub gravity: Vec2,
    pub config: SolverConfig,

    bodies: Vec<Option<RigidBody>>,
    body_generations: Vec<u32>,
    free_body_slots: Vec<u32>,

    joints: Vec<Option<Joint>>,
    joint_generations: Vec<u32>,
    free_joint_slots: Vec<u32>,

    force_fields: Vec<ForceField>,

    bvh: DynamicBvh,
    active_proxies: Vec<usize>,
    broadphase_pairs: Vec<(usize, usize)>,
    ignored_pairs: FxHashSet<(BodyHandle, BodyHandle)>,
    manifolds: Vec<ContactManifold>,
    warm_start: WarmStartCache,
    solver_scratch: SolverScratch,
    islands: IslandScratch,
    edited_bodies: Vec<bool>,
    edited_joints: Vec<JointHandle>,
    previous_sub_dt: f32,
    queries_dirty: bool,

    prev_contact_pairs: FxHashSet<(BodyHandle, BodyHandle)>,
    curr_contact_pairs: FxHashSet<(BodyHandle, BodyHandle)>,
    prev_sensor_pairs: FxHashSet<(BodyHandle, BodyHandle)>,
    curr_sensor_pairs: FxHashSet<(BodyHandle, BodyHandle)>,
    collision_events: Vec<CollisionEvent>,
    trigger_events: Vec<TriggerEvent>,

    // Reusable CCD scratch buffers (zero per-step heap allocations)
    ccd_bullets: Vec<usize>,
    ccd_sweeps: Vec<Option<ShapeSweep>>,

    // Reusable SoA scratch buffers for SIMD velocity integration
    soa_indices: Vec<usize>,
    soa_vx: Vec<f32>,
    soa_vy: Vec<f32>,
    soa_fx: Vec<f32>,
    soa_fy: Vec<f32>,
    soa_inv_mass: Vec<f32>,
    soa_gravity_scale: Vec<f32>,
    soa_damping: Vec<f32>,

    last_stats: StepStats,
}

impl Default for PhysicsWorld {
    fn default() -> Self {
        Self::new(Vec2::new(0.0, 9.81))
    }
}

impl PhysicsWorld {
    /// Creates a new physics world with the given gravity vector.
    pub fn new(gravity: Vec2) -> Self {
        Self {
            gravity,
            config: SolverConfig::game_default(),
            bodies: Vec::new(),
            body_generations: Vec::new(),
            free_body_slots: Vec::new(),
            joints: Vec::new(),
            joint_generations: Vec::new(),
            free_joint_slots: Vec::new(),
            force_fields: Vec::new(),
            bvh: DynamicBvh::new(),
            active_proxies: Vec::with_capacity(128),
            broadphase_pairs: Vec::with_capacity(256),
            ignored_pairs: FxHashSet::default(),
            manifolds: Vec::with_capacity(128),
            warm_start: WarmStartCache::default(),
            solver_scratch: SolverScratch::default(),
            islands: IslandScratch::default(),
            edited_bodies: Vec::new(),
            edited_joints: Vec::new(),
            previous_sub_dt: 0.0,
            queries_dirty: false,
            prev_contact_pairs: FxHashSet::default(),
            curr_contact_pairs: FxHashSet::default(),
            prev_sensor_pairs: FxHashSet::default(),
            curr_sensor_pairs: FxHashSet::default(),
            collision_events: Vec::new(),
            trigger_events: Vec::new(),
            ccd_bullets: Vec::new(),
            ccd_sweeps: Vec::new(),
            soa_indices: Vec::new(),
            soa_vx: Vec::new(),
            soa_vy: Vec::new(),
            soa_fx: Vec::new(),
            soa_fy: Vec::new(),
            soa_inv_mass: Vec::new(),
            soa_gravity_scale: Vec::new(),
            soa_damping: Vec::new(),
            last_stats: StepStats::default(),
        }
    }

    pub fn with_config(mut self, config: SolverConfig) -> Self {
        self.config = config;
        self
    }

    /// Removes all bodies, joints, force fields, and cached state.
    pub fn clear(&mut self) {
        // Retain the generation of every slot across clears. Resetting the arrays
        // would make old handles alias newly-created bodies and joints.
        self.bodies.iter_mut().for_each(|slot| *slot = None);
        for generation in &mut self.body_generations {
            *generation = generation.wrapping_add(1).max(1);
        }
        self.free_body_slots.clear();
        self.free_body_slots
            .extend((0..self.bodies.len() as u32).rev());
        self.joints.iter_mut().for_each(|slot| *slot = None);
        for generation in &mut self.joint_generations {
            *generation = generation.wrapping_add(1).max(1);
        }
        self.free_joint_slots.clear();
        self.free_joint_slots
            .extend((0..self.joints.len() as u32).rev());
        self.force_fields.clear();
        self.bvh.clear();
        self.active_proxies.clear();
        self.broadphase_pairs.clear();
        self.ignored_pairs.clear();
        self.manifolds.clear();
        self.warm_start.clear();
        self.prev_contact_pairs.clear();
        self.curr_contact_pairs.clear();
        self.prev_sensor_pairs.clear();
        self.curr_sensor_pairs.clear();
        self.collision_events.clear();
        self.trigger_events.clear();
        self.ccd_bullets.clear();
        self.edited_bodies.fill(false);
        self.edited_joints.clear();
        self.previous_sub_dt = 0.0;
        self.queries_dirty = false;
        self.last_stats = StepStats::default();
    }

    /// Adds a rigid body from a [`BodyBuilder`] and returns its generational [`BodyHandle`].
    pub fn add_body(&mut self, builder: BodyBuilder) -> BodyHandle {
        let (index, generation) = if let Some(idx) = self.free_body_slots.pop() {
            let gen = self.body_generations[idx as usize];
            (idx, gen)
        } else {
            let idx = self.bodies.len() as u32;
            self.bodies.push(None);
            self.body_generations.push(1);
            (idx, 1)
        };
        let handle = BodyHandle { index, generation };
        let mut body = builder.build(handle);
        let proxy = self.bvh.insert(index as usize, body.aabb);
        body.bvh_proxy = Some(proxy);
        if !body.is_dynamic() && !body.is_sensor {
            let bodies = &mut self.bodies;
            self.bvh.query_aabb(body.aabb, |other| {
                let Some(other) = bodies.get_mut(other).and_then(Option::as_mut) else {
                    return;
                };
                if other.is_dynamic()
                    && other.is_sleeping
                    && !other.is_sensor
                    && body.filter.should_collide(other.filter)
                    && collide_shapes(
                        body.handle,
                        &body.shape,
                        body.transform(),
                        other.handle,
                        &other.shape,
                        other.transform(),
                    )
                    .is_some()
                {
                    other.wake_up();
                }
            });
        }
        self.bodies[index as usize] = Some(body);
        self.edited_bodies.resize(self.bodies.len(), false);
        self.edited_bodies[index as usize] = false;
        handle
    }

    /// Removes a rigid body and any joints attached to it.
    pub fn remove_body(&mut self, handle: BodyHandle) -> bool {
        let idx = handle.index();
        if idx >= self.bodies.len() {
            return false;
        }
        let matches = self.bodies[idx]
            .as_ref()
            .is_some_and(|b| b.handle == handle);
        if !matches {
            return false;
        }
        self.wake_neighbours(handle);
        if let Some(body) = self.bodies[idx].take() {
            if let Some(proxy) = body.bvh_proxy {
                self.bvh.remove(proxy);
            }
        }
        self.body_generations[idx] = self.body_generations[idx].wrapping_add(1).max(1);
        self.free_body_slots.push(handle.index);

        // Reclaim attached joints as well: leaving broken slots alive leaks storage
        // in long-running scenes which repeatedly spawn and remove constrained bodies.
        for (index, slot) in self.joints.iter_mut().enumerate() {
            if slot
                .as_ref()
                .is_some_and(|j| j.body_a == handle || j.body_b == handle)
            {
                *slot = None;
                self.joint_generations[index] =
                    self.joint_generations[index].wrapping_add(1).max(1);
                self.free_joint_slots.push(index as u32);
            }
        }
        true
    }

    #[inline]
    pub fn body(&self, handle: BodyHandle) -> Option<&RigidBody> {
        self.bodies
            .get(handle.index())?
            .as_ref()
            .filter(|b| b.handle == handle)
    }

    #[inline]
    pub fn body_mut(&mut self, handle: BodyHandle) -> Option<&mut RigidBody> {
        let dynamic = self.body(handle)?.is_dynamic();
        self.edited_bodies[handle.index()] = true;
        if !dynamic {
            self.wake_neighbours(handle);
        }
        let body = self.body_mut_untracked(handle)?;
        if body.is_dynamic() {
            body.wake_up();
        }
        Some(body)
    }

    /// Snapshot restoration restores sleep state explicitly and must not wake
    /// earlier bodies again while applying later inspector summaries.
    pub(crate) fn body_mut_untracked(&mut self, handle: BodyHandle) -> Option<&mut RigidBody> {
        self.queries_dirty = true;
        self.bodies
            .get_mut(handle.index())?
            .as_mut()
            .filter(|b| b.handle == handle)
    }

    /// Iterates over all live rigid bodies.
    pub fn bodies(&self) -> impl Iterator<Item = &RigidBody> {
        self.bodies.iter().filter_map(|s| s.as_ref())
    }

    /// Mutably iterates over all live rigid bodies.
    pub fn bodies_mut(&mut self) -> impl Iterator<Item = &mut RigidBody> {
        self.queries_dirty = true;
        self.edited_bodies.fill(true);
        for body in self.bodies.iter_mut().flatten().filter(|b| b.is_dynamic()) {
            body.wake_up();
        }
        self.bodies.iter_mut().filter_map(|s| s.as_mut())
    }

    pub fn body_count(&self) -> usize {
        self.bodies.iter().filter(|s| s.is_some()).count()
    }

    /// Adds a mechanical joint and returns its [`JointHandle`].
    pub fn add_joint(&mut self, mut joint: Joint) -> JointHandle {
        let (index, generation) = if let Some(idx) = self.free_joint_slots.pop() {
            let gen = self.joint_generations[idx as usize];
            (idx, gen)
        } else {
            let idx = self.joints.len() as u32;
            self.joints.push(None);
            self.joint_generations.push(1);
            (idx, 1)
        };
        let handle = JointHandle { index, generation };
        joint.handle = handle;
        // Wake connected bodies
        if let Some(a) = self.body_mut(joint.body_a) {
            a.wake_up();
        }
        if let Some(b) = self.body_mut(joint.body_b) {
            b.wake_up();
        }
        self.joints[index as usize] = Some(joint);
        handle
    }

    pub fn remove_joint(&mut self, handle: JointHandle) -> bool {
        let idx = handle.index as usize;
        if idx >= self.joints.len() {
            return false;
        }
        let matches = self.joints[idx]
            .as_ref()
            .is_some_and(|j| j.handle == handle);
        if !matches {
            return false;
        }
        if let Some(joint) = &self.joints[idx] {
            for handle in [joint.body_a, joint.body_b] {
                if let Some(body) = self
                    .bodies
                    .get_mut(handle.index())
                    .and_then(Option::as_mut)
                    .filter(|b| b.handle == handle)
                {
                    body.wake_up();
                }
            }
        }
        self.joints[idx] = None;
        self.joint_generations[idx] = self.joint_generations[idx].wrapping_add(1).max(1);
        self.free_joint_slots.push(handle.index);
        true
    }

    #[inline]
    pub fn joint(&self, handle: JointHandle) -> Option<&Joint> {
        self.joints
            .get(handle.index as usize)?
            .as_ref()
            .filter(|j| j.handle == handle)
    }

    #[inline]
    pub fn joint_mut(&mut self, handle: JointHandle) -> Option<&mut Joint> {
        let joint = self.joint(handle)?;
        for handle in [joint.body_a, joint.body_b] {
            if let Some(body) = self
                .bodies
                .get_mut(handle.index())
                .and_then(Option::as_mut)
                .filter(|b| b.handle == handle)
            {
                body.wake_up();
            }
        }
        if !self.edited_joints.contains(&handle) {
            self.edited_joints.push(handle);
        }
        self.joint_mut_untracked(handle)
    }

    pub(crate) fn joint_mut_untracked(&mut self, handle: JointHandle) -> Option<&mut Joint> {
        self.joints
            .get_mut(handle.index as usize)?
            .as_mut()
            .filter(|j| j.handle == handle)
    }

    pub fn joints(&self) -> impl Iterator<Item = &Joint> {
        self.joints
            .iter()
            .filter_map(|j| j.as_ref())
            .filter(|j| !j.broken)
    }

    /// Iterates over all live joints including broken ones (used for snapshot/rollback).
    pub fn all_joints(&self) -> impl Iterator<Item = &Joint> {
        self.joints.iter().filter_map(|j| j.as_ref())
    }

    /// Updates the world target of a [`JointKind::Target`] (e.g., mouse/touch dragging).
    pub fn set_target_joint_position(&mut self, handle: JointHandle, target: Vec2) {
        if let Some(j) = self.joint_mut(handle) {
            let body_a = j.body_a;
            if let JointKind::Target {
                target: ref mut t, ..
            } = j.kind
            {
                *t = target;
            }
            if let Some(b) = self.body_mut(body_a) {
                b.wake_up();
            }
        }
    }

    pub fn add_force_field(&mut self, field: ForceField) -> usize {
        let id = self.force_fields.len();
        self.force_fields.push(field);
        self.wake_all();
        id
    }

    pub fn clear_force_fields(&mut self) {
        self.force_fields.clear();
        self.wake_all();
    }

    pub fn force_fields(&self) -> &[ForceField] {
        &self.force_fields
    }

    /// Applies an instantaneous radial explosion blast impulse to all dynamic bodies within `radius`.
    pub fn apply_explosion(&mut self, center: Vec2, radius: f32, strength: f32) {
        let r2 = radius * radius;
        for body in self.bodies.iter_mut().filter_map(|s| s.as_mut()) {
            if !body.is_dynamic() {
                continue;
            }
            let delta = body.world_center_of_mass() - center;
            let d2 = delta.length_squared();
            if d2 < r2 {
                let dist = d2.sqrt();
                let dir = if dist > 1e-4 {
                    delta * (1.0 / dist)
                } else {
                    Vec2::new(0.0, -1.0)
                };
                let falloff = (1.0 - dist / radius).clamp(0.0, 1.0);
                let impulse = dir * (strength * falloff * body.mass);
                body.apply_impulse(impulse);
            }
        }
    }

    /// Wakes every dynamic body in the world (useful when changing gravity).
    pub fn wake_all(&mut self) {
        for body in self.bodies.iter_mut().filter_map(|s| s.as_mut()) {
            body.wake_up();
        }
    }

    /// Returns the contact manifolds generated in the most recent substep (for debug rendering & queries).
    pub fn contacts(&self) -> &[ContactManifold] {
        &self.manifolds
    }

    /// Returns collision lifecycle events from the most recent [`Self::step`] call.
    pub fn collision_events(&self) -> &[CollisionEvent] {
        &self.collision_events
    }

    /// Returns sensor trigger events from the most recent [`Self::step`] call.
    pub fn trigger_events(&self) -> &[TriggerEvent] {
        &self.trigger_events
    }

    /// Returns performance and diagnostic telemetry from the most recent [`Self::step`] call.
    pub fn last_stats(&self) -> StepStats {
        self.last_stats
    }

    /// Advances the entire physics simulation by `dt` seconds using substepped TGS/Sequential Impulse.
    pub fn step(&mut self, dt: f32) -> StepStats {
        let total_start = Instant::now();
        if dt <= 0.0 || !dt.is_finite() {
            return self.last_stats;
        }
        let substeps = self.config.substeps.max(1);
        let sub_dt = dt / substeps as f32;
        if sub_dt <= 0.0 {
            return self.last_stats;
        }

        // Mutable joint access may replace either endpoint. Wake the resulting
        // endpoints as well as the old ones before building the island graph.
        for handle in &self.edited_joints {
            if let Some(joint) = self
                .joints
                .get(handle.index as usize)
                .and_then(Option::as_ref)
                .filter(|j| j.handle == *handle)
            {
                for handle in [joint.body_a, joint.body_b] {
                    if let Some(body) = self
                        .bodies
                        .get_mut(handle.index())
                        .and_then(Option::as_mut)
                        .filter(|b| b.handle == handle && b.is_dynamic())
                    {
                        body.wake_up();
                    }
                }
            }
        }

        let sleep_enabled = self
            .bodies
            .iter()
            .flatten()
            .any(|body| body.is_dynamic() && body.can_sleep);
        if sleep_enabled {
            self.islands.rebuild(
                &self.bodies,
                &self.manifolds,
                &self.joints,
                &self.edited_bodies,
            );
            self.islands.wake(&mut self.bodies);
        }

        // Snapshot previous transforms for smooth render interpolation
        for body in self.bodies.iter_mut().filter_map(|s| s.as_mut()) {
            body.prev_position = body.position;
            body.prev_rotation = body.rotation;
            if body.fixed_rotation {
                body.angular_velocity = 0.0;
            }
        }

        let mut broadphase_us = 0u64;
        let mut narrowphase_us = 0u64;
        let mut solver_us = 0u64;
        let mut integrate_us = 0u64;
        let mut ccd_events = 0usize;
        let mut ccd_clamped_substeps = 0usize;
        let mut ccd_unadvanced_seconds = 0.0;
        self.collision_events.clear();
        self.trigger_events.clear();

        for substep in 0..substeps {
            // 1. Force fields & SIMD velocity integration
            let t_int = Instant::now();
            self.integrate_velocities_simd(sub_dt);
            integrate_us += t_int.elapsed().as_micros() as u64;

            // 2. Broadphase (BVH update + pair collection)
            let t_bp = Instant::now();
            self.update_broadphase(sub_dt);
            broadphase_us += t_bp.elapsed().as_micros() as u64;

            // 3. Narrowphase (exact manifolds + warm-start lookup)
            let t_np = Instant::now();
            self.run_narrowphase(sub_dt);
            if sleep_enabled {
                self.islands.rebuild(
                    &self.bodies,
                    &self.manifolds,
                    &self.joints,
                    &self.edited_bodies,
                );
                self.islands.wake(&mut self.bodies);
            }
            // Observe before impulses change closing velocity, and at every
            // substep so brief impacts/trigger crossings are not lost.
            self.emit_events(substep + 1 == substeps);
            narrowphase_us += t_np.elapsed().as_micros() as u64;

            // 4. Constraint solver (warm-start, iterative velocity, positional stabilization)
            let t_sol = Instant::now();
            solve_constraints(
                &mut self.bodies,
                &mut self.manifolds,
                &mut self.joints,
                &self.config,
                sub_dt,
                &mut self.solver_scratch,
            );
            self.warm_start.store_from(&self.manifolds);
            self.previous_sub_dt = sub_dt;
            solver_us += t_sol.elapsed().as_micros() as u64;

            // 5. Integrate positions + optional CCD anti-tunneling
            let t_pos = Instant::now();
            let (events, unadvanced) = self.integrate_positions_and_ccd(sub_dt, sleep_enabled);
            ccd_events += events;
            ccd_clamped_substeps += usize::from(unadvanced > 0.0);
            ccd_unadvanced_seconds += unadvanced;
            integrate_us += t_pos.elapsed().as_micros() as u64;
        }

        // Clear accumulated per-step user forces & torques
        for body in self.bodies.iter_mut().filter_map(|s| s.as_mut()) {
            body.force = Vec2::ZERO;
            body.torque = 0.0;
        }

        // Update sleeping state
        if sleep_enabled {
            self.update_sleeping(dt);
        }
        self.edited_bodies.fill(false);
        self.edited_joints.clear();

        // Queries run between frames must see the final integrated positions, not
        // the broadphase from the beginning of the final substep.
        for body in self
            .bodies
            .iter_mut()
            .flatten()
            .filter(|body| !body.is_static())
        {
            body.aabb = body.shape.compute_aabb(body.transform());
            if let Some(proxy) = body.bvh_proxy {
                self.bvh.update(proxy, body.aabb, Vec2::ZERO);
            }
        }
        self.queries_dirty = false;

        // Collect telemetry
        let mut total_bodies = 0;
        let mut active_bodies = 0;
        let mut sleeping_bodies = 0;
        for body in self.bodies.iter().filter_map(|s| s.as_ref()) {
            total_bodies += 1;
            if body.is_dynamic() {
                if body.is_sleeping {
                    sleeping_bodies += 1;
                } else {
                    active_bodies += 1;
                }
            }
        }
        let contact_points: usize = self.manifolds.iter().map(|m| m.points.len()).sum();
        let active_joints = self
            .joints
            .iter()
            .filter(|j| j.as_ref().is_some_and(|x| !x.broken))
            .count();

        self.last_stats = StepStats {
            total_us: total_start.elapsed().as_micros() as u64,
            broadphase_us,
            narrowphase_us,
            solver_us,
            integrate_us,
            total_bodies,
            active_bodies,
            sleeping_bodies,
            contact_manifolds: self.manifolds.len(),
            contact_points,
            active_joints,
            broadphase_pairs: self.broadphase_pairs.len(),
            ccd_events,
            ccd_clamped_substeps,
            ccd_unadvanced_seconds,
            simd_backend: Some(SimdBackend::active()),
        };
        self.last_stats
    }

    fn integrate_velocities_simd(&mut self, dt: f32) {
        self.soa_indices.clear();
        self.soa_vx.clear();
        self.soa_vy.clear();
        self.soa_fx.clear();
        self.soa_fy.clear();
        self.soa_inv_mass.clear();
        self.soa_gravity_scale.clear();
        self.soa_damping.clear();

        let gravity = self.gravity;
        for (idx, slot) in self.bodies.iter_mut().enumerate() {
            let Some(body) = slot.as_mut() else { continue };
            if !body.is_dynamic() || body.is_sleeping {
                continue;
            }
            // Apply spatial force fields for THIS substep only (do not accumulate across substeps!)
            let user_force = body.force;
            let user_torque = body.torque;
            for field in &self.force_fields {
                field.apply_to_body(body, gravity);
            }
            let total_force = body.force;
            let total_torque = body.torque;
            body.force = user_force;
            body.torque = user_torque;

            // Angular velocity update
            if !body.fixed_rotation {
                let ang_damp = 1.0 / (1.0 + body.angular_damping * dt);
                body.angular_velocity =
                    (body.angular_velocity + total_torque * body.inv_inertia * dt) * ang_damp;
            }
            self.soa_indices.push(idx);
            self.soa_vx.push(body.linear_velocity.x);
            self.soa_vy.push(body.linear_velocity.y);
            self.soa_fx.push(total_force.x);
            self.soa_fy.push(total_force.y);
            self.soa_inv_mass.push(body.inv_mass);
            self.soa_gravity_scale.push(body.gravity_scale);
            self.soa_damping.push(body.linear_damping);
        }

        // Batch SIMD kernel (NEON / AVX2 / SSE2 / Scalar)
        integrate_rigid_velocities_soa(
            &mut self.soa_vx,
            &mut self.soa_vy,
            &self.soa_fx,
            &self.soa_fy,
            &self.soa_inv_mass,
            &self.soa_gravity_scale,
            &self.soa_damping,
            gravity.x,
            gravity.y,
            dt,
        );

        for (k, &idx) in self.soa_indices.iter().enumerate() {
            if let Some(body) = self.bodies[idx].as_mut() {
                body.linear_velocity = Vec2::new(self.soa_vx[k], self.soa_vy[k]);
            }
        }
    }

    fn update_broadphase(&mut self, dt: f32) {
        self.active_proxies.clear();
        let refresh_static = self.queries_dirty;
        for body in self.bodies.iter_mut().filter_map(|s| s.as_mut()) {
            if let Some(proxy) = body.bvh_proxy {
                if refresh_static || !body.is_static() {
                    let tight = body.shape.compute_aabb(body.transform());
                    body.aabb = tight;
                    self.bvh.update(proxy, tight, body.linear_velocity * dt);
                }
                // A static/kinematic solid only needs to be visited by a
                // dynamic body. Sensors still query static/kinematic geometry.
                if body.is_dynamic() || body.is_sensor {
                    self.active_proxies.push(proxy);
                }
            }
        }
        let bodies = &self.bodies;
        self.bvh.collect_pairs_filtered(
            &self.active_proxies,
            &mut self.broadphase_pairs,
            |a, b| {
                let (Some(a), Some(b)) = (&bodies[a], &bodies[b]) else {
                    return false;
                };
                // Two querying proxies encounter each other in both directions.
                // Emit only their ordered visit; an inactive lower-index solid
                // still needs the visit initiated by its dynamic/sensor neighbor.
                if a.handle.index() > b.handle.index() && (b.is_dynamic() || b.is_sensor) {
                    return false;
                }
                (a.is_dynamic() || b.is_dynamic() || a.is_sensor || b.is_sensor)
                    && a.filter.should_collide(b.filter)
                    && a.aabb.intersects(b.aabb)
            },
        );
        self.queries_dirty = false;
    }

    fn refresh_ignored_pairs(&mut self) {
        // Build non-colliding joint pair exclusion set using reusable scratch hashset
        self.ignored_pairs.clear();
        for joint in self.joints.iter().filter_map(|j| j.as_ref()) {
            if !joint.broken && !joint.collide_connected && joint.body_b != BodyHandle::INVALID {
                let pair = ordered_pair(joint.body_a, joint.body_b);
                self.ignored_pairs.insert(pair);
            }
        }
    }

    fn run_narrowphase(&mut self, dt: f32) {
        self.manifolds.clear();

        self.refresh_ignored_pairs();
        let has_ignored = !self.ignored_pairs.is_empty();

        for &(idx_a, idx_b) in &self.broadphase_pairs {
            let (Some(a), Some(b)) = (self.bodies[idx_a].as_ref(), self.bodies[idx_b].as_ref())
            else {
                continue;
            };
            if !a.is_dynamic() && !b.is_dynamic() && !a.is_sensor && !b.is_sensor {
                continue;
            }
            if !a.filter.should_collide(b.filter) {
                continue;
            }
            if !a.aabb.intersects(b.aabb) {
                continue;
            }
            if has_ignored
                && self
                    .ignored_pairs
                    .contains(&ordered_pair(a.handle, b.handle))
            {
                continue;
            }

            if let Some(mut manifold) = collide_shapes(
                a.handle,
                &a.shape,
                a.transform(),
                b.handle,
                &b.shape,
                b.transform(),
            ) {
                manifold.friction = PhysicsMaterial::combine_friction(a.material, b.material);
                manifold.restitution = PhysicsMaterial::combine_restitution(a.material, b.material);
                manifold.is_sensor = a.is_sensor || b.is_sensor;
                self.manifolds.push(manifold);
            }
        }

        self.warm_start.apply_to(
            &mut self.manifolds,
            self.config.warm_start_factor
                * if self.previous_sub_dt > 0.0 {
                    dt / self.previous_sub_dt
                } else {
                    1.0
                },
        );
    }

    fn integrate_positions_and_ccd(&mut self, dt: f32, sleep_enabled: bool) -> (usize, f32) {
        self.ccd_bullets.clear();
        if self.config.enable_ccd {
            self.ccd_bullets
                .extend(self.bodies.iter().enumerate().filter_map(|(i, body)| {
                    body.as_ref()
                        .filter(|b| b.is_dynamic() && b.is_bullet && !b.is_sensor)
                        .map(|_| i)
                }));
        }
        if self.ccd_bullets.is_empty() {
            for body in self.bodies.iter_mut().flatten() {
                advance_body(body, dt);
            }
            return (0, 0.0);
        }

        // A joint may have broken during velocity solving after narrowphase.
        // Its endpoints must participate in this substep's CCD immediately.
        self.refresh_ignored_pairs();

        // Advance the world to successive, globally earliest impact times. Both
        // participants keep their actual motion; a moving obstacle is never
        // frozen at a different body's end-of-step pose. A finite budget leaves
        // the world at the last safe time rather than integrating unchecked.
        let mut remaining = dt;
        let mut events = 0;
        self.ccd_sweeps.resize(self.bodies.len(), None);
        for _ in 0..128 {
            for (index, slot) in self.bodies.iter().enumerate() {
                self.ccd_sweeps[index] = slot.as_ref().map(|body| body_sweep(body, remaining));
            }
            for body in self.bodies.iter().flatten() {
                let motion = self.ccd_sweeps[body.handle.index()].unwrap();
                if let Some(proxy) = body.bvh_proxy {
                    self.bvh
                        .update(proxy, swept_bounds(&body.shape, motion), Vec2::ZERO);
                }
            }
            let mut best: Option<(usize, usize, crate::narrowphase::SweepHit)> = None;
            for &index in &self.ccd_bullets {
                let Some(a) = self.bodies[index].as_ref() else {
                    continue;
                };
                let motion_a = self.ccd_sweeps[index].unwrap();
                let bounds = swept_bounds(&a.shape, motion_a);
                let bodies = &self.bodies;
                let sweeps = &self.ccd_sweeps;
                let ignored = &self.ignored_pairs;
                self.bvh.query_aabb(bounds, |other| {
                    if other == index {
                        return;
                    }
                    let Some(b) = bodies[other].as_ref() else {
                        return;
                    };
                    if b.is_sensor
                        || !a.filter.should_collide(b.filter)
                        || ignored.contains(&ordered_pair(a.handle, b.handle))
                    {
                        return;
                    }
                    // Two bullets only need one ordered sweep.
                    if b.is_dynamic() && b.is_bullet && other < index {
                        return;
                    }
                    let motion_b = sweeps[other].unwrap();
                    let Some(hit) = swept_contact_motion(&a.shape, motion_a, &b.shape, motion_b)
                    else {
                        return;
                    };
                    if best.as_ref().is_none_or(|&(old_a, old_b, old)| {
                        hit.fraction < old.fraction
                            || hit.fraction == old.fraction
                                && (index.min(other), index.max(other))
                                    < (old_a.min(old_b), old_a.max(old_b))
                    }) {
                        best = Some((index, other, hit));
                    }
                });
            }
            let Some((index_a, index_b, hit)) = best else {
                for body in self.bodies.iter_mut().flatten() {
                    advance_body(body, remaining);
                }
                return (events, 0.0);
            };
            let elapsed = remaining * hit.fraction;
            for body in self.bodies.iter_mut().flatten() {
                advance_body(body, elapsed);
            }
            remaining -= elapsed;
            if hit.status == SweepStatus::ConservativeLimit {
                return (events, remaining);
            }
            let (Some(a), Some(b)) =
                crate::solver::get_pair_mut(&mut self.bodies, index_a, index_b)
            else {
                break;
            };
            let ra = hit.point - a.world_center_of_mass();
            let rb = hit.point - b.world_center_of_mass();
            let relative =
                b.velocity_at_world_point(hit.point) - a.velocity_at_world_point(hit.point);
            let vn = relative.dot(hit.normal);
            let normal_mass = a.inv_mass
                + b.inv_mass
                + a.inv_inertia * ra.cross(hit.normal).powi(2)
                + b.inv_inertia * rb.cross(hit.normal).powi(2);
            if normal_mass > 1e-8 && vn < 0.0 {
                let restitution = if -vn >= self.config.restitution_threshold {
                    PhysicsMaterial::combine_restitution(a.material, b.material)
                } else {
                    0.0
                };
                let normal_impulse = -(1.0 + restitution) * vn / normal_mass;
                let impulse = hit.normal * normal_impulse;
                a.apply_impulse_at_point(-impulse, hit.point);
                b.apply_impulse_at_point(impulse, hit.point);
                let tangent = hit.normal.perp();
                let tangent_mass = a.inv_mass
                    + b.inv_mass
                    + a.inv_inertia * ra.cross(tangent).powi(2)
                    + b.inv_inertia * rb.cross(tangent).powi(2);
                if tangent_mass > 1e-8 {
                    let vt = (b.velocity_at_world_point(hit.point)
                        - a.velocity_at_world_point(hit.point))
                    .dot(tangent);
                    let friction_limit = PhysicsMaterial::combine_friction(a.material, b.material)
                        .max(0.0)
                        * normal_impulse;
                    let tangent_impulse =
                        tangent * (-vt / tangent_mass).clamp(-friction_limit, friction_limit);
                    a.apply_impulse_at_point(-tangent_impulse, hit.point);
                    b.apply_impulse_at_point(tangent_impulse, hit.point);
                }
                let pair = ordered_pair(a.handle, b.handle);
                if self.prev_contact_pairs.insert(pair) {
                    self.collision_events.push(CollisionEvent::Started {
                        body_a: a.handle,
                        body_b: b.handle,
                        normal: hit.normal,
                        point: hit.point,
                        impact_speed: -vn,
                    });
                }
            }
            events += 1;
            // An impact can wake an entire constrained assembly during the
            // remaining CCD interval, including joints to a sleeping body.
            if sleep_enabled {
                self.islands.rebuild(
                    &self.bodies,
                    &self.manifolds,
                    &self.joints,
                    &self.edited_bodies,
                );
                self.islands.wake(&mut self.bodies);
            }
            if remaining <= 0.0 {
                return (events, 0.0);
            }
        }
        (events, remaining)
    }

    fn update_sleeping(&mut self, dt: f32) {
        self.islands.sleep(
            &mut self.bodies,
            dt,
            self.config.sleep_linear_threshold,
            self.config.sleep_angular_threshold,
            self.config.sleep_time_threshold,
        );
    }

    fn wake_neighbours(&mut self, handle: BodyHandle) {
        let contacts = self
            .manifolds
            .iter()
            .filter(|m| !m.is_sensor)
            .map(|m| (m.body_a, m.body_b));
        let joints = self
            .joints
            .iter()
            .flatten()
            .filter(|j| !j.broken)
            .map(|j| (j.body_a, j.body_b));
        for (a, b) in contacts.chain(joints) {
            let other = if a == handle {
                b
            } else if b == handle {
                a
            } else {
                continue;
            };
            if let Some(body) = self
                .bodies
                .get_mut(other.index())
                .and_then(Option::as_mut)
                .filter(|b| b.handle == other && b.is_dynamic())
            {
                body.wake_up();
            }
        }
    }

    fn emit_events(&mut self, include_persisted: bool) {
        self.curr_contact_pairs.clear();
        self.curr_sensor_pairs.clear();

        let bodies = &self.bodies;
        let lookup_body = |handle: BodyHandle| -> Option<&RigidBody> {
            bodies
                .get(handle.index())?
                .as_ref()
                .filter(|b| b.handle == handle)
        };

        for m in &self.manifolds {
            let pair = ordered_pair(m.body_a, m.body_b);
            if m.is_sensor {
                for (sensor, other) in [(m.body_a, m.body_b), (m.body_b, m.body_a)] {
                    if lookup_body(sensor).is_some_and(|body| body.is_sensor) {
                        // Keep orientation, so removing the sensor does not swap
                        // sensor/other in the subsequent Exited event.
                        self.curr_sensor_pairs.insert((sensor, other));
                        if !self.prev_sensor_pairs.contains(&(sensor, other)) {
                            self.trigger_events
                                .push(TriggerEvent::Entered { sensor, other });
                        }
                    }
                }
            } else {
                self.curr_contact_pairs.insert(pair);
                let pt = m.points.first().map_or(Vec2::ZERO, |p| p.position);
                if !self.prev_contact_pairs.contains(&pair) {
                    let va =
                        lookup_body(m.body_a).map_or(Vec2::ZERO, |b| b.velocity_at_world_point(pt));
                    let vb =
                        lookup_body(m.body_b).map_or(Vec2::ZERO, |b| b.velocity_at_world_point(pt));
                    let impact_speed = (va - vb).dot(m.normal).max(0.0);
                    self.collision_events.push(CollisionEvent::Started {
                        body_a: m.body_a,
                        body_b: m.body_b,
                        normal: m.normal,
                        point: pt,
                        impact_speed,
                    });
                } else if include_persisted {
                    self.collision_events.push(CollisionEvent::Persisted {
                        body_a: m.body_a,
                        body_b: m.body_b,
                        normal: m.normal,
                        point: pt,
                    });
                }
            }
        }

        for &pair in &self.prev_contact_pairs {
            if !self.curr_contact_pairs.contains(&pair) {
                self.collision_events.push(CollisionEvent::Ended {
                    body_a: pair.0,
                    body_b: pair.1,
                });
            }
        }
        for &pair in &self.prev_sensor_pairs {
            if !self.curr_sensor_pairs.contains(&pair) {
                self.trigger_events.push(TriggerEvent::Exited {
                    sensor: pair.0,
                    other: pair.1,
                });
            }
        }

        std::mem::swap(&mut self.prev_contact_pairs, &mut self.curr_contact_pairs);
        std::mem::swap(&mut self.prev_sensor_pairs, &mut self.curr_sensor_pairs);
    }

    // -------------------------------------------------------------------------
    // Spatial Queries
    // -------------------------------------------------------------------------

    /// Synchronizes the acceleration structure after direct body edits or teleports.
    /// Mutable queries call this automatically; call once after a batch of edits to
    /// retain BVH acceleration for subsequent immutable [`Self::raycast`] calls.
    pub fn synchronize_queries(&mut self) {
        if !self.queries_dirty {
            return;
        }
        for body in self.bodies.iter_mut().filter_map(Option::as_mut) {
            body.aabb = body.shape.compute_aabb(body.transform());
            if let Some(proxy) = body.bvh_proxy {
                self.bvh.update(proxy, body.aabb, Vec2::ZERO);
            }
        }
        self.queries_dirty = false;
    }

    pub(crate) fn capture_snapshot_state(&self) -> WorldSnapshotState {
        WorldSnapshotState {
            gravity: self.gravity,
            config: self.config,
            bodies: self.bodies.clone(),
            body_generations: self.body_generations.clone(),
            free_body_slots: self.free_body_slots.clone(),
            joints: self.joints.clone(),
            joint_generations: self.joint_generations.clone(),
            free_joint_slots: self.free_joint_slots.clone(),
            force_fields: self.force_fields.clone(),
            manifolds: self.manifolds.clone(),
            warm_start: self.warm_start.clone(),
            contact_pairs: self.prev_contact_pairs.clone(),
            sensor_pairs: self.prev_sensor_pairs.clone(),
            edited_bodies: self.edited_bodies.clone(),
            edited_joints: self.edited_joints.clone(),
            previous_sub_dt: self.previous_sub_dt,
        }
    }

    pub(crate) fn restore_snapshot_state(&mut self, state: &WorldSnapshotState) {
        self.gravity = state.gravity;
        self.config = state.config;
        self.bodies.clone_from(&state.bodies);
        self.body_generations.clone_from(&state.body_generations);
        self.free_body_slots.clone_from(&state.free_body_slots);
        self.joints.clone_from(&state.joints);
        self.joint_generations.clone_from(&state.joint_generations);
        self.free_joint_slots.clone_from(&state.free_joint_slots);
        self.force_fields.clone_from(&state.force_fields);
        self.manifolds.clone_from(&state.manifolds);
        self.warm_start.clone_from(&state.warm_start);
        self.prev_contact_pairs.clone_from(&state.contact_pairs);
        self.prev_sensor_pairs.clone_from(&state.sensor_pairs);
        self.edited_bodies.clone_from(&state.edited_bodies);
        self.edited_joints.clone_from(&state.edited_joints);
        self.previous_sub_dt = state.previous_sub_dt;
        self.curr_contact_pairs.clear();
        self.curr_sensor_pairs.clear();
        self.active_proxies.clear();
        self.broadphase_pairs.clear();
        self.ignored_pairs.clear();
        self.ccd_bullets.clear();
        self.collision_events.clear();
        self.trigger_events.clear();
        self.bvh.clear();
        for (index, slot) in self.bodies.iter_mut().enumerate() {
            if let Some(body) = slot {
                body.aabb = body.shape.compute_aabb(body.transform());
                body.bvh_proxy = Some(self.bvh.insert(index, body.aabb));
            }
        }
        self.queries_dirty = false;
        self.last_stats = StepStats::default();
    }

    /// Casts a ray through the BVH and returns the closest hit within `max_toi`.
    pub fn raycast(&self, ray: Ray2, max_toi: f32, filter: CollisionFilter) -> Option<RayHit> {
        if max_toi.is_nan() || max_toi < 0.0 || ray.direction.length_squared() < 1e-12 {
            return None;
        }
        let mut best: Option<RayHit> = None;
        let mut visit = |idx: usize, curr_max: f32| {
            let Some(body) = self.bodies.get(idx).and_then(|s| s.as_ref()) else {
                return curr_max;
            };
            if !filter.should_collide(body.filter) {
                return curr_max;
            }
            if let Some((toi, normal)) = raycast_shape(&body.shape, body.transform(), ray, curr_max)
            {
                if toi <= curr_max {
                    best = Some(RayHit {
                        body: body.handle,
                        toi,
                        point: ray.point_at(toi),
                        normal,
                    });
                    return toi;
                }
            }
            curr_max
        };
        if self.queries_dirty {
            // Immutable API compatibility: a caller can edit a body and raycast
            // immediately, without a simulation tick. Never use stale BVH bounds.
            let mut limit = max_toi;
            for idx in 0..self.bodies.len() {
                limit = visit(idx, limit);
            }
        } else {
            self.bvh.query_ray(ray, max_toi, visit);
        }
        best
    }

    /// Returns all bodies containing `world_point` matching `filter`.
    pub fn point_query(&mut self, world_point: Vec2, filter: CollisionFilter) -> Vec<BodyHandle> {
        let mut hits = Vec::new();
        self.point_query_into(world_point, filter, &mut hits);
        hits
    }

    /// Replaces `hits`, retaining its capacity for repeated queries.
    pub fn point_query_into(
        &mut self,
        world_point: Vec2,
        filter: CollisionFilter,
        hits: &mut Vec<BodyHandle>,
    ) {
        hits.clear();
        self.point_query_visit(world_point, filter, |handle| hits.push(handle));
    }

    /// Visits exact point hits without allocating an intermediate result list.
    pub fn point_query_visit(
        &mut self,
        world_point: Vec2,
        filter: CollisionFilter,
        mut visit: impl FnMut(BodyHandle),
    ) {
        if !finite_vec(world_point) {
            return;
        }
        self.synchronize_queries();
        let bodies = &self.bodies;
        let region = Aabb2::from_center_half_extents(world_point, Vec2::splat(1e-3));
        self.bvh.query_aabb(region, |index| {
            let Some(body) = bodies.get(index).and_then(Option::as_ref) else {
                return;
            };
            if filter.should_collide(body.filter)
                && body.shape.contains_point(body.transform(), world_point)
            {
                visit(body.handle);
            }
        });
    }

    /// Picks the first matching body in spatial traversal order.
    pub fn pick_body(&mut self, world_point: Vec2, dynamic_only: bool) -> Option<BodyHandle> {
        if !finite_vec(world_point) {
            return None;
        }
        self.synchronize_queries();
        let bodies = &self.bodies;
        let mut hit = None;
        let region = Aabb2::from_center_half_extents(world_point, Vec2::splat(1e-3));
        self.bvh.query_aabb(region, |index| {
            if hit.is_some() {
                return;
            }
            let Some(body) = bodies.get(index).and_then(Option::as_ref) else {
                return;
            };
            if (!dynamic_only || body.is_dynamic())
                && CollisionFilter::ALL.should_collide(body.filter)
                && body.shape.contains_point(body.transform(), world_point)
            {
                hit = Some(body.handle);
            }
        });
        hit
    }

    /// Queries all bodies whose tight AABB intersects `region`.
    pub fn aabb_query(&mut self, region: Aabb2, filter: CollisionFilter) -> Vec<BodyHandle> {
        let mut hits = Vec::new();
        self.aabb_query_into(region, filter, &mut hits);
        hits
    }

    /// Replaces `hits`, retaining its capacity for repeated queries.
    pub fn aabb_query_into(
        &mut self,
        region: Aabb2,
        filter: CollisionFilter,
        hits: &mut Vec<BodyHandle>,
    ) {
        hits.clear();
        self.aabb_query_visit(region, filter, |handle| hits.push(handle));
    }

    /// Visits tight AABB hits directly. Query callbacks receive stable handles;
    /// collect them when the caller needs to mutate the world afterward.
    pub fn aabb_query_visit(
        &mut self,
        region: Aabb2,
        filter: CollisionFilter,
        mut visit: impl FnMut(BodyHandle),
    ) {
        if !finite_vec(region.min)
            || !finite_vec(region.max)
            || region.min.x > region.max.x
            || region.min.y > region.max.y
        {
            return;
        }
        self.synchronize_queries();
        let bodies = &self.bodies;
        self.bvh.query_aabb(region, |index| {
            let Some(body) = bodies.get(index).and_then(Option::as_ref) else {
                return;
            };
            if filter.should_collide(body.filter) && body.aabb.intersects(region) {
                visit(body.handle);
            }
        });
    }

    /// Sweeps `shape` along `direction` up to `max_distance` and returns the
    /// nearest safe stopping point, including an impact exactly at the endpoint.
    /// Inspect the returned status for a contact versus a conservative numeric limit.
    /// Initial overlaps block only motion into the obstacle. Equal-distance
    /// hits use handle order, independent of BVH rotations.
    pub fn shape_cast(
        &mut self,
        shape: &Shape2D,
        start_tf: Transform2D,
        direction: Vec2,
        max_distance: f32,
        filter: CollisionFilter,
        ignore_body: Option<BodyHandle>,
    ) -> Option<ShapeCastHit> {
        if !max_distance.is_finite()
            || max_distance <= 0.0
            || !finite_vec(direction)
            || !finite_vec(start_tf.position)
        {
            return None;
        }
        let dir = direction.normalize_or_zero();
        if dir.length_squared() < 0.5 {
            return None;
        }
        let end_tf = Transform2D {
            position: start_tf.position + dir * max_distance,
            rotation: start_tf.rotation,
        };
        if !finite_vec(end_tf.position) {
            return None;
        }
        self.synchronize_queries();
        let bounds = shape.compute_aabb(start_tf).expanded(1e-4);
        let bodies = &self.bodies;
        let mut best: Option<ShapeCastHit> = None;
        self.bvh
            .query_swept_aabb(bounds, dir, max_distance, |index, limit| {
                let Some(body) = bodies.get(index).and_then(Option::as_ref) else {
                    return limit;
                };
                if body.is_sensor
                    || Some(body.handle) == ignore_body
                    || !filter.should_collide(body.filter)
                {
                    return limit;
                }
                if let Some(contact) = collide_shapes(
                    BodyHandle::INVALID,
                    shape,
                    start_tf,
                    body.handle,
                    &body.shape,
                    body.transform(),
                ) {
                    if contact.normal.dot(dir) > 1e-6
                        && best.is_none_or(|old| old.toi > 0.0 || body.handle < old.body)
                    {
                        best = Some(ShapeCastHit {
                            body: body.handle,
                            toi: 0.0,
                            point: contact
                                .points
                                .first()
                                .map_or(start_tf.position, |p| p.position),
                            normal: -contact.normal,
                            status: SweepStatus::Impact,
                        });
                    }
                    return best.map_or(limit, |hit| hit.toi);
                }
                let end = Transform2D {
                    position: start_tf.position + dir * limit,
                    rotation: start_tf.rotation,
                };
                let Some(hit) = swept_contact_relative(
                    shape,
                    start_tf,
                    end,
                    &body.shape,
                    body.transform(),
                    body.transform(),
                ) else {
                    return limit;
                };
                if hit.fraction == 0.0 && hit.normal.dot(dir) <= 1e-6 {
                    return limit;
                }
                let distance = hit.fraction * limit;
                if best.is_none_or(|old| {
                    distance < old.toi || distance == old.toi && body.handle < old.body
                }) {
                    best = Some(ShapeCastHit {
                        body: body.handle,
                        toi: distance,
                        point: hit.point,
                        normal: -hit.normal,
                        status: hit.status,
                    });
                }
                best.map_or(limit, |hit| hit.toi)
            });
        best
    }

    /// Projects `query_point` onto the nearest solid shape within `max_radius`.
    /// A point inside a solid projects to itself at distance zero. The search
    /// radius is inclusive; equal-distance hits use stable handle order.
    pub fn closest_point(
        &mut self,
        query_point: Vec2,
        max_radius: f32,
        filter: CollisionFilter,
    ) -> Option<ClosestPointHit> {
        if !max_radius.is_finite() || max_radius < 0.0 || !finite_vec(query_point) {
            return None;
        }
        self.synchronize_queries();
        let region = Aabb2::from_center_half_extents(query_point, Vec2::splat(max_radius));
        let bodies = &self.bodies;
        let mut best: Option<ClosestPointHit> = None;
        let mut best_distance = max_radius;
        self.bvh.query_aabb(region, |index| {
            let Some(body) = bodies.get(index).and_then(Option::as_ref) else {
                return;
            };
            if body.is_sensor || !filter.should_collide(body.filter) {
                return;
            }
            let point = closest_point_on_shape(&body.shape, body.transform(), query_point);
            let delta = point - query_point;
            let distance = delta.x.hypot(delta.y);
            if distance <= best_distance
                && best.is_none_or(|old| distance < old.distance || body.handle < old.body)
            {
                best_distance = distance;
                best = Some(ClosestPointHit {
                    body: body.handle,
                    point,
                    distance,
                });
            }
        });
        best
    }
}

fn closest_point_on_shape(shape: &Shape2D, tf: Transform2D, world_point: Vec2) -> Vec2 {
    let local = tf.inv_transform_point(world_point);
    let local_closest = match shape {
        Shape2D::Circle { radius } => {
            let len = local.length();
            if len > *radius {
                local * (*radius / len)
            } else {
                local
            }
        }
        Shape2D::Box { half_extents } => local.clamp(-*half_extents, *half_extents),
        Shape2D::Capsule {
            half_height,
            radius,
        } => {
            let seg_pt = Vec2::new(0.0, local.y.clamp(-*half_height, *half_height));
            let d = local - seg_pt;
            let len = d.length();
            if len > *radius {
                seg_pt + d * (*radius / len)
            } else {
                local
            }
        }
        Shape2D::Segment { a, b } => closest_point_on_segment(local, *a, *b),
        Shape2D::Polygon(poly) => {
            if shape.contains_point(Transform2D::IDENTITY, local) {
                local
            } else {
                let n = poly.vertices.len();
                let mut best_p = poly.vertices[0];
                let mut best_d2 = f32::INFINITY;
                for i in 0..n {
                    let c = closest_point_on_segment(
                        local,
                        poly.vertices[i],
                        poly.vertices[(i + 1) % n],
                    );
                    let d2 = c.distance_squared(local);
                    if d2 < best_d2 {
                        best_d2 = d2;
                        best_p = c;
                    }
                }
                best_p
            }
        }
    };
    tf.transform_point(local_closest)
}

#[inline]
fn ordered_pair(a: BodyHandle, b: BodyHandle) -> (BodyHandle, BodyHandle) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

#[inline]
fn finite_vec(value: Vec2) -> bool {
    value.x.is_finite() && value.y.is_finite()
}

fn predicted_transform(body: &RigidBody, dt: f32) -> Transform2D {
    if body.is_static() || body.is_sleeping {
        return body.transform();
    }
    let rotation = Rot2::from_radians(body.angle + body.angular_velocity * dt);
    let center = body.world_center_of_mass() + body.linear_velocity * dt;
    Transform2D {
        position: center - rotation.rotate(body.local_center_of_mass),
        rotation,
    }
}

fn advance_body(body: &mut RigidBody, dt: f32) {
    if body.is_static() || body.is_sleeping {
        return;
    }
    let transform = predicted_transform(body, dt);
    body.position = transform.position;
    body.rotation = transform.rotation;
    body.angle += body.angular_velocity * dt;
}

fn body_sweep(body: &RigidBody, dt: f32) -> ShapeSweep {
    let moving = !body.is_static() && !body.is_sleeping;
    ShapeSweep {
        start: body.transform(),
        linear_displacement: if moving {
            body.linear_velocity * dt
        } else {
            Vec2::ZERO
        },
        angular_displacement: if moving {
            body.angular_velocity * dt
        } else {
            0.0
        },
        local_center: body.local_center_of_mass,
    }
}

fn swept_bounds(shape: &Shape2D, motion: ShapeSweep) -> Aabb2 {
    if motion.angular_displacement == 0.0 {
        shape
            .compute_aabb(motion.start)
            .union(shape.compute_aabb(motion.transform_at(1.0)))
    } else {
        let center = motion.start.transform_point(motion.local_center);
        let radius = Vec2::splat(shape.bounding_radius_about(motion.local_center));
        Aabb2::from_center_half_extents(center, radius).union(Aabb2::from_center_half_extents(
            center + motion.linear_displacement,
            radius,
        ))
    }
}
