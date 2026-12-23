use super::*;
use crate::body::BodyBuilder;
use crate::controller::CharacterController2D;
use crate::material::CollisionFilter;
use crate::math::Ray2;
use crate::queries::raycast_shape;
use crate::world::PhysicsWorld;

fn near(actual: f32, expected: f32, tolerance: f32) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} != {expected} (±{tolerance})"
    );
}

#[test]
fn convex_distance_retains_exact_circle_witnesses_and_swap_symmetry() {
    let a = Shape2D::circle(1.0);
    let b = Shape2D::circle(2.0);
    let ta = Transform2D::IDENTITY;
    let tb = Transform2D::from_position(Vec2::new(5.0, 0.0));
    let ab = shape_distance(&a, ta, &b, tb).unwrap();
    let ba = shape_distance(&b, tb, &a, ta).unwrap();
    near(ab.distance, 2.0, 1e-5);
    assert_eq!(ab.normal, Vec2::X);
    assert_eq!(ab.point_a, Vec2::X);
    assert_eq!(ab.point_b, Vec2::new(3.0, 0.0));
    near(ba.distance, ab.distance, 1e-5);
    assert_eq!(ba.normal, -ab.normal);
    assert_eq!(ba.point_a, ab.point_b);
    assert_eq!(ba.point_b, ab.point_a);
}

#[test]
fn convex_distance_projects_an_unequal_face_pair_without_corner_bias() {
    let a = Shape2D::rect(2.0, 8.0);
    let b = Shape2D::rect(2.0, 2.0);
    let distance = shape_distance(
        &a,
        Transform2D::IDENTITY,
        &b,
        Transform2D::from_position(Vec2::new(4.0, 0.7)),
    )
    .unwrap();
    near(distance.distance, 2.0, 1e-5);
    near(distance.point_a.x, 1.0, 1e-5);
    near(distance.point_b.x, 3.0, 1e-5);
    near(distance.point_a.y, distance.point_b.y, 1e-5);
    assert!(distance.point_b.y >= -0.3 && distance.point_b.y <= 1.7);
}

#[test]
fn rounded_distance_near_a_long_face_preserves_gap_and_normal() {
    let wall = Shape2D::rect(0.08, 10.0);
    let wall_transform = Transform2D::from_position(Vec2::new(5.0, 0.0));
    for rounded in [Shape2D::circle(0.15), Shape2D::capsule(1.0, 0.15)] {
        let pose = Transform2D::from_position(Vec2::new(4.80999, 0.0));
        let distance = shape_distance(&rounded, pose, &wall, wall_transform).unwrap();
        near(distance.distance, 4.96 - pose.position.x - 0.15, 2e-7);
        assert!(distance.distance > 0.0);
        assert!(distance.normal.distance(Vec2::X) < 1e-6);
        near(distance.point_a.y, distance.point_b.y, 1e-6);

        let hit = swept_contact_relative(
            &rounded,
            Transform2D::IDENTITY,
            Transform2D::from_position(Vec2::new(5.0, 0.0)),
            &wall,
            wall_transform,
            wall_transform,
        )
        .unwrap();
        assert_eq!(hit.status, SweepStatus::Impact);
        near(hit.fraction, 0.962, 1e-6);
        assert!(hit.normal.distance(Vec2::X) < 1e-6);
    }
}

#[test]
fn contained_round_shapes_return_a_shared_overlap_witness() {
    let outer = Shape2D::circle(10.0);
    let inner = Shape2D::circle(0.1);
    let pose = Transform2D::from_position(Vec2::X);
    let ab = shape_distance(&outer, Transform2D::IDENTITY, &inner, pose).unwrap();
    let ba = shape_distance(&inner, pose, &outer, Transform2D::IDENTITY).unwrap();
    assert_eq!(ab.distance, 0.0);
    assert_eq!(ab.normal, Vec2::ZERO);
    assert_eq!(ab.point_a, ab.point_b);
    assert!(ab.point_a.distance(pose.position) <= 0.1);
    assert!(ab.point_a.length() <= 10.0);
    assert!(ab.point_a.distance(ba.point_a) < 1e-6);
}

#[test]
fn relative_sweep_detects_two_bodies_crossing_and_reports_world_witnesses() {
    let shape = Shape2D::circle(1.0);
    let hit = swept_contact_relative(
        &shape,
        Transform2D::from_position(Vec2::new(-10.0, 0.0)),
        Transform2D::from_position(Vec2::new(10.0, 0.0)),
        &shape,
        Transform2D::from_position(Vec2::new(10.0, 0.0)),
        Transform2D::from_position(Vec2::new(-10.0, 0.0)),
    )
    .unwrap();
    near(hit.fraction, 0.45, 1e-5);
    assert!(hit.normal.x > 0.999);
    assert!(hit.point.length() < 1e-4);
}

#[test]
fn relative_sweep_detects_a_moving_target_against_a_stationary_shape() {
    let shape = Shape2D::circle(1.0);
    let stationary = Transform2D::IDENTITY;
    let start = Transform2D::from_position(Vec2::new(5.0, 0.0));
    let end = Transform2D::from_position(Vec2::new(-5.0, 0.0));
    let ab = swept_contact_relative(&shape, stationary, stationary, &shape, start, end).unwrap();
    let ba = swept_contact_relative(&shape, start, end, &shape, stationary, stationary).unwrap();
    near(ab.fraction, 0.3, 1e-5);
    near(ba.fraction, ab.fraction, 1e-5);
    assert!(ab.normal.x > 0.999 && ba.normal.x < -0.999);
    near(ab.point.x, 1.0, 1e-4);
    assert!(ab.point.distance(ba.point) < 1e-4);
}

#[test]
fn sweep_includes_exact_endpoint_and_ignores_equal_translation() {
    let shape = Shape2D::circle(1.0);
    near(
        swept_toi(
            &shape,
            Transform2D::from_position(Vec2::new(-4.0, 0.0)),
            Transform2D::from_position(Vec2::new(-2.0, 0.0)),
            &shape,
            Transform2D::IDENTITY,
        )
        .unwrap(),
        1.0,
        1e-5,
    );
    assert!(swept_toi_relative(
        &shape,
        Transform2D::IDENTITY,
        Transform2D::from_position(Vec2::new(20.0, 1.0)),
        &shape,
        Transform2D::from_position(Vec2::new(4.0, 0.0)),
        Transform2D::from_position(Vec2::new(24.0, 1.0))
    )
    .is_none());
}

#[test]
fn relative_sweep_includes_angular_motion_of_the_target() {
    let circle = Shape2D::circle(0.2);
    let rod = Shape2D::rect(6.0, 0.2);
    let fixed = Transform2D::from_position(Vec2::new(0.0, 2.0));
    let hit = swept_contact_relative(
        &circle,
        fixed,
        fixed,
        &rod,
        Transform2D::IDENTITY,
        Transform2D::new(Vec2::ZERO, std::f32::consts::FRAC_PI_2),
    )
    .unwrap();
    let expected = 0.15_f32.acos() / std::f32::consts::FRAC_PI_2;
    near(hit.fraction, expected, 2e-3);
    assert!(hit.normal.x > 0.98 && hit.normal.y < 0.0);
    assert!(hit.point.x.is_finite() && hit.point.y.is_finite());
}

#[test]
fn initial_touch_only_stops_closing_motion_and_penetration_is_left_to_solver() {
    let circle = Shape2D::circle(1.0);
    let touching = Transform2D::from_position(Vec2::new(-2.0, 0.0));
    let hit = swept_contact_relative(
        &circle,
        touching,
        Transform2D::IDENTITY,
        &circle,
        Transform2D::IDENTITY,
        Transform2D::IDENTITY,
    )
    .unwrap();
    assert_eq!(hit.fraction, 0.0);
    assert!(hit.normal.x > 0.99);
    assert!(swept_toi(
        &circle,
        touching,
        Transform2D::from_position(Vec2::new(-4.0, 0.0)),
        &circle,
        Transform2D::IDENTITY
    )
    .is_none());
    assert!(swept_toi(
        &circle,
        Transform2D::IDENTITY,
        Transform2D::from_position(Vec2::new(4.0, 0.0)),
        &circle,
        Transform2D::IDENTITY
    )
    .is_none());
}

#[test]
fn capsule_crossing_box_uses_the_full_shape_penetration() {
    let capsule = Shape2D::capsule(10.0, 0.25);
    let obstacle = Shape2D::rect(10.0, 1.0);
    let m = collide_shapes(
        BodyHandle::INVALID,
        &capsule,
        Transform2D::IDENTITY,
        BodyHandle::INVALID,
        &obstacle,
        Transform2D::IDENTITY,
    )
    .unwrap();
    near(m.points[0].depth, 5.25, 2e-3);
    assert!(m.normal.x.abs() > 0.999);
}

#[test]
fn circle_on_capsule_core_depenetrates_through_the_side() {
    let circle = Shape2D::circle(0.2);
    let capsule = Shape2D::capsule(4.0, 0.5);
    let rotation = Transform2D::new(Vec2::ZERO, 0.7);
    let m = collide_shapes(
        BodyHandle::INVALID,
        &circle,
        Transform2D::IDENTITY,
        BodyHandle::INVALID,
        &capsule,
        rotation,
    )
    .unwrap();
    near(m.points[0].depth, 0.7, 1e-5);
    assert!(m.normal.dot(rotation.transform_vector(Vec2::X)).abs() > 0.999);
    let separated = Transform2D::from_position(-m.normal * (m.points[0].depth + 1e-3));
    assert!(collide_shapes(
        BodyHandle::INVALID,
        &circle,
        separated,
        BodyHandle::INVALID,
        &capsule,
        rotation
    )
    .is_none());
}

#[test]
fn parallel_capsules_generate_two_distinct_face_contacts() {
    let a = Shape2D::capsule(2.0, 0.5);
    let b = Shape2D::capsule(1.0, 0.5);
    let m = collide_shapes(
        BodyHandle::INVALID,
        &a,
        Transform2D::IDENTITY,
        BodyHandle::INVALID,
        &b,
        Transform2D::from_position(Vec2::new(0.8, 0.4)),
    )
    .unwrap();
    assert_eq!(m.points.len(), 2);
    assert!(m.normal.x > 0.999);
    near(m.points[0].depth, 0.2, 1e-5);
    near(m.points[1].depth, 0.2, 1e-5);
    near(
        (m.points[0].position.y - m.points[1].position.y).abs(),
        2.0,
        1e-5,
    );
    assert_ne!(m.points[0].feature_id, m.points[1].feature_id);
}

#[test]
fn coincident_capsules_choose_a_real_minimum_translation() {
    let shape = Shape2D::capsule(4.0, 0.5);
    let m = collide_shapes(
        BodyHandle::INVALID,
        &shape,
        Transform2D::IDENTITY,
        BodyHandle::INVALID,
        &shape,
        Transform2D::IDENTITY,
    )
    .unwrap();
    near(m.points[0].depth, 1.0, 1e-3);
    assert!(m.normal.x.abs() > 0.999);
}

#[test]
fn segment_contacts_do_not_add_an_undocumented_collision_radius() {
    let segment = Shape2D::segment(Vec2::new(0.0, -5.0), Vec2::new(0.0, 5.0));
    let obstacle = Shape2D::rect(1.0, 1.0);
    assert!(collide_shapes(
        BodyHandle::INVALID,
        &segment,
        Transform2D::IDENTITY,
        BodyHandle::INVALID,
        &obstacle,
        Transform2D::from_position(Vec2::new(0.505, 0.0))
    )
    .is_none());
}

#[test]
fn capsule_rays_ignore_internal_union_seams() {
    let shape = Shape2D::capsule(2.0, 0.5);
    for origin in [Vec2::ZERO, Vec2::new(0.1, 1.5), Vec2::new(0.0, 2.2)] {
        for direction in [Vec2::Y, -Vec2::Y, Vec2::X] {
            assert!(raycast_shape(
                &shape,
                Transform2D::IDENTITY,
                Ray2::new(origin, direction),
                20.0
            )
            .is_none());
        }
    }
    let (distance, normal) = raycast_shape(
        &shape,
        Transform2D::IDENTITY,
        Ray2::new(Vec2::new(0.0, 5.0), -Vec2::Y),
        20.0,
    )
    .unwrap();
    near(distance, 2.5, 1e-5);
    assert!(normal.y > 0.999);
}

#[test]
fn circle_rays_preserve_small_targets_at_long_range_and_ray_parameters() {
    let circle = Shape2D::circle(0.5);
    let (toi, normal) = raycast_shape(
        &circle,
        Transform2D::IDENTITY,
        Ray2::new(Vec2::new(-100_000.0, 0.25), Vec2::X),
        100_001.0,
    )
    .unwrap();
    near(toi, (100_000.0_f64 - 0.1875_f64.sqrt()) as f32, 0.01);
    near(normal.x, -0.75_f32.sqrt(), 1e-6);
    near(normal.y, 0.5, 1e-6);

    let ray = Ray2 {
        origin: Vec2::new(-2.0, 0.0),
        direction: Vec2::new(2.0, 0.0),
    };
    let (toi, normal) = raycast_shape(&circle, Transform2D::IDENTITY, ray, 1.0).unwrap();
    near(toi, 0.75, 1e-6);
    assert_eq!(ray.point_at(toi), Vec2::new(-0.5, 0.0));
    assert_eq!(normal, -Vec2::X);
    assert!(raycast_shape(&circle, Transform2D::IDENTITY, ray, 0.7).is_none());
}

#[test]
fn ray_parameters_scale_consistently_for_every_primitive() {
    for (shape, distance) in [
        (Shape2D::circle(0.5), 1.5),
        (Shape2D::rect(1.0, 1.0), 1.5),
        (Shape2D::capsule(1.0, 0.5), 1.5),
        (Shape2D::Polygon(ConvexPolygon::rectangle(0.5, 0.5)), 1.5),
        (
            Shape2D::segment(Vec2::new(0.0, -1.0), Vec2::new(0.0, 1.0)),
            2.0,
        ),
    ] {
        for scale in [1e-20_f32, 0.25, 1.0, 1e20] {
            let ray = Ray2 {
                origin: Vec2::new(-2.0, 0.0),
                direction: Vec2::new(scale, 0.0),
            };
            let (toi, normal) = raycast_shape(&shape, Transform2D::IDENTITY, ray, 3.0 / scale)
                .unwrap_or_else(|| panic!("missing scaled ray hit: {shape:?}, direction {scale}"));
            near(toi * scale, distance, 1e-5);
            assert!(normal.distance(-Vec2::X) < 1e-6);
            assert!(raycast_shape(&shape, Transform2D::IDENTITY, ray, 0.5 / scale).is_none());
        }
        let unrepresentable = Ray2 {
            origin: Vec2::new(-2.0, 0.0),
            direction: Vec2::new(f32::from_bits(1), 0.0),
        };
        assert!(raycast_shape(
            &shape,
            Transform2D::IDENTITY,
            unrepresentable,
            f32::INFINITY
        )
        .is_none());
    }
}

#[test]
fn near_corner_and_embedded_circle_contacts_match_box_and_polygon_geometry() {
    let box_shape = Shape2D::rect(2.0, 2.0);
    let polygon = Shape2D::Polygon(ConvexPolygon::rectangle(1.0, 1.0));
    for (center, radius) in [
        (Vec2::new(1.00005, 1.00005), 0.001),
        (Vec2::new(0.8, 0.6), 0.5),
    ] {
        let circle = Shape2D::Circle { radius };
        let pose = Transform2D::from_position(center);
        let a = collide_shapes(
            BodyHandle::INVALID,
            &circle,
            pose,
            BodyHandle::INVALID,
            &box_shape,
            Transform2D::IDENTITY,
        )
        .unwrap();
        let b = collide_shapes(
            BodyHandle::INVALID,
            &circle,
            pose,
            BodyHandle::INVALID,
            &polygon,
            Transform2D::IDENTITY,
        )
        .unwrap();
        assert!(a.normal.distance(b.normal) < 1e-6);
        near(a.points[0].depth, b.points[0].depth, 1e-6);
        assert!(a.points[0].position.distance(b.points[0].position) < 1e-6);
    }
}

#[test]
fn point_segments_have_a_contact_normal_and_tiny_segments_keep_their_projection() {
    let segment = Shape2D::segment(Vec2::ZERO, Vec2::ZERO);
    let circle = Shape2D::circle(0.5);
    let contact = collide_shapes(
        BodyHandle::INVALID,
        &circle,
        Transform2D::IDENTITY,
        BodyHandle::INVALID,
        &segment,
        Transform2D::IDENTITY,
    )
    .unwrap();
    near(contact.normal.length(), 1.0, 1e-6);
    near(contact.points[0].depth, 0.5, 1e-6);
    assert_eq!(
        closest_point_on_segment(
            Vec2::new(0.0, 1e-8),
            Vec2::new(-1e-8, 0.0),
            Vec2::new(1e-8, 0.0)
        ),
        Vec2::ZERO
    );
}

#[test]
fn sat_box_conversion_does_not_enlarge_tiny_explicit_geometry() {
    let shape = Shape2D::Box {
        half_extents: Vec2::splat(1e-4),
    };
    let polygon = Shape2D::Polygon(
        ConvexPolygon::from_points(&[
            Vec2::new(-1e-4, -1e-4),
            Vec2::new(1e-4, -1e-4),
            Vec2::new(1e-4, 1e-4),
            Vec2::new(-1e-4, 1e-4),
        ])
        .unwrap(),
    );
    for other in [&shape, &polygon] {
        assert!(collide_shapes(
            BodyHandle::INVALID,
            &shape,
            Transform2D::IDENTITY,
            BodyHandle::INVALID,
            other,
            Transform2D::from_position(Vec2::new(3e-4, 0.0))
        )
        .is_none());
        let contact = collide_shapes(
            BodyHandle::INVALID,
            &shape,
            Transform2D::IDENTITY,
            BodyHandle::INVALID,
            other,
            Transform2D::from_position(Vec2::new(1.5e-4, 0.0)),
        )
        .unwrap();
        assert!(contact.normal.x > 0.999);
        near(contact.points[0].depth, 5e-5, 1e-8);
    }
}

#[test]
fn hull_preserves_more_than_eight_vertices_and_rejects_feature_overflow() {
    let polygon = ConvexPolygon::regular(32, 2.0);
    let reconstructed = ConvexPolygon::from_points(&polygon.vertices).unwrap();
    assert_eq!(polygon.vertices.len(), 32);
    assert_eq!(reconstructed.vertices.len(), 32);
    assert!(reconstructed.vertices.spilled());
    for point in polygon.vertices {
        assert!(reconstructed.vertices.contains(&point));
    }
    let too_many: Vec<_> = (0..257)
        .map(|index| {
            let angle = index as f32 * std::f32::consts::TAU / 257.0;
            Vec2::new(angle.cos(), angle.sin())
        })
        .collect();
    assert!(ConvexPolygon::from_points(&too_many).is_none());
}

#[test]
fn tiny_hulls_keep_their_true_mass_and_inertia() {
    let hull =
        ConvexPolygon::from_points(&[Vec2::ZERO, Vec2::new(1e-4, 0.0), Vec2::new(0.0, 1e-4)])
            .unwrap();
    let shape = Shape2D::Polygon(hull);
    let origin = shape.compute_mass_properties(2.0);
    let centered = shape.compute_centered_mass_properties(2.0);
    near(origin.mass, 1e-8, 1e-13);
    near(origin.inertia, 1e-8 * 2e-8 / 6.0, 1e-21);
    near(centered.inertia, 1e-8 * 2e-8 / 18.0, 1e-21);
    assert!(centered.center_of_mass.distance(Vec2::splat(1e-4 / 3.0)) < 1e-9);
}

#[test]
fn centered_inertia_is_stable_for_a_far_offset_polygon() {
    let center = Vec2::new(10000.0, -30000.0);
    let points = [
        Vec2::new(-2.0, -1.0),
        Vec2::new(2.0, -1.0),
        Vec2::new(2.0, 1.0),
        Vec2::new(-2.0, 1.0),
    ]
    .map(|point| point + center);
    let shape = Shape2D::Polygon(ConvexPolygon::from_points(&points).unwrap());
    let mass = shape.compute_centered_mass_properties(3.0);
    near(mass.mass, 24.0, 1e-5);
    near(mass.inertia, 40.0, 1e-5);
    assert_eq!(mass.center_of_mass, center);
    assert!(shape.compute_mass_properties(3.0).inertia > 1e10);
}

#[test]
fn character_invalid_time_does_not_change_position_velocity_or_timers() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let mut character = CharacterController2D::new(Shape2D::circle(0.5), Vec2::new(4.0, 6.0));
    character.velocity = Vec2::new(1.0, 2.0);
    character.request_jump();
    let timer = character.jump_buffer_timer;
    for dt in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
        let result = character.move_and_slide(&mut world, dt, None);
        assert_eq!(character.position, Vec2::new(4.0, 6.0));
        assert_eq!(character.velocity, Vec2::new(1.0, 2.0));
        assert_eq!(character.jump_buffer_timer, timer);
        assert_eq!(result.position, character.position);
    }
}

#[test]
fn character_keeps_ground_support_at_rest_and_can_jump_away() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    world.add_body(BodyBuilder::static_body(Shape2D::rect(10.0, 1.0)).position((0.0, 1.0)));
    let mut character = CharacterController2D::new(Shape2D::circle(0.5), Vec2::new(0.0, -0.015));
    for _ in 0..20 {
        let result = character.move_and_slide(&mut world, 1.0 / 60.0, None);
        assert!(result.is_grounded);
        near(character.position.y, -0.015, 1e-6);
    }
    character.request_jump();
    assert!(!character.try_consume_jump(f32::NAN));
    assert!(character.try_consume_jump(3.0));
    let result = character.move_and_slide(&mut world, 1.0 / 60.0, None);
    assert!(!result.is_grounded);
    assert!(result.position.y < -0.015);
}

fn stair_scene(height: f32, ceiling: bool) -> (PhysicsWorld, CharacterController2D) {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    world.add_body(BodyBuilder::static_body(Shape2D::rect(20.0, 1.0)).position((0.0, 1.5)));
    world.add_body(
        BodyBuilder::static_body(Shape2D::rect(2.0, height)).position((1.5, 1.0 - height * 0.5)),
    );
    if ceiling {
        world.add_body(BodyBuilder::static_body(Shape2D::rect(4.0, 0.1)).position((1.0, 0.29)));
    }
    let mut character = CharacterController2D::new(Shape2D::rect(0.4, 0.6), Vec2::new(0.0, 0.685));
    character.velocity = Vec2::new(2.0, 0.0);
    (world, character)
}

#[test]
fn character_steps_only_with_ground_support_clearance_and_an_allowed_height() {
    let (mut world, mut character) = stair_scene(0.2, false);
    let blocked = character.move_and_slide(&mut world, 0.5, None);
    assert!(!blocked.stepped_up && blocked.is_on_wall);
    assert!(character.position.x < 0.3);

    let (mut world, mut character) = stair_scene(0.2, false);
    character.step_height = 0.25;
    let climbed = character.move_and_slide(&mut world, 0.5, None);
    assert!(climbed.stepped_up && climbed.is_grounded);
    near(character.position.x, 1.0, 2e-4);
    near(character.position.y, 0.485, 2e-4);
    assert!(!climbed.motion_limited);

    for (height, ceiling) in [(0.4, false), (0.2, true)] {
        let (mut world, mut character) = stair_scene(height, ceiling);
        character.step_height = 0.25;
        let result = character.move_and_slide(&mut world, 0.5, None);
        assert!(!result.stepped_up);
        assert!(character.position.x < 0.3);
    }

    let (mut world, mut character) = stair_scene(0.6, false);
    character.position.y = 0.2;
    character.step_height = 0.75;
    let airborne = character.move_and_slide(&mut world, 0.5, None);
    assert!(!airborne.stepped_up && !airborne.is_grounded);
}

#[test]
fn character_snaps_down_small_drops_but_never_pulls_a_jump_to_the_floor() {
    let scene = || {
        let mut world = PhysicsWorld::new(Vec2::ZERO);
        world.add_body(BodyBuilder::static_body(Shape2D::rect(2.0, 1.0)).position((-0.5, 1.5)));
        world.add_body(BodyBuilder::static_body(Shape2D::rect(20.0, 1.0)).position((0.0, 1.7)));
        let character = CharacterController2D::new(Shape2D::rect(0.4, 0.6), Vec2::new(0.0, 0.685));
        (world, character)
    };
    let (mut world, mut character) = scene();
    character.velocity = Vec2::new(20.0, 0.0);
    character.ground_snap_distance = 0.25;
    let snapped = character.move_and_slide(&mut world, 0.05, None);
    assert!(snapped.is_grounded && snapped.snapped_to_ground);
    near(character.position.y, 0.885, 2e-4);

    let (mut world, mut character) = scene();
    character.move_and_slide(&mut world, 0.01, None);
    character.velocity = Vec2::new(20.0, 0.0);
    let departed = character.move_and_slide(&mut world, 0.05, None);
    assert!(!departed.is_grounded && !departed.snapped_to_ground);
    assert!(character.coyote_timer > 0.0);

    let (mut world, mut character) = scene();
    character.velocity = Vec2::new(20.0, -1.0);
    character.ground_snap_distance = 0.5;
    let jumped = character.move_and_slide(&mut world, 0.05, None);
    assert!(!jumped.is_grounded && !jumped.snapped_to_ground);
    near(character.position.y, 0.635, 2e-4);
}

#[test]
fn character_snap_tracks_a_descending_platform_beyond_the_collision_skin() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let platform =
        world.add_body(BodyBuilder::kinematic(Shape2D::rect(4.0, 0.2)).position((0.0, 1.1)));
    let mut character = CharacterController2D::new(Shape2D::rect(0.4, 0.6), Vec2::new(0.0, 0.685));
    character.ground_snap_distance = 0.2;
    assert!(
        character
            .move_and_slide(&mut world, 1.0 / 60.0, None)
            .is_grounded
    );
    world.body_mut(platform).unwrap().position.y += 0.06;
    let result = character.move_and_slide(&mut world, 1.0 / 60.0, None);
    assert!(result.is_grounded && result.snapped_to_ground);
    near(character.position.y, 0.745, 2e-4);
}

#[test]
fn capsule_stair_assistance_preserves_horizontal_input_without_a_corner_launch() {
    let (mut world, mut character) = stair_scene(0.2, false);
    character.shape = Shape2D::capsule(0.36, 0.26);
    character.position.y = 0.365;
    character.step_height = 0.25;
    let mut assisted = false;
    for _ in 0..12 {
        character.velocity.x = 2.0;
        character.velocity.y += 9.81 / 60.0;
        let result = character.move_and_slide(&mut world, 1.0 / 60.0, None);
        if result.stepped_up {
            assisted = true;
            assert!(character.velocity.y.abs() < 1e-6);
            near(character.velocity.x, 2.0, 1e-6);
        }
    }
    assert!(assisted);
    assert!(
        character.position.x > 0.35,
        "capsule stuck at the step lip: {:?}",
        character.position
    );
    for _ in 0..48 {
        character.velocity.x = 2.0;
        character.velocity.y += 9.81 / 60.0;
        character.move_and_slide(&mut world, 1.0 / 60.0, None);
    }
    assert!(
        character.position.x > 1.9,
        "capsule failed to traverse the stair: {:?}",
        character.position
    );
    assert!(character.last_result.is_grounded);
    assert!(
        character.velocity.y >= -1e-5,
        "the stair must not launch the character"
    );
}

#[test]
fn character_resolves_initial_wall_overlap_and_clips_inward_velocity() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    world.add_body(BodyBuilder::static_body(Shape2D::rect(0.5, 10.0)));
    let mut character = CharacterController2D::new(Shape2D::circle(0.5), Vec2::new(0.25, 0.0));
    character.velocity = Vec2::new(-1.0, 0.0);
    let result = character.move_and_slide(&mut world, 1.0 / 60.0, None);
    assert!(result.is_on_wall);
    assert!(result.position.x >= 0.749);
    assert!(result.velocity.x >= 0.0);
    assert!(world
        .closest_point(Vec2::new(0.0, 0.0), 0.0, CollisionFilter::ALL)
        .is_some());
}

#[test]
fn capsule_endpoint_inside_a_wall_uses_the_complete_core_for_depenetration() {
    let capsule = Shape2D::capsule(2.0, 0.25);
    let obstacle = Shape2D::rect(10.0, 1.0);
    let m = collide_shapes(
        BodyHandle::INVALID,
        &capsule,
        Transform2D::from_position(Vec2::new(0.0, 1.6)),
        BodyHandle::INVALID,
        &obstacle,
        Transform2D::IDENTITY,
    )
    .unwrap();
    near(m.points[0].depth, 1.15, 2e-3);
    assert!(m.normal.y < -0.999);
}

#[test]
fn zero_length_capsule_has_one_circle_contact() {
    let circle_capsule = Shape2D::capsule(0.0, 0.5);
    let obstacle = Shape2D::rect(4.0, 1.0);
    let m = collide_shapes(
        BodyHandle::INVALID,
        &circle_capsule,
        Transform2D::from_position(Vec2::new(0.0, -0.9)),
        BodyHandle::INVALID,
        &obstacle,
        Transform2D::IDENTITY,
    )
    .unwrap();
    assert_eq!(m.points.len(), 1);
    near(m.points[0].depth, 0.1, 1e-5);
}

#[test]
fn rotating_support_sat_matches_exhaustive_projection_for_irregular_hulls() {
    let mut seed = 17_u32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.0
    };
    for _ in 0..200 {
        let cloud_a: Vec<_> = (0..40)
            .map(|_| Vec2::new(random() * 8.0, random() * 0.7))
            .collect();
        let cloud_b: Vec<_> = (0..30)
            .map(|_| Vec2::new(random() * 0.8, random() * 7.0))
            .collect();
        let a = ConvexPolygon::from_points(&cloud_a).unwrap();
        let b = ConvexPolygon::from_points(&cloud_b).unwrap();
        let ta = Transform2D::new(
            Vec2::new(random(), random()),
            random() * std::f32::consts::TAU,
        );
        let tb = Transform2D::new(
            Vec2::new(random(), random()),
            random() * std::f32::consts::TAU,
        );
        let optimized = find_max_separation(&a, ta, &b, tb).0;
        let mut exhaustive = f32::NEG_INFINITY;
        for (vertex, normal) in a.vertices.iter().zip(&a.normals) {
            let axis = ta.transform_vector(*normal);
            let face = ta.transform_point(*vertex);
            let projection = b
                .vertices
                .iter()
                .map(|point| (tb.transform_point(*point) - face).dot(axis))
                .fold(f32::INFINITY, f32::min);
            exhaustive = exhaustive.max(projection);
        }
        near(optimized, exhaustive, 2e-5 * exhaustive.abs().max(1.0));
    }
}

#[test]
fn shape_sweep_preserves_offset_center_motion_through_full_turns() {
    let center = Vec2::new(10.0, -4.0);
    let start = Transform2D::new(Vec2::new(3.0, 5.0), 0.4);
    let displacement = Vec2::new(2.0, -1.0);
    let motion = ShapeSweep {
        start,
        local_center: center,
        linear_displacement: displacement,
        angular_displacement: 2.0 * std::f32::consts::TAU,
    };
    for fraction in [0.0, 0.125, 0.25, 0.5, 0.75, 1.0] {
        let transform = motion.transform_at(fraction);
        let expected = start.transform_point(center) + displacement * fraction;
        assert!(transform.transform_point(center).distance(expected) < 2e-5);
    }
}

#[test]
fn unwrapped_full_turn_sweep_catches_a_collision_hidden_by_matching_end_rotations() {
    let circle = Shape2D::circle(0.2);
    let rod = Shape2D::rect(6.0, 0.2);
    let fixed = ShapeSweep {
        start: Transform2D::from_position(Vec2::new(0.0, 2.0)),
        linear_displacement: Vec2::ZERO,
        angular_displacement: 0.0,
        local_center: Vec2::ZERO,
    };
    let turn = ShapeSweep {
        start: Transform2D::IDENTITY,
        linear_displacement: Vec2::ZERO,
        angular_displacement: std::f32::consts::TAU,
        local_center: Vec2::ZERO,
    };
    let hit = swept_contact_motion(&circle, fixed, &rod, turn).unwrap();
    near(hit.fraction, 0.15_f32.acos() / std::f32::consts::TAU, 2e-3);
    assert!(hit.normal.x > 0.98);
    assert!(hit.fraction < 0.25);
}

#[test]
fn angular_sweep_of_an_offset_polygon_uses_its_mass_center_and_tight_radius() {
    let center = Vec2::new(1000.0, 500.0);
    let cloud = [
        Vec2::new(-3.0, -0.1),
        Vec2::new(3.0, -0.1),
        Vec2::new(3.0, 0.1),
        Vec2::new(-3.0, 0.1),
    ]
    .map(|point| center + point);
    let rod = Shape2D::Polygon(ConvexPolygon::from_points(&cloud).unwrap());
    near(rod.bounding_radius_about(center), 9.01_f32.sqrt(), 1e-4);
    assert!(rod.bounding_radius() > 1000.0);
    let start = Transform2D::from_position(Vec2::new(5.0, -7.0));
    let turn = ShapeSweep {
        start,
        linear_displacement: Vec2::ZERO,
        angular_displacement: std::f32::consts::TAU,
        local_center: center,
    };
    let circle = Shape2D::circle(0.2);
    let fixed = ShapeSweep {
        start: Transform2D::from_position(start.transform_point(center) + Vec2::new(0.0, 2.0)),
        linear_displacement: Vec2::ZERO,
        angular_displacement: 0.0,
        local_center: Vec2::ZERO,
    };
    let hit = swept_contact_motion(&circle, fixed, &rod, turn).unwrap();
    near(hit.fraction, 0.15_f32.acos() / std::f32::consts::TAU, 3e-3);
    assert!(hit.normal.x > 0.97);
}

#[test]
fn force_fields_sample_the_world_center_of_mass_of_offset_shapes() {
    use crate::queries::ForceField;
    let cloud = [
        Vec2::new(9.0, -1.0),
        Vec2::new(11.0, -1.0),
        Vec2::new(11.0, 1.0),
        Vec2::new(9.0, 1.0),
    ];
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let handle = world.add_body(BodyBuilder::dynamic(Shape2D::Polygon(
        ConvexPolygon::from_points(&cloud).unwrap(),
    )));
    let body = world.body_mut(handle).unwrap();
    let mass = body.mass;
    ForceField::Radial {
        center: Vec2::new(10.0, 3.0),
        strength: 2.0,
        radius: 10.0,
        falloff_power: 0.0,
    }
    .apply_to_body(body, Vec2::ZERO);
    near(body.force.x, 0.0, 1e-5);
    near(body.force.y, 2.0 * mass, 1e-5);
    body.force = Vec2::ZERO;
    ForceField::Wind {
        acceleration: Vec2::new(3.0, 0.0),
        region: Some(crate::math::Aabb2::new(
            Vec2::new(9.0, -1.0),
            Vec2::new(11.0, 1.0),
        )),
    }
    .apply_to_body(body, Vec2::ZERO);
    near(body.force.x, 3.0 * mass, 1e-5);
}

#[test]
fn signed_zero_coordinates_cannot_remove_a_true_hull_corner() {
    let hull = ConvexPolygon::from_points(&[
        Vec2::new(-0.0, 10.0),
        Vec2::new(0.0, 0.0),
        Vec2::new(0.0, 20.0),
        Vec2::new(1.0, 0.0),
        Vec2::new(1.0, 20.0),
    ])
    .unwrap();
    assert_eq!(hull.vertices.len(), 4);
    assert!(hull.vertices.contains(&Vec2::ZERO));
    near(
        Shape2D::Polygon(hull).compute_mass_properties(1.0).area,
        20.0,
        1e-6,
    );
}

#[test]
fn departing_rotational_touch_still_detects_later_reentry() {
    let rod = Shape2D::rect(6.0, 0.2);
    let circle = Shape2D::circle(0.2);
    let motion = ShapeSweep {
        start: Transform2D::IDENTITY,
        linear_displacement: Vec2::ZERO,
        angular_displacement: -std::f32::consts::TAU,
        local_center: Vec2::ZERO,
    };
    let fixed = ShapeSweep {
        start: Transform2D::from_position(Vec2::new(1.0, 0.3)),
        linear_displacement: Vec2::ZERO,
        angular_displacement: 0.0,
        local_center: Vec2::ZERO,
    };
    let hit = swept_contact_motion(&rod, motion, &circle, fixed).unwrap();
    let expected = (std::f32::consts::PI - 2.0 * 0.3_f32.atan()) / std::f32::consts::TAU;
    assert_eq!(hit.status, SweepStatus::Impact);
    near(hit.fraction, expected, 2e-3);
    assert!(hit.fraction > 0.3);
}

#[test]
fn zero_normal_velocity_does_not_hide_second_order_angular_entry() {
    let rod = Shape2D::rect(6.0, 0.2);
    let circle = Shape2D::circle(0.2);
    let turn = ShapeSweep {
        start: Transform2D::IDENTITY,
        linear_displacement: Vec2::ZERO,
        angular_displacement: std::f32::consts::TAU,
        local_center: Vec2::ZERO,
    };
    let fixed = ShapeSweep {
        start: Transform2D::from_position(Vec2::new(0.0, 0.3)),
        linear_displacement: Vec2::ZERO,
        angular_displacement: 0.0,
        local_center: Vec2::ZERO,
    };
    let hit = swept_contact_motion(&rod, turn, &circle, fixed).unwrap();
    assert!(hit.fraction <= 1e-4);
    assert!(hit.normal.length_squared() > 0.99);
}

#[test]
fn spinning_round_shapes_do_not_create_false_angular_toi_or_clamps() {
    for round_shape in [Shape2D::circle(0.5), Shape2D::capsule(0.0, 0.5)] {
        let spin = ShapeSweep {
            start: Transform2D::IDENTITY,
            linear_displacement: Vec2::ZERO,
            angular_displacement: 10.0 * std::f32::consts::TAU,
            local_center: Vec2::ZERO,
        };
        let floor = ShapeSweep {
            start: Transform2D::from_position(Vec2::new(0.0, 1.0)),
            linear_displacement: Vec2::ZERO,
            angular_displacement: 0.0,
            local_center: Vec2::ZERO,
        };
        assert!(
            swept_contact_motion(&round_shape, spin, &Shape2D::rect(8.0, 1.0), floor).is_none()
        );
    }
}

#[test]
fn angular_face_contact_uses_the_closing_witness_instead_of_zero_mean_velocity() {
    let rod = Shape2D::rect(6.0, 0.2);
    let turn = ShapeSweep {
        start: Transform2D::IDENTITY,
        linear_displacement: Vec2::ZERO,
        angular_displacement: std::f32::consts::TAU,
        local_center: Vec2::ZERO,
    };
    let ground = ShapeSweep {
        start: Transform2D::from_position(Vec2::new(0.0, 0.6)),
        linear_displacement: Vec2::ZERO,
        angular_displacement: 0.0,
        local_center: Vec2::ZERO,
    };
    let hit = swept_contact_motion(&rod, turn, &Shape2D::rect(8.0, 1.0), ground).unwrap();
    assert_eq!(hit.status, SweepStatus::Impact);
    assert_eq!(hit.fraction, 0.0);
    assert!(hit.point.x > 2.9);
    assert!(hit.normal.y > 0.99);
}
