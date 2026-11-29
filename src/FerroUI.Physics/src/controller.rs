//! Kinematic 2D character controller (`CharacterController2D`) with swept move-and-slide,
//! slope classification, coyote time, jump buffering, and dynamic rigid-body pushing.

use crate::body::BodyHandle;
use crate::material::CollisionFilter;
use crate::math::{Transform2D, Vec2};
use crate::narrowphase::collide_shapes;
use crate::shapes::Shape2D;
use crate::world::PhysicsWorld;
use smallvec::SmallVec;

/// Output of a single [`CharacterController2D::move_and_slide`] call.
#[derive(Clone, Copy, Debug, Default)]
pub struct CharacterMoveResult {
    pub position: Vec2,
    pub velocity: Vec2,
    pub is_grounded: bool,
    pub is_on_wall: bool,
    pub is_on_ceiling: bool,
    pub ground_normal: Vec2,
    pub slope_angle_radians: f32,
    pub hit_count: usize,
}

/// Production-ready 2D game character controller with swept slide-and-collide, slope limits,
/// coyote-time / jump-buffer ergonomics, and impulse transfer onto dynamic boxes.
#[derive(Clone, Debug)]
pub struct CharacterController2D {
    pub shape: Shape2D,
    pub position: Vec2,
    pub velocity: Vec2,
    /// Maximum walkable slope angle in radians (default ~48 degrees).
    pub max_slope_radians: f32,
    /// Small collision skin margin to prevent sticking on acute corners.
    pub skin_width: f32,
    /// Impulse multiplier applied when pushing dynamic rigid bodies.
    pub push_strength: f32,
    pub filter: CollisionFilter,
    /// Coyote time remaining (seconds after walking off a ledge where jump is still allowed).
    pub coyote_timer: f32,
    pub coyote_duration: f32,
    /// Jump buffer remaining (seconds a pressed jump stays queued before landing).
    pub jump_buffer_timer: f32,
    pub jump_buffer_duration: f32,
    pub last_result: CharacterMoveResult,
}

impl CharacterController2D {
    pub fn new(shape: Shape2D, position: Vec2) -> Self {
        Self {
            shape,
            position,
            velocity: Vec2::ZERO,
            max_slope_radians: 48.0_f32.to_radians(),
            skin_width: 0.015,
            push_strength: 1.6,
            filter: CollisionFilter::ALL,
            coyote_timer: 0.0,
            coyote_duration: 0.12,
            jump_buffer_timer: 0.0,
            jump_buffer_duration: 0.12,
            last_result: CharacterMoveResult {
                position,
                ..Default::default()
            },
        }
    }

    /// Queues a jump request (honored immediately if grounded/in coyote time, or upon landing within jump buffer).
    pub fn request_jump(&mut self) {
        self.jump_buffer_timer = if self.jump_buffer_duration.is_finite() {
            self.jump_buffer_duration.max(0.0)
        } else {
            0.0
        };
    }

    /// Consumes a buffered jump if currently allowed and returns `true` when jump fired.
    pub fn try_consume_jump(&mut self, jump_speed: f32) -> bool {
        if jump_speed.is_finite()
            && jump_speed != 0.0
            && self.jump_buffer_timer > 0.0
            && self.coyote_timer > 0.0
        {
            self.velocity.y = -jump_speed.abs();
            self.coyote_timer = 0.0;
            self.jump_buffer_timer = 0.0;
            self.last_result.is_grounded = false;
            self.last_result.velocity = self.velocity;
            true
        } else {
            false
        }
    }

    /// Sweeps and slides the character through `world` over `dt` seconds, resolving slopes,
    /// walls, ceilings, and pushing dynamic rigid bodies it walks into.
    pub fn move_and_slide(
        &mut self,
        world: &mut PhysicsWorld,
        dt: f32,
        ignore_body: Option<BodyHandle>,
    ) -> CharacterMoveResult {
        if !dt.is_finite()
            || dt <= 0.0
            || !self.position.x.is_finite()
            || !self.position.y.is_finite()
            || !self.velocity.x.is_finite()
            || !self.velocity.y.is_finite()
            || !(self.velocity * dt).length_squared().is_finite()
        {
            return self.last_result;
        }
        self.jump_buffer_timer = (self.jump_buffer_timer - dt).max(0.0);

        let mut result = CharacterMoveResult {
            position: self.position,
            velocity: self.velocity,
            ground_normal: Vec2::new(0.0, -1.0),
            ..Default::default()
        };

        let mut remaining_disp = self.velocity * dt;
        let max_cos_slope = if self.max_slope_radians.is_finite() {
            self.max_slope_radians
                .clamp(0.0, std::f32::consts::FRAC_PI_2)
                .cos()
        } else {
            48.0_f32.to_radians().cos()
        };
        let skin = if self.skin_width.is_finite() {
            self.skin_width.max(0.0)
        } else {
            0.015
        };
        let push_strength = if self.push_strength.is_finite() {
            self.push_strength.max(0.0)
        } else {
            0.0
        };

        for _slide in 0..4 {
            let step_len = remaining_disp.length();
            if step_len < 1e-5 {
                break;
            }
            let dir = remaining_disp / step_len;

            if let Some(hit) = world.shape_cast(
                &self.shape,
                Transform2D::from_position(self.position),
                dir,
                step_len + skin,
                self.filter,
                ignore_body,
            ) {
                let advance = (hit.toi - skin).max(0.0).min(step_len);
                self.position += dir * advance;
                result.hit_count += 1;

                classify_surface(&mut result, hit.normal, max_cos_slope);

                // Transfer push impulse to dynamic bodies
                let vn = self.velocity.dot(hit.normal);
                if vn < 0.0 {
                    if let Some(body) = world.body_mut(hit.body) {
                        if body.is_dynamic() {
                            let closing_speed = -(self.velocity
                                - body.velocity_at_world_point(hit.point))
                            .dot(hit.normal)
                            .min(0.0);
                            body.apply_impulse_at_point(
                                -hit.normal * (closing_speed * push_strength * body.mass.min(3.0)),
                                hit.point,
                            );
                        }
                    }
                    // Slide velocity along surface plane
                    self.velocity -= hit.normal * vn;
                }

                let leftover = (step_len - advance).max(0.0);
                let rem_vec = dir * leftover;
                remaining_disp = rem_vec - hit.normal * rem_vec.dot(hit.normal).min(0.0);
            } else {
                self.position += remaining_disp;
                break;
            }
        }

        // Moving bodies can overlap a character before its sweep starts.
        // Re-query after corrections so a correction into an adjacent obstacle
        // is resolved too. Typical contacts stay entirely in inline storage.
        let mut candidates = SmallVec::<[BodyHandle; 16]>::new();
        for _ in 0..4 {
            candidates.clear();
            let query_aabb = self
                .shape
                .compute_aabb(Transform2D::from_position(self.position))
                .expanded(skin.max(1e-4));
            world.aabb_query_visit(query_aabb, self.filter, |handle| candidates.push(handle));
            let mut corrected = false;
            for &handle in &candidates {
                if Some(handle) == ignore_body {
                    continue;
                }
                let Some(body) = world.body(handle) else {
                    continue;
                };
                if body.is_sensor {
                    continue;
                }
                if let Some(manifold) = collide_shapes(
                    BodyHandle::INVALID,
                    &self.shape,
                    Transform2D::from_position(self.position),
                    handle,
                    &body.shape,
                    body.transform(),
                ) {
                    let depth = manifold
                        .points
                        .iter()
                        .map(|point| point.depth)
                        .fold(0.0_f32, f32::max);
                    let outward = -manifold.normal;
                    if depth > 0.0 {
                        self.position += outward * depth;
                        self.velocity -= outward * self.velocity.dot(outward).min(0.0);
                        corrected |= depth > 1e-5;
                    }
                    classify_surface(&mut result, outward, max_cos_slope);
                }
            }
            if !corrected {
                break;
            }
        }

        // Sweeping no displacement cannot discover a floor. Keep contact at
        // rest (and through horizontal walking) with a short downward support
        // query, while a character moving upward remains free to jump away.
        if !result.is_grounded && self.velocity.y >= 0.0 {
            if let Some(hit) = world.shape_cast(
                &self.shape,
                Transform2D::from_position(self.position),
                Vec2::Y,
                (2.0 * skin).max(1e-4),
                self.filter,
                ignore_body,
            ) {
                if -hit.normal.y >= max_cos_slope {
                    classify_surface(&mut result, hit.normal, max_cos_slope);
                }
            }
        }

        if result.is_grounded {
            self.coyote_timer = self.coyote_duration.max(0.0);
        } else {
            self.coyote_timer = (self.coyote_timer - dt).max(0.0);
        }

        result.position = self.position;
        result.velocity = self.velocity;
        self.last_result = result;
        result
    }
}

fn classify_surface(result: &mut CharacterMoveResult, normal: Vec2, max_cos_slope: f32) {
    let up_dot = -normal.y;
    if up_dot >= max_cos_slope {
        if !result.is_grounded || up_dot > -result.ground_normal.y {
            result.ground_normal = normal;
            result.slope_angle_radians = up_dot.clamp(-1.0, 1.0).acos();
        }
        result.is_grounded = true;
    } else if up_dot <= -0.7 {
        result.is_on_ceiling = true;
    } else {
        result.is_on_wall = true;
    }
}
