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
        let force = joint.reaction_force(inverse_substep);
        let torque = joint.reaction_torque(inverse_substep);
        assert!(force.distance(Vec2::new(-3.0 * inverse_substep, 0.0)) < 1e-4);
        assert!((torque + 0.5 * inverse_substep).abs() < 1e-4);

        world.step(0.2);
        let joint = world.joint(handle).unwrap();
        assert!(joint.broken);
        assert_eq!(joint.reaction_force(inverse_substep), force);
        assert_eq!(joint.reaction_torque(inverse_substep), torque);
    }
}
