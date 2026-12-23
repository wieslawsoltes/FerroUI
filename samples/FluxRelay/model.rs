//! Renderer-independent Flux Relay gameplay. The physics world is authoritative:
//! receiver trigger events award deliveries and real contacts change trajectories.
//! Stable render slots let UI controls survive the whole room without per-frame
//! construction, reconciliation or layout writes.

pub use crate::levels::{FieldKind, Gravity};
use crate::levels::{LevelSpec, LEVELS, LEVEL_COUNT, WORLD_HEIGHT, WORLD_WIDTH};
use ferroui_physics::prelude::*;

pub const FIXED_DT: f32 = 1.0 / 120.0;
pub const MIN_AIM: f32 = -65.0;
pub const MAX_AIM: f32 = 35.0;
pub const MIN_POWER: f32 = 4.0;
pub const MAX_POWER: f32 = 14.0;
pub const CAPSULE_SIZE: f32 = 0.62;
pub const MAX_CAPSULES: usize = 12;
pub const RECEIVER_ID: u32 = 10;
pub const ROTOR_ID: u32 = 70;
const CAPSULE_ID: u32 = 100;
const SOLID_LAYER: u32 = 1;
const CAPSULE_LAYER: u32 = 2;
const SENSOR_LAYER: u32 = 4;
const LAUNCH_COOLDOWN: f32 = 0.35;
const CAPSULE_LIFETIME: f32 = 12.0;
const MAX_FRAME_DT: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready,
    Running,
    Paused,
    Won,
    Lost,
}

impl Phase {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ready => "Ready",
            Self::Running => "In flight",
            Self::Paused => "Paused",
            Self::Won => "Relay complete",
            Self::Lost => "Try another route",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityKind {
    Capsule,
    Platform,
    Bumper,
    Rotor,
    Receiver,
}

#[derive(Clone, Copy, Debug)]
pub struct EntityView {
    pub id: u32,
    pub kind: EntityKind,
    /// Centre position and full local dimensions, in metres.
    pub position: Vec2,
    pub size: Vec2,
    pub angle: f32,
    pub label: &'static str,
    pub active: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct FieldView {
    pub id: usize,
    pub position: Vec2,
    pub radius: f32,
    pub enabled: bool,
    pub kind: FieldKind,
    pub label: &'static str,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LevelRecord {
    pub completed: bool,
    pub best_score: u32,
    pub stars: u8,
}

#[derive(Clone, Copy)]
struct Binding {
    body: Option<BodyHandle>,
    view: usize,
}

#[derive(Clone, Copy)]
struct Capsule {
    body: Option<BodyHandle>,
    view: usize,
    age: f32,
}

/// A complete campaign session. No FerroUI objects or renderer types are held.
pub struct Game {
    world: PhysicsWorld,
    level_index: usize,
    phase: Phase,
    resume_phase: Phase,
    aim: f32,
    power: f32,
    gravity: Gravity,
    launched: u32,
    delivered: u32,
    pulses_used: u32,
    score: u32,
    stars: u8,
    elapsed: f32,
    accumulator: f64,
    cooldown: f32,
    step_count: u64,
    collision_count: u32,
    ccd_count: u32,
    receiver: BodyHandle,
    entities: Vec<EntityView>,
    bindings: Vec<Binding>,
    capsules: Vec<Capsule>,
    fields: Vec<FieldView>,
    records: [LevelRecord; LEVEL_COUNT],
    highest_unlocked: usize,
    revision: u64,
    message: &'static str,
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

impl Game {
    pub fn new() -> Self {
        let mut game = Self {
            world: PhysicsWorld::new(Vec2::ZERO),
            level_index: 0,
            phase: Phase::Ready,
            resume_phase: Phase::Ready,
            aim: 0.0,
            power: 0.0,
            gravity: Gravity::Down,
            launched: 0,
            delivered: 0,
            pulses_used: 0,
            score: 0,
            stars: 0,
            elapsed: 0.0,
            accumulator: 0.0,
            cooldown: 0.0,
            step_count: 0,
            collision_count: 0,
            ccd_count: 0,
            receiver: BodyHandle::INVALID,
            entities: Vec::with_capacity(32),
            bindings: Vec::with_capacity(16),
            capsules: Vec::with_capacity(MAX_CAPSULES),
            fields: Vec::with_capacity(4),
            records: [LevelRecord::default(); LEVEL_COUNT],
            highest_unlocked: 0,
            revision: 0,
            message:
                "Choose an angle and launch. The starting settings deliver your first capsule.",
        };
        game.reset_room();
        game
    }

    pub fn level(&self) -> &'static LevelSpec {
        &LEVELS[self.level_index]
    }
    pub fn level_index(&self) -> usize {
        self.level_index
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn aim(&self) -> f32 {
        self.aim
    }
    pub fn power(&self) -> f32 {
        self.power
    }
    pub fn gravity(&self) -> Gravity {
        self.gravity
    }
    pub fn score(&self) -> u32 {
        self.score
    }
    pub fn stars(&self) -> u8 {
        self.stars
    }
    pub fn launched(&self) -> u32 {
        self.launched
    }
    pub fn delivered(&self) -> u32 {
        self.delivered
    }
    pub fn goal(&self) -> u32 {
        self.level().goal
    }
    pub fn launches_remaining(&self) -> u32 {
        self.level().launch_limit.saturating_sub(self.launched)
    }
    pub fn pulses_remaining(&self) -> u32 {
        self.level().pulse_limit.saturating_sub(self.pulses_used)
    }
    pub fn elapsed(&self) -> f32 {
        self.elapsed
    }
    pub fn step_count(&self) -> u64 {
        self.step_count
    }
    pub fn collision_count(&self) -> u32 {
        self.collision_count
    }
    pub fn ccd_count(&self) -> u32 {
        self.ccd_count
    }
    pub fn telemetry(&self) -> StepStats {
        self.world.last_stats()
    }
    pub fn message(&self) -> &'static str {
        self.message
    }
    pub fn highest_unlocked(&self) -> usize {
        self.highest_unlocked
    }
    pub fn records(&self) -> &[LevelRecord; LEVEL_COUNT] {
        &self.records
    }
    pub fn entities(&self) -> &[EntityView] {
        &self.entities
    }
    pub fn fields(&self) -> &[FieldView] {
        &self.fields
    }
    /// Changes only when a room is reconstructed, so UI can reconcile once.
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn active_capsules(&self) -> usize {
        self.capsules
            .iter()
            .filter(|capsule| capsule.body.is_some())
            .count()
    }
    pub fn can_launch(&self) -> bool {
        matches!(self.phase, Phase::Ready | Phase::Running)
            && self.launches_remaining() > 0
            && self.cooldown <= 0.0
    }

    /// Completed rooms remain replayable. Campaign records survive every retry.
    pub fn load_level(&mut self, index: usize) -> bool {
        if index >= LEVEL_COUNT || index > self.highest_unlocked {
            return false;
        }
        self.level_index = index;
        self.reset_room();
        true
    }

    pub fn restart(&mut self) {
        self.reset_room();
    }

    pub fn next_level(&mut self) -> bool {
        if self.phase != Phase::Won || self.level_index + 1 >= LEVEL_COUNT {
            return false;
        }
        self.load_level(self.level_index + 1)
    }

    pub fn set_aim(&mut self, degrees: f32) {
        if degrees.is_finite() && !matches!(self.phase, Phase::Won | Phase::Lost) {
            self.aim = degrees.clamp(MIN_AIM, MAX_AIM);
        }
    }

    pub fn set_power(&mut self, metres_per_second: f32) {
        if metres_per_second.is_finite() && !matches!(self.phase, Phase::Won | Phase::Lost) {
            self.power = metres_per_second.clamp(MIN_POWER, MAX_POWER);
        }
    }

    pub fn set_gravity(&mut self, gravity: Gravity) {
        if self.gravity == gravity || matches!(self.phase, Phase::Won | Phase::Lost) {
            return;
        }
        self.gravity = gravity;
        self.world.gravity = gravity.vector(self.level().gravity_strength);
        self.world.wake_all();
        self.message = "Gravity changed. Capsules now fall in the new direction.";
    }

    pub fn toggle_field(&mut self, id: usize) -> bool {
        if matches!(self.phase, Phase::Won | Phase::Lost) {
            return false;
        }
        let Some(field) = self.fields.get_mut(id) else {
            return false;
        };
        field.enabled = !field.enabled;
        self.message = if field.enabled {
            "Field enabled. Capsules bend their route when they pass through its range."
        } else {
            "Field disabled. Momentum carries the capsules onward."
        };
        self.rebuild_fields();
        true
    }

    pub fn launch(&mut self) -> bool {
        if !self.can_launch() {
            return false;
        }
        let slot = self.launched as usize;
        let launcher = self.level().launcher;
        let direction = Vec2::new(self.aim.to_radians().cos(), self.aim.to_radians().sin());
        let body = self.world.add_body(
            BodyBuilder::dynamic(Shape2D::Circle {
                radius: CAPSULE_SIZE * 0.5,
            })
            .position(launcher)
            .linear_velocity(direction * self.power)
            .angular_velocity(-1.3)
            .mass(1.0)
            .restitution(0.48)
            .friction(0.22)
            .linear_damping(0.0)
            .angular_damping(0.08)
            .bullet(true)
            .filter(CollisionFilter {
                membership: CAPSULE_LAYER,
                mask: SOLID_LAYER | CAPSULE_LAYER | SENSOR_LAYER,
                group_index: 0,
            })
            .user_data((CAPSULE_ID + slot as u32) as u64),
        );
        let capsule = &mut self.capsules[slot];
        capsule.body = Some(body);
        capsule.age = 0.0;
        self.entities[capsule.view].position = launcher;
        self.entities[capsule.view].angle = 0.0;
        self.entities[capsule.view].active = true;
        self.launched += 1;
        self.cooldown = LAUNCH_COOLDOWN;
        self.phase = Phase::Running;
        self.resume_phase = Phase::Running;
        self.message = "Capsule launched. Toggle fields or gravity while it flies.";
        true
    }

    /// A limited impulse acts on all flying capsules. It never moves a body by
    /// editing position and therefore still respects contacts, CCD and gates.
    pub fn pulse(&mut self) -> bool {
        if self.phase != Phase::Running
            || self.pulses_remaining() == 0
            || self.active_capsules() == 0
        {
            return false;
        }
        for capsule in &self.capsules {
            if let Some(body) = capsule.body.and_then(|handle| self.world.body_mut(handle)) {
                body.apply_impulse(Vec2::new(3.2, -2.8) * body.mass);
            }
        }
        self.pulses_used += 1;
        self.message = "Pulse released: a rightward lift impulse rescued the flight.";
        true
    }

    pub fn toggle_pause(&mut self) {
        match self.phase {
            Phase::Ready | Phase::Running => {
                self.resume_phase = self.phase;
                self.phase = Phase::Paused;
                self.accumulator = 0.0;
                self.message = "Paused. Adjust the machine, then resume when ready.";
            }
            Phase::Paused => {
                self.phase = self.resume_phase;
                self.message = "Resumed. The relay keeps its momentum.";
            }
            Phase::Won | Phase::Lost => {}
        }
    }

    /// Accumulates bounded wall time and advances at 120 Hz. Paused, idle and
    /// terminal rooms consume no time and carry no delayed simulation debt.
    pub fn advance(&mut self, seconds: f32) -> u32 {
        if self.phase != Phase::Running || !seconds.is_finite() || seconds <= 0.0 {
            return 0;
        }
        self.accumulator += seconds.min(MAX_FRAME_DT) as f64;
        let fixed = FIXED_DT as f64;
        let mut steps = 0;
        while self.accumulator + 1.0e-10 >= fixed && steps < 30 {
            self.accumulator -= fixed;
            self.step();
            steps += 1;
            if self.phase != Phase::Running {
                self.accumulator = 0.0;
                break;
            }
        }
        self.update_views();
        steps
    }

    fn reset_room(&mut self) {
        let level = self.level();
        assert!(level.launch_limit as usize <= MAX_CAPSULES);
        self.world.clear();
        self.world.gravity = Gravity::Down.vector(level.gravity_strength);
        self.world.config = SolverConfig::game_default();
        self.phase = Phase::Ready;
        self.resume_phase = Phase::Ready;
        self.aim = level.default_aim;
        self.power = level.default_power;
        self.gravity = Gravity::Down;
        self.launched = 0;
        self.delivered = 0;
        self.pulses_used = 0;
        self.score = 0;
        self.stars = 0;
        self.elapsed = 0.0;
        self.accumulator = 0.0;
        self.cooldown = 0.0;
        self.step_count = 0;
        self.collision_count = 0;
        self.ccd_count = 0;
        self.entities.clear();
        self.bindings.clear();
        self.capsules.clear();
        self.fields.clear();
        self.revision = self.revision.wrapping_add(1);
        self.message = level.hint;

        for (id, position, size) in [
            (1, Vec2::new(9.0, 9.75), Vec2::new(18.0, 0.5)),
            (2, Vec2::new(0.15, 5.0), Vec2::new(0.3, 10.0)),
            (3, Vec2::new(17.85, 5.0), Vec2::new(0.3, 10.0)),
            (4, Vec2::new(9.0, 0.15), Vec2::new(18.0, 0.3)),
        ] {
            self.add_platform(id, position, size, 0.0, "");
        }
        for (index, platform) in level.platforms.iter().enumerate() {
            self.add_platform(
                20 + index as u32,
                platform.position,
                platform.size,
                platform.angle,
                platform.label,
            );
        }
        for (index, bumper) in level.bumpers.iter().enumerate() {
            let body = self.world.add_body(
                BodyBuilder::static_body(Shape2D::Circle {
                    radius: bumper.radius,
                })
                .position(bumper.position)
                .restitution(0.95)
                .friction(0.05)
                .filter(solid_filter()),
            );
            self.add_bound_view(
                body,
                EntityView {
                    id: 40 + index as u32,
                    kind: EntityKind::Bumper,
                    position: bumper.position,
                    size: Vec2::splat(bumper.radius * 2.0),
                    angle: 0.0,
                    label: "BOUNCE",
                    active: true,
                },
            );
        }

        self.receiver = self.world.add_body(
            BodyBuilder::static_body(Shape2D::Box {
                half_extents: level.receiver_size * 0.5,
            })
            .position(level.receiver)
            .sensor(true)
            .filter(CollisionFilter {
                membership: SENSOR_LAYER,
                mask: CAPSULE_LAYER,
                group_index: 0,
            }),
        );
        self.add_bound_view(
            self.receiver,
            EntityView {
                id: RECEIVER_ID,
                kind: EntityKind::Receiver,
                position: level.receiver,
                size: level.receiver_size,
                angle: 0.0,
                label: "RECEIVER",
                active: true,
            },
        );

        if let Some(rotor) = level.rotor {
            let anchor = self.world.add_body(
                BodyBuilder::static_body(Shape2D::Circle { radius: 0.12 })
                    .position(rotor.pivot)
                    .filter(CollisionFilter {
                        membership: 0,
                        mask: 0,
                        group_index: 0,
                    }),
            );
            let half = rotor.length * 0.5;
            let position =
                rotor.pivot + Rot2::from_radians(rotor.angle).rotate(Vec2::new(0.0, half));
            let body = self.world.add_body(
                BodyBuilder::dynamic(Shape2D::Box {
                    half_extents: Vec2::new(0.17, half),
                })
                .position(position)
                .angle(rotor.angle)
                .mass(2.0)
                .friction(0.25)
                .restitution(0.25)
                .angular_damping(0.1)
                .filter(solid_filter()),
            );
            let mut joint = Joint::revolute(anchor, body, Vec2::ZERO, Vec2::new(0.0, -half));
            if let JointKind::Revolute {
                enable_motor,
                motor_speed,
                max_motor_torque,
                ..
            } = &mut joint.kind
            {
                *enable_motor = true;
                *motor_speed = rotor.motor_speed;
                *max_motor_torque = 9.0;
            }
            self.world.add_joint(joint);
            self.add_bound_view(
                body,
                EntityView {
                    id: ROTOR_ID,
                    kind: EntityKind::Rotor,
                    position,
                    size: Vec2::new(0.34, rotor.length),
                    angle: rotor.angle,
                    label: "GATE",
                    active: true,
                },
            );
            // The fixed pivot is a real control, too; it has no contact mask.
            self.add_bound_view(
                anchor,
                EntityView {
                    id: ROTOR_ID + 1,
                    kind: EntityKind::Bumper,
                    position: rotor.pivot,
                    size: Vec2::splat(0.38),
                    angle: 0.0,
                    label: "",
                    active: true,
                },
            );
        }

        for (id, field) in level.fields.iter().enumerate() {
            self.fields.push(FieldView {
                id,
                position: field.position,
                radius: field.radius,
                enabled: field.enabled,
                kind: field.kind,
                label: field.label,
            });
        }
        self.rebuild_fields();
        for index in 0..level.launch_limit as usize {
            let view = self.entities.len();
            self.entities.push(EntityView {
                id: CAPSULE_ID + index as u32,
                kind: EntityKind::Capsule,
                position: level.launcher,
                size: Vec2::splat(CAPSULE_SIZE),
                angle: 0.0,
                label: "◆",
                active: false,
            });
            self.capsules.push(Capsule {
                body: None,
                view,
                age: 0.0,
            });
        }
    }

    fn add_platform(
        &mut self,
        id: u32,
        position: Vec2,
        size: Vec2,
        angle: f32,
        label: &'static str,
    ) {
        let body = self.world.add_body(
            BodyBuilder::static_body(Shape2D::Box {
                half_extents: size * 0.5,
            })
            .position(position)
            .angle(angle)
            .friction(0.3)
            .restitution(0.25)
            .filter(solid_filter()),
        );
        self.add_bound_view(
            body,
            EntityView {
                id,
                kind: EntityKind::Platform,
                position,
                size,
                angle,
                label,
                active: true,
            },
        );
    }

    fn add_bound_view(&mut self, body: BodyHandle, view: EntityView) {
        self.bindings.push(Binding {
            body: Some(body),
            view: self.entities.len(),
        });
        self.entities.push(view);
    }

    fn rebuild_fields(&mut self) {
        self.world.clear_force_fields();
        for (view, spec) in self.fields.iter().zip(self.level().fields) {
            if !view.enabled {
                continue;
            }
            let field = match spec.kind {
                FieldKind::Attract | FieldKind::Repel => ForceField::Radial {
                    center: spec.position,
                    strength: if spec.kind == FieldKind::Repel {
                        -spec.strength
                    } else {
                        spec.strength
                    },
                    radius: spec.radius,
                    falloff_power: 1.0,
                },
                FieldKind::Wind => ForceField::Wind {
                    acceleration: spec.acceleration,
                    region: Some(Aabb2::new(
                        spec.position - Vec2::splat(spec.radius),
                        spec.position + Vec2::splat(spec.radius),
                    )),
                },
            };
            self.world.add_force_field(field);
        }
        self.world.wake_all();
    }

    fn step(&mut self) {
        self.elapsed += FIXED_DT;
        self.step_count += 1;
        self.cooldown = (self.cooldown - FIXED_DT).max(0.0);
        let stats = self.world.step(FIXED_DT);
        self.ccd_count = self.ccd_count.saturating_add(stats.ccd_events as u32);
        self.collision_count = self.collision_count.saturating_add(
            self.world
                .collision_events()
                .iter()
                .filter(|event| matches!(event, CollisionEvent::Started { .. }))
                .count() as u32,
        );

        // A fixed bitset defers body removal until after trigger iteration and
        // prevents an overlap from awarding the same capsule more than once.
        let mut delivered = 0_u16;
        for event in self.world.trigger_events() {
            if let TriggerEvent::Entered { sensor, other } = *event {
                if sensor != self.receiver {
                    continue;
                }
                if let Some(index) = self
                    .capsules
                    .iter()
                    .position(|capsule| capsule.body == Some(other))
                {
                    delivered |= 1 << index;
                }
            }
        }
        for index in 0..self.capsules.len() {
            let Some(handle) = self.capsules[index].body else {
                continue;
            };
            self.capsules[index].age += FIXED_DT;
            let expired = self.world.body(handle).is_none_or(|body| {
                !body.position.is_finite()
                    || !body.linear_velocity.is_finite()
                    || body.position.x < -1.0
                    || body.position.x > WORLD_WIDTH + 1.0
                    || body.position.y < -1.0
                    || body.position.y > WORLD_HEIGHT + 1.0
                    || self.capsules[index].age >= CAPSULE_LIFETIME
            });
            if delivered & (1 << index) != 0 {
                self.retire_capsule(index);
                // Several capsules may enter in one tick. Retire each body,
                // but only award energy still needed by this room.
                if self.delivered < self.goal() {
                    self.delivered += 1;
                    self.score += 100;
                }
                self.message =
                    "Delivered. The relay is charging; send the next capsule when ready.";
            } else if expired {
                self.retire_capsule(index);
                self.message = "Capsule recycled. Adjust the route and use a remaining launch.";
            }
        }
        if self.delivered >= self.goal() {
            self.finish();
        } else if self.active_capsules() == 0 {
            if self.launches_remaining() == 0 {
                self.phase = Phase::Lost;
                self.message = "No launches remain. Retry the room with a different route.";
            } else {
                self.phase = Phase::Ready;
                self.cooldown = 0.0;
            }
        }
    }

    fn retire_capsule(&mut self, index: usize) {
        let capsule = &mut self.capsules[index];
        if let Some(body) = capsule.body.take() {
            self.world.remove_body(body);
        }
        self.entities[capsule.view].active = false;
    }

    fn finish(&mut self) {
        self.phase = Phase::Won;
        self.stars = if self.launched == self.goal() && self.pulses_used == 0 {
            3
        } else if self.launched <= self.goal() + 1 {
            2
        } else {
            1
        };
        self.score += self.launches_remaining() * 75
            + self.pulses_remaining() * 40
            + (300.0 - self.elapsed * 8.0).max(0.0) as u32;
        let record = &mut self.records[self.level_index];
        record.completed = true;
        record.best_score = record.best_score.max(self.score);
        record.stars = record.stars.max(self.stars);
        self.highest_unlocked = self
            .highest_unlocked
            .max((self.level_index + 1).min(LEVEL_COUNT - 1));
        self.message = if self.level_index + 1 == LEVEL_COUNT {
            "Campaign complete. Replay any room to improve your score and medals."
        } else {
            "Relay complete. The next chamber is unlocked; replay any completed room for a better medal."
        };
    }

    fn update_views(&mut self) {
        for binding in &self.bindings {
            if let Some(body) = binding.body.and_then(|handle| self.world.body(handle)) {
                let view = &mut self.entities[binding.view];
                view.position = body.position;
                view.angle = body.angle;
            }
        }
        for capsule in &self.capsules {
            if let Some(body) = capsule.body.and_then(|handle| self.world.body(handle)) {
                let view = &mut self.entities[capsule.view];
                view.position = body.position;
                view.angle = body.angle;
            }
        }
    }
}

fn solid_filter() -> CollisionFilter {
    CollisionFilter {
        membership: SOLID_LAYER,
        mask: SOLID_LAYER | CAPSULE_LAYER,
        group_index: 0,
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
