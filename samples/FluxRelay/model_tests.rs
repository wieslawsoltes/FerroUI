use super::*;
use crate::levels::REFERENCE_SOLUTIONS;

fn finish_current_room(game: &mut Game) {
    let solution = REFERENCE_SOLUTIONS[game.level_index()];
    game.set_aim(solution.aim);
    game.set_power(solution.power);
    game.set_gravity(solution.gravity);
    for id in 0..game.fields().len() {
        if game.fields()[id].enabled != solution.enabled_fields.contains(&id) {
            assert!(game.toggle_field(id));
        }
    }
    for delivery in 0..game.goal() {
        assert!(
            game.launch(),
            "room {} launch {delivery}",
            game.level_index()
        );
        for _ in 0..(120 * 13) {
            game.advance(FIXED_DT);
            if game.active_capsules() == 0 {
                break;
            }
        }
        assert_eq!(
            game.delivered(),
            delivery + 1,
            "room {} did not deliver shot {delivery}; phase {:?}, message {}",
            game.level_index(),
            game.phase(),
            game.message()
        );
    }
    assert_eq!(game.phase(), Phase::Won);
}

#[test]
fn every_authored_room_has_a_real_physics_solution() {
    let mut game = Game::new();
    for index in 0..LEVEL_COUNT {
        assert_eq!(game.level_index(), index);
        finish_current_room(&mut game);
        assert_eq!(game.stars(), 3);
        assert!(game.records()[index].completed);
        if index + 1 < LEVEL_COUNT {
            assert!(game.next_level());
        }
    }
    assert!(!game.next_level());
    assert!(game
        .records()
        .iter()
        .all(|record| record.completed && record.stars == 3));
}

#[test]
fn first_default_launch_is_teachable_and_delivers_once() {
    let mut game = Game::new();
    assert!(game.launch());
    for _ in 0..(120 * 8) {
        game.advance(FIXED_DT);
    }
    assert_eq!(game.delivered(), 1);
    assert_eq!(game.score(), 100);
    assert_eq!(game.active_capsules(), 0);
    assert_eq!(game.phase(), Phase::Ready);
    let steps = game.step_count();
    game.advance(20.0);
    assert_eq!(game.step_count(), steps);
    assert_eq!(game.score(), 100);
}

#[test]
fn pause_preserves_positions_time_and_cooldown_without_catch_up() {
    let mut game = Game::new();
    game.launch();
    game.advance(0.1);
    game.toggle_pause();
    let entities = game.entities().to_vec();
    let time = game.elapsed();
    let steps = game.step_count();
    assert!(!game.launch());
    assert!(!game.pulse());
    assert_eq!(game.advance(60.0), 0);
    assert_eq!(game.elapsed(), time);
    assert_eq!(game.step_count(), steps);
    for (before, after) in entities.iter().zip(game.entities()) {
        assert_eq!(before.position, after.position);
        assert_eq!(before.angle, after.angle);
    }
    game.toggle_pause();
    assert_eq!(game.advance(FIXED_DT), 1);
    assert_eq!(game.step_count(), steps + 1);
}

#[test]
fn retries_restore_controls_and_bodies_but_keep_campaign_records() {
    let mut game = Game::new();
    finish_current_room(&mut game);
    let record = game.records()[0];
    let revision = game.revision();
    game.restart();
    assert_eq!(game.phase(), Phase::Ready);
    assert_eq!(game.launched(), 0);
    assert_eq!(game.delivered(), 0);
    assert_eq!(game.active_capsules(), 0);
    assert_eq!(game.score(), 0);
    assert_eq!(game.records()[0], record);
    assert_eq!(game.highest_unlocked(), 1);
    assert_ne!(game.revision(), revision);
    assert_eq!(game.aim(), game.level().default_aim);
    assert_eq!(
        game.entities()
            .iter()
            .filter(|view| view.kind == EntityKind::Capsule && view.active)
            .count(),
        0
    );
    assert!(game.load_level(1));
    assert!(!game.load_level(LEVEL_COUNT));
    assert!(!game.load_level(2));
}

#[test]
fn launch_budget_and_cooldown_bound_every_capsule() {
    let mut game = Game::new();
    game.set_aim(-65.0);
    game.set_power(4.0);
    assert!(game.launch());
    assert!(!game.launch());
    for _ in 1..game.level().launch_limit {
        game.advance(0.25);
        game.advance(0.25);
        assert!(game.launch());
    }
    assert_eq!(game.launches_remaining(), 0);
    assert!(!game.launch());
    assert!(game.active_capsules() <= MAX_CAPSULES);
    for _ in 0..(120 * 15) {
        game.advance(FIXED_DT);
    }
    assert_eq!(game.phase(), Phase::Lost);
    assert_eq!(game.active_capsules(), 0);
}

#[test]
fn controls_reject_nonfinite_inputs_and_large_frames_are_bounded() {
    let mut game = Game::new();
    let aim = game.aim();
    let power = game.power();
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        game.set_aim(invalid);
        game.set_power(invalid);
        assert_eq!(game.aim(), aim);
        assert_eq!(game.power(), power);
        assert_eq!(game.advance(invalid), 0);
    }
    game.set_aim(-1000.0);
    game.set_power(1000.0);
    assert_eq!(game.aim(), MIN_AIM);
    assert_eq!(game.power(), MAX_POWER);
    game.launch();
    assert!(game.advance(1000.0) <= 30);
    assert!(game.elapsed() <= MAX_FRAME_DT + FIXED_DT);
    assert!(game
        .entities()
        .iter()
        .all(|view| view.position.is_finite() && view.angle.is_finite()));
}

#[test]
fn fields_gravity_and_pulse_change_real_motion() {
    let mut baseline = Game::new();
    let mut changed = Game::new();
    baseline.launch();
    changed.launch();
    assert!(changed.toggle_field(0));
    changed.set_gravity(Gravity::Up);
    for _ in 0..60 {
        baseline.advance(FIXED_DT);
        changed.advance(FIXED_DT);
    }
    let position = |game: &Game| {
        game.entities()
            .iter()
            .find(|view| view.kind == EntityKind::Capsule && view.active)
            .unwrap()
            .position
    };
    assert!(position(&changed).y < position(&baseline).y);
    assert!(changed.pulse());
    assert!(changed.pulse());
    assert!(!changed.pulse());
    assert_eq!(changed.pulses_remaining(), 0);
    assert!(!changed.toggle_field(usize::MAX));
}

#[test]
fn fixed_timestep_partition_preserves_game_state() {
    let mut a = Game::new();
    let mut b = Game::new();
    a.launch();
    b.launch();
    for _ in 0..120 {
        a.advance(FIXED_DT);
    }
    for _ in 0..60 {
        b.advance(FIXED_DT * 2.0);
    }
    assert_eq!(a.step_count(), b.step_count());
    assert_eq!(a.elapsed(), b.elapsed());
    for (a, b) in a.entities().iter().zip(b.entities()) {
        assert_eq!(a.position, b.position);
        assert_eq!(a.angle, b.angle);
        assert_eq!(a.active, b.active);
    }
}

#[test]
fn won_room_is_immutable_under_time_and_gameplay_commands() {
    let mut game = Game::new();
    finish_current_room(&mut game);
    let score = game.score();
    let elapsed = game.elapsed();
    let aim = game.aim();
    let power = game.power();
    assert!(!game.launch());
    assert!(!game.pulse());
    assert!(!game.toggle_field(0));
    game.set_gravity(Gravity::Up);
    game.set_aim(35.0);
    game.set_power(4.0);
    game.toggle_pause();
    assert_eq!(game.advance(100.0), 0);
    assert_eq!(game.phase(), Phase::Won);
    assert_eq!(game.score(), score);
    assert_eq!(game.elapsed(), elapsed);
    assert_eq!(game.aim(), aim);
    assert_eq!(game.power(), power);
}

#[test]
fn simultaneous_receiver_entries_do_not_overcharge_the_goal() {
    let mut game = Game::new();
    game.set_aim(-65.0);
    game.set_power(4.0);
    for index in 0..game.level().launch_limit {
        if index != 0 {
            game.advance(0.25);
            game.advance(0.25);
        }
        assert!(game.launch());
    }
    assert_eq!(game.active_capsules(), game.level().launch_limit as usize);
    // Enlarge the actual sensor for this adversarial contact fixture. The next
    // engine step must report every real overlap; no delivery is injected.
    game.world.body_mut(game.receiver).unwrap().shape = Shape2D::Box {
        half_extents: Vec2::splat(20.0),
    };
    game.advance(FIXED_DT);
    assert_eq!(game.phase(), Phase::Won);
    assert_eq!(game.delivered(), game.goal());
    assert_eq!(game.active_capsules(), 0);
    let expected = game.goal() * 100
        + game.launches_remaining() * 75
        + game.pulses_remaining() * 40
        + (300.0 - game.elapsed() * 8.0).max(0.0) as u32;
    assert_eq!(game.score(), expected);
    let score = game.score();
    game.advance(1.0);
    assert_eq!(game.score(), score);
}

#[test]
fn a_magnetic_switch_alone_bends_the_capsule_trajectory() {
    let mut baseline = Game::new();
    let mut magnetic = Game::new();
    for game in [&mut baseline, &mut magnetic] {
        finish_current_room(game);
        assert!(game.next_level());
        game.set_aim(-25.0);
        game.set_power(10.0);
        assert!(game.launch());
    }
    assert!(magnetic.toggle_field(0));
    for _ in 0..144 {
        baseline.advance(FIXED_DT);
        magnetic.advance(FIXED_DT);
    }
    let position = |game: &Game| {
        game.entities()
            .iter()
            .find(|view| view.kind == EntityKind::Capsule && view.active)
            .unwrap()
            .position
    };
    assert_eq!(baseline.gravity(), magnetic.gravity());
    assert_eq!(baseline.launched(), magnetic.launched());
    assert!((position(&baseline) - position(&magnetic)).length() > 0.01);
    assert!(magnetic.toggle_field(0));
    assert!(magnetic.world.force_fields().is_empty());
}

#[test]
fn motor_gate_stays_on_its_hinge_and_collides_with_a_capsule() {
    let mut game = Game::new();
    for _ in 0..3 {
        finish_current_room(&mut game);
        assert!(game.next_level());
    }
    let rotor = game.level().rotor.unwrap();
    let handle = game
        .bindings
        .iter()
        .find(|binding| game.entities[binding.view].id == ROTOR_ID)
        .unwrap()
        .body
        .unwrap();
    let initial_angle = game.world.body(handle).unwrap().angle;
    assert!(game.launch());
    let capsule = game.capsules[0].body.unwrap();
    let mut collided = false;
    for _ in 0..480 {
        game.advance(FIXED_DT);
        for event in game.world.collision_events() {
            if let CollisionEvent::Started { body_a, body_b, .. } = *event {
                collided |= (body_a == handle && body_b == capsule)
                    || (body_b == handle && body_a == capsule);
            }
        }
        let gate = game.world.body(handle).unwrap();
        let actual_pivot = gate
            .transform()
            .transform_point(Vec2::new(0.0, -rotor.length * 0.5));
        assert!((actual_pivot - rotor.pivot).length() < 0.04);
        if collided {
            break;
        }
    }
    assert!((game.world.body(handle).unwrap().angle - initial_angle).abs() > 0.1);
    assert!(
        collided,
        "The default Clockwork shot should meet its moving gate"
    );
    assert_eq!(game.telemetry().active_joints, 1);
}
