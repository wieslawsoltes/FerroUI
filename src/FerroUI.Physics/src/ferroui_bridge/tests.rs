use super::*;
use ferroui_base::{Point, RelativeUnit};

fn child(parent: &Ref<Visual>, bounds: Rect) -> Ref<Visual> {
    let visual = Visual::new();
    visual.set_bounds(bounds);
    parent.visual_children().add(visual.clone());
    visual
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 0.002, "{actual} != {expected}");
}

fn close_point(actual: Point, expected: Point) {
    close(actual.x, expected.x);
    close(actual.y, expected.y);
}

#[test]
fn rooted_affine_motion_matches_world_geometry_and_preserves_application_transform() {
    let root = Visual::new();
    let panel = child(&root, Rect::new(130.0, 75.0, 360.0, 240.0));
    let parent_transform = MatrixTransform::with_matrix(
        Matrix::create_scale(1.8, 0.7)
            * Matrix::create_rotation(0.37)
            * Matrix::new(1.0, 0.2, 0.35, 1.0, 0.0, 0.0),
    );
    panel.set_render_transform(Some((&parent_transform).into()));
    panel.set_render_transform_origin(RelativePoint::CENTER);
    let visual = child(&panel, Rect::new(21.0, 32.0, 86.0, 42.0));
    visual.set_has_mirror_transform(true);
    visual.set_manipulation_transform(Some(Matrix::create_scale(0.9, 1.2)));
    let original = MatrixTransform::with_matrix(Matrix::new(1.1, 0.0, 0.0, 0.8, 9.0, -3.0));
    let original: Rc<dyn ITransform> = (&original).into();
    let origin = RelativePoint::new(8.0, 11.0, RelativeUnit::Absolute);
    visual.set_render_transform(Some(original.clone()));
    visual.set_render_transform_origin(origin);
    let corners = [
        Point::new(0.0, 0.0),
        Point::new(86.0, 0.0),
        Point::new(86.0, 42.0),
        Point::new(0.0, 42.0),
    ];
    let initial = corners.map(|corner| visual.translate_point(corner, &root).unwrap());
    let center = visual
        .translate_point(Point::new(43.0, 21.0), &root)
        .unwrap();
    let mut host = VisualPhysicsHost::with_root(&root, 64.0);
    let handle = host.attach_visual(&visual, None, VisualBodyOptions::default());
    for (corner, expected) in corners.into_iter().zip(initial) {
        close_point(visual.translate_point(corner, &root).unwrap(), expected);
    }
    let body = host.world.body_mut(handle).unwrap();
    close(body.position.x as f64 * 64.0, center.x);
    close(body.position.y as f64 * 64.0, center.y);
    let offset = Vec2::new(31.0, -19.0);
    body.set_position(body.position + offset / 64.0);
    body.set_angle(0.43);
    assert_eq!(host.step_and_sync(0.0).transforms_written, 1);
    let rotation = Matrix::create_rotation(0.43_f32 as f64);
    let mut expected_min = Vec2::splat(f32::INFINITY);
    let mut expected_max = Vec2::splat(f32::NEG_INFINITY);
    for (corner, initial) in corners.into_iter().zip(initial) {
        let relative = rotation.transform(Point::new(initial.x - center.x, initial.y - center.y));
        let expected = Point::new(
            relative.x + center.x + offset.x as f64,
            relative.y + center.y + offset.y as f64,
        );
        close_point(visual.translate_point(corner, &root).unwrap(), expected);
        expected_min.x = expected_min.x.min(expected.x as f32 / 64.0);
        expected_min.y = expected_min.y.min(expected.y as f32 / 64.0);
        expected_max.x = expected_max.x.max(expected.x as f32 / 64.0);
        expected_max.y = expected_max.y.max(expected.y as f32 / 64.0);
    }
    let aabb = host.world.body(handle).unwrap().aabb;
    close(aabb.min.x as f64, expected_min.x as f64);
    close(aabb.min.y as f64, expected_min.y as f64);
    close(aabb.max.x as f64, expected_max.x as f64);
    close(aabb.max.y as f64, expected_max.y as f64);
    host.detach_visual(handle);
    assert!(Rc::ptr_eq(&visual.render_transform().unwrap(), &original));
    assert_eq!(visual.render_transform_origin(), origin);
}

#[test]
fn circular_root_geometry_remains_centered_below_sheared_parents() {
    let root = Visual::new();
    let parent = child(&root, Rect::new(80.0, 40.0, 200.0, 200.0));
    let transform = MatrixTransform::with_matrix(Matrix::new(2.0, 0.5, 0.75, 1.0, 0.0, 0.0));
    parent.set_render_transform(Some((&transform).into()));
    let visual = child(&parent, Rect::new(15.0, 25.0, 60.0, 60.0));
    let mut host = VisualPhysicsHost::with_root(&root, 64.0);
    let body = host.attach_visual(
        &visual,
        None,
        VisualBodyOptions {
            circular: true,
            ..VisualBodyOptions::default()
        },
    );
    let initial_center = visual
        .translate_point(Point::new(30.0, 30.0), &root)
        .unwrap();
    let original_position = host.world.body(body).unwrap().position;
    let radius = match host.world.body(body).unwrap().shape {
        Shape2D::Circle { radius } => radius,
        _ => panic!("circle collider"),
    };
    assert!(radius > 0.0 && radius < 60.0 / 64.0);
    for angle in [0.5, 1.5, 3.0, -2.0] {
        host.world.body_mut(body).unwrap().set_angle(angle);
        host.step_and_sync(0.0);
        close_point(
            visual
                .translate_point(Point::new(30.0, 30.0), &root)
                .unwrap(),
            initial_center,
        );
        assert_eq!(host.world.body(body).unwrap().position, original_position);
    }
}

#[test]
fn layout_reflow_preserves_motion_and_refreshes_home_targets_without_anchor_bodies() {
    let root = Visual::new();
    let visual = child(&root, Rect::new(10.0, 20.0, 100.0, 40.0));
    let mut host = VisualPhysicsHost::with_root(&root, 64.0);
    let handle = host.attach_visual(&visual, None, VisualBodyOptions::elastic_card(5.0, 0.85));
    assert_eq!(host.world.body_count(), 1);
    assert_eq!(host.world.joints().count(), 1);
    let body = host.world.body_mut(handle).unwrap();
    body.set_position(body.position + Vec2::new(0.25, -0.5));
    body.linear_velocity = Vec2::new(1.25, -0.75);
    let before = body.position;
    let mass = body.mass;
    visual.set_bounds(Rect::new(10.0, 100.0, 100.0, 40.0));
    let stats = host.step_and_sync(0.0);
    assert_eq!(stats.layout_updates, 1);
    let body = host.world.body(handle).unwrap();
    assert_eq!(body.position, before + Vec2::new(0.0, 80.0 / 64.0));
    assert_eq!(body.linear_velocity, Vec2::new(1.25, -0.75));
    assert_eq!(body.mass, mass);
    let target = match host.world.joints().next().unwrap().kind {
        JointKind::Target { target, .. } => target,
        _ => panic!("world-space target"),
    };
    assert_eq!(target, Vec2::new(60.0, 120.0) / 64.0);
    close(visual.render_transform().unwrap().value().m31, 16.0);
    close(visual.render_transform().unwrap().value().m32, -32.0);
    host.reset_all_to_rest();
    host.world.body_mut(handle).unwrap().put_to_sleep();
    assert_eq!(host.step_and_sync(0.0).layout_updates, 0);
    assert!(host.world.body(handle).unwrap().is_sleeping);
    host.step_and_sync(1.0 / 60.0);
    assert!(host.world.body(handle).unwrap().is_sleeping);
    visual.set_bounds(Rect::new(10.0, 100.0, 200.0, 40.0));
    assert_eq!(host.step_and_sync(0.0).layout_updates, 1);
    close(
        host.world.body(handle).unwrap().mass as f64,
        mass as f64 * 2.0,
    );
}

#[test]
fn strong_recycled_controls_release_bodies_targets_and_subscriptions_before_simulation() {
    let root = Visual::new();
    let visual = child(&root, Rect::new(0.0, 0.0, 80.0, 40.0));
    let subscriptions = visual.property_changed_subscriber_count();
    let mut host = VisualPhysicsHost::with_root(&root, 64.0);
    let body = host.attach_visual(&visual, None, VisualBodyOptions::elastic_card(4.0, 0.8));
    assert_eq!(
        visual.property_changed_subscriber_count(),
        subscriptions + 1
    );
    assert_eq!(
        host.begin_pointer_drag_px(Vec2::new(40.0, 20.0)),
        Some(body)
    );
    assert_eq!(host.world.joints().count(), 2);
    root.visual_children().remove(&visual);
    let stats = host.step_and_sync(1.0 / 60.0);
    assert_eq!(stats.pruned_visuals, 1);
    assert_eq!(host.bound_count(), 0);
    assert_eq!(host.world.body_count(), 0);
    assert_eq!(host.world.joints().count(), 0);
    assert!(host.drag_joint.is_none());
    assert!(visual.render_transform().is_none());
    assert_eq!(visual.property_changed_subscriber_count(), subscriptions);
}

#[test]
fn root_reparenting_keeps_handle_but_leaving_root_releases_nested_visuals() {
    let root = Visual::new();
    let left = child(&root, Rect::new(10.0, 20.0, 300.0, 300.0));
    let right = child(&root, Rect::new(360.0, 20.0, 300.0, 300.0));
    let visual = child(&left, Rect::new(12.0, 15.0, 80.0, 40.0));
    let mut host = VisualPhysicsHost::with_root(&root, 64.0);
    let handle = host.attach_visual(&visual, None, VisualBodyOptions::default());
    let previous = host.world.body(handle).unwrap().position;
    left.visual_children().remove(&visual);
    right.visual_children().add(visual.clone());
    assert_eq!(host.step_and_sync(0.0).layout_updates, 1);
    assert_eq!(host.body_for_visual(&visual), Some(handle));
    assert_eq!(
        host.world.body(handle).unwrap().position,
        previous + Vec2::new(350.0 / 64.0, 0.0)
    );
    root.visual_children().remove(&right);
    assert!(visual.visual_parent().is_some());
    assert!(host.body_for_visual(&visual).is_none());
    assert!(host.visual_for_body(handle).is_none());
    assert_eq!(host.step_and_sync(0.0).pruned_visuals, 1);
    assert!(visual.render_transform().is_none());
}

#[test]
fn reparenting_cannot_create_two_rigid_bindings_along_one_visual_path() {
    let root = Visual::new();
    let panel = child(&root, Rect::new(0.0, 0.0, 300.0, 200.0));
    let visual = child(&root, Rect::new(20.0, 30.0, 80.0, 40.0));
    let mut host = VisualPhysicsHost::with_root(&root, 64.0);
    let panel_body = host.attach_visual(&panel, None, VisualBodyOptions::default());
    let child_body = host.attach_visual(&visual, None, VisualBodyOptions::default());
    root.visual_children().remove(&visual);
    panel.visual_children().add(visual.clone());
    assert!(host.body_for_visual(&visual).is_none());
    assert!(host.visual_for_body(child_body).is_none());
    assert_eq!(host.step_and_sync(0.0).pruned_visuals, 1);
    assert!(host.world.body(child_body).is_none());
    assert_eq!(host.body_for_visual(&panel), Some(panel_body));
    assert!(visual.render_transform().is_none());
    assert!(panel.render_transform().is_some());
}

#[test]
fn raw_input_caches_observe_mutable_original_transforms_while_settled() {
    let root = Visual::new();
    let visual = child(&root, Rect::new(10.0, 20.0, 80.0, 40.0));
    let original = MatrixTransform::with_matrix(Matrix::IDENTITY);
    visual.set_render_transform(Some((&original).into()));
    visual.set_render_transform_origin(RelativePoint::TOP_LEFT);
    let mut host = VisualPhysicsHost::with_root(&root, 64.0);
    let body = host.attach_visual(&visual, None, VisualBodyOptions::default());
    let old_mass = host.world.body(body).unwrap().mass;
    assert_eq!(host.step_and_sync(0.0).layout_updates, 0);
    original.set_matrix(Matrix::create_scale(2.0, 1.0));
    assert_eq!(host.step_and_sync(0.0).layout_updates, 1);
    close(
        host.world.body(body).unwrap().mass as f64,
        old_mass as f64 * 2.0,
    );
    close_point(
        visual
            .translate_point(Point::new(80.0, 40.0), &root)
            .unwrap(),
        Point::new(170.0, 60.0),
    );
    drop(host);

    let mut driver = VisualSpringDriver::new();
    driver.attach(&visual, SpringConfig::snappy());
    assert_eq!(driver.step(0.0), 0);
    original.set_matrix(Matrix::new(2.0, 0.0, 0.0, 1.0, 5.0, 0.0));
    assert_eq!(driver.step(0.0), 0);
    close_point(
        visual.translate_point(Point::new(0.0, 0.0), &root).unwrap(),
        Point::new(15.0, 20.0),
    );
    visual.set_bounds(Rect::new(10.0, 20.0, 160.0, 40.0));
    driver.step(0.0);
    close_point(
        visual.translate_point(Point::new(0.0, 0.0), &root).unwrap(),
        Point::new(15.0, 20.0),
    );
}

#[test]
fn stale_world_bodies_and_external_transform_ownership_are_pruned_on_paused_frames() {
    let root = Visual::new();
    let visual = child(&root, Rect::new(0.0, 0.0, 80.0, 40.0));
    let mut host = VisualPhysicsHost::with_root(&root, 64.0);
    let handle = host.attach_visual(&visual, None, VisualBodyOptions::default());
    host.world.remove_body(handle);
    assert_eq!(host.step_and_sync(0.0).pruned_visuals, 1);
    assert!(visual.render_transform().is_none());
    host.attach_visual(&visual, None, VisualBodyOptions::default());
    let override_transform = MatrixTransform::with_matrix(Matrix::create_translation(9.0, 4.0));
    let override_transform: Rc<dyn ITransform> = (&override_transform).into();
    visual.set_render_transform(Some(override_transform.clone()));
    visual.set_render_transform_origin(RelativePoint::TOP_LEFT);
    assert_eq!(host.step_and_sync(f32::NAN).pruned_visuals, 1);
    assert!(Rc::ptr_eq(
        &visual.render_transform().unwrap(),
        &override_transform
    ));
    assert_eq!(visual.render_transform_origin(), RelativePoint::TOP_LEFT);
}

#[test]
fn transform_overrides_preserve_theme_priority_and_local_observable_bindings() {
    use ferroui_base::data::BindingPriority;
    use ferroui_base::reactive::{IObserver, LightweightSubject};

    let visual = Visual::new();
    visual.set_bounds(Rect::new(0.0, 0.0, 80.0, 40.0));
    let original = MatrixTransform::with_matrix(Matrix::create_translation(7.0, 9.0));
    let original: Rc<dyn ITransform> = (&original).into();
    let _style = Subscription::new(
        visual
            .set_value_with_priority(
                Visual::render_transform_property(),
                Some(original.clone()),
                BindingPriority::Style,
            )
            .unwrap(),
    );
    let _origin = Subscription::new(
        visual
            .set_value_with_priority(
                Visual::render_transform_origin_property(),
                RelativePoint::BOTTOM_RIGHT,
                BindingPriority::Style,
            )
            .unwrap(),
    );
    {
        let mut host = VisualPhysicsHost::default();
        host.attach_visual(&visual, None, VisualBodyOptions::default());
        assert!(visual
            .get_local_value(Visual::render_transform_property())
            .is_none());
        assert!(visual
            .get_local_value(Visual::render_transform_origin_property())
            .is_none());
    }
    assert!(Rc::ptr_eq(&visual.render_transform().unwrap(), &original));
    assert_eq!(
        visual.render_transform_origin(),
        RelativePoint::BOTTOM_RIGHT
    );
    // A new theme/template value must remain able to win after release.
    let themed = MatrixTransform::with_matrix(Matrix::create_scale(0.9, 0.9));
    let themed: Rc<dyn ITransform> = (&themed).into();
    let _template = Subscription::new(
        visual
            .set_value_with_priority(
                Visual::render_transform_property(),
                Some(themed.clone()),
                BindingPriority::Template,
            )
            .unwrap(),
    );
    assert!(Rc::ptr_eq(&visual.render_transform().unwrap(), &themed));

    let source = LightweightSubject::<Option<Rc<dyn ITransform>>>::new();
    let origin_source = LightweightSubject::<RelativePoint>::new();
    let _binding = Subscription::new(visual.bind(
        Visual::render_transform_property(),
        Rc::new(source.clone()),
        BindingPriority::LocalValue,
    ));
    let _origin_binding = Subscription::new(visual.bind(
        Visual::render_transform_origin_property(),
        Rc::new(origin_source.clone()),
        BindingPriority::LocalValue,
    ));
    source.on_next(Some(original.clone()));
    origin_source.on_next(RelativePoint::TOP_LEFT);
    {
        let mut driver = VisualSpringDriver::new();
        driver.attach(&visual, SpringConfig::snappy());
        assert!(visual.has_local_value_binding(Visual::render_transform_property().as_property()));
        assert!(visual
            .has_local_value_binding(Visual::render_transform_origin_property().as_property()));
        assert!(source.has_observers());
    }
    source.on_next(Some(themed.clone()));
    origin_source.on_next(RelativePoint::BOTTOM_RIGHT);
    assert!(Rc::ptr_eq(&visual.render_transform().unwrap(), &themed));
    assert_eq!(
        visual.render_transform_origin(),
        RelativePoint::BOTTOM_RIGHT
    );

    // Application updates during motion relinquish ownership immediately; the
    // bridge must not restore a stale value over the binding's newest emission.
    let mut driver = VisualSpringDriver::new();
    driver.attach(&visual, SpringConfig::snappy());
    source.on_next(Some(original.clone()));
    driver.step(0.0);
    assert_eq!(driver.bound_count(), 0);
    assert!(Rc::ptr_eq(&visual.render_transform().unwrap(), &original));
    assert_eq!(
        visual.render_transform_origin(),
        RelativePoint::BOTTOM_RIGHT
    );
    origin_source.on_next(RelativePoint::TOP_LEFT);
    assert_eq!(visual.render_transform_origin(), RelativePoint::TOP_LEFT);
}

#[test]
fn logical_reconciliation_descends_nonvisual_matches_and_preserves_surviving_handles() {
    let root = Visual::new();
    let group = StyledElement::new();
    root.logical_children().add(group.clone());
    let a = child(&root, Rect::new(10.0, 20.0, 80.0, 40.0));
    let b = child(&root, Rect::new(10.0, 90.0, 80.0, 40.0));
    group.logical_children().add(a.clone().upcast());
    group.logical_children().add(b.clone().upcast());
    let mut host = VisualPhysicsHost::with_root(&root, 64.0);
    let options = VisualBodyOptions::elastic_card(5.0, 0.8);
    assert_eq!(
        host.sync_logical_subtree(&root, &|_| true, options).added,
        2
    );
    let a_handle = host.body_for_visual(&a).unwrap();
    let b_handle = host.body_for_visual(&b).unwrap();
    host.world.body_mut(a_handle).unwrap().linear_velocity = Vec2::new(1.0, 0.0);
    group.logical_children().remove(&b.clone().upcast());
    let stats = host.sync_logical_subtree(&root, &|_| true, options);
    assert_eq!((stats.retained, stats.removed, stats.added), (1, 1, 0));
    assert_eq!(host.body_for_visual(&a), Some(a_handle));
    assert_eq!(
        host.world.body(a_handle).unwrap().linear_velocity,
        Vec2::new(1.0, 0.0)
    );
    assert!(host.world.body(b_handle).is_none());
    assert!(b.render_transform().is_none());
    group.logical_children().add(b.clone().upcast());
    assert_eq!(
        host.sync_logical_subtree(&root, &|_| true, options).added,
        1
    );
    assert_ne!(host.body_for_visual(&b), Some(b_handle));
}

#[test]
fn checked_attachment_skips_unarranged_disconnected_singular_and_overlapping_selections() {
    let root = Visual::new();
    let parent = child(&root, Rect::new(0.0, 0.0, 200.0, 100.0));
    let visual = child(&parent, Rect::new(0.0, 0.0, 0.0, 0.0));
    let mut host = VisualPhysicsHost::with_root(&root, 64.0);
    let options = VisualBodyOptions::default();
    assert!(host.try_attach_visual(&visual, None, options).is_none());
    visual.set_bounds(Rect::new(10.0, 10.0, 80.0, 40.0));
    let singular = MatrixTransform::with_matrix(Matrix::create_scale(0.0, 1.0));
    parent.set_render_transform(Some((&singular).into()));
    assert!(host.try_attach_visual(&visual, None, options).is_none());
    assert!(visual.render_transform().is_none());
    parent.set_render_transform(None);
    host.attach_visual(&visual, None, options);
    assert!(host.try_attach_visual(&parent, None, options).is_none());
    let outsider = Visual::new();
    outsider.set_bounds(Rect::new(0.0, 0.0, 80.0, 40.0));
    assert!(host.try_attach_visual(&outsider, None, options).is_none());
    assert_eq!(host.bound_count(), 1);
}

#[test]
fn picking_follows_nested_visual_stacking_and_excludes_unbound_world_objects() {
    let root = Visual::new();
    let low = child(&root, Rect::new(0.0, 0.0, 100.0, 100.0));
    let high = child(&root, Rect::new(0.0, 0.0, 100.0, 100.0));
    low.set_z_index(10);
    let front = child(&low, Rect::new(10.0, 10.0, 80.0, 40.0));
    let back = child(&high, Rect::new(10.0, 10.0, 80.0, 40.0));
    back.set_z_index(100);
    let mut host = VisualPhysicsHost::with_root(&root, 64.0);
    let front_body = host.attach_visual(&front, None, VisualBodyOptions::default());
    let back_body = host.attach_visual(&back, None, VisualBodyOptions::default());
    host.world.add_body(
        BodyBuilder::dynamic(Shape2D::circle(2.0)).position(Vec2::new(50.0, 30.0) / 64.0),
    );
    assert_eq!(
        host.begin_pointer_drag_px(Vec2::new(50.0, 30.0)),
        Some(front_body)
    );
    low.set_z_index(0);
    assert_eq!(
        host.begin_pointer_drag_px(Vec2::new(50.0, 30.0)),
        Some(back_body)
    );
    high.set_is_visible(false);
    assert_eq!(
        host.begin_pointer_drag_px(Vec2::new(50.0, 30.0)),
        Some(front_body)
    );
}

#[test]
fn routed_drag_uses_the_selected_binding_and_rejects_stale_or_unbound_handles() {
    let root = Visual::new();
    let first = child(&root, Rect::new(0.0, 0.0, 80.0, 40.0));
    let second = child(&root, Rect::new(0.0, 80.0, 80.0, 40.0));
    let fixed = child(&root, Rect::new(0.0, 160.0, 80.0, 40.0));
    let mut host = VisualPhysicsHost::with_root(&root, 64.0);
    let first_body = host.attach_visual(&first, None, VisualBodyOptions::default());
    let second_body = host.attach_visual(&second, None, VisualBodyOptions::default());
    let fixed_body = host.attach_visual(&fixed, None, VisualBodyOptions::static_collider());
    let unbound = host
        .world
        .add_body(BodyBuilder::dynamic(Shape2D::circle(0.5)));
    let point = Vec2::new(40.0, 20.0);
    assert_eq!(host.begin_pointer_drag_px(point), Some(first_body));
    // A spring-driven header from the second row is currently presented over
    // the first collider. Routed input has already selected that second row.
    assert!(host.begin_body_drag_px(second_body, point));
    let joint = host.world.joint(host.drag_joint.unwrap()).unwrap();
    assert_eq!(joint.body_a, second_body);
    assert!(!host.begin_body_drag_px(unbound, point));
    assert!(host.drag_joint.is_none());
    assert!(!host.begin_body_drag_px(fixed_body, point));
    assert!(!host.begin_body_drag_px(first_body, Vec2::new(f32::NAN, 0.0)));
    root.visual_children().remove(&second);
    assert!(!host.begin_body_drag_px(second_body, point));
    assert!(host.world.body(second_body).is_none());
    first.set_is_visible(false);
    assert!(!host.begin_body_drag_px(first_body, point));
}

#[test]
fn spring_slots_compact_without_recycling_ids_or_reawakening_unchanged_hover() {
    let visual = Visual::new();
    visual.set_bounds(Rect::new(0.0, 0.0, 100.0, 40.0));
    let mut driver = VisualSpringDriver::new();
    let first = driver.attach(&visual, SpringConfig::snappy());
    assert!(driver.detach(first));
    for _ in 0..256 {
        let id = driver.attach(&visual, SpringConfig::snappy());
        assert_ne!(id, first);
        assert!(driver.detach(id));
    }
    assert_eq!(driver.entries.len(), 0);
    assert_eq!(driver.indices.len(), 0);
    let id = driver.attach(&visual, SpringConfig::snappy());
    driver.configure_magnetic_hover(id, 100.0, 10.0, 0.02);
    driver.update_pointer_in_parent(Vec2::new(500.0, 500.0));
    assert_eq!(driver.active_count(), 0);
    driver.update_pointer_in_parent(Vec2::new(50.0, 20.0));
    assert_eq!(driver.active_count(), 1);
    for _ in 0..240 {
        driver.step(1.0 / 60.0);
    }
    assert_eq!(driver.active_count(), 0);
    driver.update_pointer_in_parent(Vec2::new(50.0, 20.0));
    assert_eq!(driver.step(1.0 / 60.0), 0);
    driver.impulse_pop(first, 10.0);
    assert_eq!(driver.active_count(), 0);
    assert_eq!(driver.bound_count(), 1);
}

#[test]
fn stationary_hover_cache_observes_transform_manipulation_layout_and_target_changes() {
    let visual = Visual::new();
    visual.set_bounds(Rect::new(0.0, 0.0, 100.0, 40.0));
    let previous = MatrixTransform::with_matrix(Matrix::IDENTITY);
    visual.set_render_transform(Some((&previous).into()));
    let mut driver = VisualSpringDriver::new();
    let id = driver.attach(&visual, SpringConfig::snappy());
    driver.configure_magnetic_hover(id, 100.0, 10.0, 0.02);
    let pointer = Vec2::new(50.0, 20.0);
    driver.update_pointer_in_parent(pointer);
    assert!(driver.entry_mut(id).unwrap().scale.target > 1.0);
    for _ in 0..240 {
        driver.step(1.0 / 60.0);
    }
    driver.update_pointer_in_parent(pointer);
    assert_eq!(driver.active_count(), 0);

    previous.set_matrix(Matrix::create_translation(500.0, 0.0));
    driver.update_pointer_in_parent(pointer);
    assert_eq!(driver.entry_mut(id).unwrap().scale.target, 1.0);
    visual.set_manipulation_transform(Some(Matrix::create_translation(-500.0, 0.0)));
    driver.update_pointer_in_parent(pointer);
    assert!(driver.entry_mut(id).unwrap().scale.target > 1.0);
    visual.set_bounds(Rect::new(500.0, 0.0, 100.0, 40.0));
    driver.update_pointer_in_parent(pointer);
    assert_eq!(driver.entry_mut(id).unwrap().scale.target, 1.0);

    // An explicit target/entrance can invalidate the cached hover target even
    // when neither the input point nor the geometry has changed.
    driver.set_offset_target(id, Vec2::new(15.0, 0.0));
    driver.update_pointer_in_parent(pointer);
    assert_eq!(driver.entry_mut(id).unwrap().offset.target(), Vec2::ZERO);
    visual.set_bounds(Rect::new(0.0, 0.0, 100.0, 40.0));
    driver.update_pointer_in_parent(pointer);
    driver.trigger_entrance(id, Vec2::ZERO, 1.0);
    driver.update_pointer_in_parent(pointer);
    assert!(driver.entry_mut(id).unwrap().scale.target > 1.0);
    driver.configure_magnetic_hover(id, 0.0, 10.0, 0.02);
    assert_eq!(driver.entry_mut(id).unwrap().scale.target, 1.0);
}

#[test]
fn cached_ownership_uses_effective_values_under_reentrant_and_hidden_base_changes() {
    use ferroui_base::data::BindingPriority;

    let visual = Visual::new();
    visual.set_bounds(Rect::new(0.0, 0.0, 100.0, 40.0));
    let armed = Rc::new(Cell::new(false));
    let installed = Rc::new(RefCell::new(None::<Rc<dyn ITransform>>));
    let weak = visual.downgrade();
    let observed_armed = armed.clone();
    let observed_installed = installed.clone();
    let _handler = Subscription::new(visual.property_changed(move |change| {
        if change.property() == Visual::render_transform_property().as_property()
            && observed_armed.replace(false)
        {
            let transform = observed_installed.borrow().clone();
            if let Some(visual) = weak.upgrade() {
                visual.set_render_transform(transform);
            }
        }
    }));
    let mut driver = VisualSpringDriver::new();
    driver.attach(&visual, SpringConfig::snappy());
    *installed.borrow_mut() = visual.render_transform();
    let other = MatrixTransform::with_matrix(Matrix::create_translation(3.0, 5.0));
    armed.set(true);
    visual.set_render_transform(Some((&other).into()));
    driver.step(0.0);
    assert_eq!(
        driver.bound_count(),
        1,
        "outer stale notification must not override the actual restored identity"
    );
    drop(driver);

    let visual = Visual::new();
    let animated = MatrixTransform::with_matrix(Matrix::create_translation(2.0, 4.0));
    let animated: Rc<dyn ITransform> = (&animated).into();
    let animation = Subscription::new(
        visual
            .set_value_with_priority(
                Visual::render_transform_property(),
                Some(animated.clone()),
                BindingPriority::Animation,
            )
            .unwrap(),
    );
    let mut driver = VisualSpringDriver::new();
    driver.attach(&visual, SpringConfig::snappy());
    let effective = visual.render_transform().unwrap();
    let local: Rc<dyn ITransform> = (&other).into();
    visual.set_render_transform(Some(local.clone()));
    assert_eq!(
        visual.render_transform().unwrap().reference_id(),
        effective.reference_id()
    );
    driver.step(0.0);
    assert_eq!(
        driver.bound_count(),
        1,
        "a hidden base-value write does not change ownership"
    );
    drop(driver);
    assert_eq!(
        visual.render_transform().unwrap().reference_id(),
        animated.reference_id(),
        "release immediately reveals the active animation source"
    );
    drop(animation);
    assert_eq!(
        visual.render_transform().unwrap().reference_id(),
        local.reference_id()
    );
}

#[test]
fn releasing_transform_ownership_does_not_pin_removed_style_sources() {
    use ferroui_base::data::BindingPriority;

    for remove_before_release in [false, true] {
        let visual = Visual::new();
        let original = MatrixTransform::with_matrix(Matrix::create_translation(7.0, 9.0));
        let original: Rc<dyn ITransform> = (&original).into();
        let mut transform_style = Some(Subscription::new(
            visual
                .set_value_with_priority(
                    Visual::render_transform_property(),
                    Some(original.clone()),
                    BindingPriority::Style,
                )
                .unwrap(),
        ));
        let mut origin_style = Some(Subscription::new(
            visual
                .set_value_with_priority(
                    Visual::render_transform_origin_property(),
                    RelativePoint::BOTTOM_RIGHT,
                    BindingPriority::Style,
                )
                .unwrap(),
        ));
        let mut driver = VisualSpringDriver::new();
        driver.attach(&visual, SpringConfig::snappy());
        if remove_before_release {
            transform_style.take();
            origin_style.take();
        }
        drop(driver);
        if !remove_before_release {
            assert!(Rc::ptr_eq(&visual.render_transform().unwrap(), &original));
            assert_eq!(
                visual.render_transform_origin(),
                RelativePoint::BOTTOM_RIGHT
            );
        }
        transform_style.take();
        origin_style.take();
        assert!(visual.render_transform().is_none());
        assert_eq!(visual.render_transform_origin(), RelativePoint::CENTER);
        assert!(!visual.is_set(Visual::render_transform_property().as_property()));
        assert!(!visual.is_set(Visual::render_transform_origin_property().as_property()));
    }
}

#[test]
fn releasing_transform_ownership_preserves_preexisting_current_value_overrides() {
    let visual = Visual::new();
    let original = MatrixTransform::with_matrix(Matrix::create_translation(7.0, 9.0));
    let original: Rc<dyn ITransform> = (&original).into();
    visual.set_current_value(Visual::render_transform_property(), Some(original.clone()));
    visual.set_current_value(
        Visual::render_transform_origin_property(),
        RelativePoint::TOP_LEFT,
    );
    let mut driver = VisualSpringDriver::new();
    driver.attach(&visual, SpringConfig::snappy());
    drop(driver);
    assert!(Rc::ptr_eq(&visual.render_transform().unwrap(), &original));
    assert_eq!(visual.render_transform_origin(), RelativePoint::TOP_LEFT);
    assert!(visual
        .get_diagnostic(Visual::render_transform_property().as_property())
        .is_overridden_current_value());
    assert!(visual
        .get_diagnostic(Visual::render_transform_origin_property().as_property())
        .is_overridden_current_value());
}

#[test]
fn cached_ownership_still_releases_a_visual_after_its_retained_parent_dies() {
    let parent = Visual::new();
    let visual = child(&parent, Rect::new(0.0, 0.0, 100.0, 40.0));
    let mut driver = VisualSpringDriver::new();
    driver.attach(&visual, SpringConfig::snappy());
    drop(parent);
    assert!(visual.visual_parent().is_none());
    driver.step(0.0);
    assert_eq!(driver.bound_count(), 0);
    assert!(visual.render_transform().is_none());
}

#[test]
fn spring_and_drag_bindings_release_retained_detached_controls_and_cancel_without_fling() {
    let root = Visual::new();
    let visual = child(&root, Rect::new(0.0, 0.0, 100.0, 40.0));
    let mut driver = VisualSpringDriver::new();
    driver.attach(&visual, SpringConfig::snappy());
    root.visual_children().remove(&visual);
    driver.step(0.0);
    assert_eq!(driver.bound_count(), 0);
    assert!(visual.render_transform().is_none());
    root.visual_children().add(visual.clone());
    let mut drag = DraggableVisual::attach(&visual, SpringConfig::snappy(), vec![Vec2::ZERO]);
    drag.begin_drag(Vec2::ZERO);
    drag.drag_to(Vec2::new(80.0, 30.0), 0.016);
    drag.cancel_drag();
    assert!(!drag.card.is_dragging);
    assert_eq!(drag.card.position.velocity(), Vec2::ZERO);
    assert_eq!(drag.card.position.target(), Vec2::ZERO);
    root.visual_children().remove(&visual);
    drag.step(0.0);
    assert!(!drag.is_attached());
    assert!(visual.render_transform().is_none());
}

#[test]
fn unchanged_container_bounds_keep_handles_and_sleeping_islands() {
    let mut host = VisualPhysicsHost::default();
    let bounds = Rect::new(0.0, 0.0, 800.0, 600.0);
    host.set_container_bounds(bounds);
    let handles = host.wall_handles.clone();
    for _ in 0..100 {
        host.set_container_bounds(bounds);
    }
    assert_eq!(host.wall_handles, handles);
    assert_eq!(host.world.body_count(), 4);
    host.set_container_bounds(Rect::new(0.0, 0.0, f64::NAN, 600.0));
    assert_eq!(host.world.body_count(), 0);
}
