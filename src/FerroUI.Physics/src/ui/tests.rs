use super::*;

#[test]
fn finite_heavy_damping_and_frame_hitches_do_not_produce_nan() {
    let mut heavy = Spring1D::new(10.0, SpringConfig::new(100.0, 1e30, 1.0));
    heavy.set_target(0.0);
    heavy.step(1.0);
    assert!(heavy.value.is_finite() && heavy.velocity.is_finite());
    assert!((heavy.value - 10.0).abs() < 1e-5);
    assert!(heavy.velocity <= 0.0);

    let mut hitch = Spring1D::new(0.0, SpringConfig::critically_damped(0.35));
    hitch.set_target(100.0);
    hitch.step(f32::MAX);
    assert_eq!(hitch.value, 100.0);
    assert_eq!(hitch.velocity, 0.0);
}

#[test]
fn a_small_nonzero_stiffness_retains_its_restoring_force() {
    let mut config = SpringConfig::new(1e-12, 0.0, 1.0);
    config.position_tolerance = 0.0;
    config.velocity_tolerance = 0.0;
    let mut spring = Spring1D::new(1.0, config);
    spring.set_target(0.0);
    spring.step(1e6);
    assert!((spring.value - 1.0_f64.cos() as f32).abs() < 1e-6);
    assert!((spring.velocity + 1e-6 * 1.0_f64.sin() as f32).abs() < 1e-10);
}

#[test]
fn near_critical_modes_do_not_cancel_the_initial_state_at_small_times() {
    let mut spring = Spring1D::new(1e30, SpringConfig::new(1e-30, 2.000002, 1e30));
    spring.set_target(0.0);
    spring.velocity = 1e30;
    spring.step(1e-20);
    assert_eq!(spring.value, 1e30);
    assert_eq!(spring.velocity, 1e30);
}

#[test]
fn near_critical_springs_agree_across_frame_subdivisions() {
    for ratio in [0.999999, 1.0, 1.000001] {
        let mut config = SpringConfig::new(100.0, 20.0 * ratio, 1.0);
        config.position_tolerance = 0.0;
        config.velocity_tolerance = 0.0;
        let mut once = Spring1D::new(10.0, config);
        once.velocity = -3.0;
        once.set_target(0.0);
        let mut divided = once;
        once.step(0.4);
        for _ in 0..100 {
            divided.step(0.004);
        }
        assert!((once.value - divided.value).abs() < 2e-5);
        assert!((once.velocity - divided.velocity).abs() < 2e-4);
    }
}

#[test]
fn grabbing_an_overscrolled_position_does_not_compress_it_twice() {
    for delta in [-60.0, 160.0] {
        let mut scroller = InertiaScroller::new(0.0, 100.0, 200.0);
        scroller.begin_drag();
        scroller.drag_by(delta);
        scroller.end_drag(0.0);
        let before = scroller.position;
        scroller.begin_drag();
        scroller.drag_by(0.0);
        assert!((scroller.position - before).abs() < 1e-5);
    }
}

#[test]
fn rubber_band_preserves_subpixel_motion() {
    let small = InertiaScroller::rubber_band(0.0001, 1920.0, 0.55);
    assert!((small - 0.000055).abs() < 1e-9);
    assert_eq!(
        InertiaScroller::rubber_band(-f32::INFINITY, 200.0, 0.55),
        -200.0
    );
}

#[test]
fn detent_selection_compares_the_bounded_stops() {
    let mut scroller = InertiaScroller::new(0.0, 100.0, 200.0);
    scroller.jump_to(40.0);
    scroller.detents = vec![-100.0, 150.0];
    scroller.end_drag(0.0);
    for _ in 0..120 {
        scroller.step(1.0 / 60.0);
    }
    assert_eq!(scroller.position, 0.0);
}

#[test]
fn gesture_tracker_discards_stale_invalid_and_restarted_clock_samples() {
    let mut tracker = GestureTracker::new(0.08);
    tracker.push(1.0, Vec2::ZERO);
    tracker.push(1.04, Vec2::new(4.0, 0.0));
    assert!((tracker.velocity().x - 100.0).abs() < 1e-4);
    tracker.push(2.0, Vec2::new(10.0, 0.0));
    assert_eq!(tracker.velocity(), Vec2::ZERO);
    tracker.push(f64::NAN, Vec2::ZERO);
    tracker.push(2.04, Vec2::new(f32::NAN, 0.0));
    assert_eq!(tracker.velocity(), Vec2::ZERO);
    tracker.push(0.0, Vec2::ZERO);
    tracker.push(0.04, Vec2::new(2.0, 0.0));
    assert!((tracker.velocity().x - 50.0).abs() < 1e-4);
}

#[test]
fn duplicate_gesture_timestamps_replace_the_sample() {
    let mut tracker = GestureTracker::default();
    tracker.push(0.0, Vec2::ZERO);
    for i in 0..1000 {
        tracker.push(0.0, Vec2::new(i as f32, 0.0));
    }
    assert_eq!(tracker.samples.len(), 1);
    tracker.push(0.02, Vec2::new(1000.0, 0.0));
    assert!((tracker.velocity().x - 50.0).abs() < 1e-4);
}

#[test]
fn magnetic_snapping_ignores_nonfinite_anchors() {
    let snaps = MagneticSnap::new(vec![Vec2::new(f32::NAN, 0.0), Vec2::new(10.0, 20.0)]);
    assert_eq!(
        snaps.choose_anchor(Vec2::ZERO, Vec2::ZERO),
        Some((1, Vec2::new(10.0, 20.0)))
    );
    assert_eq!(
        snaps.choose_anchor(Vec2::new(f32::NAN, 0.0), Vec2::ZERO),
        None
    );
}
