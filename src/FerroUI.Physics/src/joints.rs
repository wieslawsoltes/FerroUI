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
#[derive(Clone, Debug)]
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
}

impl Joint {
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
) -> (f32, f32) {
    if frequency_hz <= 0.0 || eff_mass <= 0.0 {
        return (0.0, 0.25 / dt.max(1e-5));
    }
    let omega = TAU * frequency_hz;
    let d = 2.0 * eff_mass * damping_ratio * omega;
    let k = eff_mass * omega * omega;
    let h = dt;
    let gamma_denom = h * (d + h * k);
    let gamma = if gamma_denom > 1e-8 {
        1.0 / gamma_denom
    } else {
        0.0
    };
    let beta_over_h = h * k * gamma;
    (gamma, beta_over_h)
}

/// Solves one velocity iteration of a [`Joint`].
pub(crate) fn solve_joint_velocity(
    joint: &mut Joint,
    a: &mut RigidBody,
    b: Option<&mut RigidBody>,
    dt: f32,
) {
    if joint.broken || !dt.is_finite() || dt <= 0.0 {
        return;
    }

    match joint.kind {
        JointKind::Target {
            local_anchor_a,
            target,
            frequency_hz,
            damping_ratio,
            max_force,
        } => {
            if !a.is_dynamic() {
                return;
            }
            let r = a.rotation.rotate(local_anchor_a - a.local_center_of_mass);
            let p = a.world_center_of_mass() + r;
            let k11 = a.inv_mass + a.inv_inertia * r.y * r.y;
            let k12 = -a.inv_inertia * r.x * r.y;
            let k22 = a.inv_mass + a.inv_inertia * r.x * r.x;

            let eff_m = if k11 + k22 > 1e-8 {
                2.0 / (k11 + k22)
            } else {
                0.0
            };
            let (gamma, bias_rate) = soft_constraint_params(frequency_hz, damping_ratio, eff_m, dt);

            let mat = Mat2::from_cols(Vec2::new(k11 + gamma, k12), Vec2::new(k12, k22 + gamma));
            let c = p - target;
            let vel = a.linear_velocity + Vec2::cross_scalar_left(a.angular_velocity, r);
            let rhs = -(vel + c * bias_rate + joint.impulse_linear * gamma);
            let old_impulse = joint.impulse_linear;
            let mut accumulated = old_impulse + mat.solve(rhs);

            let max_imp = max_force.max(0.0) * dt;
            let imp_len = accumulated.length();
            if imp_len > max_imp {
                accumulated *= max_imp / imp_len;
            }
            let impulse = accumulated - old_impulse;

            a.linear_velocity += impulse * a.inv_mass;
            a.angular_velocity += r.cross(impulse) * a.inv_inertia;
            joint.impulse_linear = accumulated;
        }
        JointKind::Distance {
            local_anchor_a,
            local_anchor_b,
            rest_length,
            frequency_hz,
            damping_ratio,
        } => {
            let Some(b) = b else { return };
            let ra = a.rotation.rotate(local_anchor_a - a.local_center_of_mass);
            let rb = b.rotation.rotate(local_anchor_b - b.local_center_of_mass);
            let pa = a.world_center_of_mass() + ra;
            let pb = b.world_center_of_mass() + rb;
            if rest_length <= 0.0 {
                solve_point_constraint(joint, a, b, ra, rb, dt, frequency_hz, damping_ratio);
            } else {
                let (mut axis, dist) = (pb - pa).normalize_with_length();
                if dist < 1e-6 {
                    // At coincident anchors the radial gradient has no unique direction.
                    // A deterministic axis lets a nonzero-rest-length rod recover.
                    axis = Vec2::X;
                }
                let rxa = ra.cross(axis);
                let rxb = rb.cross(axis);
                let inv_eff =
                    a.inv_mass + b.inv_mass + a.inv_inertia * rxa * rxa + b.inv_inertia * rxb * rxb;
                if inv_eff <= 1e-8 {
                    return;
                }
                let eff_m = 1.0 / inv_eff;
                let (gamma, bias_rate) =
                    soft_constraint_params(frequency_hz, damping_ratio, eff_m, dt);

                let va = a.linear_velocity + Vec2::cross_scalar_left(a.angular_velocity, ra);
                let vb = b.linear_velocity + Vec2::cross_scalar_left(b.angular_velocity, rb);
                let c_dot = (vb - va).dot(axis);
                let c = dist - rest_length;

                let lambda = -(c_dot + c * bias_rate + gamma * joint.impulse_linear.dot(axis))
                    / (inv_eff + gamma);
                let p = axis * lambda;
                apply_pair_impulse(a, b, ra, rb, p);
                joint.impulse_linear += p;
            }
        }
        JointKind::Rope {
            local_anchor_a,
            local_anchor_b,
            max_length,
        } => {
            let Some(b) = b else { return };
            let ra = a.rotation.rotate(local_anchor_a - a.local_center_of_mass);
            let rb = b.rotation.rotate(local_anchor_b - b.local_center_of_mass);
            let pa = a.world_center_of_mass() + ra;
            let pb = b.world_center_of_mass() + rb;
            if max_length <= 0.0 {
                solve_point_constraint(joint, a, b, ra, rb, dt, 0.0, 0.0);
            } else {
                let (mut axis, dist) = (pb - pa).normalize_with_length();
                let c = dist - max_length;
                if dist < 1e-6 {
                    let relative = b.velocity_at_world_point(pb) - a.velocity_at_world_point(pa);
                    axis = relative.normalize_or_zero();
                    if axis.length_squared() == 0.0 {
                        axis = Vec2::X;
                    }
                }
                let rxa = ra.cross(axis);
                let rxb = rb.cross(axis);
                let inv_eff =
                    a.inv_mass + b.inv_mass + a.inv_inertia * rxa * rxa + b.inv_inertia * rxb * rxb;
                if inv_eff <= 1e-8 {
                    return;
                }
                let va = a.linear_velocity + Vec2::cross_scalar_left(a.angular_velocity, ra);
                let vb = b.linear_velocity + Vec2::cross_scalar_left(b.angular_velocity, rb);
                let c_dot = (vb - va).dot(axis);
                // Slack permits outward motion only until the rope would become taut.
                // Project the accumulated impulse, so later iterations can release
                // excessive tension without ever turning the rope into a strut.
                let max_speed = if c > 0.0 { -0.3 * c / dt } else { -c / dt };
                let old = joint.impulse_linear.dot(axis);
                let free_speed = c_dot - inv_eff * old;
                let accumulated = ((max_speed - free_speed) / inv_eff).min(0.0);
                let p = axis * (accumulated - old);
                apply_pair_impulse(a, b, ra, rb, p);
                joint.impulse_linear = axis * accumulated;
            }
        }
        JointKind::Revolute {
            local_anchor_a,
            local_anchor_b,
            reference_angle,
            enable_limit,
            lower_angle,
            upper_angle,
            enable_motor,
            motor_speed,
            max_motor_torque,
        } => {
            let Some(b) = b else { return };
            let ra = a.rotation.rotate(local_anchor_a - a.local_center_of_mass);
            let rb = b.rotation.rotate(local_anchor_b - b.local_center_of_mass);

            // 1. Point-to-point 2-DOF constraint
            let k11 =
                a.inv_mass + b.inv_mass + a.inv_inertia * ra.y * ra.y + b.inv_inertia * rb.y * rb.y;
            let k12 = -a.inv_inertia * ra.x * ra.y - b.inv_inertia * rb.x * rb.y;
            let k22 =
                a.inv_mass + b.inv_mass + a.inv_inertia * ra.x * ra.x + b.inv_inertia * rb.x * rb.x;
            let mat = Mat2::from_cols(Vec2::new(k11, k12), Vec2::new(k12, k22));

            let va = a.linear_velocity + Vec2::cross_scalar_left(a.angular_velocity, ra);
            let vb = b.linear_velocity + Vec2::cross_scalar_left(b.angular_velocity, rb);
            let c = (b.world_center_of_mass() + rb) - (a.world_center_of_mass() + ra);
            let bias = c * (0.25 / dt.max(1e-5));
            let impulse = mat.solve(-(vb - va + bias));
            apply_pair_impulse(a, b, ra, rb, impulse);
            joint.impulse_linear += impulse;

            let inv_i_sum = a.inv_inertia + b.inv_inertia;
            if inv_i_sum > 1e-8 {
                // 2. Optional motor
                if enable_motor {
                    let c_dot = b.angular_velocity - a.angular_velocity - motor_speed;
                    let old = joint.impulse_motor;
                    let max_imp = max_motor_torque.max(0.0) * dt;
                    joint.impulse_motor = (old - c_dot / inv_i_sum).clamp(-max_imp, max_imp);
                    let motor_imp = joint.impulse_motor - old;
                    a.angular_velocity -= a.inv_inertia * motor_imp;
                    b.angular_velocity += b.inv_inertia * motor_imp;
                }

                // 3. Optional angular limit
                if enable_limit {
                    let angle = b.angle - a.angle - reference_angle;
                    let old = joint.impulse_limit;
                    joint.impulse_limit = limit_impulse(
                        angle,
                        lower_angle,
                        upper_angle,
                        b.angular_velocity - a.angular_velocity,
                        inv_i_sum,
                        old,
                        dt,
                    );
                    let impulse = joint.impulse_limit - old;
                    a.angular_velocity -= a.inv_inertia * impulse;
                    b.angular_velocity += b.inv_inertia * impulse;
                }
            }
        }
        JointKind::Weld {
            local_anchor_a,
            local_anchor_b,
            reference_angle,
            frequency_hz,
            damping_ratio,
        } => {
            let Some(b) = b else { return };
            let ra = a.rotation.rotate(local_anchor_a - a.local_center_of_mass);
            let rb = b.rotation.rotate(local_anchor_b - b.local_center_of_mass);

            let k11 =
                a.inv_mass + b.inv_mass + a.inv_inertia * ra.y * ra.y + b.inv_inertia * rb.y * rb.y;
            let k12 = -a.inv_inertia * ra.x * ra.y - b.inv_inertia * rb.x * rb.y;
            let k22 =
                a.inv_mass + b.inv_mass + a.inv_inertia * ra.x * ra.x + b.inv_inertia * rb.x * rb.x;
            let mat = Mat2::from_cols(Vec2::new(k11, k12), Vec2::new(k12, k22));

            let va = a.linear_velocity + Vec2::cross_scalar_left(a.angular_velocity, ra);
            let vb = b.linear_velocity + Vec2::cross_scalar_left(b.angular_velocity, rb);
            let c = (b.world_center_of_mass() + rb) - (a.world_center_of_mass() + ra);
            let bias = c * (0.25 / dt.max(1e-5));
            let impulse = mat.solve(-(vb - va + bias));
            apply_pair_impulse(a, b, ra, rb, impulse);
            joint.impulse_linear += impulse;

            // Angular lock (rigid or compliant bendable weld)
            let inv_i_sum = a.inv_inertia + b.inv_inertia;
            if inv_i_sum > 1e-8 {
                let (gamma, bias_rate) =
                    soft_constraint_params(frequency_hz, damping_ratio, 1.0 / inv_i_sum, dt);
                let c_ang = b.angle - a.angle - reference_angle;
                let c_dot = b.angular_velocity - a.angular_velocity;
                let ang_imp = -(c_dot + c_ang * bias_rate + gamma * joint.impulse_angular)
                    / (inv_i_sum + gamma);
                a.angular_velocity -= a.inv_inertia * ang_imp;
                b.angular_velocity += b.inv_inertia * ang_imp;
                joint.impulse_angular += ang_imp;
            }
        }
        JointKind::Prismatic {
            local_anchor_a,
            local_anchor_b,
            local_axis_a,
            reference_angle,
            enable_limit,
            lower_translation,
            upper_translation,
            enable_motor,
            motor_speed,
            max_motor_force,
        } => {
            let Some(b) = b else { return };
            let ra = a.rotation.rotate(local_anchor_a - a.local_center_of_mass);
            let rb = b.rotation.rotate(local_anchor_b - b.local_center_of_mass);
            let d = (b.world_center_of_mass() + rb) - (a.world_center_of_mass() + ra);
            let axis = a.rotation.rotate(local_axis_a).normalize_or_zero();
            let perp = axis.perp();

            // 1. Constrain motion perpendicular to the axis attached to body A.
            let rxa_p = (d + ra).cross(perp);
            let rxb_p = rb.cross(perp);
            let inv_eff_p = a.inv_mass
                + b.inv_mass
                + a.inv_inertia * rxa_p * rxa_p
                + b.inv_inertia * rxb_p * rxb_p;
            if inv_eff_p > 1e-8 {
                let c_p = d.dot(perp);
                let c_dot_p = axis_velocity(a, b, perp, rxa_p, rxb_p);
                let lambda = -(c_dot_p + 0.25 * c_p / dt.max(1e-5)) / inv_eff_p;
                apply_axis_impulse(a, b, perp, rxa_p, rxb_p, lambda);
                joint.impulse_linear += perp * lambda;
            }

            // 2. Lock relative rotation
            let inv_i_sum = a.inv_inertia + b.inv_inertia;
            if inv_i_sum > 1e-8 {
                let c_ang = b.angle - a.angle - reference_angle;
                let c_dot = b.angular_velocity - a.angular_velocity;
                let ang_imp = -(c_dot + 0.25 * c_ang / dt.max(1e-5)) / inv_i_sum;
                a.angular_velocity -= a.inv_inertia * ang_imp;
                b.angular_velocity += b.inv_inertia * ang_imp;
                joint.impulse_angular += ang_imp;
            }

            // 3. Linear motor & translation limits along axis
            let rxa_a = (d + ra).cross(axis);
            let rxb_a = rb.cross(axis);
            let inv_eff_a = a.inv_mass
                + b.inv_mass
                + a.inv_inertia * rxa_a * rxa_a
                + b.inv_inertia * rxb_a * rxb_a;
            if inv_eff_a > 1e-8 {
                if enable_motor {
                    let c_dot = axis_velocity(a, b, axis, rxa_a, rxb_a) - motor_speed;
                    let max_imp = max_motor_force.max(0.0) * dt;
                    let old = joint.impulse_motor;
                    joint.impulse_motor = (old - c_dot / inv_eff_a).clamp(-max_imp, max_imp);
                    let imp = joint.impulse_motor - old;
                    apply_axis_impulse(a, b, axis, rxa_a, rxb_a, imp);
                    joint.impulse_linear += axis * imp;
                }
                if enable_limit {
                    let translation = d.dot(axis);
                    let c_dot = axis_velocity(a, b, axis, rxa_a, rxb_a);
                    let old = joint.impulse_limit;
                    joint.impulse_limit = limit_impulse(
                        translation,
                        lower_translation,
                        upper_translation,
                        c_dot,
                        inv_eff_a,
                        old,
                        dt,
                    );
                    let impulse = joint.impulse_limit - old;
                    apply_axis_impulse(a, b, axis, rxa_a, rxb_a, impulse);
                    joint.impulse_linear += axis * impulse;
                }
            }
        }
        JointKind::Wheel {
            local_anchor_a,
            local_anchor_b,
            local_axis_a,
            frequency_hz,
            damping_ratio,
            enable_motor,
            motor_speed,
            max_motor_torque,
        } => {
            let Some(b) = b else { return };
            let ra = a.rotation.rotate(local_anchor_a - a.local_center_of_mass);
            let rb = b.rotation.rotate(local_anchor_b - b.local_center_of_mass);
            let d = (b.world_center_of_mass() + rb) - (a.world_center_of_mass() + ra);
            let axis = a.rotation.rotate(local_axis_a).normalize_or_zero();
            let perp = axis.perp();

            // 1. Rigid lateral guide (perpendicular to suspension travel)
            let rxa_p = (d + ra).cross(perp);
            let rxb_p = rb.cross(perp);
            let inv_eff_p = a.inv_mass
                + b.inv_mass
                + a.inv_inertia * rxa_p * rxa_p
                + b.inv_inertia * rxb_p * rxb_p;
            if inv_eff_p > 1e-8 {
                let c_p = d.dot(perp);
                let c_dot_p = axis_velocity(a, b, perp, rxa_p, rxb_p);
                let lambda = -(c_dot_p + 0.3 * c_p / dt.max(1e-5)) / inv_eff_p;
                apply_axis_impulse(a, b, perp, rxa_p, rxb_p, lambda);
                joint.impulse_linear += perp * lambda;
            }

            // 2. Suspension spring along `axis`
            let rxa_s = (d + ra).cross(axis);
            let rxb_s = rb.cross(axis);
            let inv_eff_s = a.inv_mass
                + b.inv_mass
                + a.inv_inertia * rxa_s * rxa_s
                + b.inv_inertia * rxb_s * rxb_s;
            if inv_eff_s > 1e-8 {
                let (gamma, bias_rate) =
                    soft_constraint_params(frequency_hz, damping_ratio, 1.0 / inv_eff_s, dt);
                let c_s = d.dot(axis);
                let c_dot_s = axis_velocity(a, b, axis, rxa_s, rxb_s);
                let lambda = -(c_dot_s + c_s * bias_rate + gamma * joint.impulse_linear.dot(axis))
                    / (inv_eff_s + gamma);
                apply_axis_impulse(a, b, axis, rxa_s, rxb_s, lambda);
                joint.impulse_linear += axis * lambda;
            }

            // 3. Wheel drive motor
            let inv_i_sum = a.inv_inertia + b.inv_inertia;
            if enable_motor && inv_i_sum > 1e-8 {
                let c_dot = b.angular_velocity - a.angular_velocity - motor_speed;
                let max_imp = max_motor_torque.max(0.0) * dt;
                let old = joint.impulse_motor;
                joint.impulse_motor = (old - c_dot / inv_i_sum).clamp(-max_imp, max_imp);
                let imp = joint.impulse_motor - old;
                a.angular_velocity -= a.inv_inertia * imp;
                b.angular_velocity += b.inv_inertia * imp;
            }
        }
    }
}

/// Evaluates break thresholds after the substep's velocity iterations finish.
/// Intermediate linear/angular iterations can temporarily overshoot the final load.
/// Keep the breaking impulses available for diagnostics in later substeps.
pub(crate) fn finalize_joint_velocity(joint: &mut Joint, dt: f32) {
    if joint.broken || !dt.is_finite() || dt <= 0.0 {
        return;
    }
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

#[allow(clippy::too_many_arguments)]
fn solve_point_constraint(
    joint: &mut Joint,
    a: &mut RigidBody,
    b: &mut RigidBody,
    ra: Vec2,
    rb: Vec2,
    dt: f32,
    frequency: f32,
    damping: f32,
) {
    let k11 = a.inv_mass + b.inv_mass + a.inv_inertia * ra.y * ra.y + b.inv_inertia * rb.y * rb.y;
    let k12 = -a.inv_inertia * ra.x * ra.y - b.inv_inertia * rb.x * rb.y;
    let k22 = a.inv_mass + b.inv_mass + a.inv_inertia * ra.x * ra.x + b.inv_inertia * rb.x * rb.x;
    let effective_mass = if k11 + k22 > 1e-8 {
        2.0 / (k11 + k22)
    } else {
        0.0
    };
    let (gamma, bias_rate) = soft_constraint_params(frequency, damping, effective_mass, dt);
    let mass = Mat2::from_cols(Vec2::new(k11 + gamma, k12), Vec2::new(k12, k22 + gamma));
    let velocity = b.linear_velocity + Vec2::cross_scalar_left(b.angular_velocity, rb)
        - a.linear_velocity
        - Vec2::cross_scalar_left(a.angular_velocity, ra);
    let error = b.world_center_of_mass() + rb - a.world_center_of_mass() - ra;
    let impulse = mass.solve(-(velocity + error * bias_rate + joint.impulse_linear * gamma));
    apply_pair_impulse(a, b, ra, rb, impulse);
    joint.impulse_linear += impulse;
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

/// Projects the free relative speed into the interval allowed by both limits.
/// Interior bounds are predictive; penetrated bounds use gradual stabilization.
/// Removing the old impulse before projection permits proper unilateral release.
#[inline]
fn limit_impulse(
    coordinate: f32,
    lower: f32,
    upper: f32,
    speed: f32,
    inverse_mass: f32,
    old_impulse: f32,
    dt: f32,
) -> f32 {
    if !lower.is_finite() || !upper.is_finite() {
        return 0.0;
    }
    let (lower, upper) = (lower.min(upper), lower.max(upper));
    let lower_error = lower - coordinate;
    let upper_error = upper - coordinate;
    let (min_speed, max_speed) = if lower == upper {
        let speed = 0.25 * lower_error / dt;
        (speed, speed)
    } else {
        (
            lower_error * if lower_error > 0.0 { 0.25 } else { 1.0 } / dt,
            upper_error * if upper_error < 0.0 { 0.25 } else { 1.0 } / dt,
        )
    };
    let free_speed = speed - inverse_mass * old_impulse;
    (free_speed.clamp(min_speed, max_speed) - free_speed) / inverse_mass
}

#[cfg(test)]
#[path = "constraint_tests.rs"]
mod tests;
