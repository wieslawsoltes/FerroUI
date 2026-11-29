//! Headless examples of the reusable engine APIs; no UI or GPU initialization.
//! Run: cargo run -p ferroui-physics --example physics-engine-workbench

use ferroui_physics::prelude::*;

fn main() {
    println!(
        "Physics engine workbench — {}",
        SimdBackend::active().name()
    );
    relative_impact_and_replay();
    offset_center_and_reusable_queries();
    rotational_shape_sweep();
    joint_loads_and_island_sleep();
    filtered_scene_queries();
    large_world_replay();
}

fn filtered_scene_queries() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let actor = world.add_body(BodyBuilder::dynamic(Shape2D::circle(0.4)).position((1.0, 0.0)));
    let trigger = world.add_body(
        BodyBuilder::static_body(Shape2D::circle(0.6))
            .position((3.0, 0.0))
            .sensor(true),
    );
    let wall =
        world.add_body(BodyBuilder::static_body(Shape2D::rect(0.5, 3.0)).position((5.0, 0.0)));
    let filter = QueryFilter::SOLIDS.excluding(actor);
    let ray = Ray2::new(Vec2::ZERO, Vec2::X);
    let visible = world.raycast(ray, 10.0, filter).unwrap();
    assert_eq!(visible.body, wall);
    let mut entries = Vec::with_capacity(8);
    world.raycast_all_into(ray, 10.0, QueryFilter::ALL.excluding(actor), &mut entries);
    assert_eq!(
        entries.iter().map(|hit| hit.body).collect::<Vec<_>>(),
        [trigger, wall]
    );
    let mut nearby_triggers = Vec::with_capacity(8);
    world.overlap_query_into(
        &Shape2D::circle(1.0),
        Transform2D::new(Vec2::new(3.0, 0.0), 0.0),
        QueryFilter::ALL.sensors_only(),
        &mut nearby_triggers,
    );
    assert_eq!(nearby_triggers, [trigger]);
    println!(
        "Scene selection: blocking wall at {:.2}, {} sorted entries, {} exact trigger overlap",
        visible.toi,
        entries.len(),
        nearby_triggers.len()
    );
}

fn large_world_replay() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let local_origin = Vec2::new(4096.0, 2048.0);
    let body = world.add_body(
        BodyBuilder::dynamic(Shape2D::circle(0.25))
            .position(local_origin)
            .can_sleep(false),
    );
    world.add_joint(Joint::target(
        body,
        Vec2::ZERO,
        local_origin + Vec2::new(2.0, 0.0),
        50.0,
    ));
    let mut history = WorldHistory::new(120);
    for _ in 0..30 {
        world.step(1.0 / 60.0);
        history.record(&world);
    }
    let before = world.body(body).unwrap().position;
    history.shift_origin(&mut world, local_origin).unwrap();
    assert_eq!(world.body(body).unwrap().position, before - local_origin);
    assert!(history.step_back(&mut world));
    assert!(world.body(body).unwrap().position.length() < 3.0);
    assert!(history.step_forward(&mut world));
    let checkpoint = WorldSnapshot::capture(&world, 30);
    world.step(1.0 / 120.0);
    let expected = world.body(body).unwrap().position;
    checkpoint.restore(&mut world);
    world.step(1.0 / 120.0);
    assert_eq!(world.body(body).unwrap().position, expected);
    println!(
        "Origin shift: {} replay frames rebased, target and warm-start state retained",
        history.len()
    );
}

fn relative_impact_and_replay() {
    let mut world = PhysicsWorld::new(Vec2::ZERO).with_config(SolverConfig {
        substeps: 1,
        restitution_threshold: 0.0,
        ..SolverConfig::default()
    });
    let projectile = |x, velocity| {
        BodyBuilder::dynamic(Shape2D::circle(0.5))
            .position((x, 0.0))
            .linear_velocity((velocity, 0.0))
            .linear_damping(0.0)
            .mass(1.0)
            .friction(0.0)
            .restitution(1.0)
            .bullet(true)
    };
    let left = world.add_body(projectile(-5.0, 100.0));
    let right = world.add_body(projectile(5.0, -100.0));
    let checkpoint = WorldSnapshot::capture(&world, 0);
    let stats = world.step(0.1);
    let result = [
        world.body(left).unwrap().position,
        world.body(right).unwrap().position,
    ];
    assert_eq!(stats.ccd_clamped_substeps, 0);
    assert!(world.body(left).unwrap().linear_velocity.x < 0.0);
    assert!(world.body(right).unwrap().linear_velocity.x > 0.0);
    checkpoint.restore(&mut world);
    world.step(0.1);
    assert_eq!(
        result,
        [
            world.body(left).unwrap().position,
            world.body(right).unwrap().position
        ]
    );
    println!(
        "Moving-body impact: {} CCD event(s), exact same-build replay",
        stats.ccd_events
    );
}

fn offset_center_and_reusable_queries() {
    let shape = Shape2D::Polygon(
        ConvexPolygon::from_points(&[
            Vec2::new(4.0, -1.0),
            Vec2::new(6.0, -1.0),
            Vec2::new(6.0, 1.0),
            Vec2::new(4.0, 1.0),
        ])
        .unwrap(),
    );
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let rotor = world.add_body(
        BodyBuilder::dynamic(shape)
            .angular_velocity(1.0)
            .angular_damping(0.0),
    );
    let initial_center = world.body(rotor).unwrap().world_center_of_mass();
    for _ in 0..60 {
        world.step(1.0 / 60.0);
    }
    assert!(
        world
            .body(rotor)
            .unwrap()
            .world_center_of_mass()
            .distance(initial_center)
            < 1e-4
    );
    let mut hits = Vec::with_capacity(8);
    world.aabb_query_into(
        Aabb2::from_center_half_extents(initial_center, Vec2::splat(2.0)),
        CollisionFilter::ALL,
        &mut hits,
    );
    assert_eq!(hits, [rotor]);
    world.point_query_into(initial_center, CollisionFilter::ALL, &mut hits);
    assert_eq!(hits, [rotor]);
    println!(
        "Offset rotor: stationary mass center, reusable query capacity {}",
        hits.capacity()
    );
}

fn rotational_shape_sweep() {
    let rotor = Shape2D::rect(4.0, 0.1);
    let obstacle = Shape2D::circle(0.15);
    let sweep = ShapeSweep {
        start: Transform2D::IDENTITY,
        linear_displacement: Vec2::ZERO,
        angular_displacement: std::f32::consts::TAU,
        local_center: Vec2::ZERO,
    };
    let fixed = ShapeSweep {
        start: Transform2D::new(Vec2::new(0.0, 1.5), 0.0),
        angular_displacement: 0.0,
        ..sweep
    };
    let hit = swept_contact_motion(&rotor, sweep, &obstacle, fixed).unwrap();
    assert!(hit.fraction > 0.0 && hit.fraction < 0.25);
    println!(
        "Full-turn sweep: impact fraction {:.6}, witness {:?}",
        hit.fraction, hit.point
    );
}

fn joint_loads_and_island_sleep() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let a = world.add_body(BodyBuilder::dynamic(Shape2D::circle(0.25)));
    let b = world.add_body(BodyBuilder::dynamic(Shape2D::circle(0.25)).position((2.0, 0.0)));
    let rod = world
        .add_joint(Joint::distance(a, b, Vec2::ZERO, Vec2::ZERO, 2.0).with_break_force(1000.0));
    for _ in 0..120 {
        world.step(1.0 / 60.0);
    }
    assert!(world.body(a).unwrap().is_sleeping && world.body(b).unwrap().is_sleeping);
    world.body_mut(a).unwrap().apply_force(Vec2::X);
    world.step(1.0 / 60.0);
    assert!(!world.body(a).unwrap().is_sleeping && !world.body(b).unwrap().is_sleeping);
    let inverse_substep_dt = 60.0 * world.config.substeps as f32;
    let joint = world.joint(rod).unwrap();
    println!(
        "Constraint island: both members woke; reaction {:?} N, {:.6} Nm",
        joint.reaction_force(inverse_substep_dt),
        joint.reaction_torque(inverse_substep_dt)
    );
}
