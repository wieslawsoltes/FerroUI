use super::*;
use crate::{body::BodyBuilder, shapes::Shape2D};

fn dynamic(position: Vec2) -> RigidBody {
    BodyBuilder::dynamic(Shape2D::circle(0.5))
        .position(position)
        .mass(1.0)
        .build(BodyHandle::INVALID)
}

fn fixed() -> RigidBody {
    BodyBuilder::static_body(Shape2D::circle(0.1)).build(BodyHandle::INVALID)
}

#[test]
fn rotating_rails_and_wheel_guides_transport_their_attached_body() {
    for wheel in [false, true] {
        let mut a = BodyBuilder::kinematic(Shape2D::circle(0.1))
            .angular_velocity(1.0)
            .build(BodyHandle::INVALID);
        let mut b = dynamic(Vec2::new(2.0, 0.0));
        let mut joint = if wheel {
            Joint::wheel(
                a.handle,
                b.handle,
                Vec2::ZERO,
                Vec2::ZERO,
                Vec2::X,
                2.0,
                0.7,
            )
        } else {
            Joint::prismatic(a.handle, b.handle, Vec2::ZERO, Vec2::ZERO, Vec2::X)
        };
        solve_joint_velocity(&mut joint, &mut a, Some(&mut b), 0.1);
        assert!((b.linear_velocity.y - 2.0).abs() < 1e-6);
    }
}

#[test]
fn wheel_guide_uses_the_same_jacobian_for_mass_velocity_and_impulse() {
    let mut a = dynamic(Vec2::ZERO);
    let mut b = dynamic(Vec2::new(2.0, 0.0));
    b.linear_velocity.y = 1.0;
    let before = a.inertia * a.angular_velocity
        + b.inertia * b.angular_velocity
        + b.position.cross(b.linear_velocity * b.mass);
    let mut joint = Joint::wheel(
        a.handle,
        b.handle,
        Vec2::ZERO,
        Vec2::ZERO,
        Vec2::X,
        2.0,
        0.7,
    );
    solve_joint_velocity(&mut joint, &mut a, Some(&mut b), 0.1);
    let guide_speed = axis_velocity(&a, &b, Vec2::Y, 2.0, 0.0);
    assert!(guide_speed.abs() < 1e-5, "guide speed: {guide_speed}");
    let after = a.inertia * a.angular_velocity
        + b.inertia * b.angular_velocity
        + b.position.cross(b.linear_velocity * b.mass);
    assert!(
        (after - before).abs() < 1e-5,
        "angular momentum: {before} -> {after}"
    );
}

#[test]
fn equal_joint_limits_lock_motion_without_first_crossing_the_limit() {
    let mut a = fixed();
    let mut b = dynamic(Vec2::ZERO);
    b.angular_velocity = 10.0;
    let mut hinge =
        Joint::revolute(a.handle, b.handle, Vec2::ZERO, Vec2::ZERO).with_limits(0.0, 0.0);
    solve_joint_velocity(&mut hinge, &mut a, Some(&mut b), 0.1);
    assert!(b.angular_velocity.abs() < 1e-5);

    b.linear_velocity.x = 10.0;
    let mut rail =
        Joint::prismatic(a.handle, b.handle, Vec2::ZERO, Vec2::ZERO, Vec2::X).with_limits(0.0, 0.0);
    solve_joint_velocity(&mut rail, &mut a, Some(&mut b), 0.1);
    assert!(b.linear_velocity.x.abs() < 1e-5);
}

#[test]
fn predictive_limit_and_reaction_force_do_not_depend_on_iteration_count() {
    let run = |iterations| {
        let mut a = fixed();
        let mut b = dynamic(Vec2::new(0.9, 0.0));
        b.linear_velocity.x = 10.0;
        let mut rail = Joint::prismatic(a.handle, b.handle, Vec2::ZERO, Vec2::ZERO, Vec2::X)
            .with_limits(-1.0, 1.0);
        for _ in 0..iterations {
            solve_joint_velocity(&mut rail, &mut a, Some(&mut b), 0.1);
        }
        assert!((b.linear_velocity.x - 1.0).abs() < 1e-5);
        assert!((rail.reaction_force(10.0).x + 90.0).abs() < 1e-4);
        rail.reaction_force(10.0)
    };
    assert!(run(1).distance(run(16)) < 1e-5);
}

#[test]
fn rope_releases_accumulated_tension_and_predicts_tautness() {
    let mut a = fixed();
    let mut b = dynamic(Vec2::new(2.0, 0.0));
    let mut rope = Joint::rope(a.handle, b.handle, Vec2::ZERO, Vec2::ZERO, 1.0);
    solve_joint_velocity(&mut rope, &mut a, Some(&mut b), 0.1);
    assert!(rope.reaction_force(10.0).x < 0.0);
    b.linear_velocity.x = -20.0;
    solve_joint_velocity(&mut rope, &mut a, Some(&mut b), 0.1);
    assert_eq!(rope.reaction_force(10.0), Vec2::ZERO);
    b.position.x = 0.5;
    b.linear_velocity.x = 20.0;
    solve_joint_velocity(&mut rope, &mut a, Some(&mut b), 0.1);
    assert!((b.linear_velocity.x - 5.0).abs() < 1e-5);
}

#[test]
fn target_prismatic_and_wheel_all_observe_break_force() {
    let mut a = fixed();
    let mut b = dynamic(Vec2::ZERO);
    let mut target =
        Joint::target(b.handle, Vec2::ZERO, Vec2::new(10.0, 0.0), 100.0).with_break_force(0.5);
    solve_joint_velocity(&mut target, &mut b, None, 0.1);
    finalize_joint_velocity(&mut target, 0.1);
    assert!(target.broken);

    for wheel in [false, true] {
        let mut b = dynamic(Vec2::new(0.0, 1.0));
        let mut joint = if wheel {
            Joint::wheel(
                a.handle,
                b.handle,
                Vec2::ZERO,
                Vec2::ZERO,
                Vec2::X,
                2.0,
                0.7,
            )
        } else {
            Joint::prismatic(a.handle, b.handle, Vec2::ZERO, Vec2::ZERO, Vec2::X)
        }
        .with_break_force(0.5);
        solve_joint_velocity(&mut joint, &mut a, Some(&mut b), 0.1);
        finalize_joint_velocity(&mut joint, 0.1);
        assert!(joint.broken);
    }
}

#[test]
fn torque_breakage_is_independent_of_linear_force() {
    let mut a = fixed();
    let mut b = dynamic(Vec2::ZERO);
    b.angular_velocity = 10.0;
    let mut weld = Joint::weld(a.handle, b.handle, Vec2::ZERO, Vec2::ZERO, 0.0)
        .with_break_force(1.0)
        .with_break_torque(0.5);
    solve_joint_velocity(&mut weld, &mut a, Some(&mut b), 0.1);
    finalize_joint_velocity(&mut weld, 0.1);
    assert_eq!(weld.reaction_force(10.0), Vec2::ZERO);
    assert!(weld.reaction_torque(10.0).abs() > 0.5);
    assert!(weld.broken);
}

#[test]
fn a_zero_force_target_cannot_accelerate_a_body() {
    let mut body = dynamic(Vec2::ZERO);
    let mut joint = Joint::target(body.handle, Vec2::ZERO, Vec2::new(10.0, 0.0), 0.0);
    solve_joint_velocity(&mut joint, &mut body, None, 0.1);
    assert_eq!(body.linear_velocity, Vec2::ZERO);
    assert_eq!(joint.reaction_force(10.0), Vec2::ZERO);
}

#[test]
fn zero_length_rods_and_ropes_hold_coincident_anchors() {
    for rope in [false, true] {
        let mut a = fixed();
        let mut b = dynamic(Vec2::ZERO);
        b.linear_velocity = Vec2::new(3.0, 7.0);
        let mut joint = if rope {
            Joint::rope(a.handle, b.handle, Vec2::ZERO, Vec2::ZERO, 0.0)
        } else {
            Joint::distance(a.handle, b.handle, Vec2::ZERO, Vec2::ZERO, 0.0)
        };
        solve_joint_velocity(&mut joint, &mut a, Some(&mut b), 0.1);
        assert!(b.linear_velocity.length() < 1e-6);
        assert!(joint.reaction_force(10.0).length() > 0.0);
    }
}

#[test]
fn a_collapsed_rod_recovers_its_nonzero_rest_length() {
    let mut a = fixed();
    let mut b = dynamic(Vec2::ZERO);
    let mut joint = Joint::distance(a.handle, b.handle, Vec2::ZERO, Vec2::ZERO, 2.0);
    solve_joint_velocity(&mut joint, &mut a, Some(&mut b), 0.1);
    assert!(b.linear_velocity.is_finite());
    assert!(b.linear_velocity.x > 0.0);
}

fn cached_distance_load() -> (RigidBody, RigidBody, Joint) {
    let mut a = fixed();
    let mut b = dynamic(Vec2::X);
    b.linear_velocity = Vec2::X;
    let mut joint = Joint::distance(a.handle, b.handle, Vec2::ZERO, Vec2::ZERO, 1.0);
    let mut arena = JointRowArena::default();
    let prepared = prepare_joint(&mut joint, &a, Some(&b), 0.1, 1.0, &mut arena).unwrap();
    prepared.warm_start(&mut joint, &mut a, Some(&mut b), &arena);
    prepared.solve(&mut joint, &mut a, Some(&mut b), &arena);
    finalize_joint_velocity(&mut joint, 0.1);
    (a, b, joint)
}

#[test]
fn joint_warm_start_scales_with_the_previous_actual_solve_duration() {
    let (mut a, mut b, mut joint) = cached_distance_load();
    assert_eq!(joint.last_solve_dt(), Some(0.1));
    assert!(joint.reaction_force(10.0).distance(Vec2::new(-10.0, 0.0)) < 1e-5);
    b.linear_velocity = Vec2::new(2.0, 0.0);
    let mut arena = JointRowArena::default();
    let prepared = prepare_joint(&mut joint, &a, Some(&b), 0.2, 1.0, &mut arena).unwrap();
    prepared.warm_start(&mut joint, &mut a, Some(&mut b), &arena);
    assert!(b.linear_velocity.length() < 1e-6);
    assert!(joint.reaction_force(5.0).distance(Vec2::new(-10.0, 0.0)) < 1e-5);
    prepared.solve(&mut joint, &mut a, Some(&mut b), &arena);
    finalize_joint_velocity(&mut joint, 0.2);
    assert_eq!(joint.last_solve_dt(), Some(0.2));
}

#[test]
fn joint_cache_is_invalidated_by_definition_endpoint_mass_and_centroid_changes() {
    let (a, b, joint) = cached_distance_load();
    for change in 0..4 {
        let (mut a, mut b, mut joint) = (a.clone(), b.clone(), joint.clone());
        match change {
            0 => {
                if let JointKind::Distance { rest_length, .. } = &mut joint.kind {
                    *rest_length = 2.0;
                }
            }
            1 => {
                b.handle = BodyHandle {
                    index: 4,
                    generation: 2,
                };
                joint.body_b = b.handle;
            }
            2 => b.inv_mass *= 0.5,
            3 => b.local_center_of_mass = Vec2::new(0.5, 0.0),
            _ => unreachable!(),
        }
        let mut arena = JointRowArena::default();
        let prepared = prepare_joint(&mut joint, &a, Some(&b), 0.1, 1.0, &mut arena).unwrap();
        prepared.warm_start(&mut joint, &mut a, Some(&mut b), &arena);
        assert_eq!(joint.impulse_linear, Vec2::ZERO);
        assert_eq!(b.linear_velocity, Vec2::ZERO);
    }
}

#[test]
fn rebasing_a_target_preserves_its_warm_start_identity() {
    let mut body = dynamic(Vec2::ZERO);
    let mut joint = Joint::target(body.handle, Vec2::ZERO, Vec2::new(4.0, 2.0), 100.0);
    let mut arena = JointRowArena::default();
    let prepared = prepare_joint(&mut joint, &body, None, 0.1, 1.0, &mut arena).unwrap();
    prepared.warm_start(&mut joint, &mut body, None, &arena);
    prepared.solve(&mut joint, &mut body, None, &arena);
    finalize_joint_velocity(&mut joint, 0.1);
    let expected = joint.impulse_linear;
    assert!(expected.length() > 0.0);
    let shift = Vec2::new(128.0, -64.0);
    assert!(joint.can_shift_origin(shift));
    joint.shift_origin(shift);
    body.position -= shift;
    body.linear_velocity = Vec2::ZERO;
    let mut arena = JointRowArena::default();
    let prepared = prepare_joint(&mut joint, &body, None, 0.1, 1.0, &mut arena).unwrap();
    prepared.warm_start(&mut joint, &mut body, None, &arena);
    assert!(joint.impulse_linear.distance(expected) < 1e-6);
    assert!(body.linear_velocity.distance(expected * body.inv_mass) < 1e-6);
}

#[test]
fn valid_large_masses_do_not_make_point_constraints_artificially_singular() {
    let mut a = fixed();
    let mut b = BodyBuilder::dynamic(Shape2D::circle(0.5))
        .mass(1e8)
        .linear_velocity((1.0, 0.0))
        .build(BodyHandle::INVALID);
    let mut joint = Joint::revolute(a.handle, b.handle, Vec2::ZERO, Vec2::ZERO);
    solve_joint_velocity(&mut joint, &mut a, Some(&mut b), 0.1);
    assert!(b.linear_velocity.length() < 1e-6);
    assert!(joint.impulse_linear.is_finite());
}

#[test]
fn spring_frequency_response_is_consistent_across_mass_scales() {
    let run = |mass| {
        let mut a = fixed();
        let mut b = BodyBuilder::dynamic(Shape2D::circle(0.5))
            .mass(mass)
            .position((2.0, 0.0))
            .build(BodyHandle::INVALID);
        let mut joint = Joint::spring(a.handle, b.handle, Vec2::ZERO, Vec2::ZERO, 1.0, 2.0, 0.7);
        solve_joint_velocity(&mut joint, &mut a, Some(&mut b), 0.01);
        assert!(b.linear_velocity.is_finite());
        assert!(b.linear_velocity.x < 0.0);
        b.linear_velocity.x
    };
    let expected = run(1.0);
    for mass in [1e-30, 1e-8, 1e8] {
        assert!((run(mass) - expected).abs() < 1e-5);
    }
}
