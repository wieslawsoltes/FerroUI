use super::*;

#[test]
fn an_external_impact_preserves_geometry_mass_and_parent_settings() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let original = world.add_body(
        BodyBuilder::dynamic(Shape2D::rect(2.0, 1.0))
            .position((4.0, -2.0))
            .angle(0.6)
            .mass(13.0)
            .linear_damping(0.4)
            .angular_damping(0.7)
            .gravity_scale(0.25)
            .bullet(true)
            .sensor(true)
            .can_sleep(false)
            .user_data(42),
    );
    let parent = world.body(original).unwrap().clone();
    let fragments = fracture_body(&mut world, original, Vec2::new(100.0, -200.0), 0.0);
    assert!(fragments.len() >= 4);
    assert!(world.body(original).is_none());
    let mut area = 0.0;
    let mut mass = 0.0;
    for handle in fragments {
        let fragment = world.body(handle).unwrap();
        mass += fragment.mass;
        area += fragment.shape.compute_mass_properties(1.0).area;
        assert_eq!(fragment.linear_damping, parent.linear_damping);
        assert_eq!(fragment.angular_damping, parent.angular_damping);
        assert_eq!(fragment.gravity_scale, parent.gravity_scale);
        assert_eq!(fragment.is_bullet, parent.is_bullet);
        assert_eq!(fragment.is_sensor, parent.is_sensor);
        assert_eq!(fragment.can_sleep, parent.can_sleep);
        assert_eq!(fragment.user_data, parent.user_data);
        for vertex in fragment.shape.as_polygon_vertices().unwrap() {
            let local = parent
                .transform()
                .inv_transform_point(fragment.transform().transform_point(vertex));
            assert!(
                local.x.abs() <= 1.00001 && local.y.abs() <= 0.50001,
                "outside partition: {local:?}"
            );
        }
    }
    assert!((area - 2.0).abs() < 1e-5, "area: {area}");
    assert!((mass - parent.mass).abs() < 1e-5, "mass: {mass}");
}

#[test]
fn fracture_conserves_rigid_momentum_and_pending_force_including_offset_polygons() {
    let polygon = ConvexPolygon::from_points(&[
        Vec2::new(3.0, 1.0),
        Vec2::new(5.0, 1.0),
        Vec2::new(5.0, 3.0),
        Vec2::new(3.0, 3.0),
    ])
    .unwrap();
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let original = world.add_body(
        BodyBuilder::dynamic(Shape2D::Polygon(polygon))
            .position((2.0, -4.0))
            .angle(0.4)
            .mass(7.0)
            .linear_velocity((3.0, 2.0))
            .angular_velocity(2.5),
    );
    world.body_mut(original).unwrap().force = Vec2::new(13.0, 17.0);
    world.body_mut(original).unwrap().torque = 11.0;
    let parent = world.body(original).unwrap().clone();
    let center = parent.world_center_of_mass();
    let fragments = fracture_body(&mut world, original, center + Vec2::new(0.4, 0.7), 0.0);
    assert!(!fragments.is_empty());
    let mut momentum = Vec2::ZERO;
    let mut angular_momentum = 0.0;
    let mut force = Vec2::ZERO;
    let mut torque = 0.0;
    for handle in fragments {
        let fragment = world.body(handle).unwrap();
        let offset = fragment.world_center_of_mass() - center;
        let linear = fragment.linear_velocity * fragment.mass;
        momentum += linear;
        angular_momentum += offset.cross(linear) + fragment.inertia * fragment.angular_velocity;
        force += fragment.force;
        torque += offset.cross(fragment.force) + fragment.torque;
        assert!((fragment.angular_velocity - parent.angular_velocity).abs() < 1e-6);
    }
    assert!(momentum.distance(parent.linear_velocity * parent.mass) < 1e-4);
    assert!((angular_momentum - parent.inertia * parent.angular_velocity).abs() < 1e-4);
    assert!(force.distance(parent.force) < 1e-4);
    assert!((torque - parent.torque).abs() < 1e-4);
}

#[test]
fn tiny_valid_shards_are_not_discarded_or_inflated_to_the_default_mass() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let original = world.add_body(BodyBuilder::dynamic(Shape2D::rect(0.002, 0.002)).mass(0.00001));
    let fragments = fracture_body(&mut world, original, Vec2::ZERO, 0.0);
    assert_eq!(fragments.len(), 4);
    let mass: f32 = fragments.iter().map(|h| world.body(*h).unwrap().mass).sum();
    assert!((mass - 0.00001).abs() < 1e-10);
    let area: f32 = fragments
        .iter()
        .map(|h| {
            world
                .body(*h)
                .unwrap()
                .shape
                .compute_mass_properties(1.0)
                .area
        })
        .sum();
    assert!((area - 0.000004).abs() < 1e-10);
}

#[test]
fn invalid_fracture_requests_leave_the_original_body_unchanged() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    let original = world.add_body(BodyBuilder::dynamic(Shape2D::rect(2.0, 2.0)));
    assert!(fracture_body(&mut world, original, Vec2::new(f32::NAN, 0.0), 0.0).is_empty());
    assert!(fracture_body(&mut world, original, Vec2::ZERO, f32::INFINITY).is_empty());
    assert!(world.body(original).is_some());
    assert_eq!(world.bodies().count(), 1);
}
