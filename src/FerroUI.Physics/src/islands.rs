//! Reusable union-find scratch for coherent sleeping and immediate constraint wake propagation.

use crate::{
    body::{BodyHandle, RigidBody},
    joints::{Joint, JointKind},
    narrowphase::ContactManifold,
};

const NONE: usize = usize::MAX;

#[derive(Default)]
pub(crate) struct IslandScratch {
    parents: Vec<usize>,
    ranks: Vec<u8>,
    awake: Vec<bool>,
    driven: Vec<bool>,
    sleep_time: Vec<f32>,
}

impl IslandScratch {
    fn root(&mut self, mut i: usize) -> usize {
        while self.parents[i] != i {
            self.parents[i] = self.parents[self.parents[i]];
            i = self.parents[i];
        }
        i
    }

    fn dynamic_index(bodies: &[Option<RigidBody>], handle: BodyHandle) -> Option<usize> {
        bodies
            .get(handle.index())
            .and_then(Option::as_ref)
            .filter(|body| body.handle == handle && body.is_dynamic())
            .map(|_| handle.index())
    }

    fn join(&mut self, bodies: &[Option<RigidBody>], a: BodyHandle, b: BodyHandle) {
        let (Some(a), Some(b)) = (
            Self::dynamic_index(bodies, a),
            Self::dynamic_index(bodies, b),
        ) else {
            return;
        };
        let (mut a, mut b) = (self.root(a), self.root(b));
        if a == b {
            return;
        }
        if self.ranks[a] < self.ranks[b] {
            std::mem::swap(&mut a, &mut b);
        }
        self.parents[b] = a;
        if self.ranks[a] == self.ranks[b] {
            self.ranks[a] += 1;
        }
    }

    fn mark_anchor(
        &mut self,
        bodies: &[Option<RigidBody>],
        changed: &[bool],
        a: BodyHandle,
        b: BodyHandle,
    ) {
        let Some(a) = Self::dynamic_index(bodies, a) else {
            return;
        };
        let Some(b) = bodies
            .get(b.index())
            .and_then(Option::as_ref)
            .filter(|body| body.handle == b)
        else {
            return;
        };
        if !b.is_dynamic()
            && (b.linear_velocity.length_squared() > 0.0
                || b.angular_velocity != 0.0
                || changed.get(b.handle.index()).copied().unwrap_or(false))
        {
            let root = self.root(a);
            self.driven[root] = true;
        }
    }

    pub fn rebuild(
        &mut self,
        bodies: &[Option<RigidBody>],
        contacts: &[ContactManifold],
        joints: &[Option<Joint>],
        changed: &[bool],
    ) {
        let count = bodies.len();
        self.parents.resize(count, NONE);
        self.ranks.resize(count, 0);
        self.ranks.fill(0);
        self.awake.resize(count, false);
        self.awake.fill(false);
        self.driven.resize(count, false);
        self.driven.fill(false);
        self.sleep_time.resize(count, f32::INFINITY);
        self.sleep_time.fill(f32::INFINITY);
        for (i, body) in bodies.iter().enumerate() {
            self.parents[i] = if body.as_ref().is_some_and(RigidBody::is_dynamic) {
                i
            } else {
                NONE
            };
        }
        for contact in contacts.iter().filter(|c| !c.is_sensor) {
            self.join(bodies, contact.body_a, contact.body_b);
        }
        for joint in joints.iter().flatten().filter(|j| !j.broken) {
            let [a, b] = joint.endpoints();
            self.join(bodies, a, b);
        }
        for contact in contacts.iter().filter(|c| !c.is_sensor) {
            self.mark_anchor(bodies, changed, contact.body_a, contact.body_b);
            self.mark_anchor(bodies, changed, contact.body_b, contact.body_a);
        }
        for joint in joints.iter().flatten().filter(|j| !j.broken) {
            let [a, b] = joint.endpoints();
            self.mark_anchor(bodies, changed, a, b);
            self.mark_anchor(bodies, changed, b, a);
            let driven = match joint.kind {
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
                } => enable_motor && motor_speed != 0.0 && max_motor_torque > 0.0,
                JointKind::Prismatic {
                    enable_motor,
                    motor_speed,
                    max_motor_force,
                    ..
                } => enable_motor && motor_speed != 0.0 && max_motor_force > 0.0,
                _ => false,
            };
            if driven {
                for handle in joint.endpoints() {
                    if let Some(i) = Self::dynamic_index(bodies, handle) {
                        let root = self.root(i);
                        self.driven[root] = true;
                    }
                }
            }
        }
        for (i, body) in bodies.iter().enumerate() {
            if let Some(body) = body.as_ref().filter(|b| b.is_dynamic()) {
                let root = self.root(i);
                self.awake[root] |= !body.is_sleeping || !body.can_sleep;
                self.driven[root] |= !body.can_sleep;
            }
        }
    }

    pub fn wake(&mut self, bodies: &mut [Option<RigidBody>]) {
        for (i, body) in bodies.iter_mut().enumerate() {
            let Some(body) = body.as_mut().filter(|b| b.is_dynamic()) else {
                continue;
            };
            let root = self.root(i);
            if body.is_sleeping && (self.awake[root] || self.driven[root]) {
                body.wake_up();
            }
        }
    }

    pub fn sleep(
        &mut self,
        bodies: &mut [Option<RigidBody>],
        dt: f32,
        linear_threshold: f32,
        angular_threshold: f32,
        time_threshold: f32,
    ) {
        let linear_sq = linear_threshold * linear_threshold;
        for (i, body) in bodies.iter_mut().enumerate() {
            let Some(body) = body.as_mut().filter(|b| b.is_dynamic()) else {
                continue;
            };
            let root = self.root(i);
            if self.driven[root]
                || body.linear_velocity.length_squared() >= linear_sq
                || body.angular_velocity.abs() >= angular_threshold
            {
                body.sleep_time = 0.0;
            } else if !body.is_sleeping {
                body.sleep_time += dt;
            }
            self.sleep_time[root] = self.sleep_time[root].min(body.sleep_time);
        }
        for (i, body) in bodies.iter_mut().enumerate() {
            let Some(body) = body.as_mut().filter(|b| b.is_dynamic()) else {
                continue;
            };
            let root = self.root(i);
            if !self.driven[root] && self.sleep_time[root] >= time_threshold {
                body.put_to_sleep();
            }
        }
    }
}
