//! Kinematic 2D character controller (`CharacterController2D`) with swept move-and-slide,
//! slope classification, coyote time, jump buffering, and dynamic rigid-body pushing.

use crate::body::BodyHandle;
use crate::material::CollisionFilter;
use crate::math::{Transform2D, Vec2};
use crate::narrowphase::{closest_point_on_segment, collide_shapes, SweepStatus};
use crate::queries::ShapeCastHit;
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
    /// A verified up/forward/down maneuver crossed a low obstacle.
    pub stepped_up: bool,
    /// Existing ground support was retained by a downward snap.
    pub snapped_to_ground: bool,
    /// Motion stopped at a conservative numeric bound or the slide budget.
    pub motion_limited: bool,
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
    /// Maximum automatic stair height. Zero disables stepping (the default).
    pub step_height: f32,
    /// Maximum downward snap while already supported. Zero disables snapping;
    /// upward jumps and unsupported falls never snap to a distant floor.
    pub ground_snap_distance: f32,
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
            step_height: 0.0,
            ground_snap_distance: 0.0,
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
        let step_height = finite_nonnegative(self.step_height);
        let snap_distance = finite_nonnegative(self.ground_snap_distance);
        let support_distance = (2.0 * skin).max(1e-4);
        // A descending platform can move beyond the skin before the next call.
        // Only an established support may use the wider snap search at startup.
        let initial_support_distance = if self.last_result.is_grounded {
            support_distance.max(snap_distance + skin)
        } else {
            support_distance
        };
        let may_follow_ground = self.velocity.y >= 0.0
            || self.last_result.is_grounded
                && self.velocity.dot(self.last_result.ground_normal) <= 1e-5;
        let had_ground_support = may_follow_ground
            && (step_height > 0.0 || snap_distance > 0.0)
            && world
                .shape_cast(
                    &self.shape,
                    Transform2D::from_position(self.position),
                    Vec2::Y,
                    initial_support_distance,
                    self.filter,
                    ignore_body,
                )
                .and_then(|hit| walkable_support(world, hit, max_cos_slope))
                .is_some();

        for slide in 0..4 {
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
                if hit.status == SweepStatus::ConservativeLimit {
                    // A safe stopping bound is not evidence of a surface or an
                    // impulse. Preserve velocity and report the limited motion.
                    result.motion_limited = true;
                    break;
                }
                result.hit_count += 1;

                if had_ground_support
                    && step_height > 0.0
                    && -hit.normal.y < max_cos_slope
                    && hit.normal.y.abs() < 0.7
                {
                    let forward = Vec2::new(dir.x * (step_len - advance), 0.0);
                    if let Some((position, landing)) = self.find_step_landing(
                        world,
                        forward,
                        step_height,
                        skin,
                        max_cos_slope,
                        ignore_body,
                    ) {
                        self.position = position;
                        // Stair assistance raises the pose; it does not turn
                        // horizontal input into an upward launch off a round lip.
                        self.velocity.y = 0.0;
                        classify_surface(&mut result, landing.normal, max_cos_slope);
                        result.stepped_up = true;
                        result.hit_count += 1;
                        break;
                    }
                }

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
                if slide == 3 && remaining_disp.length_squared() >= 1e-10 {
                    result.motion_limited = true;
                }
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
        if self.velocity.y >= 0.0 || had_ground_support {
            // Only the final pose determines support. A contact earlier in the
            // move must not keep a character grounded after walking off an edge.
            result.is_grounded = false;
            result.ground_normal = Vec2::new(0.0, -1.0);
            result.slope_angle_radians = 0.0;
            let query_distance = if had_ground_support && !result.motion_limited {
                support_distance.max(snap_distance + skin)
            } else {
                support_distance
            };
            let support = world.shape_cast(
                &self.shape,
                Transform2D::from_position(self.position),
                Vec2::Y,
                query_distance,
                self.filter,
                ignore_body,
            );
            if let Some(hit) = support.and_then(|hit| walkable_support(world, hit, max_cos_slope)) {
                if had_ground_support && snap_distance > 0.0 && !result.motion_limited {
                    let advance = (hit.toi - skin).max(0.0).min(snap_distance);
                    self.position.y += advance;
                    result.snapped_to_ground = advance > 1e-5;
                    // Follow a previously supported slope through its crest.
                    // Explicit jumps were excluded by may_follow_ground above.
                    self.velocity -= hit.normal * self.velocity.dot(hit.normal);
                }
                classify_surface(&mut result, hit.normal, max_cos_slope);
            }
        }

        if result.is_grounded {
            self.coyote_timer = finite_nonnegative(self.coyote_duration);
        } else {
            self.coyote_timer = (self.coyote_timer - dt).max(0.0);
        }

        result.position = self.position;
        result.velocity = self.velocity;
        self.last_result = result;
        result
    }

    fn find_step_landing(
        &self,
        world: &mut PhysicsWorld,
        forward: Vec2,
        step_height: f32,
        skin: f32,
        max_cos_slope: f32,
        ignore_body: Option<BodyHandle>,
    ) -> Option<(Vec2, ShapeCastHit)> {
        let distance = forward.x.abs();
        if distance < 1e-5 {
            return None;
        }
        let mut lift = step_height + skin;
        if let Some(hit) = world.shape_cast(
            &self.shape,
            Transform2D::from_position(self.position),
            -Vec2::Y,
            lift,
            self.filter,
            ignore_body,
        ) {
            if hit.status != SweepStatus::Impact {
                return None;
            }
            lift = (hit.toi - skin).max(0.0);
        }
        if lift <= skin {
            return None;
        }
        let raised = self.position - Vec2::Y * lift;
        if let Some(hit) = world.shape_cast(
            &self.shape,
            Transform2D::from_position(raised),
            forward,
            distance + skin,
            self.filter,
            ignore_body,
        ) {
            if hit.status != SweepStatus::Impact || hit.toi - skin < distance - 1e-5 {
                return None;
            }
        }
        let advanced = raised + forward;
        let landing = world.shape_cast(
            &self.shape,
            Transform2D::from_position(advanced),
            Vec2::Y,
            lift + skin,
            self.filter,
            ignore_body,
        )?;
        let landing = walkable_support(world, landing, max_cos_slope)?;
        let position = advanced + Vec2::Y * (landing.toi - skin).max(0.0);
        let height = self.position.y - position.y;
        if height < -1e-5 || height > step_height + 1e-5 {
            return None;
        }
        Some((position, landing))
    }
}

/// At a sharp terrain vertex a capsule's separating normal includes its round
/// skin. The supporting terrain face can still be horizontal. Recover only a
/// face actually incident to the hit witness; keep curved terrain and physical
/// slide normals unchanged.
fn walkable_support(
    world: &PhysicsWorld,
    mut hit: ShapeCastHit,
    max_cos_slope: f32,
) -> Option<ShapeCastHit> {
    if hit.status != SweepStatus::Impact {
        return None;
    }
    if -hit.normal.y >= max_cos_slope {
        return Some(hit);
    }
    let body = world.body(hit.body)?;
    let transform = body.transform();
    let point = transform.inv_transform_point(hit.point);
    let mut support_normal = None;
    let mut consider = |a: Vec2, b: Vec2, local_normal: Vec2| {
        let normal = transform.transform_vector(local_normal);
        if -normal.y >= max_cos_slope
            && normal.dot(hit.normal) > 1e-5
            && closest_point_on_segment(point, a, b).distance_squared(point) <= 1e-8
            && support_normal.is_none_or(|old: Vec2| normal.y < old.y)
        {
            support_normal = Some(normal);
        }
    };
    match &body.shape {
        Shape2D::Box { half_extents: half } => {
            let corners = [
                Vec2::new(-half.x, -half.y),
                Vec2::new(half.x, -half.y),
                Vec2::new(half.x, half.y),
                Vec2::new(-half.x, half.y),
            ];
            for (index, normal) in [-Vec2::Y, Vec2::X, Vec2::Y, -Vec2::X]
                .into_iter()
                .enumerate()
            {
                consider(corners[index], corners[(index + 1) % 4], normal);
            }
        }
        Shape2D::Polygon(polygon) => {
            for (index, &normal) in polygon.normals.iter().enumerate() {
                consider(
                    polygon.vertices[index],
                    polygon.vertices[(index + 1) % polygon.vertices.len()],
                    normal,
                );
            }
        }
        Shape2D::Segment { a, b } => {
            let edge = *b - *a;
            let length = edge.x.hypot(edge.y);
            if length > 0.0 {
                let normal = edge.perp() / length;
                consider(*a, *b, normal);
                consider(*a, *b, -normal);
            }
        }
        _ => {}
    }
    hit.normal = support_normal?;
    Some(hit)
}

fn finite_nonnegative(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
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
