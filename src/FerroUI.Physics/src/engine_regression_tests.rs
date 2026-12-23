use crate::prelude::*;

fn world() -> PhysicsWorld {
    PhysicsWorld::new(Vec2::ZERO).with_config(SolverConfig {
        substeps: 1,
        restitution_threshold: 0.0,
        ..SolverConfig::default()
    })
}

fn moving_ball(x: f32, vx: f32) -> BodyBuilder {
    BodyBuilder::dynamic(Shape2D::circle(0.5))
        .position((x, 0.0))
        .linear_velocity((vx, 0.0))
        .linear_damping(0.0)
        .angular_damping(0.0)
        .restitution(1.0)
        .friction(0.0)
        .mass(1.0)
        .bullet(true)
}

fn offset_box(x: f32) -> Shape2D {
    Shape2D::Polygon(
        ConvexPolygon::from_points(&[
            Vec2::new(x - 1.0, -1.0),
            Vec2::new(x + 1.0, -1.0),
            Vec2::new(x + 1.0, 1.0),
            Vec2::new(x - 1.0, 1.0),
        ])
        .unwrap(),
    )
}

#[test]
fn offset_polygon_rotates_about_its_center_without_translating_its_mass() {
    let mut world = world();
    let body = world.add_body(
        BodyBuilder::dynamic(offset_box(10.0))
            .angular_velocity(1.0)
            .angular_damping(0.0)
            .linear_damping(0.0),
    );
    let before = world.body(body).unwrap().world_center_of_mass();
    assert!((world.body(body).unwrap().inertia - 8.0 / 3.0).abs() < 1e-5);
    world.step(0.5);
    let body = world.body(body).unwrap();
    assert!(body.world_center_of_mass().distance(before) < 1e-5);
    assert!(body.position.distance(Vec2::ZERO) > 1.0);
    assert!((body.angle - 0.5).abs() < 1e-6);
}

#[test]
fn impulse_through_offset_center_does_not_inject_torque() {
    let mut world = world();
    let handle = world.add_body(BodyBuilder::dynamic(offset_box(10.0)).mass(8.0));
    let body = world.body_mut(handle).unwrap();
    body.apply_impulse_at_point(Vec2::new(0.0, 8.0), body.world_center_of_mass());
    assert_eq!(body.angular_velocity, 0.0);
    assert!((body.linear_velocity.y - 1.0).abs() < 1e-6);
    assert!((body.inertia - 16.0 / 3.0).abs() < 1e-5);
}

#[test]
fn tiny_valid_shapes_retain_their_mass_and_rotational_freedom() {
    let mut world = world();
    let handle = world.add_body(BodyBuilder::dynamic(Shape2D::Box {
        half_extents: Vec2::splat(5e-5),
    }));
    let body = world.body(handle).unwrap();
    assert!((body.mass / 1e-8 - 1.0).abs() < 1e-5);
    assert!(body.inv_inertia.is_finite() && body.inv_inertia > 1e15);
    let override_handle = world.add_body(BodyBuilder::dynamic(Shape2D::circle(0.5)).mass(1e-8));
    assert_eq!(world.body(override_handle).unwrap().mass, 1e-8);
}

#[test]
fn moving_bullets_collide_in_relative_motion_and_exchange_momentum() {
    let mut world = world();
    let a = world.add_body(moving_ball(-5.0, 100.0));
    let b = world.add_body(moving_ball(5.0, -100.0));
    let stats = world.step(0.1);
    assert!(stats.ccd_events > 0);
    let (a, b) = (world.body(a).unwrap(), world.body(b).unwrap());
    assert!(a.position.x < b.position.x);
    assert!((a.linear_velocity.x + 100.0).abs() < 0.01);
    assert!((b.linear_velocity.x - 100.0).abs() < 0.01);
    assert!((a.linear_velocity.x + b.linear_velocity.x).abs() < 1e-5);
    assert!(world.collision_events().iter().any(|event| matches!(event, CollisionEvent::Started { impact_speed, .. } if *impact_speed > 199.0)));
}

#[test]
fn ccd_impulse_accelerates_the_dynamic_target_instead_of_reflecting_only_the_bullet() {
    let mut world = world();
    let a = world.add_body(moving_ball(-5.0, 100.0).restitution(0.0).mass(2.0));
    let b = world.add_body(moving_ball(0.0, 0.0).restitution(0.0).bullet(false));
    world.step(0.1);
    let (a, b) = (world.body(a).unwrap(), world.body(b).unwrap());
    assert!(b.linear_velocity.x > 60.0);
    assert!((2.0 * a.linear_velocity.x + b.linear_velocity.x - 200.0).abs() < 0.02);
    assert!((a.linear_velocity.x - b.linear_velocity.x).abs() < 0.02);
}

#[test]
fn moving_kinematic_obstacle_is_found_in_its_swept_bounds() {
    let mut world = world();
    let bullet = world.add_body(moving_ball(0.0, 50.0));
    let obstacle = world.add_body(
        BodyBuilder::kinematic(Shape2D::rect(0.2, 4.0))
            .position((10.0, 0.0))
            .linear_velocity((-100.0, 0.0))
            .restitution(1.0)
            .friction(0.0),
    );
    assert!(world.step(0.1).ccd_events > 0);
    let bullet = world.body(bullet).unwrap();
    let obstacle = world.body(obstacle).unwrap();
    assert!(bullet.position.x < obstacle.position.x);
    assert!((bullet.linear_velocity.x + 250.0).abs() < 0.05);
    assert!((obstacle.position.x - 0.0).abs() < 1e-4);
}

#[test]
fn ccd_subdivision_does_not_move_an_unrelated_rotating_center_of_mass() {
    let mut world = world();
    world.add_body(moving_ball(-5.0, 100.0));
    world.add_body(BodyBuilder::static_body(Shape2D::rect(0.2, 4.0)));
    let handle = world.add_body(
        BodyBuilder::dynamic(offset_box(2.0))
            .position((40.0, 0.0))
            .angular_velocity(std::f32::consts::PI / 0.1)
            .angular_damping(0.0),
    );
    let center = world.body(handle).unwrap().world_center_of_mass();
    assert!(world.step(0.1).ccd_events > 0);
    let body = world.body(handle).unwrap();
    assert!(body.world_center_of_mass().distance(center) < 1e-4);
    assert!((body.angle - std::f32::consts::PI).abs() < 1e-5);
    assert!(body.rotation.rotate(Vec2::X).distance(Vec2::new(-1.0, 0.0)) < 1e-5);
}

#[test]
fn angular_ccd_detects_a_full_turn_with_identical_endpoint_orientations() {
    let mut world = world();
    world.add_body(
        BodyBuilder::dynamic(Shape2D::rect(4.0, 0.1))
            .bullet(true)
            .angular_velocity(std::f32::consts::TAU)
            .angular_damping(0.0)
            .friction(0.0),
    );
    world.add_body(BodyBuilder::static_body(Shape2D::circle(0.15)).position((0.0, 1.5)));
    assert!(world.step(1.0).ccd_events > 0);
}

#[test]
fn waking_one_member_wakes_the_entire_joint_chain_in_the_same_step() {
    let mut world = world();
    let handles: Vec<_> = (0..4)
        .map(|i| {
            world.add_body(
                BodyBuilder::dynamic(Shape2D::circle(0.25)).position((i as f32 * 2.0, 0.0)),
            )
        })
        .collect();
    for pair in handles.windows(2) {
        world.add_joint(Joint::distance(
            pair[0],
            pair[1],
            Vec2::ZERO,
            Vec2::ZERO,
            2.0,
        ));
    }
    for body in world.bodies_mut() {
        body.put_to_sleep();
    }
    world
        .body_mut(handles[0])
        .unwrap()
        .apply_impulse(Vec2::new(0.01, 0.0));
    world.step(0.01);
    assert!(handles
        .iter()
        .all(|&handle| !world.body(handle).unwrap().is_sleeping));
}

#[test]
fn a_never_sleeping_member_keeps_its_whole_island_awake() {
    let mut world = world();
    world.config.sleep_time_threshold = 0.01;
    let a = world.add_body(BodyBuilder::dynamic(Shape2D::circle(0.25)).can_sleep(false));
    let b = world.add_body(BodyBuilder::dynamic(Shape2D::circle(0.25)).position((2.0, 0.0)));
    world.add_joint(Joint::distance(a, b, Vec2::ZERO, Vec2::ZERO, 2.0));
    for _ in 0..10 {
        world.step(0.02);
    }
    assert!(!world.body(b).unwrap().is_sleeping);
}

#[test]
fn changing_or_removing_a_joint_wakes_its_sleeping_members() {
    let mut world = world();
    let a = world.add_body(BodyBuilder::dynamic(Shape2D::circle(0.25)));
    let b = world.add_body(BodyBuilder::dynamic(Shape2D::circle(0.25)).position((2.0, 0.0)));
    let joint = world.add_joint(Joint::distance(a, b, Vec2::ZERO, Vec2::ZERO, 2.0));
    for body in world.bodies_mut() {
        body.put_to_sleep();
    }
    let _ = world.joint_mut(joint).unwrap();
    assert!(!world.body(a).unwrap().is_sleeping && !world.body(b).unwrap().is_sleeping);
    for body in world.bodies_mut() {
        body.put_to_sleep();
    }
    assert!(world.remove_joint(joint));
    assert!(!world.body(a).unwrap().is_sleeping && !world.body(b).unwrap().is_sleeping);
}

#[test]
fn adding_a_force_field_wakes_and_accelerates_sleeping_bodies() {
    let mut world = world();
    let body = world.add_body(BodyBuilder::dynamic(Shape2D::circle(0.5)).linear_damping(0.0));
    world.body_mut(body).unwrap().put_to_sleep();
    world.add_force_field(ForceField::Wind {
        acceleration: Vec2::X,
        region: None,
    });
    world.step(0.1);
    assert!((world.body(body).unwrap().linear_velocity.x - 0.1).abs() < 1e-6);
}

#[test]
fn query_output_storage_is_reused_and_empty_results_replace_previous_hits() {
    let mut world = world();
    let body = world.add_body(BodyBuilder::static_body(Shape2D::rect(2.0, 2.0)));
    let mut hits = Vec::with_capacity(16);
    let storage = hits.as_ptr();
    world.point_query_into(Vec2::ZERO, CollisionFilter::ALL, &mut hits);
    assert_eq!(hits, vec![body]);
    world.aabb_query_into(
        Aabb2::from_center_half_extents(Vec2::new(20.0, 0.0), Vec2::X),
        CollisionFilter::ALL,
        &mut hits,
    );
    assert!(hits.is_empty());
    assert_eq!(hits.as_ptr(), storage);
}

#[test]
fn filtered_broadphase_keeps_static_lower_indices_and_static_sensor_pairs() {
    let mut world = world();
    world.add_body(BodyBuilder::static_body(Shape2D::circle(1.0)));
    world.add_body(BodyBuilder::static_body(Shape2D::circle(1.0)).sensor(true));
    world.add_body(BodyBuilder::dynamic(Shape2D::circle(1.0)).position((1.5, 0.0)));
    world.step(0.01);
    assert!(!world.collision_events().is_empty());
    assert_eq!(
        world
            .trigger_events()
            .iter()
            .filter(|event| matches!(event, TriggerEvent::Entered { .. }))
            .count(),
        2
    );
}

#[test]
fn spatial_hash_extreme_cells_do_not_overflow_or_duplicate_callbacks() {
    let mut grid = crate::broadphase::SpatialHashGrid::new(1.0);
    grid.insert_point(1, f32::MAX, f32::MAX);
    grid.insert_point(2, -f32::MAX, -f32::MAX);
    let mut hits = Vec::new();
    grid.query_neighbors(f32::MAX, f32::MAX, |id| hits.push(id));
    assert_eq!(hits, vec![1]);
    hits.clear();
    grid.query_neighbors(-f32::MAX, -f32::MAX, |id| hits.push(id));
    assert_eq!(hits, vec![2]);
}

#[test]
fn fixed_rotation_rejects_prescribed_spin_and_later_velocity_edits() {
    let mut world = world();
    let handle = world.add_body(
        BodyBuilder::dynamic(Shape2D::rect(2.0, 1.0))
            .fixed_rotation(true)
            .angular_velocity(2.0),
    );
    world.step(0.1);
    assert_eq!(world.body(handle).unwrap().angle, 0.0);
    world.body_mut(handle).unwrap().angular_velocity = 4.0;
    world.step(0.1);
    assert_eq!(world.body(handle).unwrap().angle, 0.0);
    assert_eq!(world.body(handle).unwrap().angular_velocity, 0.0);
}

#[test]
fn a_joint_break_releases_its_collision_exclusion_before_ccd() {
    let mut world = world();
    let bullet = world.add_body(moving_ball(-5.0, 100.0));
    let wall = world.add_body(BodyBuilder::static_body(Shape2D::rect(0.2, 4.0)));
    let joint = world.add_joint(
        Joint::spring(bullet, wall, Vec2::ZERO, Vec2::ZERO, 5.0, 0.1, 0.01)
            .with_break_force(0.0001),
    );
    let stats = world.step(0.1);
    assert!(world.joint(joint).unwrap().broken);
    assert!(stats.ccd_events > 0);
    assert!(world.body(bullet).unwrap().position.x < 0.0);
}

#[test]
fn bvh_retires_oversized_motion_bounds_when_a_body_stops() {
    let mut bvh = DynamicBvh::new();
    let start = Aabb2::new(Vec2::ZERO, Vec2::splat(1.0));
    let proxy = bvh.insert(7, start);
    let moved = Aabb2::new(Vec2::new(2.0, 0.0), Vec2::new(3.0, 1.0));
    assert!(bvh.update(proxy, moved, Vec2::new(100.0, 0.0)));
    assert!(bvh.fat_aabb(proxy).unwrap().extents().x > 100.0);
    assert!(bvh.update(proxy, moved, Vec2::ZERO));
    assert!(bvh.fat_aabb(proxy).unwrap().contains_aabb(moved));
    assert!(bvh.fat_aabb(proxy).unwrap().extents().x < 2.0);
    assert!(!bvh.update(proxy, moved, Vec2::ZERO));
    let mut far_hits = 0;
    bvh.query_aabb(
        Aabb2::new(Vec2::new(50.0, 0.0), Vec2::new(51.0, 1.0)),
        |_| far_hits += 1,
    );
    assert_eq!(far_hits, 0);
}

#[test]
fn exhausting_the_ccd_budget_reports_unadvanced_time_without_tunneling() {
    let mut world = world();
    let bullet = world.add_body(moving_ball(0.0, 10000.0));
    for x in [-1.0, 1.0] {
        world.add_body(
            BodyBuilder::static_body(Shape2D::rect(0.1, 4.0))
                .position((x, 0.0))
                .friction(0.0)
                .restitution(1.0),
        );
    }
    let stats = world.step(0.1);
    assert_eq!(stats.ccd_clamped_substeps, 1);
    assert!(stats.ccd_unadvanced_seconds > 0.0 && stats.ccd_unadvanced_seconds < 0.1);
    assert_eq!(stats.ccd_events, 128);
    assert!(world.body(bullet).unwrap().position.x.abs() <= 0.451);
}

#[test]
fn replacing_joint_endpoints_wakes_the_new_assembly_and_survives_snapshot_restore() {
    let mut world = world();
    let handles: Vec<_> = (0..4)
        .map(|i| {
            world.add_body(
                BodyBuilder::dynamic(Shape2D::circle(0.25)).position((i as f32 * 2.0, 0.0)),
            )
        })
        .collect();
    let joint = world.add_joint(Joint::distance(
        handles[0],
        handles[1],
        Vec2::ZERO,
        Vec2::ZERO,
        1.0,
    ));
    for body in world.bodies_mut() {
        body.put_to_sleep();
    }
    let replacement = world.joint_mut(joint).unwrap();
    replacement.body_a = handles[2];
    replacement.body_b = handles[3];
    let snapshot = WorldSnapshot::capture(&world, 0);
    world.step(0.01);
    let expected = world.body(handles[2]).unwrap().linear_velocity;
    assert!(expected.length_squared() > 0.0);
    assert!(!world.body(handles[3]).unwrap().is_sleeping);
    snapshot.restore(&mut world);
    world.step(0.01);
    assert_eq!(world.body(handles[2]).unwrap().linear_velocity, expected);
}

#[test]
fn swept_bvh_traversal_clips_far_nodes_after_the_nearest_hit() {
    let mut bvh = DynamicBvh::new();
    for x in (1..65).rev() {
        bvh.insert(
            x,
            Aabb2::new(
                Vec2::new(x as f32 * 2.0, -0.5),
                Vec2::new(x as f32 * 2.0 + 1.0, 0.5),
            ),
        );
    }
    let mut visited = Vec::new();
    bvh.query_swept_aabb(
        Aabb2::from_center_half_extents(Vec2::ZERO, Vec2::splat(0.25)),
        Vec2::X,
        200.0,
        |index, _| {
            visited.push(index);
            1.75
        },
    );
    assert_eq!(visited, [1]);
}

#[test]
fn departing_rotational_contact_is_not_skipped_for_the_remaining_sweep() {
    let mut world = world();
    let rotor = world.add_body(
        BodyBuilder::dynamic(Shape2D::rect(6.0, 0.2))
            .angular_velocity(-std::f32::consts::TAU)
            .angular_damping(0.0)
            .friction(0.0)
            .bullet(true),
    );
    world.add_body(
        BodyBuilder::static_body(Shape2D::circle(0.2))
            .position((1.0, 0.3))
            .friction(0.0),
    );
    let stats = world.step(1.0);
    assert!(stats.ccd_events > 0 || stats.ccd_clamped_substeps > 0);
    assert!(world.body(rotor).unwrap().angle > -std::f32::consts::TAU + 1e-3);
}
