use crate::prelude::*;

#[test]
fn target_ignores_body_b_in_collision_islands_waking_and_removal() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let driven = world.add_body(BodyBuilder::dynamic(Shape2D::circle(0.25)).can_sleep(false));
    let other = world.add_body(BodyBuilder::dynamic(Shape2D::circle(0.25)).position((5.0, 0.0)));
    world.body_mut(other).unwrap().put_to_sleep();
    let mut target = Joint::target(driven, Vec2::ZERO, Vec2::ZERO, 10.0);
    target.body_b = other;
    let target = world.add_joint(target);
    assert!(world.body(other).unwrap().is_sleeping);
    world.step(1.0 / 60.0);
    assert!(world.body(other).unwrap().is_sleeping);
    world.joint_mut(target).unwrap().collide_connected = false;
    assert!(world.body(other).unwrap().is_sleeping);
    world.body_mut(other).unwrap().position = Vec2::new(0.25, 0.0);
    world.step(1.0 / 60.0);
    assert!(
        !world.contacts().is_empty(),
        "Target must not exclude an unrelated body from collision"
    );
    world.remove_body(other);
    assert!(
        world.joint(target).is_some(),
        "removing ignored body B must preserve the Target"
    );
}

#[test]
fn shared_filters_select_motion_types_sensors_and_generational_exclusions() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let fixed = world.add_body(BodyBuilder::static_body(Shape2D::circle(1.0)).position((5.0, 0.0)));
    let dynamic = world.add_body(BodyBuilder::dynamic(Shape2D::circle(1.0)).position((5.0, 0.0)));
    world.add_body(BodyBuilder::kinematic(Shape2D::circle(1.0)).position((5.0, 0.0)));
    let sensor = world.add_body(
        BodyBuilder::dynamic(Shape2D::circle(1.0))
            .position((5.0, 0.0))
            .sensor(true),
    );
    let filter = QueryFilter::SOLIDS.dynamic_only();
    let ray = Ray2::new(Vec2::ZERO, Vec2::X);
    assert_eq!(world.raycast(ray, 10.0, filter).unwrap().body, dynamic);
    assert_eq!(world.point_query(Vec2::new(5.0, 0.0), filter), [dynamic]);
    assert_eq!(
        world.aabb_query(
            Aabb2::new(Vec2::new(4.0, -1.0), Vec2::new(6.0, 1.0)),
            filter
        ),
        [dynamic]
    );
    assert_eq!(
        world.overlap_query(
            &Shape2D::circle(0.25),
            Transform2D::new(Vec2::new(5.0, 0.0), 0.0),
            filter
        ),
        [dynamic]
    );
    assert_eq!(
        world
            .closest_point_filtered(Vec2::new(3.0, 0.0), 2.0, filter)
            .unwrap()
            .body,
        dynamic
    );
    assert_eq!(
        world
            .shape_cast_filtered(
                &Shape2D::circle(0.25),
                Transform2D::IDENTITY,
                Vec2::X,
                10.0,
                filter
            )
            .unwrap()
            .body,
        dynamic
    );
    assert_eq!(
        world
            .raycast(ray, 10.0, QueryFilter::ALL.sensors_only())
            .unwrap()
            .body,
        sensor
    );
    let excluded = [fixed, dynamic];
    assert!(world
        .raycast(ray, 10.0, filter.excluding_bodies(&excluded))
        .is_none());
    world.remove_body(dynamic);
    let replacement =
        world.add_body(BodyBuilder::dynamic(Shape2D::circle(1.0)).position((5.0, 0.0)));
    assert_ne!(dynamic, replacement);
    assert_eq!(
        world
            .raycast(ray, 10.0, filter.excluding(dynamic))
            .unwrap()
            .body,
        replacement
    );
}

#[test]
fn ray_entries_are_sorted_include_endpoints_and_resolve_ties_after_edits() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let far = world.add_body(BodyBuilder::static_body(Shape2D::circle(1.0)).position((8.0, 0.0)));
    let first = world.add_body(BodyBuilder::static_body(Shape2D::circle(1.0)).position((5.0, 0.0)));
    let second =
        world.add_body(BodyBuilder::static_body(Shape2D::circle(1.0)).position((5.0, 0.0)));
    let ray = Ray2 {
        origin: Vec2::ZERO,
        direction: Vec2::new(2.0, 0.0),
    };
    let mut hits = Vec::with_capacity(16);
    for dirty in [false, true, false] {
        if dirty {
            world.body_mut(second).unwrap().position = Vec2::new(5.0, 0.0);
        } else {
            world.synchronize_queries();
        }
        assert_eq!(
            world.raycast(ray, 2.0, QueryFilter::ALL).unwrap().body,
            first
        );
        world.raycast_all_into(ray, 3.5, QueryFilter::ALL, &mut hits);
        assert_eq!(
            hits.iter().map(|hit| hit.body).collect::<Vec<_>>(),
            [first, second, far]
        );
        assert_eq!(hits[2].toi, 3.5);
        assert_eq!(hits[2].point, ray.point_at(hits[2].toi));
        assert_eq!(hits.capacity(), 16);
        let mut visited = 0;
        world.raycast_visit(ray, 10.0, QueryFilter::ALL, |_| {
            visited += 1;
            false
        });
        assert_eq!(visited, 1);
    }

    let mut surface_world = PhysicsWorld::new(Vec2::ZERO);
    let first = surface_world.add_body(BodyBuilder::static_body(Shape2D::Segment {
        a: Vec2::new(0.0, -1.0),
        b: Vec2::new(0.0, 1.0),
    }));
    let second = surface_world.add_body(BodyBuilder::static_body(Shape2D::Segment {
        a: Vec2::new(0.0, 1.0),
        b: Vec2::new(0.0, -1.0),
    }));
    let hits = surface_world.raycast_all(ray, 0.0, QueryFilter::ALL);
    assert_eq!(
        hits.iter().map(|hit| hit.body).collect::<Vec<_>>(),
        [first, second]
    );
    assert_eq!(
        surface_world
            .raycast(ray, 0.0, QueryFilter::ALL)
            .unwrap()
            .body,
        first
    );
}

#[test]
fn ray_parameterization_survives_tiny_directions_and_rejects_invalid_inputs() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let body = world.add_body(BodyBuilder::static_body(Shape2D::circle(1.0)).position((5.0, 0.0)));
    for scale in [1.0, 1e-13, 1e-20, 1e20] {
        let ray = Ray2 {
            origin: Vec2::ZERO,
            direction: Vec2::new(scale, 0.0),
        };
        let hit = world.raycast(ray, 5.0 / scale, QueryFilter::ALL).unwrap();
        assert_eq!(hit.body, body);
        assert!(
            hit.point.distance(Vec2::new(4.0, 0.0)) < 1e-5,
            "{scale}: {hit:?}"
        );
    }
    for scale in [f32::from_bits(1), 1e-20, 1e20, f32::MAX] {
        let ray = Ray2::new(Vec2::ZERO, Vec2::new(scale, 0.0));
        assert_eq!(ray.direction, Vec2::X);
        assert_eq!(
            world.raycast(ray, 4.0, QueryFilter::ALL).unwrap().body,
            body
        );
        let cast = world
            .shape_cast_filtered(
                &Shape2D::circle(0.25),
                Transform2D::IDENTITY,
                Vec2::new(scale, 0.0),
                10.0,
                QueryFilter::ALL,
            )
            .unwrap();
        assert!((cast.toi - 3.75).abs() < 1e-4);
    }
    for ray in [
        Ray2 {
            origin: Vec2::ZERO,
            direction: Vec2::ZERO,
        },
        Ray2 {
            origin: Vec2::new(f32::NAN, 0.0),
            direction: Vec2::X,
        },
        Ray2 {
            origin: Vec2::ZERO,
            direction: Vec2::new(f32::INFINITY, 0.0),
        },
    ] {
        assert!(world.raycast(ray, 10.0, QueryFilter::ALL).is_none());
    }
    let mut hits = world.raycast_all(Ray2::new(Vec2::ZERO, Vec2::X), 10.0, QueryFilter::ALL);
    world.raycast_all_into(
        Ray2::new(Vec2::ZERO, Vec2::X),
        f32::NAN,
        QueryFilter::ALL,
        &mut hits,
    );
    assert!(hits.is_empty());
}

#[test]
fn overlap_queries_reject_bounding_box_false_positives_and_use_updated_geometry() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let near = world.add_body(BodyBuilder::static_body(Shape2D::circle(0.25)).position((1.1, 0.0)));
    let diagonal =
        world.add_body(BodyBuilder::static_body(Shape2D::circle(0.25)).position((1.2, 1.2)));
    let bounds = Aabb2::from_center_half_extents(Vec2::ZERO, Vec2::splat(1.0));
    assert_eq!(world.aabb_query(bounds, QueryFilter::ALL).len(), 2);
    let mut hits = Vec::with_capacity(4);
    world.overlap_query_into(
        &Shape2D::circle(1.0),
        Transform2D::IDENTITY,
        QueryFilter::ALL,
        &mut hits,
    );
    assert_eq!(hits, [near]);
    world.body_mut(diagonal).unwrap().position = Vec2::new(-0.5, 0.0);
    world.overlap_query_into(
        &Shape2D::circle(1.0),
        Transform2D::IDENTITY,
        QueryFilter::ALL.excluding(near),
        &mut hits,
    );
    assert_eq!(hits, [diagonal]);
    assert_eq!(hits.capacity(), 4);
}

#[test]
fn overlap_queries_include_corner_and_segment_touches_without_a_manifold() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let corner =
        world.add_body(BodyBuilder::static_body(Shape2D::rect(2.0, 2.0)).position((2.0, 2.0)));
    assert_eq!(
        world.overlap_query(
            &Shape2D::rect(2.0, 2.0),
            Transform2D::IDENTITY,
            QueryFilter::ALL
        ),
        [corner]
    );
    world.body_mut(corner).unwrap().position += Vec2::splat(1e-5);
    assert!(world
        .overlap_query(
            &Shape2D::rect(2.0, 2.0),
            Transform2D::IDENTITY,
            QueryFilter::ALL
        )
        .is_empty());

    let segment = Shape2D::Segment {
        a: Vec2::ZERO,
        b: Vec2::X,
    };
    let line = world.add_body(BodyBuilder::static_body(segment.clone()));
    assert_eq!(
        world.overlap_query(
            &segment,
            Transform2D::new(Vec2::new(0.5, 0.0), 0.0),
            QueryFilter::ALL
        ),
        [line]
    );
    // A representable gap, even below the distance routine's contact tolerance,
    // cannot be an overlap when the tight bounds are disjoint.
    assert!(world
        .overlap_query(
            &segment,
            Transform2D::new(Vec2::new(0.5, 1e-8), 0.0),
            QueryFilter::ALL
        )
        .is_empty());
}

#[test]
fn origin_shift_preserves_contacts_sleep_interpolation_targets_and_fields() {
    let mut world = PhysicsWorld::new(Vec2::ZERO).with_config(SolverConfig {
        substeps: 1,
        ..SolverConfig::default()
    });
    let shift = Vec2::new(1024.0, -2048.0);
    world.add_body(BodyBuilder::static_body(Shape2D::circle(1.0)).position(shift));
    let ball = world
        .add_body(BodyBuilder::dynamic(Shape2D::circle(1.0)).position(shift + Vec2::new(1.5, 0.0)));
    world.step(1.0 / 60.0);
    let target = world.add_joint(Joint::target(
        ball,
        Vec2::ZERO,
        shift + Vec2::new(3.0, 4.0),
        100.0,
    ));
    let region = Aabb2::new(shift - Vec2::splat(10.0), shift + Vec2::splat(10.0));
    world.add_force_field(ForceField::Wind {
        acceleration: Vec2::X,
        region: Some(region),
    });
    world.add_force_field(ForceField::Radial {
        center: shift,
        strength: 1.0,
        radius: 10.0,
        falloff_power: 1.0,
    });
    world.add_force_field(ForceField::NewtonianGravity {
        center: shift,
        mu: 1.0,
        min_radius: 0.1,
        max_radius: 10.0,
    });
    world.add_force_field(ForceField::Vortex {
        center: shift,
        tangent_strength: 1.0,
        inward_strength: 1.0,
        radius: 10.0,
    });
    world.add_force_field(ForceField::Buoyancy {
        region,
        fluid_density: 1.0,
        linear_drag: 0.1,
        angular_drag: 0.1,
    });
    world.body_mut(ball).unwrap().is_sleeping = true;
    let before = world.body(ball).unwrap().clone();
    let point = world.contacts()[0].points[0].position;
    let impulse = world.contacts()[0].points[0].normal_impulse;
    world.shift_origin(shift).unwrap();
    let after = world.body(ball).unwrap();
    assert_eq!(after.position, before.position - shift);
    assert_eq!(after.prev_position, before.prev_position - shift);
    assert_eq!(after.linear_velocity, before.linear_velocity);
    assert_eq!(after.is_sleeping, before.is_sleeping);
    assert_eq!(after.sleep_time, before.sleep_time);
    assert_eq!(world.contacts()[0].points[0].position, point - shift);
    assert_eq!(world.contacts()[0].points[0].normal_impulse, impulse);
    assert!(
        matches!(world.joint(target).unwrap().kind, JointKind::Target { target, .. } if target == Vec2::new(3.0, 4.0))
    );
    assert!(
        matches!(world.force_fields()[0], ForceField::Wind { region: Some(bounds), .. } if bounds.min == Vec2::splat(-10.0))
    );
    for field in &world.force_fields()[1..4] {
        match field {
            ForceField::Radial { center, .. }
            | ForceField::NewtonianGravity { center, .. }
            | ForceField::Vortex { center, .. } => assert_eq!(*center, Vec2::ZERO),
            _ => unreachable!(),
        }
    }
    assert!(
        matches!(world.force_fields()[4], ForceField::Buoyancy { region: bounds, .. } if bounds.max == Vec2::splat(10.0))
    );
    assert!(world
        .raycast(
            Ray2::new(Vec2::new(-5.0, 0.0), Vec2::X),
            10.0,
            QueryFilter::ALL
        )
        .is_some());
    assert!(world.collision_events().iter().all(|event| match event {
        CollisionEvent::Started { point, .. } | CollisionEvent::Persisted { point, .. } =>
            point.length() < 10.0,
        CollisionEvent::Ended { .. } => true,
    }));
}

#[test]
fn rebasing_history_preserves_redo_and_same_build_replay() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let handle = world.add_body(
        BodyBuilder::dynamic(Shape2D::circle(0.25))
            .position((128.0, 64.0))
            .linear_velocity((1.0, 0.0))
            .can_sleep(false),
    );
    world.add_joint(Joint::target(
        handle,
        Vec2::ZERO,
        Vec2::new(130.0, 64.0),
        100.0,
    ));
    let mut history = WorldHistory::new(4);
    for _ in 0..3 {
        world.step(1.0 / 60.0);
        history.record(&world);
    }
    assert!(history.step_back(&mut world));
    let before = world.body(handle).unwrap().position;
    history
        .shift_origin(&mut world, Vec2::new(128.0, 64.0))
        .unwrap();
    assert_eq!(history.cursor(), 1);
    assert_eq!(
        world.body(handle).unwrap().position,
        before - Vec2::new(128.0, 64.0)
    );
    assert!(history.step_forward(&mut world));
    let snapshot = WorldSnapshot::capture(&world, 4);
    world.step(1.0 / 120.0);
    let expected = world.body(handle).unwrap().clone();
    snapshot.restore(&mut world);
    world.step(1.0 / 120.0);
    let actual = world.body(handle).unwrap();
    assert_eq!(actual.position, expected.position);
    assert_eq!(actual.linear_velocity, expected.linear_velocity);
}

#[test]
fn origin_shift_validates_all_history_before_mutating_any_state() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let body =
        world.add_body(BodyBuilder::static_body(Shape2D::circle(1.0)).position((f32::MAX, 0.0)));
    let mut history = WorldHistory::new(2);
    history.record(&world);
    world.body_mut(body).unwrap().position = Vec2::ZERO;
    world.synchronize_queries();
    let shift = Vec2::new(-f32::MAX, 0.0);
    assert_eq!(
        history.shift_origin(&mut world, shift),
        Err(OriginShiftError::NonFiniteResult)
    );
    assert_eq!(world.body(body).unwrap().position, Vec2::ZERO);
    assert!(history.scrub(&mut world, 0.0));
    assert_eq!(world.body(body).unwrap().position.x, f32::MAX);
    assert_eq!(
        world.shift_origin(Vec2::new(f32::NAN, 0.0)),
        Err(OriginShiftError::NonFiniteOffset)
    );
    assert_eq!(world.body(body).unwrap().position.x, f32::MAX);
}

#[test]
fn origin_shift_refits_leaf_and_parent_bounds_after_local_precision_improves() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let shift = Vec2::new(1e9, 1e9);
    let mut handles = Vec::new();
    for index in 0..16 {
        handles.push(
            world.add_body(
                BodyBuilder::static_body(Shape2D::circle(0.05))
                    .position(shift + Vec2::new(index as f32 * 128.0, 0.0)),
            ),
        );
    }
    // Both the old local extent and fat margin round away at this magnitude.
    // Rebasing must refit parents around the newly representable tight geometry.
    world.shift_origin(shift).unwrap();
    for (index, handle) in handles.into_iter().enumerate() {
        let point = Vec2::new(index as f32 * 128.0 + 0.04, 0.0);
        assert_eq!(world.point_query(point, QueryFilter::ALL), [handle]);
        assert_eq!(
            world
                .raycast(
                    Ray2::new(point + Vec2::new(0.0, -1.0), Vec2::Y),
                    2.0,
                    QueryFilter::ALL
                )
                .unwrap()
                .body,
            handle
        );
    }
}
