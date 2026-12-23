use super::*;
use crate::{
    body::BodyBuilder,
    math::Rot2,
    narrowphase::ContactPoint,
    shapes::{ConvexPolygon, Shape2D},
    world::PhysicsWorld,
};

#[test]
fn all_manifolds_share_the_same_incoming_restitution_state() {
    let left = BodyHandle {
        index: 0,
        generation: 1,
    };
    let right = BodyHandle {
        index: 1,
        generation: 1,
    };
    let falling = BodyHandle {
        index: 2,
        generation: 1,
    };
    let bodies = vec![
        Some(
            BodyBuilder::static_body(Shape2D::rect(1.0, 1.0))
                .position((-0.5, 0.0))
                .build(left),
        ),
        Some(
            BodyBuilder::static_body(Shape2D::rect(1.0, 1.0))
                .position((0.5, 0.0))
                .build(right),
        ),
        Some(
            BodyBuilder::dynamic(Shape2D::rect(2.0, 1.0))
                .mass(1.0)
                .position((0.0, 1.0))
                .linear_velocity((0.0, -10.0))
                .build(falling),
        ),
    ];
    let contact = |ground, x, warm| ContactManifold {
        body_a: ground,
        body_b: falling,
        normal: Vec2::Y,
        points: smallvec::smallvec![ContactPoint {
            position: Vec2::new(x, 0.5),
            depth: 0.0,
            feature_id: FeatureId::default(),
            normal_impulse: warm,
            tangent_impulse: 0.0,
        }],
        friction: 0.0,
        restitution: 1.0,
        is_sensor: false,
    };
    let config = SolverConfig {
        velocity_iterations: 8,
        position_iterations: 0,
        ..SolverConfig::default()
    };
    for reverse in [false, true] {
        let mut bodies = bodies.clone();
        let mut contacts = vec![contact(left, -0.5, 5.0), contact(right, 0.5, 0.0)];
        if reverse {
            contacts.reverse();
        }
        let mut scratch = SolverScratch::default();
        solve_constraints(
            &mut bodies,
            &mut contacts,
            &mut [],
            &config,
            0.01,
            &mut scratch,
        );
        for contact in &scratch.prepared {
            assert!((contact.points[0].velocity_bias - 10.0).abs() < 1e-6);
        }
        let body = bodies[falling.index()].as_ref().unwrap();
        assert!(
            (body.linear_velocity.y - 10.0).abs() < 1e-3,
            "bounce: {:?}",
            body.linear_velocity
        );
        assert!(
            body.angular_velocity.abs() < 1e-3,
            "spurious spin: {}",
            body.angular_velocity
        );
    }
}

#[test]
fn interpolating_offset_geometry_preserves_the_center_of_mass_path() {
    let shape = Shape2D::Polygon(
        ConvexPolygon::from_points(&[
            Vec2::new(1.0, -1.0),
            Vec2::new(3.0, -1.0),
            Vec2::new(3.0, 1.0),
            Vec2::new(1.0, 1.0),
        ])
        .unwrap(),
    );
    let mut body = BodyBuilder::dynamic(shape).build(BodyHandle::INVALID);
    let previous_center = body.world_center_of_mass();
    let next_center = previous_center + Vec2::new(3.0, 4.0);
    body.rotation = Rot2::from_radians(120.0_f32.to_radians());
    body.position = next_center - body.rotation.rotate(body.local_center_of_mass);
    for alpha in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let transform = body.interpolated_transform(alpha);
        let center = transform.transform_point(body.local_center_of_mass);
        assert!(center.distance(previous_center.lerp(next_center, alpha)) < 1e-5);
    }
    assert!(
        body.interpolated_transform(1.0)
            .rotation
            .rotate(Vec2::X)
            .distance(body.rotation.rotate(Vec2::X))
            < 1e-6
    );
}

#[test]
fn exactly_zero_loads_do_not_wake_or_reset_sleep_progress() {
    for sleeping in [false, true] {
        let mut body = BodyBuilder::dynamic(Shape2D::circle(1.0)).build(BodyHandle::INVALID);
        body.is_sleeping = sleeping;
        body.sleep_time = 0.75;
        body.apply_force(Vec2::ZERO);
        body.apply_force_at_point(Vec2::ZERO, Vec2::new(2.0, 3.0));
        body.apply_torque(0.0);
        body.apply_impulse(Vec2::ZERO);
        body.apply_impulse_at_point(Vec2::ZERO, Vec2::new(2.0, 3.0));
        body.apply_angular_impulse(0.0);
        assert_eq!(body.is_sleeping, sleeping);
        assert_eq!(body.sleep_time, 0.75);
        assert_eq!(body.linear_velocity, Vec2::ZERO);
        assert_eq!(body.angular_velocity, 0.0);
    }
}

#[test]
fn an_offset_weld_does_not_break_from_transient_linear_reaction_to_a_pure_angular_load() {
    let run = |break_force: Option<f32>| {
        let mut world = PhysicsWorld::new(Vec2::ZERO).with_config(SolverConfig {
            substeps: 1,
            velocity_iterations: 16,
            position_iterations: 0,
            ..SolverConfig::default()
        });
        let a = world.add_body(BodyBuilder::static_body(Shape2D::circle(0.1)));
        let b = world.add_body(
            BodyBuilder::dynamic(Shape2D::circle(std::f32::consts::SQRT_2))
                .mass(1.0)
                .angular_velocity(1.0)
                .linear_damping(0.0)
                .angular_damping(0.0)
                .can_sleep(false),
        );
        assert!((world.body(b).unwrap().inertia - 1.0).abs() < 1e-6);
        let mut weld = Joint::weld(a, b, Vec2::X, Vec2::X, 0.0);
        weld.break_force = break_force;
        let handle = world.add_joint(weld);
        world.step(0.1);
        let weld = world.joint(handle).unwrap();
        assert!(!weld.broken);
        let force = weld.reaction_force(10.0);
        let torque = weld.reaction_torque(10.0);
        // The first linear iteration produces 5 N, but the angular lock and
        // subsequent iterations cancel that force. The final load is a torque.
        assert!(force.length() < 0.001, "unexpected linear load: {force:?}");
        assert!((torque + 10.0).abs() < 0.001, "torque: {torque}");
        (force, torque, world.body(b).unwrap().linear_velocity)
    };
    let unbreakable = run(None);
    let breakable = run(Some(1.0));
    assert_eq!(breakable, unbreakable);
}

#[test]
fn broken_joint_diagnostics_preserve_the_breaking_substep_load() {
    for substeps in [1, 4] {
        let mut world = PhysicsWorld::new(Vec2::ZERO).with_config(SolverConfig {
            substeps,
            velocity_iterations: 8,
            ..SolverConfig::default()
        });
        let a =
            world.add_body(BodyBuilder::static_body(Shape2D::circle(0.1)).position((-3.0, 0.0)));
        let b = world.add_body(
            BodyBuilder::dynamic(Shape2D::circle(0.5))
                .mass(1.0)
                .linear_velocity((3.0, 0.0))
                .angular_velocity(4.0)
                .linear_damping(0.0)
                .angular_damping(0.0)
                .can_sleep(false),
        );
        let handle = world.add_joint(
            Joint::weld(a, b, Vec2::new(3.0, 0.0), Vec2::ZERO, 0.0)
                .with_break_force(1.0)
                .with_break_torque(1.0),
        );
        world.step(0.1);
        let inverse_substep = substeps as f32 / 0.1;
        let joint = world.joint(handle).unwrap();
        assert!(joint.broken);
        assert_eq!(joint.last_solve_dt(), Some(0.1 / substeps as f32));
        let force = joint.reaction_force(inverse_substep);
        let torque = joint.reaction_torque(inverse_substep);
        assert!(force.distance(Vec2::new(-3.0 * inverse_substep, 0.0)) < 1e-4);
        assert!((torque + 0.5 * inverse_substep).abs() < 1e-4);

        world.step(0.2);
        let joint = world.joint(handle).unwrap();
        assert!(joint.broken);
        assert_eq!(joint.reaction_force(inverse_substep), force);
        assert_eq!(joint.reaction_torque(inverse_substep), torque);
        assert_eq!(joint.last_solve_dt(), Some(0.1 / substeps as f32));
    }
}

fn flat_box_contact(
    fixed_rotation: bool,
    velocity: Vec2,
    spin: f32,
) -> (Vec<Option<RigidBody>>, ContactManifold) {
    let a = BodyHandle {
        index: 0,
        generation: 1,
    };
    let b = BodyHandle {
        index: 1,
        generation: 1,
    };
    let ground = BodyBuilder::static_body(Shape2D::rect(4.0, 1.0)).build(a);
    let body = BodyBuilder::dynamic(Shape2D::rect(2.0, 1.0))
        .position((0.0, 0.99))
        .mass(1.0)
        .fixed_rotation(fixed_rotation)
        .linear_velocity(velocity)
        .angular_velocity(spin)
        .build(b);
    let manifold = crate::narrowphase::collide_shapes(
        a,
        &ground.shape,
        ground.transform(),
        b,
        &body.shape,
        body.transform(),
    )
    .unwrap();
    assert_eq!(manifold.points.len(), 2);
    (vec![Some(ground), Some(body)], manifold)
}

#[test]
fn a_flat_two_point_impact_has_no_order_dependent_spin_with_one_iteration() {
    let (bodies, mut manifold) = flat_box_contact(false, Vec2::new(0.0, -10.0), 0.0);
    manifold.friction = 0.0;
    manifold.restitution = 1.0;
    let config = SolverConfig {
        velocity_iterations: 1,
        position_iterations: 0,
        ..SolverConfig::default()
    };
    for reverse in [false, true] {
        let mut bodies = bodies.clone();
        let mut contacts = [manifold.clone()];
        if reverse {
            contacts[0].points.reverse();
        }
        let mut scratch = SolverScratch::default();
        solve_constraints(
            &mut bodies,
            &mut contacts,
            &mut [],
            &config,
            0.01,
            &mut scratch,
        );
        let body = bodies[1].as_ref().unwrap();
        assert!((body.linear_velocity.y - 10.0).abs() < 1e-5);
        assert!(body.angular_velocity.abs() < 1e-5);
        for point in &contacts[0].points {
            assert!((point.normal_impulse - 10.0).abs() < 1e-5);
        }
    }
}

#[test]
fn a_two_point_normal_solve_releases_the_separating_contact() {
    let (mut bodies, mut manifold) = flat_box_contact(false, Vec2::Y, 10.0);
    manifold.friction = 0.0;
    manifold.restitution = 0.0;
    let mut contacts = [manifold];
    let config = SolverConfig {
        velocity_iterations: 1,
        position_iterations: 0,
        ..SolverConfig::default()
    };
    solve_constraints(
        &mut bodies,
        &mut contacts,
        &mut [],
        &config,
        0.01,
        &mut SolverScratch::default(),
    );
    let body = bodies[1].as_ref().unwrap();
    let contact = &contacts[0];
    assert_eq!(
        contact
            .points
            .iter()
            .filter(|point| point.normal_impulse == 0.0)
            .count(),
        1
    );
    for point in &contact.points {
        let speed = body
            .velocity_at_world_point(point.position)
            .dot(contact.normal);
        assert!(point.normal_impulse >= 0.0);
        assert!(speed >= -1e-5);
        if point.normal_impulse > 0.0 {
            assert!(speed.abs() < 1e-5);
        }
    }
}

#[test]
fn first_iteration_friction_uses_current_load_and_releases_excess_cached_friction() {
    for cached in [false, true] {
        let (mut bodies, mut manifold) = flat_box_contact(true, Vec2::new(10.0, -1.0), 0.0);
        manifold.friction = 0.5;
        manifold.restitution = 0.0;
        if cached {
            for point in &mut manifold.points {
                point.normal_impulse = 100.0;
                point.tangent_impulse = 10.0;
            }
        }
        let mut contacts = [manifold];
        let config = SolverConfig {
            velocity_iterations: 1,
            position_iterations: 0,
            ..SolverConfig::default()
        };
        let mut scratch = SolverScratch::default();
        solve_constraints(
            &mut bodies,
            &mut contacts,
            &mut [],
            &config,
            0.01,
            &mut scratch,
        );
        // Fixed rotation makes these two normal rows dependent: the scalar
        // fallback must remain finite and obey the same Coulomb load bound.
        assert!(scratch.prepared[0].normal_block.is_none());
        let body = bodies[1].as_ref().unwrap();
        assert!((body.linear_velocity.x - 9.5).abs() < 1e-5);
        assert!(body.linear_velocity.y.abs() < 1e-5);
        for point in &contacts[0].points {
            assert!(point.tangent_impulse.abs() <= 0.5 * point.normal_impulse + 1e-6);
        }
    }
}

#[test]
fn warm_starting_reduces_loaded_chain_drift_at_one_velocity_iteration() {
    let run = |warm_start_factor| {
        let handles = [0, 1, 2].map(|index| BodyHandle {
            index,
            generation: 1,
        });
        let mut bodies = vec![Some(
            BodyBuilder::static_body(Shape2D::circle(0.1)).build(handles[0]),
        )];
        for i in 1..3 {
            bodies.push(Some(
                BodyBuilder::dynamic(Shape2D::circle(0.1))
                    .mass(1.0)
                    .position((i as f32, 0.0))
                    .build(handles[i]),
            ));
        }
        let mut joints = vec![
            Some(Joint::distance(
                handles[0],
                handles[1],
                Vec2::ZERO,
                Vec2::ZERO,
                1.0,
            )),
            Some(Joint::distance(
                handles[1],
                handles[2],
                Vec2::ZERO,
                Vec2::ZERO,
                1.0,
            )),
        ];
        let config = SolverConfig {
            velocity_iterations: 1,
            position_iterations: 0,
            warm_start_factor,
            ..SolverConfig::default()
        };
        let mut scratch = SolverScratch::default();
        // Hold the geometry at its rest configuration to isolate velocity
        // convergence under the same repeated external load.
        for _ in 0..24 {
            for body in bodies[1..].iter_mut().flatten() {
                body.linear_velocity.x += 1.0;
            }
            solve_constraints(
                &mut bodies,
                &mut [],
                &mut joints,
                &config,
                0.1,
                &mut scratch,
            );
        }
        bodies[2].as_ref().unwrap().linear_velocity.x.abs()
    };
    let cold = run(0.0);
    let warm = run(1.0);
    assert!(cold > 0.9);
    assert!(warm < cold * 0.1, "chain drift: cold={cold}, warm={warm}");
}

#[test]
fn warm_started_joint_chain_replays_exactly_after_snapshot_restore() {
    let mut world = PhysicsWorld::new(Vec2::new(0.0, 9.81)).with_config(SolverConfig {
        substeps: 2,
        velocity_iterations: 2,
        ..SolverConfig::default()
    });
    let anchor = world.add_body(BodyBuilder::static_body(Shape2D::circle(0.1)));
    let mut previous = anchor;
    let mut bodies = Vec::new();
    let mut joints = Vec::new();
    for i in 1..=4 {
        let body = world.add_body(
            BodyBuilder::dynamic(Shape2D::circle(0.1))
                .mass(1.0)
                .position((0.0, i as f32))
                .can_sleep(false),
        );
        joints.push(world.add_joint(Joint::distance(previous, body, Vec2::ZERO, Vec2::ZERO, 1.0)));
        bodies.push(body);
        previous = body;
    }
    world.body_mut(previous).unwrap().apply_impulse(Vec2::X);
    for _ in 0..24 {
        world.step(1.0 / 60.0);
    }
    let snapshot = crate::snapshot::WorldSnapshot::capture(&world, 24);
    let advance = |world: &mut PhysicsWorld| {
        for _ in 0..16 {
            world.step(1.0 / 60.0);
        }
        let state: Vec<_> = bodies
            .iter()
            .map(|&handle| {
                let body = world.body(handle).unwrap();
                (body.position, body.linear_velocity, body.angular_velocity)
            })
            .collect();
        let loads: Vec<_> = joints
            .iter()
            .map(|&handle| {
                let joint = world.joint(handle).unwrap();
                (
                    joint.reaction_force(joint.last_solve_dt().unwrap().recip()),
                    joint.last_solve_dt(),
                )
            })
            .collect();
        (state, loads)
    };
    let expected = advance(&mut world);
    snapshot.restore(&mut world);
    assert_eq!(advance(&mut world), expected);
}

#[test]
fn sleeping_joints_retain_their_last_load_and_actual_solve_duration() {
    let mut world = PhysicsWorld::new(Vec2::ZERO).with_config(SolverConfig {
        substeps: 1,
        ..SolverConfig::default()
    });
    let a = world.add_body(
        BodyBuilder::dynamic(Shape2D::circle(0.25))
            .mass(1.0)
            .linear_velocity((2.0, 0.0))
            .linear_damping(0.0),
    );
    let b = world.add_body(
        BodyBuilder::dynamic(Shape2D::circle(0.25))
            .mass(1.0)
            .position((2.0, 0.0)),
    );
    let handle = world.add_joint(Joint::distance(a, b, Vec2::ZERO, Vec2::ZERO, 2.0));
    world.step(0.1);
    let force = world.joint(handle).unwrap().reaction_force(10.0);
    assert!(force.length() > 0.0);
    for body in world.bodies_mut() {
        body.put_to_sleep();
    }
    world.config.substeps = 4;
    world.step(0.2);
    assert!(world.body(a).unwrap().is_sleeping && world.body(b).unwrap().is_sleeping);
    let joint = world.joint(handle).unwrap();
    assert_eq!(joint.last_solve_dt(), Some(0.1));
    assert_eq!(joint.reaction_force(10.0), force);
}
