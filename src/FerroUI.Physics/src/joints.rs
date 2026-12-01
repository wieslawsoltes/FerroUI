//! Constraint & joint suite: Distance/Spring, Revolute (hinge + limits + motor),
//! Prismatic (slider + limits + motor), Weld, Wheel (suspension + drive), Rope, and Mouse/Target drag.

use crate::body::{BodyHandle, RigidBody};
use crate::math::{Mat2, Vec2};
use std::f32::consts::TAU;

/// Type-safe generational handle to a joint in a [`crate::PhysicsWorld`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct JointHandle {
    pub(crate) index: u32,
    pub(crate) generation: u32,
}

impl JointHandle {
    pub const INVALID: Self = Self {
        index: u32::MAX,
        generation: 0,
    };
}

/// Specific mechanical constraint definition.
#[derive(Clone, Debug, PartialEq)]
pub enum JointKind {
    /// Maintains a target distance between two local anchor points, either rigidly or as a damped harmonic spring.
    Distance {
        local_anchor_a: Vec2,
        local_anchor_b: Vec2,
        rest_length: f32,
        /// Spring stiffness frequency in Hz (`0.0` = rigid rod).
        frequency_hz: f32,
        /// Damping ratio (`1.0` = critically damped, `< 1.0` = bouncy).
        damping_ratio: f32,
    },
    /// Pin / hinge joint sharing a common anchor point with optional angular limits and motor.
    Revolute {
        local_anchor_a: Vec2,
        local_anchor_b: Vec2,
        reference_angle: f32,
        enable_limit: bool,
        lower_angle: f32,
        upper_angle: f32,
        enable_motor: bool,
        motor_speed: f32,
        max_motor_torque: f32,
    },
    /// Slider / piston joint constraining motion to a local axis on body A, with limits and linear motor.
    Prismatic {
        local_anchor_a: Vec2,
        local_anchor_b: Vec2,
        local_axis_a: Vec2,
        reference_angle: f32,
        enable_limit: bool,
        lower_translation: f32,
        upper_translation: f32,
        enable_motor: bool,
        motor_speed: f32,
        max_motor_force: f32,
    },
    /// Glues two bodies together rigidly or with compliant bending stiffness.
    Weld {
        local_anchor_a: Vec2,
        local_anchor_b: Vec2,
        reference_angle: f32,
        frequency_hz: f32,
        damping_ratio: f32,
    },
    /// Vehicle wheel suspension spring along `local_axis_a` plus rotational drive motor.
    Wheel {
        local_anchor_a: Vec2,
        local_anchor_b: Vec2,
        local_axis_a: Vec2,
        frequency_hz: f32,
        damping_ratio: f32,
        enable_motor: bool,
        motor_speed: f32,
        max_motor_torque: f32,
    },
    /// Enforces a maximum distance between two local anchors (goes slack when closer).
    Rope {
        local_anchor_a: Vec2,
        local_anchor_b: Vec2,
        max_length: f32,
    },
    /// Pulls a local anchor on `body_a` toward a world-space `target` (interactive mouse/touch drag).
    Target {
        local_anchor_a: Vec2,
        target: Vec2,
        frequency_hz: f32,
        damping_ratio: f32,
        max_force: f32,
    },
}

/// A joint connecting `body_a` and `body_b` (for `Target`, `body_b` is ignored).
#[derive(Clone, Debug)]
pub struct Joint {
    pub handle: JointHandle,
    pub body_a: BodyHandle,
    pub body_b: BodyHandle,
    pub kind: JointKind,
    pub collide_connected: bool,
    /// Optional reaction-force threshold in newtons, evaluated after each substep's velocity solve.
    pub break_force: Option<f32>,
    /// Optional reaction-torque threshold in newton-metres, evaluated after each substep's velocity solve.
    pub break_torque: Option<f32>,
    pub broken: bool,
    // Warm-start / diagnostic accumulated impulses
    pub(crate) impulse_linear: Vec2,
    pub(crate) impulse_angular: f32,
    pub(crate) impulse_motor: f32,
    pub(crate) impulse_limit: f32,
    last_solve_dt: f32,
    warm_state: Option<JointWarmState>,
}

/// Persistent identity of a cached solve, included in world snapshots through Joint.
#[derive(Clone, Debug, PartialEq)]
struct JointWarmState {
    kind: JointKind,
    bodies: [BodyHandle; 2],
    inverse_mass: [f32; 4],
    local_centers: [Vec2; 2],
}

impl Joint {
    /// Actual graph endpoints. Target constraints attach only body A to a world point.
    pub(crate) fn endpoints(&self) -> [BodyHandle; 2] {
        [
            self.body_a,
            if matches!(self.kind, JointKind::Target { .. }) {
                BodyHandle::INVALID
            } else {
                self.body_b
            },
        ]
    }

    pub fn distance(
        body_a: BodyHandle,
        body_b: BodyHandle,
        local_anchor_a: Vec2,
        local_anchor_b: Vec2,
        rest_length: f32,
    ) -> Self {
        Self::new(
            body_a,
            body_b,
            JointKind::Distance {
                local_anchor_a,
                local_anchor_b,
                rest_length: rest_length.max(0.0),
                frequency_hz: 0.0,
                damping_ratio: 0.7,
            },
        )
    }

    pub fn spring(
        body_a: BodyHandle,
        body_b: BodyHandle,
        local_anchor_a: Vec2,
        local_anchor_b: Vec2,
        rest_length: f32,
        frequency_hz: f32,
        damping_ratio: f32,
    ) -> Self {
        Self::new(
            body_a,
            body_b,
            JointKind::Distance {
                local_anchor_a,
                local_anchor_b,
                rest_length: rest_length.max(0.0),
                frequency_hz: frequency_hz.max(0.1),
                damping_ratio: damping_ratio.max(0.0),
            },
        )
    }

    pub fn revolute(
        body_a: BodyHandle,
        body_b: BodyHandle,
        local_anchor_a: Vec2,
        local_anchor_b: Vec2,
    ) -> Self {
        Self::new(
            body_a,
            body_b,
            JointKind::Revolute {
                local_anchor_a,
                local_anchor_b,
                reference_angle: 0.0,
                enable_limit: false,
                lower_angle: -std::f32::consts::PI,
                upper_angle: std::f32::consts::PI,
                enable_motor: false,
                motor_speed: 0.0,
                max_motor_torque: 0.0,
            },
        )
    }

    pub fn prismatic(
        body_a: BodyHandle,
        body_b: BodyHandle,
        local_anchor_a: Vec2,
        local_anchor_b: Vec2,
        local_axis_a: Vec2,
    ) -> Self {
        Self::new(
            body_a,
            body_b,
            JointKind::Prismatic {
                local_anchor_a,
                local_anchor_b,
                local_axis_a: local_axis_a.normalize_or_zero(),
                reference_angle: 0.0,
                enable_limit: false,
                lower_translation: 0.0,
                upper_translation: 0.0,
                enable_motor: false,
                motor_speed: 0.0,
                max_motor_force: 0.0,
            },
        )
    }

    pub fn weld(
        body_a: BodyHandle,
        body_b: BodyHandle,
        local_anchor_a: Vec2,
        local_anchor_b: Vec2,
        reference_angle: f32,
    ) -> Self {
        Self::new(
            body_a,
            body_b,
            JointKind::Weld {
                local_anchor_a,
                local_anchor_b,
                reference_angle,
                frequency_hz: 0.0,
                damping_ratio: 1.0,
            },
        )
    }

    pub fn wheel(
        body_a: BodyHandle,
        body_b: BodyHandle,
        local_anchor_a: Vec2,
        local_anchor_b: Vec2,
        local_axis_a: Vec2,
        frequency_hz: f32,
        damping_ratio: f32,
    ) -> Self {
        Self::new(
            body_a,
            body_b,
            JointKind::Wheel {
                local_anchor_a,
                local_anchor_b,
                local_axis_a: local_axis_a.normalize_or_zero(),
                frequency_hz: frequency_hz.max(0.5),
                damping_ratio: damping_ratio.max(0.05),
                enable_motor: false,
                motor_speed: 0.0,
                max_motor_torque: 0.0,
            },
        )
    }

    pub fn rope(
        body_a: BodyHandle,
        body_b: BodyHandle,
        local_anchor_a: Vec2,
        local_anchor_b: Vec2,
        max_length: f32,
    ) -> Self {
        Self::new(
            body_a,
            body_b,
            JointKind::Rope {
                local_anchor_a,
                local_anchor_b,
                max_length: max_length.max(0.0),
            },
        )
    }

    pub fn target(body_a: BodyHandle, local_anchor_a: Vec2, target: Vec2, max_force: f32) -> Self {
        Self::new(
            body_a,
            BodyHandle::INVALID,
            JointKind::Target {
                local_anchor_a,
                target,
                frequency_hz: 6.0,
                damping_ratio: 0.85,
                max_force: max_force.max(0.0),
            },
        )
    }

    pub fn new(body_a: BodyHandle, body_b: BodyHandle, kind: JointKind) -> Self {
        Self {
            handle: JointHandle::INVALID,
            body_a,
            body_b,
            kind,
            collide_connected: false,
            break_force: None,
            break_torque: None,
            broken: false,
            impulse_linear: Vec2::ZERO,
            impulse_angular: 0.0,
            impulse_motor: 0.0,
            impulse_limit: 0.0,
            last_solve_dt: 0.0,
            warm_state: None,
        }
    }

    pub fn with_collide_connected(mut self, collide: bool) -> Self {
        self.collide_connected = collide;
        self
    }

    pub fn with_break_force(mut self, max_force: f32) -> Self {
        self.break_force = Some(max_force.max(0.0));
        self
    }

    pub fn with_break_torque(mut self, max_torque: f32) -> Self {
        self.break_torque = Some(max_torque.max(0.0));
        self
    }

    /// Accumulated world-space constraint force on body B (body A for a target joint).
    /// Pass the inverse **substep** duration used by the most recent solve.
    pub fn reaction_force(&self, inverse_dt: f32) -> Vec2 {
        if inverse_dt.is_finite() && inverse_dt > 0.0 {
            self.impulse_linear * inverse_dt
        } else {
            Vec2::ZERO
        }
    }

    /// Accumulated pure constraint torque on body B, including angular motors and limits.
    /// This excludes the moment of [`Self::reaction_force`] about the body centre.
    /// Pass the inverse **substep** duration used by the most recent solve.
    pub fn reaction_torque(&self, inverse_dt: f32) -> f32 {
        if !inverse_dt.is_finite() || inverse_dt <= 0.0 {
            return 0.0;
        }
        let impulse = match self.kind {
            JointKind::Revolute { .. } => self.impulse_motor + self.impulse_limit,
            JointKind::Wheel { .. } => self.impulse_motor,
            JointKind::Weld { .. } | JointKind::Prismatic { .. } => self.impulse_angular,
            _ => 0.0,
        };
        impulse * inverse_dt
    }

    /// Duration of the solve that produced the stored reaction impulses.
    /// Sleeping and broken joints retain this duration along with their last load.
    pub fn last_solve_dt(&self) -> Option<f32> {
        (self.last_solve_dt > 0.0 && self.last_solve_dt.is_finite()).then_some(self.last_solve_dt)
    }

    pub(crate) fn clear_cached_impulses(&mut self) {
        if !self.broken {
            self.impulse_linear = Vec2::ZERO;
            self.impulse_angular = 0.0;
            self.impulse_motor = 0.0;
            self.impulse_limit = 0.0;
            self.last_solve_dt = 0.0;
            self.warm_state = None;
        }
    }

    pub(crate) fn can_shift_origin(&self, shift: Vec2) -> bool {
        let valid = |kind: &JointKind| match kind {
            JointKind::Target { target, .. } => (*target - shift).is_finite(),
            _ => true,
        };
        valid(&self.kind)
            && self
                .warm_state
                .as_ref()
                .is_none_or(|state| valid(&state.kind))
    }

    pub(crate) fn shift_origin(&mut self, shift: Vec2) {
        if let JointKind::Target { target, .. } = &mut self.kind {
            *target -= shift;
        }
        if let Some(state) = &mut self.warm_state {
            if let JointKind::Target { target, .. } = &mut state.kind {
                *target -= shift;
            }
        }
    }

    pub fn with_motor(mut self, speed: f32, max_effort: f32) -> Self {
        match &mut self.kind {
            JointKind::Revolute {
                enable_motor,
                motor_speed,
                max_motor_torque,
                ..
            }
            | JointKind::Wheel {
                enable_motor,
                motor_speed,
                max_motor_torque,
                ..
            } => {
                *enable_motor = true;
                *motor_speed = speed;
                *max_motor_torque = max_effort.max(0.0);
            }
            JointKind::Prismatic {
                enable_motor,
                motor_speed,
                max_motor_force,
                ..
            } => {
                *enable_motor = true;
                *motor_speed = speed;
                *max_motor_force = max_effort.max(0.0);
            }
            _ => {}
        }
        self
    }

    pub fn with_limits(mut self, lower: f32, upper: f32) -> Self {
        if !lower.is_finite() || !upper.is_finite() {
            return self;
        }
        let (lower, upper) = (lower.min(upper), lower.max(upper));
        match &mut self.kind {
            JointKind::Revolute {
                enable_limit,
                lower_angle,
                upper_angle,
                ..
            } => {
                *enable_limit = true;
                *lower_angle = lower;
                *upper_angle = upper;
            }
            JointKind::Prismatic {
                enable_limit,
                lower_translation,
                upper_translation,
                ..
            } => {
                *enable_limit = true;
                *lower_translation = lower;
                *upper_translation = upper;
            }
            _ => {}
        }
        self
    }

    /// World-space endpoints `(anchor_a, anchor_b)` for debug/UI rendering.
    pub fn world_anchors(&self, a: &RigidBody, b: Option<&RigidBody>) -> (Vec2, Vec2) {
        match &self.kind {
            JointKind::Distance {
                local_anchor_a,
                local_anchor_b,
                ..
            }
            | JointKind::Revolute {
                local_anchor_a,
                local_anchor_b,
                ..
            }
            | JointKind::Prismatic {
                local_anchor_a,
                local_anchor_b,
                ..
            }
            | JointKind::Weld {
                local_anchor_a,
                local_anchor_b,
                ..
            }
            | JointKind::Wheel {
                local_anchor_a,
                local_anchor_b,
                ..
            }
            | JointKind::Rope {
                local_anchor_a,
                local_anchor_b,
                ..
            } => {
                let wa = a.transform().transform_point(*local_anchor_a);
                let wb = b.map_or(wa, |rb| rb.transform().transform_point(*local_anchor_b));
                (wa, wb)
            }
            JointKind::Target {
                local_anchor_a,
                target,
                ..
            } => (a.transform().transform_point(*local_anchor_a), *target),
        }
    }
}

/// Computes Erin Catto's soft-constraint `(gamma, bias_factor)` parameters from `(frequency_hz, damping_ratio, eff_mass, dt)`.
#[inline]
fn soft_constraint_params(
    frequency_hz: f32,
    damping_ratio: f32,
    eff_mass: f32,
    dt: f32,
) -> (f64, f32) {
    if frequency_hz <= 0.0 || eff_mass <= 0.0 {
        return (0.0, 0.25 / dt.max(1e-5));
    }
    let omega = TAU as f64 * frequency_hz as f64;
    let d = 2.0 * eff_mass as f64 * damping_ratio as f64 * omega;
    let k = eff_mass as f64 * omega * omega;
    let h = dt as f64;
    let gamma_denom = h * (d + h * k);
    let gamma = if gamma_denom > 0.0 && gamma_denom.is_finite() {
        1.0 / gamma_denom
    } else {
        0.0
    };
    let beta_over_h = h * k * gamma;
    (gamma, beta_over_h as f32)
}

/// Geometry, Jacobians, compliance and inverse masses prepared once per substep.
/// Rows retain their order so coupled guide, motor and limit behavior is unchanged.
pub(crate) struct PreparedJoint {
    rows: std::ops::Range<usize>,
    warm_factor: f32,
}

/// Only live rows occupy the arena; one-row joints do not carry four-row payloads.
#[derive(Default)]
pub(crate) struct JointRowArena {
    rows: Vec<JointRow>,
}

impl JointRowArena {
    pub(crate) fn clear(&mut self) {
        self.rows.clear();
    }
}

struct JointPreparation<'a> {
    rows: &'a mut Vec<JointRow>,
}

#[derive(Clone, Copy)]
enum JointRow {
    Point(PointRow),
    Scalar(ScalarRow),
}

#[derive(Clone, Copy)]
struct PointRow {
    ra: Vec2,
    rb: Vec2,
    mass: Mat2,
    bias: Vec2,
    impulse_scale: Mat2,
    max_impulse: f32,
}

#[derive(Clone, Copy)]
enum ScalarImpulse {
    Linear,
    Angular,
    Motor,
    Limit,
}

#[derive(Clone, Copy)]
struct ScalarRow {
    axis: Vec2,
    lever_a: f32,
    lever_b: f32,
    inverse_mass: f32,
    mass: f32,
    bias: f32,
    impulse_scale: f32,
    lower_impulse: f32,
    upper_impulse: f32,
    speed_range: Option<(f32, f32)>,
    component: ScalarImpulse,
}

impl ScalarRow {
    #[inline]
    fn impulse(self, joint: &Joint) -> f32 {
        match self.component {
            ScalarImpulse::Linear => joint.impulse_linear.dot(self.axis),
            ScalarImpulse::Angular => joint.impulse_angular,
            ScalarImpulse::Motor => joint.impulse_motor,
            ScalarImpulse::Limit => joint.impulse_limit,
        }
    }

    #[inline]
    fn accumulate(self, joint: &mut Joint, old: f32, new: f32) {
        match self.component {
            ScalarImpulse::Linear => {}
            ScalarImpulse::Angular => joint.impulse_angular = new,
            ScalarImpulse::Motor => joint.impulse_motor = new,
            ScalarImpulse::Limit => joint.impulse_limit = new,
        }
        joint.impulse_linear += self.axis * (new - old);
    }

    #[inline]
    fn apply(self, a: &mut RigidBody, b: &mut RigidBody, impulse: f32) {
        apply_axis_impulse(a, b, self.axis, self.lever_a, self.lever_b, impulse);
    }

    #[inline]
    fn solve(self, joint: &mut Joint, a: &mut RigidBody, b: &mut RigidBody) {
        let old = self.impulse(joint);
        let speed = axis_velocity(a, b, self.axis, self.lever_a, self.lever_b);
        let accumulated = if let Some((min_speed, max_speed)) = self.speed_range {
            // Removing the accumulated load permits limits to release or switch sides.
            let free_speed = speed - self.inverse_mass * old;
            (free_speed.clamp(min_speed, max_speed) - free_speed) * self.mass
        } else {
            self.impulse_scale * old - self.mass * (speed + self.bias)
        };
        let accumulated = accumulated.clamp(self.lower_impulse, self.upper_impulse);
        self.apply(a, b, accumulated - old);
        self.accumulate(joint, old, accumulated);
    }
}

impl PointRow {
    #[inline]
    fn apply(self, a: &mut RigidBody, b: Option<&mut RigidBody>, impulse: Vec2) {
        if let Some(b) = b {
            apply_pair_impulse(a, b, self.ra, self.rb, impulse);
        } else {
            a.linear_velocity += impulse * a.inv_mass;
            a.angular_velocity += self.ra.cross(impulse) * a.inv_inertia;
        }
    }

    #[inline]
    fn solve(self, joint: &mut Joint, a: &mut RigidBody, b: Option<&mut RigidBody>) {
        let velocity_a = a.linear_velocity + Vec2::cross_scalar_left(a.angular_velocity, self.ra);
        let velocity = b.as_deref().map_or(velocity_a, |b| {
            b.linear_velocity + Vec2::cross_scalar_left(b.angular_velocity, self.rb) - velocity_a
        });
        let old = joint.impulse_linear;
        let accumulated = clamp_impulse(
            self.impulse_scale.mul_vec(old) - self.mass.mul_vec(velocity + self.bias),
            self.max_impulse,
        );
        self.apply(a, b, accumulated - old);
        joint.impulse_linear = accumulated;
    }
}

impl PreparedJoint {
    fn new(
        joint: &Joint,
        a: &RigidBody,
        b: Option<&RigidBody>,
        dt: f32,
        arena: &mut JointRowArena,
    ) -> Option<Self> {
        if joint.broken || !dt.is_finite() || dt <= 0.0 {
            return None;
        }
        let start = arena.rows.len();
        let mut prepared = JointPreparation {
            rows: &mut arena.rows,
        };
        if let JointKind::Target {
            local_anchor_a,
            target,
            frequency_hz,
            damping_ratio,
            max_force,
        } = joint.kind
        {
            if !a.is_dynamic() {
                return None;
            }
            let ra = a.rotation.rotate(local_anchor_a - a.local_center_of_mass);
            prepared.rows.push(JointRow::Point(prepare_point(
                a,
                None,
                ra,
                Vec2::ZERO,
                a.world_center_of_mass() + ra - target,
                frequency_hz,
                damping_ratio,
                dt,
                max_force.max(0.0) * dt,
            )));
            return Some(prepared.finish(start));
        }
        let b = b?;
        let (local_a, local_b) = match joint.kind {
            JointKind::Distance {
                local_anchor_a,
                local_anchor_b,
                ..
            }
            | JointKind::Rope {
                local_anchor_a,
                local_anchor_b,
                ..
            }
            | JointKind::Revolute {
                local_anchor_a,
                local_anchor_b,
                ..
            }
            | JointKind::Weld {
                local_anchor_a,
                local_anchor_b,
                ..
            }
            | JointKind::Prismatic {
                local_anchor_a,
                local_anchor_b,
                ..
            }
            | JointKind::Wheel {
                local_anchor_a,
                local_anchor_b,
                ..
            } => (local_anchor_a, local_anchor_b),
            JointKind::Target { .. } => unreachable!(),
        };
        let ra = a.rotation.rotate(local_a - a.local_center_of_mass);
        let rb = b.rotation.rotate(local_b - b.local_center_of_mass);
        let d = b.world_center_of_mass() + rb - a.world_center_of_mass() - ra;
        let point = |frequency, damping| {
            prepare_point(a, Some(b), ra, rb, d, frequency, damping, dt, f32::INFINITY)
        };
        match joint.kind {
            JointKind::Distance {
                rest_length,
                frequency_hz,
                damping_ratio,
                ..
            } => {
                if rest_length <= 0.0 {
                    prepared
                        .rows
                        .push(JointRow::Point(point(frequency_hz, damping_ratio)));
                } else {
                    let (mut axis, distance) = d.normalize_with_length();
                    if distance < 1e-6 {
                        axis = Vec2::X;
                    }
                    prepared.push_scalar(prepare_scalar(
                        a,
                        b,
                        axis,
                        ra.cross(axis),
                        rb.cross(axis),
                        ScalarImpulse::Linear,
                        distance - rest_length,
                        frequency_hz,
                        damping_ratio,
                        dt,
                    ));
                }
            }
            JointKind::Rope { max_length, .. } => {
                if max_length <= 0.0 {
                    prepared.rows.push(JointRow::Point(point(0.0, 0.0)));
                } else {
                    let (mut axis, distance) = d.normalize_with_length();
                    if distance < 1e-6 {
                        axis = (b.linear_velocity
                            + Vec2::cross_scalar_left(b.angular_velocity, rb)
                            - a.linear_velocity
                            - Vec2::cross_scalar_left(a.angular_velocity, ra))
                        .normalize_or_zero();
                        if axis.length_squared() == 0.0 {
                            axis = Vec2::X;
                        }
                    }
                    if let Some(mut row) = prepare_scalar(
                        a,
                        b,
                        axis,
                        ra.cross(axis),
                        rb.cross(axis),
                        ScalarImpulse::Linear,
                        0.0,
                        0.0,
                        0.0,
                        dt,
                    ) {
                        let error = distance - max_length;
                        let max_speed = if error > 0.0 {
                            -0.3 * error / dt
                        } else {
                            -error / dt
                        };
                        row.speed_range = Some((f32::NEG_INFINITY, max_speed));
                        row.upper_impulse = 0.0;
                        prepared.rows.push(JointRow::Scalar(row));
                    }
                }
            }
            JointKind::Revolute {
                reference_angle,
                enable_limit,
                lower_angle,
                upper_angle,
                enable_motor,
                motor_speed,
                max_motor_torque,
                ..
            } => {
                prepared.rows.push(JointRow::Point(point(0.0, 0.0)));
                let angular = prepare_scalar(
                    a,
                    b,
                    Vec2::ZERO,
                    1.0,
                    1.0,
                    ScalarImpulse::Angular,
                    0.0,
                    0.0,
                    0.0,
                    dt,
                );
                prepared.push_motor(angular, enable_motor, motor_speed, max_motor_torque * dt);
                prepared.push_limit(
                    angular,
                    enable_limit,
                    b.angle - a.angle - reference_angle,
                    lower_angle,
                    upper_angle,
                    dt,
                );
            }
            JointKind::Weld {
                reference_angle,
                frequency_hz,
                damping_ratio,
                ..
            } => {
                prepared.rows.push(JointRow::Point(point(0.0, 0.0)));
                prepared.push_scalar(prepare_scalar(
                    a,
                    b,
                    Vec2::ZERO,
                    1.0,
                    1.0,
                    ScalarImpulse::Angular,
                    b.angle - a.angle - reference_angle,
                    frequency_hz,
                    damping_ratio,
                    dt,
                ));
            }
            JointKind::Prismatic {
                local_axis_a,
                reference_angle,
                enable_limit,
                lower_translation,
                upper_translation,
                enable_motor,
                motor_speed,
                max_motor_force,
                ..
            } => {
                let axis = a.rotation.rotate(local_axis_a).normalize_or_zero();
                let perp = axis.perp();
                prepared.push_scalar(prepare_scalar(
                    a,
                    b,
                    perp,
                    (d + ra).cross(perp),
                    rb.cross(perp),
                    ScalarImpulse::Linear,
                    d.dot(perp),
                    0.0,
                    0.0,
                    dt,
                ));
                prepared.push_scalar(prepare_scalar(
                    a,
                    b,
                    Vec2::ZERO,
                    1.0,
                    1.0,
                    ScalarImpulse::Angular,
                    b.angle - a.angle - reference_angle,
                    0.0,
                    0.0,
                    dt,
                ));
                let along = prepare_scalar(
                    a,
                    b,
                    axis,
                    (d + ra).cross(axis),
                    rb.cross(axis),
                    ScalarImpulse::Linear,
                    0.0,
                    0.0,
                    0.0,
                    dt,
                );
                prepared.push_motor(along, enable_motor, motor_speed, max_motor_force * dt);
                prepared.push_limit(
                    along,
                    enable_limit,
                    d.dot(axis),
                    lower_translation,
                    upper_translation,
                    dt,
                );
            }
            JointKind::Wheel {
                local_axis_a,
                frequency_hz,
                damping_ratio,
                enable_motor,
                motor_speed,
                max_motor_torque,
                ..
            } => {
                let axis = a.rotation.rotate(local_axis_a).normalize_or_zero();
                let perp = axis.perp();
                if let Some(mut row) = prepare_scalar(
                    a,
                    b,
                    perp,
                    (d + ra).cross(perp),
                    rb.cross(perp),
                    ScalarImpulse::Linear,
                    d.dot(perp),
                    0.0,
                    0.0,
                    dt,
                ) {
                    row.bias = 0.3 * d.dot(perp) / dt.max(1e-5);
                    prepared.rows.push(JointRow::Scalar(row));
                }
                prepared.push_scalar(prepare_scalar(
                    a,
                    b,
                    axis,
                    (d + ra).cross(axis),
                    rb.cross(axis),
                    ScalarImpulse::Linear,
                    d.dot(axis),
                    frequency_hz,
                    damping_ratio,
                    dt,
                ));
                let angular = prepare_scalar(
                    a,
                    b,
                    Vec2::ZERO,
                    1.0,
                    1.0,
                    ScalarImpulse::Angular,
                    0.0,
                    0.0,
                    0.0,
                    dt,
                );
                prepared.push_motor(angular, enable_motor, motor_speed, max_motor_torque * dt);
            }
            JointKind::Target { .. } => unreachable!(),
        }
        Some(prepared.finish(start))
    }

    #[inline]
    pub(crate) fn warm_start(
        &self,
        joint: &mut Joint,
        a: &mut RigidBody,
        mut b: Option<&mut RigidBody>,
        arena: &JointRowArena,
    ) {
        // Capture the previous basis once, then rebuild the new reaction in row
        // order without a temporary vector or a second traversal.
        let linear = joint.impulse_linear;
        let angular = joint.impulse_angular;
        let motor = joint.impulse_motor;
        let limit = joint.impulse_limit;
        joint.impulse_linear = Vec2::ZERO;
        joint.impulse_angular = 0.0;
        joint.impulse_motor = 0.0;
        joint.impulse_limit = 0.0;
        if self.warm_factor == 0.0 {
            return;
        }
        for row in &arena.rows[self.rows.clone()] {
            match *row {
                JointRow::Point(row) => {
                    let impulse = clamp_impulse(linear * self.warm_factor, row.max_impulse);
                    row.apply(a, b.as_deref_mut(), impulse);
                    joint.impulse_linear = impulse;
                }
                JointRow::Scalar(row) => {
                    let old = match row.component {
                        ScalarImpulse::Linear => linear.dot(row.axis),
                        ScalarImpulse::Angular => angular,
                        ScalarImpulse::Motor => motor,
                        ScalarImpulse::Limit => limit,
                    };
                    let impulse =
                        (old * self.warm_factor).clamp(row.lower_impulse, row.upper_impulse);
                    if let Some(b) = b.as_deref_mut() {
                        row.apply(a, b, impulse);
                    }
                    row.accumulate(joint, 0.0, impulse);
                }
            }
        }
    }

    #[inline]
    pub(crate) fn solve(
        &self,
        joint: &mut Joint,
        a: &mut RigidBody,
        mut b: Option<&mut RigidBody>,
        arena: &JointRowArena,
    ) {
        for row in &arena.rows[self.rows.clone()] {
            match *row {
                JointRow::Point(row) => row.solve(joint, a, b.as_deref_mut()),
                JointRow::Scalar(row) => {
                    if let Some(b) = b.as_deref_mut() {
                        row.solve(joint, a, b);
                    }
                }
            }
        }
    }
}

impl JointPreparation<'_> {
    fn finish(self, start: usize) -> PreparedJoint {
        PreparedJoint {
            rows: start..self.rows.len(),
            warm_factor: 0.0,
        }
    }

    fn push_scalar(&mut self, row: Option<ScalarRow>) {
        if let Some(row) = row {
            self.rows.push(JointRow::Scalar(row));
        }
    }

    fn push_motor(&mut self, row: Option<ScalarRow>, enabled: bool, speed: f32, max_impulse: f32) {
        if let Some(mut row) = row.filter(|_| enabled) {
            row.component = ScalarImpulse::Motor;
            row.bias = -speed;
            row.lower_impulse = -max_impulse.max(0.0);
            row.upper_impulse = max_impulse.max(0.0);
            self.rows.push(JointRow::Scalar(row));
        }
    }

    fn push_limit(
        &mut self,
        row: Option<ScalarRow>,
        enabled: bool,
        coordinate: f32,
        lower: f32,
        upper: f32,
        dt: f32,
    ) {
        if let Some(mut row) = row.filter(|_| enabled) {
            if let Some(range) = limit_speed_range(coordinate, lower, upper, dt) {
                row.component = ScalarImpulse::Limit;
                row.speed_range = Some(range);
                self.rows.push(JointRow::Scalar(row));
            }
        }
    }
}

/// Builds a substep's rows and validates the persistent impulse identity.
pub(crate) fn prepare_joint(
    joint: &mut Joint,
    a: &RigidBody,
    b: Option<&RigidBody>,
    dt: f32,
    warm_factor: f32,
    arena: &mut JointRowArena,
) -> Option<PreparedJoint> {
    let mut prepared = PreparedJoint::new(joint, a, b, dt, arena)?;
    let bodies = [a.handle, b.map_or(BodyHandle::INVALID, |b| b.handle)];
    let inverse_mass = [
        a.inv_mass,
        a.inv_inertia,
        b.map_or(0.0, |b| b.inv_mass),
        b.map_or(0.0, |b| b.inv_inertia),
    ];
    let local_centers = [
        a.local_center_of_mass,
        b.map_or(Vec2::ZERO, |b| b.local_center_of_mass),
    ];
    let unchanged = joint.warm_state.as_ref().is_some_and(|state| {
        state.kind == joint.kind
            && state.bodies == bodies
            && state.inverse_mass == inverse_mass
            && state.local_centers == local_centers
    });
    if unchanged && joint.last_solve_dt > 0.0 {
        let factor = warm_factor.clamp(0.0, 1.0) * dt / joint.last_solve_dt;
        if factor.is_finite() && factor > 0.0 {
            prepared.warm_factor = factor;
        }
    }
    if !unchanged {
        joint.warm_state = Some(JointWarmState {
            kind: joint.kind.clone(),
            bodies,
            inverse_mass,
            local_centers,
        });
    }
    Some(prepared)
}

#[cfg(test)]
fn solve_joint_velocity(joint: &mut Joint, a: &mut RigidBody, b: Option<&mut RigidBody>, dt: f32) {
    let mut arena = JointRowArena::default();
    if let Some(prepared) = PreparedJoint::new(joint, a, b.as_deref(), dt, &mut arena) {
        prepared.solve(joint, a, b, &arena);
    }
}

fn clamp_impulse(impulse: Vec2, maximum: f32) -> Vec2 {
    if maximum.is_finite() {
        let length = impulse.x.hypot(impulse.y);
        if length > maximum {
            return impulse * (maximum / length);
        }
    }
    impulse
}

#[allow(clippy::too_many_arguments)]
fn prepare_point(
    a: &RigidBody,
    b: Option<&RigidBody>,
    ra: Vec2,
    rb: Vec2,
    error: Vec2,
    frequency: f32,
    damping: f32,
    dt: f32,
    max_impulse: f32,
) -> PointRow {
    let inv_mass = a.inv_mass as f64 + b.map_or(0.0, |b| b.inv_mass) as f64;
    let ia = a.inv_inertia as f64;
    let ib = b.map_or(0.0, |b| b.inv_inertia) as f64;
    let k11 = inv_mass + ia * (ra.y as f64).powi(2) + ib * (rb.y as f64).powi(2);
    let k12 = -ia * ra.x as f64 * ra.y as f64 - ib * rb.x as f64 * rb.y as f64;
    let k22 = inv_mass + ia * (ra.x as f64).powi(2) + ib * (rb.x as f64).powi(2);
    let effective_mass = if k11 + k22 > 0.0 {
        (2.0 / (k11 + k22)) as f32
    } else {
        0.0
    };
    let (gamma, bias_rate) = soft_constraint_params(frequency, damping, effective_mass, dt);
    let k11 = k11 + gamma;
    let k22 = k22 + gamma;
    let determinant = k11 * k22 - k12 * k12;
    let mass = if determinant > 0.0 && determinant.is_finite() {
        Mat2::from_cols(
            Vec2::new((k22 / determinant) as f32, (-k12 / determinant) as f32),
            Vec2::new((-k12 / determinant) as f32, (k11 / determinant) as f32),
        )
    } else {
        Mat2::from_cols(Vec2::ZERO, Vec2::ZERO)
    };
    let impulse_scale = if determinant > 0.0 && determinant.is_finite() {
        Mat2::from_cols(
            Vec2::new(
                (1.0 - gamma * k22 / determinant) as f32,
                (gamma * k12 / determinant) as f32,
            ),
            Vec2::new(
                (gamma * k12 / determinant) as f32,
                (1.0 - gamma * k11 / determinant) as f32,
            ),
        )
    } else {
        Mat2::from_cols(Vec2::ZERO, Vec2::ZERO)
    };
    PointRow {
        ra,
        rb,
        mass,
        bias: error * bias_rate,
        impulse_scale,
        max_impulse,
    }
}

#[allow(clippy::too_many_arguments)]
fn prepare_scalar(
    a: &RigidBody,
    b: &RigidBody,
    axis: Vec2,
    lever_a: f32,
    lever_b: f32,
    component: ScalarImpulse,
    error: f32,
    frequency: f32,
    damping: f32,
    dt: f32,
) -> Option<ScalarRow> {
    let inverse_mass = (a.inv_mass + b.inv_mass) * axis.length_squared()
        + a.inv_inertia * lever_a * lever_a
        + b.inv_inertia * lever_b * lever_b;
    if inverse_mass <= 0.0 || !inverse_mass.is_finite() {
        return None;
    }
    let (gamma, bias_rate) = soft_constraint_params(frequency, damping, inverse_mass.recip(), dt);
    Some(ScalarRow {
        axis,
        lever_a,
        lever_b,
        inverse_mass,
        mass: (1.0 / (inverse_mass as f64 + gamma)) as f32,
        bias: error * bias_rate,
        impulse_scale: (inverse_mass as f64 / (inverse_mass as f64 + gamma)) as f32,
        lower_impulse: f32::NEG_INFINITY,
        upper_impulse: f32::INFINITY,
        speed_range: None,
        component,
    })
}

/// Evaluates break thresholds after the substep's velocity iterations finish.
/// Intermediate linear/angular iterations can temporarily overshoot the final load.
/// Keep the breaking impulses available for diagnostics in later substeps.
#[inline]
pub(crate) fn finalize_joint_velocity(joint: &mut Joint, dt: f32) {
    if joint.broken || !dt.is_finite() || dt <= 0.0 {
        return;
    }
    joint.last_solve_dt = dt;
    let inverse_dt = dt.recip();
    if joint
        .break_force
        .is_some_and(|limit| joint.reaction_force(inverse_dt).length() > limit)
        || joint
            .break_torque
            .is_some_and(|limit| joint.reaction_torque(inverse_dt).abs() > limit)
    {
        joint.broken = true;
    }
}

#[inline]
fn apply_pair_impulse(a: &mut RigidBody, b: &mut RigidBody, ra: Vec2, rb: Vec2, impulse: Vec2) {
    a.linear_velocity -= impulse * a.inv_mass;
    a.angular_velocity -= ra.cross(impulse) * a.inv_inertia;
    b.linear_velocity += impulse * b.inv_mass;
    b.angular_velocity += rb.cross(impulse) * b.inv_inertia;
}

/// Scalar Jacobian for an axis that rotates with body A. The displacement
/// contribution belongs to both velocity evaluation and angular impulse application.
#[inline]
fn axis_velocity(a: &RigidBody, b: &RigidBody, axis: Vec2, lever_a: f32, lever_b: f32) -> f32 {
    (b.linear_velocity - a.linear_velocity).dot(axis) + b.angular_velocity * lever_b
        - a.angular_velocity * lever_a
}

#[inline]
fn apply_axis_impulse(
    a: &mut RigidBody,
    b: &mut RigidBody,
    axis: Vec2,
    lever_a: f32,
    lever_b: f32,
    impulse: f32,
) {
    let linear = axis * impulse;
    a.linear_velocity -= linear * a.inv_mass;
    a.angular_velocity -= lever_a * impulse * a.inv_inertia;
    b.linear_velocity += linear * b.inv_mass;
    b.angular_velocity += lever_b * impulse * b.inv_inertia;
}

/// Interior bounds are predictive; penetrated bounds use gradual stabilization.
fn limit_speed_range(coordinate: f32, lower: f32, upper: f32, dt: f32) -> Option<(f32, f32)> {
    if !coordinate.is_finite() || !lower.is_finite() || !upper.is_finite() {
        return None;
    }
    let (lower, upper) = (lower.min(upper), lower.max(upper));
    let lower_error = lower - coordinate;
    let upper_error = upper - coordinate;
    Some(if lower == upper {
        let speed = 0.25 * lower_error / dt;
        (speed, speed)
    } else {
        (
            lower_error * if lower_error > 0.0 { 0.25 } else { 1.0 } / dt,
            upper_error * if upper_error < 0.0 { 0.25 } else { 1.0 } / dt,
        )
    })
}

#[cfg(test)]
#[path = "constraint_tests.rs"]
mod tests;
