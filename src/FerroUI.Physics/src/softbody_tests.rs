use super::*;
use crate::body::{BodyBuilder, BodyHandle};

fn bounds() -> Aabb2 {
    Aabb2::new(Vec2::splat(-1000.0), Vec2::splat(1000.0))
}

fn blob() -> SoftBody2D {
    SoftBody2D::circle_blob(Vec2::ZERO, 1.0, 8, 1.0, 0.0, bounds(), 0)
}

#[test]
fn cloth_and_soft_bodies_reject_nonfinite_time_without_changing_state() {
    let mut cloth = ClothMesh::grid(Vec2::ZERO, 2, 2, 1.0, 0.0, None, bounds());
    let mut soft = blob();
    let cloth_positions: Vec<_> = cloth.nodes.iter().map(|n| n.pos).collect();
    let soft_positions: Vec<_> = soft.nodes.iter().map(|n| n.pos).collect();
    for dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0] {
        cloth.step(dt, Vec2::Y, Vec2::X, 0.0, &[]);
        soft.step(dt, Vec2::Y, &[]);
    }
    assert_eq!(
        cloth.nodes.iter().map(|n| n.pos).collect::<Vec<_>>(),
        cloth_positions
    );
    assert_eq!(
        soft.nodes.iter().map(|n| n.pos).collect::<Vec<_>>(),
        soft_positions
    );
}

#[test]
fn a_tear_brush_intersects_the_whole_link_not_only_its_midpoint() {
    let mut cloth = ClothMesh::grid(Vec2::ZERO, 2, 2, 10.0, 0.0, None, bounds());
    cloth.constraints.truncate(1);
    assert_eq!(cloth.tear_at(Vec2::new(0.2, 0.2), 0.1), 0);
    assert_eq!(cloth.tear_at(Vec2::new(0.2, 0.0), 0.1), 1);
    assert_eq!(cloth.active_constraint_count(), 0);
}

#[test]
fn soft_nodes_escape_shape_centres_and_sweep_against_segments() {
    for shape in [
        Shape2D::circle(1.0),
        Shape2D::rect(2.0, 2.0),
        Shape2D::capsule(1.0, 0.5),
    ] {
        let body = BodyBuilder::static_body(shape).build(BodyHandle::INVALID);
        let mut node = SoftNode {
            pos: Vec2::ZERO,
            prev_pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            inv_mass: 1.0,
        };
        collide_soft_node_with_bodies(&mut node, &[&body], 0.05, CollisionFilter::ALL, 0.001);
        assert!(node.pos.is_finite());
        assert!(!body.shape.contains_point(body.transform(), node.pos));
        assert_eq!(
            node.vel,
            Vec2::ZERO,
            "depenetration must not launch a resting node"
        );
    }

    let body = BodyBuilder::static_body(Shape2D::Segment {
        a: Vec2::new(-2.0, 0.0),
        b: Vec2::new(2.0, 0.0),
    })
    .restitution(0.0)
    .build(BodyHandle::INVALID);
    let mut node = SoftNode {
        pos: Vec2::new(0.0, 5.0),
        prev_pos: Vec2::new(0.0, -5.0),
        vel: Vec2::ZERO,
        inv_mass: 1.0,
    };
    collide_soft_node_with_bodies(&mut node, &[&body], 0.05, CollisionFilter::ALL, 0.01);
    assert!((node.pos.y + 0.05).abs() < 1e-5);
    assert_eq!(node.vel, Vec2::ZERO);
}

#[test]
fn fast_soft_nodes_sweep_against_every_rigid_primitive() {
    let shapes = [
        Shape2D::circle(0.5),
        Shape2D::rect(0.1, 3.0),
        Shape2D::capsule(1.0, 0.3),
        Shape2D::Polygon(crate::shapes::ConvexPolygon::rectangle(0.1, 1.5)),
        Shape2D::segment(Vec2::new(0.0, -2.0), Vec2::new(0.0, 2.0)),
    ];
    for shape in shapes {
        let body = BodyBuilder::static_body(shape)
            .restitution(0.0)
            .friction(0.0)
            .build(BodyHandle::INVALID);
        let mut node = SoftNode {
            pos: Vec2::new(5.0, 0.0),
            prev_pos: Vec2::new(-5.0, 0.0),
            vel: Vec2::ZERO,
            inv_mass: 1.0,
        };
        collide_soft_node_with_bodies(&mut node, &[&body], 0.05, CollisionFilter::ALL, 0.01);
        assert!(
            node.pos.x < 0.0,
            "tunneled through {:?}: {:?}",
            body.shape,
            node.pos
        );
        assert!(
            node.vel.length() < 1e-3,
            "failed to stop at {:?}: {:?}",
            body.shape,
            node.vel
        );
        let gap = crate::narrowphase::shape_distance(
            &Shape2D::Circle { radius: 0.05 },
            Transform2D::from_position(node.pos),
            &body.shape,
            body.transform(),
        )
        .unwrap();
        assert!(gap.distance <= 2e-5);
    }
}

#[test]
fn soft_contact_uses_surface_velocity_friction_and_restitution() {
    let platform = BodyBuilder::kinematic(Shape2D::rect(4.0, 0.1))
        .linear_velocity((2.0, 0.0))
        .friction(1.0)
        .restitution(0.0)
        .build(BodyHandle::INVALID);
    let mut velocity = Vec2::new(0.0, 5.0);
    resolve_soft_contact_velocity(&mut velocity, -Vec2::Y, Vec2::ZERO, &platform);
    assert_eq!(velocity, Vec2::new(2.0, 0.0));

    let wall = BodyBuilder::static_body(Shape2D::rect(0.1, 4.0))
        .friction(0.0)
        .restitution(0.5)
        .build(BodyHandle::INVALID);
    let mut node = SoftNode {
        pos: Vec2::new(1.0, 0.0),
        prev_pos: Vec2::new(-1.0, 0.0),
        vel: Vec2::ZERO,
        inv_mass: 1.0,
    };
    collide_soft_node_with_bodies(&mut node, &[&wall], 0.05, CollisionFilter::ALL, 0.1);
    assert!((node.vel.x + 10.0).abs() < 1e-5);
    assert!(
        (node.pos.x + 0.65).abs() < 2e-5,
        "bounce must consume the remaining substep: {:?}",
        node.pos
    );
}

#[test]
fn cloth_collision_filter_and_sensors_do_not_block_motion() {
    for sensor in [false, true] {
        let obstacle = BodyBuilder::static_body(Shape2D::rect(0.1, 10.0))
            .sensor(sensor)
            .filter(CollisionFilter::new(2, 2))
            .build(BodyHandle::INVALID);
        let mut cloth = ClothMesh::grid(Vec2::new(-1.0, -1.0), 2, 2, 0.2, 0.0, None, bounds());
        cloth.constraints.clear();
        cloth.substeps = 1;
        cloth.damping = 1.0;
        cloth.collision_filter = if sensor {
            CollisionFilter::ALL
        } else {
            CollisionFilter::new(1, 1)
        };
        for node in &mut cloth.nodes {
            node.inv_mass = 1.0;
            node.vel = Vec2::new(20.0, 0.0);
        }
        cloth.step(0.1, Vec2::ZERO, Vec2::ZERO, 0.0, &[&obstacle]);
        assert!((cloth.nodes[0].pos.x - 1.0).abs() < 1e-5);
    }
}

#[test]
fn arena_projection_does_not_create_outward_velocity() {
    let mut node = SoftNode {
        pos: Vec2::new(2.0, 3.0),
        prev_pos: Vec2::ZERO,
        vel: Vec2::new(4.0, 5.0),
        inv_mass: 1.0,
    };
    collide_soft_node_with_bounds(&mut node, Aabb2::new(-Vec2::ONE, Vec2::ONE), 1.0);
    assert_eq!(node.pos, Vec2::ONE);
    assert_eq!(node.vel, Vec2::ZERO);
}

#[test]
fn soft_nodes_slide_into_corners_independently_of_obstacle_order() {
    let wall = BodyBuilder::static_body(Shape2D::rect(0.1, 10.0))
        .friction(0.0)
        .restitution(0.0)
        .build(BodyHandle::INVALID);
    let floor = BodyBuilder::static_body(Shape2D::rect(10.0, 0.1))
        .friction(0.0)
        .restitution(0.0)
        .build(BodyHandle::INVALID);
    for bodies in [[&wall, &floor], [&floor, &wall]] {
        let mut node = SoftNode {
            pos: Vec2::splat(2.0),
            prev_pos: Vec2::splat(-2.0),
            vel: Vec2::ZERO,
            inv_mass: 1.0,
        };
        collide_soft_node_with_bodies(&mut node, &bodies, 0.05, CollisionFilter::ALL, 0.1);
        assert!(
            node.pos.distance(Vec2::splat(-0.1)) < 2e-5,
            "{:?}",
            node.pos
        );
        assert!(node.vel.length() < 1e-3);
    }
    let mut node = SoftNode {
        pos: Vec2::new(1.0, 2.0),
        prev_pos: Vec2::new(-1.0, -2.0),
        vel: Vec2::ZERO,
        inv_mass: 1.0,
    };
    collide_soft_node_with_bodies(&mut node, &[&wall], 0.05, CollisionFilter::ALL, 0.1);
    assert!(node.pos.distance(Vec2::new(-0.1, 2.0)) < 2e-5);
    assert!(node.vel.distance(Vec2::new(0.0, 40.0)) < 1e-3);
}

#[test]
fn soft_collision_iteration_limit_never_integrates_an_unchecked_remainder() {
    let left = BodyBuilder::static_body(Shape2D::rect(0.1, 10.0))
        .position((-0.5, 0.0))
        .friction(0.0)
        .restitution(1.0)
        .build(BodyHandle::INVALID);
    let right = BodyBuilder::static_body(Shape2D::rect(0.1, 10.0))
        .position((0.5, 0.0))
        .friction(0.0)
        .restitution(1.0)
        .build(BodyHandle::INVALID);
    let mut node = SoftNode {
        pos: Vec2::new(10.0, 0.0),
        prev_pos: Vec2::ZERO,
        vel: Vec2::ZERO,
        inv_mass: 1.0,
    };
    collide_soft_node_with_bodies(&mut node, &[&left, &right], 0.05, CollisionFilter::ALL, 0.1);
    assert!(
        node.pos.x.abs() <= 0.40002,
        "collision budget tunneled: {:?}",
        node.pos
    );
    assert!((node.vel.x.abs() - 100.0).abs() < 1e-3);
}

#[test]
fn area_is_translation_stable_and_pressure_is_winding_independent() {
    let distant = SoftBody2D::circle_blob(Vec2::splat(1_000_000.0), 2.0, 8, 1.0, 0.0, bounds(), 0);
    assert!((10.0..14.0).contains(&distant.current_area()));

    let mut ccw = blob();
    ccw.constraints.clear();
    ccw.pressure = 1.2;
    ccw.substeps = 1;
    let mut cw = ccw.clone();
    cw.nodes.reverse();
    ccw.step(0.01, Vec2::ZERO, &[]);
    cw.step(0.01, Vec2::ZERO, &[]);
    assert!((ccw.current_area() - cw.current_area()).abs() < 1e-5);
    assert!(ccw.current_area() > ccw.rest_area);
}

#[test]
fn whole_body_and_local_impulses_have_the_requested_momentum() {
    let mut soft = blob();
    soft.nodes.truncate(3);
    soft.nodes[0].inv_mass = 1.0;
    soft.nodes[1].inv_mass = 0.5;
    soft.nodes[2].inv_mass = 0.0;
    soft.apply_impulse(Vec2::new(6.0, -3.0));
    let momentum = soft.nodes[0].vel + soft.nodes[1].vel * 2.0;
    assert!(momentum.distance(Vec2::new(6.0, -3.0)) < 1e-6);
    assert_eq!(soft.nodes[2].vel, Vec2::ZERO);
    assert!(soft.apply_impulse_at_node(1, Vec2::new(4.0, 0.0)));
    assert!(!soft.apply_impulse_at_node(2, Vec2::X));
    assert!(!soft.apply_impulse_at_node(99, Vec2::X));
    let momentum = soft.nodes[0].vel + soft.nodes[1].vel * 2.0;
    assert!(momentum.distance(Vec2::new(10.0, -3.0)) < 1e-6);
}

#[test]
fn soft_body_constraints_report_stress_and_can_tear() {
    let mut soft = blob();
    let constraint = &mut soft.constraints[0];
    constraint.rest_length *= 0.1;
    constraint.tear_ratio = Some(2.0);
    soft.step(0.01, Vec2::ZERO, &[]);
    assert!(soft.constraints[0].broken);
    assert!(soft.constraints[0].stretch_ratio > 2.0);
}

#[test]
fn collapsed_distance_constraints_separate_without_nan() {
    let mut nodes = vec![
        SoftNode {
            pos: Vec2::ZERO,
            prev_pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            inv_mass: 1.0
        };
        2
    ];
    let mut constraints = [DistanceConstraint {
        a: 0,
        b: 1,
        rest_length: 2.0,
        compliance: 0.0,
        tear_ratio: None,
        broken: false,
        stretch_ratio: 1.0,
    }];
    solve_distances(&mut nodes, &mut constraints, 0.01);
    assert!((nodes[0].pos.distance(nodes[1].pos) - 2.0).abs() < 1e-6);
}

#[test]
fn damping_retention_is_consistent_across_frame_subdivision() {
    let mut one = ClothMesh::grid(Vec2::ZERO, 2, 2, 1.0, 0.0, None, bounds());
    one.constraints.clear();
    one.substeps = 1;
    one.damping = 0.9;
    for node in &mut one.nodes {
        node.inv_mass = 1.0;
        node.vel = Vec2::X;
    }
    let mut divided = one.clone();
    one.step(1.0 / 30.0, Vec2::ZERO, Vec2::ZERO, 0.0, &[]);
    for _ in 0..2 {
        divided.step(1.0 / 60.0, Vec2::ZERO, Vec2::ZERO, 0.0, &[]);
    }
    assert!((one.nodes[0].vel.x - divided.nodes[0].vel.x).abs() < 1e-5);
}
