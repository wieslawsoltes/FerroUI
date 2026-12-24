use super::*;
use ferroui_base::rendering::composition::{CompositionVisual, ICompositorScheduler};
use ferroui_base::rendering::{IRenderLoop, IRenderLoopTask};
use ferroui_base::threading::{Dispatcher, UnitTestDispatcherScope};
use ferroui_base::{Rect, Ref, Vector3D, Visual};

struct NoopRenderLoop;
impl IRenderLoop for NoopRenderLoop {
    fn add(&self, _: Arc<dyn IRenderLoopTask>) {}
    fn remove(&self, _: &Arc<dyn IRenderLoopTask>) {}
    fn runs_in_background(&self) -> bool {
        false
    }
    fn wakeup(&self) {}
}

struct NoopScheduler;
impl ICompositorScheduler for NoopScheduler {
    fn commit_requested(&self, _: &Rc<Compositor>) {}
}

struct TestCompositor {
    compositor: Rc<Compositor>,
    _scheduler: Rc<dyn ICompositorScheduler>,
    _dispatcher: UnitTestDispatcherScope,
}

impl TestCompositor {
    fn new() -> Self {
        let dispatcher = Dispatcher::unit_test_scope();
        let scheduler: Rc<dyn ICompositorScheduler> = Rc::new(NoopScheduler);
        let compositor = Compositor::with_scheduler(
            Arc::new(NoopRenderLoop),
            None,
            true,
            &scheduler,
            Dispatcher::ui_thread(),
            None,
            None,
        );
        Self {
            compositor,
            _scheduler: scheduler,
            _dispatcher: dispatcher,
        }
    }

    fn visual(&self) -> Rc<CompositionVisual> {
        let visual = self.compositor.create_solid_color_visual();
        visual.set_size(Vector::new(128.0, 64.0));
        (*visual).clone()
    }

    fn controller(
        &self,
        behavior: PhysicsCompositorBehavior,
    ) -> (CompositionSimulationHandle, CompositorPhysicsController) {
        CompositorPhysicsController::attach_to_compositor(
            &self.compositor,
            "lifecycle",
            640.0,
            480.0,
            behavior,
        )
    }

    fn step(&self) -> SimulationStepResult {
        self.compositor.step_simulations(1.0 / 60.0)
    }
}

fn bind(controller: &CompositorPhysicsController, target: SimulationTarget) -> usize {
    controller.bind_visual(
        target,
        Vec2::new(200.0, 100.0),
        Vec2::new(128.0, 64.0),
        Color::from_argb(255, 0, 120, 215),
    )
}

fn detached_controller() -> CompositorPhysicsController {
    CompositorPhysicsController::create(
        "detached",
        640.0,
        480.0,
        PhysicsCompositorBehavior::ElasticSprings,
    )
    .1
}

#[test]
fn removal_keeps_public_identifiers_stable_and_never_reuses_them() {
    let controller = detached_controller();
    let visuals: Vec<Ref<Visual>> = (0..3).map(|_| Visual::new()).collect();
    let ids: Vec<_> = visuals
        .iter()
        .map(|v| bind(&controller, SimulationTarget::visual(v.clone())))
        .collect();
    assert_eq!(
        bind(&controller, SimulationTarget::visual(visuals[2].clone())),
        ids[2]
    );
    assert_eq!(controller.bound_count(), 3);
    assert!(controller.unbind_visual(ids[1]));
    assert!(!controller.unbind_visual(ids[1]));
    controller.begin_drag(ids[2], Point::new(0.5, 0.5));
    controller.drag_by(ids[2], Vec2::new(17.0, 9.0), 0.02);
    controller.drag_by(ids[1], Vec2::new(500.0, 500.0), 0.02);
    {
        let state = controller.inner.borrow();
        let slot = state.id_to_entry[&ids[2]];
        assert_eq!(state.entries[slot].spring_pos.value(), Vec2::new(17.0, 9.0));
        for (slot, entry) in state.entries.iter().enumerate() {
            assert_eq!(state.id_to_entry[&entry.id], slot);
            assert_eq!(state.body_to_entry[&entry.body], slot);
        }
    }
    controller.clear_visuals();
    let next = bind(&controller, SimulationTarget::visual(visuals[1].clone()));
    assert!(next > ids[2]);
    assert!(!controller.is_bound(ids[2]));
    assert!(controller.is_bound(next));
}

#[test]
fn responsive_reflow_preserves_absolute_pose_velocity_and_drag_target() {
    let controller = detached_controller();
    let visual = Visual::new();
    let id = bind(&controller, SimulationTarget::visual(visual));
    controller.begin_drag(id, Point::new(0.5, 0.5));
    controller.drag_by(id, Vec2::new(35.0, -12.0), 0.02);
    let velocity = controller.inner.borrow().entries[0].spring_pos.velocity();
    assert!(controller.update_visual_layout(id, Vec2::new(300.0, 180.0), Vec2::new(192.0, 96.0)));
    {
        let state = controller.inner.borrow();
        let entry = &state.entries[0];
        assert_eq!(
            entry.rest_center + entry.spring_pos.value(),
            Vec2::new(235.0, 88.0)
        );
        assert_eq!(entry.spring_pos.target(), entry.spring_pos.value());
        assert_eq!(entry.spring_pos.velocity(), velocity);
        assert_eq!(
            state.world.body(entry.body).unwrap().aabb.extents(),
            Vec2::new(3.0, 1.5)
        );
    }
    controller.end_drag(id);
    assert_eq!(
        controller.inner.borrow().entries[0].spring_pos.target(),
        Vec2::ZERO
    );
}

#[test]
fn origin_only_reflow_preserves_rigid_pose_and_sleep_while_updating_presentation() {
    let test = TestCompositor::new();
    let visual = test.visual();
    let (_handle, controller) = test.controller(PhysicsCompositorBehavior::RigidBody);
    controller.set_gravity(Vec2::ZERO);
    controller.set_shader_mode(PhysicsShaderMode::Disabled);
    let id = bind(&controller, SimulationTarget::composition(visual.clone()));
    let mut result = SimulationStepResult::Active;
    for _ in 0..600 {
        result = test.step();
        if result == SimulationStepResult::Idle {
            break;
        }
    }
    assert_eq!(result, SimulationStepResult::Idle);
    let before = {
        let state = controller.inner.borrow();
        let entry = &state.entries[state.id_to_entry[&id]];
        let body = state.world.body(entry.body).unwrap();
        assert!(body.is_sleeping);
        body.clone()
    };
    let steps_before = controller.telemetry().step_count;
    let new_home = Vec2::new(320.0, 180.0);
    assert!(controller.update_visual_layout(id, new_home, Vec2::new(128.0, 64.0)));
    {
        let state = controller.inner.borrow();
        let body = state.world.body(before.handle).unwrap();
        assert!(body.is_sleeping);
        assert_eq!(body.sleep_time, before.sleep_time);
        assert_eq!(body.position, before.position);
        assert_eq!(body.angle, before.angle);
        assert_eq!(body.linear_velocity, before.linear_velocity);
        assert_eq!(body.angular_velocity, before.angular_velocity);
    }
    assert_eq!(test.step(), SimulationStepResult::Idle);
    assert_eq!(controller.telemetry().step_count, steps_before + 1);
    assert_eq!(controller.telemetry().applied_updates, 1);
    {
        let state = controller.inner.borrow();
        let body = state.world.body(before.handle).unwrap();
        assert!(body.is_sleeping);
        assert_eq!(body.position, before.position);
        assert_eq!(body.angle, before.angle);
        assert_eq!(body.mass, before.mass);
        assert_eq!(body.inertia, before.inertia);
        let offset = before.position * state.pixels_per_meter - new_home;
        assert_eq!(
            visual.translation(),
            Vector3D::new(offset.x as f64, offset.y as f64, 0.0)
        );
    }
    assert_eq!(test.step(), SimulationStepResult::Idle);
    assert_eq!(controller.telemetry().step_count, steps_before + 1);
}

#[test]
fn invalid_layout_and_settings_do_not_poison_motion() {
    let controller = detached_controller();
    let visual = Visual::new();
    let id = bind(&controller, SimulationTarget::visual(visual));
    assert!(!controller.update_visual_layout(id, Vec2::new(f32::NAN, 0.0), Vec2::new(128.0, 64.0)));
    assert!(!controller.update_visual_layout(id, Vec2::ZERO, Vec2::new(0.0, 64.0)));
    controller.set_gravity(Vec2::new(f32::INFINITY, 0.0));
    controller.set_shader_intensity(f32::NAN);
    controller.set_shader_distortion(f32::INFINITY);
    controller.set_spring_config(SpringConfig {
        mass: 0.0,
        ..SpringConfig::bouncy()
    });
    controller.trigger_impact(id, Point::new(f64::NAN, 0.5), 1.0, Vec2::ZERO);
    let state = controller.inner.borrow();
    assert_eq!(state.entries[0].rest_center, Vec2::new(200.0, 100.0));
    assert_eq!(state.spring_config, SpringConfig::bouncy());
    assert_eq!(state.shader_intensity, 1.0);
    assert_eq!(state.shader_distortion, 1.0);
    assert_eq!(state.gravity, Vec2::new(0.0, 12.5));
    assert_eq!(state.entries[0].active_ripple_count(), 0);
}

#[test]
fn cancellation_and_home_reset_release_pointer_kinematic_state() {
    let controller = detached_controller();
    let visual = Visual::new();
    let id = bind(&controller, SimulationTarget::visual(visual));
    controller.set_behavior(PhysicsCompositorBehavior::RigidBody);
    controller.begin_drag(id, Point::new(0.5, 0.5));
    controller.drag_by(id, Vec2::new(28.0, 10.0), 0.01);
    controller.cancel_drag(id);
    {
        let state = controller.inner.borrow();
        let entry = &state.entries[0];
        let body = state.world.body(entry.body).unwrap();
        assert!(!entry.dragging);
        assert!(body.is_dynamic());
        assert_eq!(body.linear_velocity, Vec2::ZERO);
        assert_eq!(body.angular_velocity, 0.0);
    }
    controller.begin_drag(id, Point::new(0.5, 0.5));
    controller.snap_home();
    let state = controller.inner.borrow();
    assert!(!state.entries[0].dragging);
    assert!(state
        .world
        .body(state.entries[0].body)
        .unwrap()
        .is_dynamic());
}

#[test]
fn unbind_restores_owned_properties_and_preserves_external_writes() {
    let test = TestCompositor::new();
    let visual = test.visual();
    visual.set_translation(Vector3D::new(23.0, 11.0, 5.0));
    visual.set_scale(Vector3D::new(1.2, 0.8, 1.1));
    visual.set_center_point(Vector3D::new(9.0, 14.0, 2.0));
    visual.set_opacity(0.7);
    let (_handle, controller) = test.controller(PhysicsCompositorBehavior::ElasticSprings);
    controller.set_shader_mode(PhysicsShaderMode::Disabled);
    let id = bind(&controller, SimulationTarget::composition(visual.clone()));
    assert_eq!(test.step(), SimulationStepResult::Idle);
    visual.set_translation(Vector3D::new(77.0, 88.0, 3.0));
    assert!(controller.unbind_visual(id));
    assert_eq!(visual.translation(), Vector3D::new(77.0, 88.0, 3.0));
    assert_eq!(visual.scale(), Vector3D::new(1.2, 0.8, 1.1));
    assert_eq!(visual.center_point(), Vector3D::new(9.0, 14.0, 2.0));
    assert_eq!(visual.opacity(), 0.7);
}

#[test]
fn disabling_shader_restores_the_application_effect_without_releasing_motion() {
    let test = TestCompositor::new();
    let visual = test.visual();
    let original: Arc<dyn IImmutableEffect> = Arc::new(ImmutableCustomEffect::new(
        PhysicsEnergyFieldEffect::default(),
    ));
    visual.set_effect(Some(original.clone()));
    let (_handle, controller) = test.controller(PhysicsCompositorBehavior::ElasticSprings);
    bind(&controller, SimulationTarget::composition(visual.clone()));
    test.step();
    assert!(!Arc::ptr_eq(&visual.effect().unwrap(), &original));
    controller.set_shader_mode(PhysicsShaderMode::Disabled);
    test.step();
    assert!(Arc::ptr_eq(&visual.effect().unwrap(), &original));
    controller.trigger_impact(0, Point::new(0.5, 0.5), 0.5, Vec2::new(150.0, 0.0));
    test.step();
    assert!(visual.translation().x > 0.0);
    assert!(Arc::ptr_eq(&visual.effect().unwrap(), &original));
}

#[test]
fn rebind_releases_the_previous_target_and_keeps_the_public_id() {
    let test = TestCompositor::new();
    let first = test.visual();
    let second = test.visual();
    first.set_translation(Vector3D::new(12.0, 18.0, 1.0));
    second.set_translation(Vector3D::new(42.0, 28.0, 2.0));
    let (_handle, controller) = test.controller(PhysicsCompositorBehavior::ElasticSprings);
    controller.set_shader_mode(PhysicsShaderMode::Disabled);
    let id = bind(&controller, SimulationTarget::composition(first.clone()));
    test.step();
    assert!(controller.rebind_visual(id, SimulationTarget::composition(second.clone())));
    assert_eq!(first.translation(), Vector3D::new(12.0, 18.0, 1.0));
    test.step();
    assert_eq!(second.translation(), Vector3D::new(0.0, 0.0, 0.0));
    assert!(controller.is_bound(id));
    controller.unbind_visual(id);
    assert_eq!(second.translation(), Vector3D::new(42.0, 28.0, 2.0));
}

#[test]
fn idle_frames_submit_no_patches_and_keep_the_cached_effect() {
    let test = TestCompositor::new();
    let visual = test.visual();
    let (handle, controller) = test.controller(PhysicsCompositorBehavior::ElasticSprings);
    bind(&controller, SimulationTarget::composition(visual.clone()));
    assert_eq!(test.step(), SimulationStepResult::Idle);
    assert_eq!(controller.telemetry().applied_updates, 1);
    let resting_effect = visual.effect().unwrap();
    let before_steps = controller.telemetry().step_count;
    for _ in 0..10 {
        assert_eq!(test.step(), SimulationStepResult::Idle);
    }
    assert_eq!(controller.telemetry().step_count, before_steps);
    // Other UI work may wake all registered simulations. Settled entries must still
    // avoid shader snapshots and empty compositor submissions on those frames.
    for _ in 0..10 {
        handle.wake();
        assert_eq!(test.step(), SimulationStepResult::Idle);
        assert_eq!(controller.telemetry().applied_updates, 0);
        assert!(Arc::ptr_eq(&visual.effect().unwrap(), &resting_effect));
    }
}

#[test]
fn kinetic_shader_settles_and_zero_strength_energy_shader_sleeps() {
    let test = TestCompositor::new();
    let visual = test.visual();
    let (_handle, controller) = test.controller(PhysicsCompositorBehavior::ElasticSprings);
    bind(&controller, SimulationTarget::composition(visual.clone()));
    controller.set_shader_mode(PhysicsShaderMode::KineticGlassOnly);
    assert_eq!(test.step(), SimulationStepResult::Idle);
    controller.set_shader_mode(PhysicsShaderMode::EnergyFieldOnly);
    assert_eq!(test.step(), SimulationStepResult::Active);
    controller.set_shader_intensity(0.0);
    controller.set_shader_distortion(0.0);
    assert_eq!(test.step(), SimulationStepResult::Idle);
}

#[test]
fn stationary_pointer_capture_settles_until_the_next_input_event() {
    let test = TestCompositor::new();
    let visual = test.visual();
    let (handle, controller) = test.controller(PhysicsCompositorBehavior::ElasticSprings);
    let id = bind(&controller, SimulationTarget::composition(visual.clone()));
    controller.begin_drag(id, Point::new(0.5, 0.5));
    controller.drag_by(id, Vec2::new(32.0, 20.0), 0.02);
    let mut result = SimulationStepResult::Active;
    for _ in 0..600 {
        result = test.step();
        if result == SimulationStepResult::Idle {
            break;
        }
    }
    assert_eq!(result, SimulationStepResult::Idle);
    assert_eq!(visual.translation().x, 32.0);
    let effect = visual.effect().unwrap();
    handle.wake();
    assert_eq!(test.step(), SimulationStepResult::Idle);
    assert_eq!(controller.telemetry().applied_updates, 0);
    assert!(Arc::ptr_eq(&effect, &visual.effect().unwrap()));
    controller.drag_by(id, Vec2::new(7.0, 4.0), 0.02);
    test.step();
    assert_eq!(visual.translation().x, 39.0);
    controller.cancel_drag(id);
    assert_eq!(test.step(), SimulationStepResult::Active);
}

#[test]
fn stationary_kinematic_drag_does_not_repeatedly_wake_its_touching_neighbor() {
    let test = TestCompositor::new();
    let held = test.visual();
    let neighbor = test.visual();
    let (_handle, controller) = test.controller(PhysicsCompositorBehavior::RigidBody);
    controller.set_gravity(Vec2::ZERO);
    controller.set_shader_mode(PhysicsShaderMode::Disabled);
    let held_id = bind(&controller, SimulationTarget::composition(held.clone()));
    let neighbor_id = controller.bind_visual(
        SimulationTarget::composition(neighbor.clone()),
        Vec2::new(200.0, 164.0),
        Vec2::new(128.0, 64.0),
        Color::from_argb(255, 0, 120, 215),
    );
    controller.begin_drag(held_id, Point::new(0.5, 0.5));
    let mut result = SimulationStepResult::Active;
    for _ in 0..600 {
        result = test.step();
        if result == SimulationStepResult::Idle {
            break;
        }
    }
    assert_eq!(result, SimulationStepResult::Idle);
    let state = controller.inner.borrow();
    let entry = &state.entries[state.id_to_entry[&neighbor_id]];
    assert!(state.world.body(entry.body).unwrap().is_sleeping);
}

#[test]
fn disposed_target_is_pruned_and_no_longer_keeps_the_clock_awake() {
    let test = TestCompositor::new();
    let visual = test.visual();
    let (handle, controller) = test.controller(PhysicsCompositorBehavior::RigidBody);
    let id = bind(&controller, SimulationTarget::composition(visual.clone()));
    test.step();
    visual.dispose();
    handle.wake();
    assert_eq!(test.step(), SimulationStepResult::Idle);
    assert!(!controller.is_bound(id));
    assert_eq!(controller.bound_count(), 0);
    let state = controller.inner.borrow();
    assert!(state.id_to_entry.is_empty());
    assert!(state.body_to_entry.is_empty());
}

#[test]
fn weak_ui_binding_does_not_retain_a_removed_visual() {
    let test = TestCompositor::new();
    let (handle, controller) = test.controller(PhysicsCompositorBehavior::RigidBody);
    let visual = Visual::new();
    let weak = visual.downgrade();
    bind(&controller, SimulationTarget::visual(visual.clone()));
    drop(visual);
    assert!(weak.upgrade().is_none());
    handle.wake();
    assert_eq!(test.step(), SimulationStepResult::Idle);
    assert_eq!(controller.bound_count(), 0);
}

#[test]
fn detached_ui_target_parks_without_collision_and_resumes_on_new_backing() {
    let test = TestCompositor::new();
    let visual = Visual::new();
    visual.set_bounds(Rect::new(136.0, 68.0, 128.0, 64.0));
    let old = visual.attach_to_compositor(&test.compositor);
    let (handle, controller) = test.controller(PhysicsCompositorBehavior::RigidBody);
    controller.set_shader_mode(PhysicsShaderMode::Disabled);
    controller.set_gravity(Vec2::ZERO);
    let id = bind(&controller, SimulationTarget::visual(visual.clone()));
    controller.trigger_impact(id, Point::new(0.5, 0.5), 0.5, Vec2::new(120.0, 0.0));
    test.step();
    visual.detach_from_compositor();
    handle.wake();
    assert_eq!(test.step(), SimulationStepResult::Idle);
    let paused_position = {
        let state = controller.inner.borrow();
        let entry = &state.entries[0];
        let body = state.world.body(entry.body).unwrap();
        assert!(entry.suspended);
        assert_eq!(body.filter, CollisionFilter::NONE);
        assert!(body.is_static());
        assert!(entry.suspended_velocity.x > 0.0);
        body.position
    };
    let replacement = visual.attach_to_compositor(&test.compositor);
    assert!(!Rc::ptr_eq(&old, &replacement));
    handle.wake();
    test.step();
    let state = controller.inner.borrow();
    let entry = &state.entries[0];
    let body = state.world.body(entry.body).unwrap();
    assert!(!entry.suspended);
    assert_eq!(body.filter, CollisionFilter::ALL);
    assert!(body.is_dynamic());
    assert!(body.position.x > paused_position.x);
    assert!(replacement.translation().x > 0.0);
}

#[test]
fn bounds_change_wakes_an_idle_ui_binding_and_updates_collider_and_pivot() {
    let test = TestCompositor::new();
    let visual = Visual::new();
    visual.set_bounds(Rect::new(136.0, 68.0, 128.0, 64.0));
    let backing = visual.attach_to_compositor(&test.compositor);
    let (_handle, controller) = test.controller(PhysicsCompositorBehavior::ElasticSprings);
    controller.set_shader_mode(PhysicsShaderMode::Disabled);
    bind(&controller, SimulationTarget::visual(visual.clone()));
    assert_eq!(test.step(), SimulationStepResult::Idle);
    visual.set_bounds(Rect::new(136.0, 68.0, 192.0, 96.0));
    assert_eq!(test.step(), SimulationStepResult::Idle);
    assert_eq!(controller.telemetry().step_count, 2);
    assert_eq!(backing.center_point(), Vector3D::new(96.0, 48.0, 0.0));
    let state = controller.inner.borrow();
    let entry = &state.entries[0];
    assert_eq!(entry.size, Vec2::new(192.0, 96.0));
    assert_eq!(
        state.world.body(entry.body).unwrap().aabb.extents(),
        Vec2::new(3.0, 1.5)
    );
}

#[test]
fn dropping_registration_restores_baselines_even_while_controller_survives() {
    let test = TestCompositor::new();
    let visual = test.visual();
    visual.set_translation(Vector3D::new(15.0, 16.0, 0.0));
    let (handle, controller) = test.controller(PhysicsCompositorBehavior::ElasticSprings);
    bind(&controller, SimulationTarget::composition(visual.clone()));
    test.step();
    drop(handle);
    assert_eq!(visual.translation(), Vector3D::new(15.0, 16.0, 0.0));
    assert!(visual.effect().is_none());
    assert_eq!(controller.telemetry().attached_visuals, 0);
    controller.trigger_impact(0, Point::new(0.5, 0.5), 0.5, Vec2::new(20.0, 0.0));
    assert_eq!(test.compositor.simulation_count(), 0);
}

#[test]
fn behavior_changes_update_compositor_and_handle_modes_immediately() {
    let test = TestCompositor::new();
    let (handle, controller) = test.controller(PhysicsCompositorBehavior::RigidBody);
    assert_eq!(handle.mode(), SimulationMode::Physics);
    assert_eq!(
        test.compositor.active_simulation_modes(),
        vec![SimulationMode::Physics]
    );
    controller.set_behavior(PhysicsCompositorBehavior::ElasticSprings);
    assert_eq!(handle.mode(), SimulationMode::SpringDynamics);
    assert_eq!(
        test.compositor.active_simulation_modes(),
        vec![SimulationMode::SpringDynamics]
    );
    controller.set_behavior(PhysicsCompositorBehavior::RigidBody);
    assert_eq!(handle.mode(), SimulationMode::Physics);
    assert_eq!(
        test.compositor.active_simulation_modes(),
        vec![SimulationMode::Physics]
    );
}
