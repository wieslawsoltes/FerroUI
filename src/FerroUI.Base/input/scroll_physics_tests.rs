//! The curves of the scroll physics against the values the platforms publish (#1840).

use super::*;

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual - expected).abs() <= tolerance, "{actual} is not {expected} (within {tolerance})");
}

/// Runs the return of an overscroll in frames of 16 ms until it is at rest; the number of frames.
fn settle(physics: &dyn ScrollPhysics, mut motion: OverscrollMotion, viewport: f64) -> (usize, f64) {
    let mut peak = motion.distance;
    for frame in 1..=1000 {
        motion = physics.overscroll_step(motion, ms(16), viewport);
        assert!(motion.distance >= 0.0);
        peak = peak.max(motion.distance);
        if motion.is_at_rest() {
            return (frame, peak);
        }
    }
    panic!("the overscroll did not return: {motion:?}");
}

#[test]
fn the_standard_physics_is_the_inertia_of_the_scroll_gesture_recognizer() {
    let physics = StandardScrollPhysics;
    for velocity in [-2400.0, -600.0, 37.5, 600.0, 4000.0] {
        let mut elapsed = Duration::ZERO;
        for frame in [ms(16), ms(17), ms(8), ms(33), ms(16)] {
            let from = elapsed;
            elapsed += frame;
            // The speed of the recognizer, bit for bit, and its step: the integral of the speed
            // over the frame (#2038).
            let speed = velocity * 0.15f64.powf(elapsed.as_secs_f64());
            assert_eq!(physics.fling_velocity(velocity, elapsed).to_bits(), speed.to_bits());
            let ln = 0.15f64.ln();
            let integral = velocity * (0.15f64.powf(from.as_secs_f64()) - 0.15f64.powf(elapsed.as_secs_f64())) / -ln;
            close(physics.fling_step(velocity, elapsed, frame), integral, 1e-9 * velocity.abs());
            assert_eq!(physics.is_fling_finished(velocity, elapsed), speed.abs() <= 5.0);
        }
    }
    // 600 pixels per second is at 5 after ln(5 / 600) / ln(0.15) = 2.523 seconds.
    assert!(!physics.is_fling_finished(600.0, ms(2500)));
    assert!(physics.is_fling_finished(600.0, ms(2530)));
}

#[test]
fn the_standard_fling_distance_is_the_integral_to_the_end_speed() {
    let physics = StandardScrollPhysics;
    assert_eq!(physics.fling_distance(0.0), 0.0);
    assert_eq!(physics.fling_distance(5.0), 0.0);
    assert_eq!(physics.fling_distance(f64::NAN), 0.0);
    // The integral of the decay until the speed is 5: (v - 5) / ln(1 / 0.15).
    let distance = physics.fling_distance(1000.0);
    close(distance, 995.0 / (1.0 / 0.15f64).ln(), 1e-9);
    assert_eq!(physics.fling_distance(-1000.0), -distance);
    // The frames of a fling cover it, however long they are, up to the time the speed is 5.
    let end = (5.0f64 / 1000.0).ln() / 0.15f64.ln();
    for frame in [ms(8), ms(16), ms(100)] {
        let (mut elapsed, mut moved) = (Duration::ZERO, 0.0);
        while elapsed.as_secs_f64() + frame.as_secs_f64() <= end {
            elapsed += frame;
            moved += physics.fling_step(1000.0, elapsed, frame);
        }
        let rest = physics.fling_offset(1000.0, Duration::from_secs_f64(end)) - physics.fling_offset(1000.0, elapsed);
        close(moved + rest, distance, 1e-6);
    }
}

#[test]
fn the_apple_deceleration_rates_are_per_millisecond() {
    assert_eq!(AppleScrollPhysics::NORMAL, 0.998);
    assert_eq!(AppleScrollPhysics::FAST, 0.99);
    let normal = AppleScrollPhysics::default();
    // After one millisecond the velocity is 0.998 of itself; after one second 0.998^1000.
    close(normal.fling_velocity(1000.0, ms(1)), 998.0, 1e-9);
    close(normal.fling_velocity(1000.0, ms(1000)), 1000.0 * 0.998f64.powi(1000), 1e-9);
    let fast = AppleScrollPhysics::new(AppleScrollPhysics::FAST);
    close(fast.fling_velocity(1000.0, ms(100)), 1000.0 * 0.99f64.powi(100), 1e-9);
}

#[test]
fn the_apple_fling_ends_where_the_projection_of_the_rate_says() {
    // The projection of a fling Apple gives for its rates:
    // velocity / 1000 * rate / (1 - rate), 499 pixels per 1000 pixels per second for `normal`.
    for (rate, velocity) in [(AppleScrollPhysics::NORMAL, 1000.0), (AppleScrollPhysics::FAST, -3000.0)] {
        let physics = AppleScrollPhysics::new(rate);
        let projected = velocity / 1000.0 * rate / (1.0 - rate);
        // The projection sums the velocity per millisecond; the fling integrates it, which goes
        // half a millisecond of velocity further (0.1 % for `normal`, 0.5 % for `fast`).
        close(physics.fling_distance(velocity), projected, projected.abs() * (1.0 - rate) * 0.6);
        // The offset approaches the whole distance; the fling ends half a pixel before it.
        let end = (0..20_000).map(ms).find(|&t| physics.is_fling_finished(velocity, t)).unwrap();
        close(physics.fling_offset(velocity, end), physics.fling_distance(velocity), 0.5);
    }
    let physics = AppleScrollPhysics::default();
    let mut moved = 0.0;
    let mut elapsed = Duration::ZERO;
    for _ in 0..60 {
        elapsed += ms(16);
        moved += physics.fling_step(2000.0, elapsed, ms(16));
    }
    close(moved, physics.fling_offset(2000.0, elapsed), 1e-9);
}

#[test]
fn the_rubber_band_is_the_one_of_the_apple_scroll_views() {
    // (1 - 1 / (x * 0.55 / d + 1)) * d
    for (pull, viewport) in [(50.0, 800.0), (400.0, 800.0), (2000.0, 600.0)] {
        let expected = (1.0 - 1.0 / (pull * 0.55 / viewport + 1.0)) * viewport;
        let physics = AppleScrollPhysics::default();
        close(physics.overscroll_distance(pull, viewport), expected, 1e-9);
        assert!(physics.overscroll_distance(pull, viewport) < pull);
        close(physics.overscroll_pull(expected, viewport), pull, 1e-6);
    }
    assert_eq!(rubber_band_distance(0.0, 800.0), 0.0);
    assert!(rubber_band_distance(1e9, 800.0) < 800.0);
    // The composition interaction tracker shows the same rubber band against 120 pixels.
    close(StandardScrollPhysics.overscroll_distance(100.0, 800.0), (1.0 - 1.0 / (100.0 * 0.55 / 120.0 + 1.0)) * 120.0, 1e-9);
}

#[test]
fn the_apple_bounce_returns_a_pull_and_absorbs_a_fling() {
    let physics = AppleScrollPhysics::default();
    let (frames, peak) = settle(&physics, OverscrollMotion::at(200.0), 800.0);
    assert_eq!(peak, 200.0, "a released pull only returns");
    assert!((20..=60).contains(&frames), "{frames} frames");
    // A fling that reaches the edge carries its velocity into the band.
    assert_eq!(physics.absorb_velocity(-1500.0), 1500.0);
    let (_, peak) = settle(&physics, OverscrollMotion { distance: 0.0, velocity: 1500.0 }, 800.0);
    // A critically damped spring peaks at v / (omega * e).
    close(peak, 1500.0 / (BOUNCE_NATURAL_FREQUENCY * std::f64::consts::E), 4.0);
}

#[test]
fn the_android_spline_is_the_one_of_the_over_scroller() {
    let table = AndroidScrollPhysics::spline_position();
    // The bisection stops within 1e-5 of the time, so the first sample is not quite 0.
    close(f64::from(table[0]), 2.288_818e-5, 1e-9);
    assert_eq!(table[100], 1.0);
    assert!(table.windows(2).all(|pair| pair[0] < pair[1]));
    // The values of `SPLINE_POSITION` (single precision, Android's bisection).
    for (index, expected) in [(1, 0.028561), (10, 0.274002), (25, 0.583811), (50, 0.858411), (75, 0.971068), (99, 0.999960)] {
        close(f64::from(table[index]), expected, 2e-6);
    }
    close(AndroidScrollPhysics::deceleration_rate(), 2.358_201_815, 1e-8);
}

#[test]
fn the_android_fling_has_the_duration_and_the_distance_of_the_over_scroller() {
    // `getSplineFlingDuration` and `getSplineFlingDistance` with the friction 0.015 at 160 dpi:
    // the physical coefficient is 9.80665 * 39.37 * 160 * 0.84 = 51890.2.
    let physics = AndroidScrollPhysics::default();
    assert_eq!(AndroidScrollPhysics::SCROLL_FRICTION, 0.015);
    for (velocity, duration_ms, distance) in
        [(1000.0, 555.182, 194.3136), (4000.0, 1540.680, 2156.9521), (8000.0, 2566.558, 7186.3628)]
    {
        close(physics.fling_duration(velocity).as_secs_f64() * 1000.0, duration_ms, 1e-3);
        close(physics.fling_distance(velocity), distance, 1e-3);
        close(physics.fling_distance(-velocity), -distance, 1e-3);
        let end = physics.fling_duration(velocity);
        assert!(!physics.is_fling_finished(velocity, end - ms(1)));
        assert!(physics.is_fling_finished(velocity, end));
        close(physics.fling_offset(velocity, end), physics.fling_distance(velocity), 1e-6);
        // Half way through the duration the spline has covered `SPLINE_POSITION[50]`.
        close(physics.fling_offset(velocity, end / 2), distance * 0.858_411, distance * 1e-5);
    }
    // The velocity at the start is the slope of the first sample: 100 * (0.028561 - 0.0000229)
    // * distance / duration, which starts the spline near the released velocity.
    let start = physics.fling_velocity(4000.0, Duration::ZERO);
    close(start, 100.0 * (0.028_561 - 0.000_022_9) * 2156.9521 / 1.540_680, 1.0);
    assert!(start > 3000.0 && start < 5000.0, "{start}");
    assert_eq!(physics.fling_velocity(4000.0, ms(5000)), 0.0);
}

#[test]
fn the_android_pull_is_linear_up_to_the_viewport() {
    let physics = AndroidScrollPhysics::default();
    assert_eq!(physics.overscroll_distance(120.0, 800.0), 120.0);
    assert_eq!(physics.overscroll_distance(1200.0, 800.0), 800.0);
    assert_eq!(physics.overscroll_pull(120.0, 800.0), 120.0);
}

#[test]
fn the_android_release_and_absorb_follow_the_spring_of_the_edge_effect() {
    let physics = AndroidScrollPhysics::default();
    // `onAbsorb`: 13 times the velocity.
    assert_eq!(physics.absorb_velocity(-2000.0), 26_000.0);

    // `updateSpring` from a pull of 100 pixels: one frame of the underdamped spring.
    let motion = physics.overscroll_step(OverscrollMotion::at(100.0), ms(16), 2000.0);
    let omega = 24.657f64;
    let zeta = 0.98f64;
    let damped = omega * (1.0 - zeta * zeta).sqrt();
    let t = 0.016;
    let expected = (-zeta * omega * t).exp() * (100.0 * (damped * t).cos() + zeta * omega * 100.0 / damped * (damped * t).sin());
    close(motion.distance, expected, 1e-9);
    assert!(motion.velocity < 0.0);

    // Near the edge and slow, it moves linearly at 200 pixels per second.
    let linear = physics.overscroll_step(OverscrollMotion { distance: 5.0, velocity: -50.0 }, ms(10), 2000.0);
    assert_eq!(linear, OverscrollMotion { distance: 3.0, velocity: -200.0 });
    let arrived = physics.overscroll_step(OverscrollMotion { distance: 1.0, velocity: -50.0 }, ms(10), 2000.0);
    assert!(arrived.is_at_rest());
    // Under a millisecond nothing moves.
    assert_eq!(physics.overscroll_step(OverscrollMotion::at(50.0), Duration::from_micros(500), 2000.0), OverscrollMotion::at(50.0));

    let (_, peak) = settle(&physics, OverscrollMotion::at(300.0), 2000.0);
    assert_eq!(peak, 300.0);
    // An absorbed fling of 1000 pixels per second peaks near 13000 / (omega * e) and returns;
    // the distance never passes the viewport.
    let (frames, peak) = settle(&physics, OverscrollMotion { distance: 0.0, velocity: physics.absorb_velocity(1000.0) }, 2000.0);
    assert!(peak > 100.0 && peak < 13_000.0 / (omega * std::f64::consts::E) * 1.2, "{peak}");
    assert!(frames < 60, "{frames}");
    let (_, peak) = settle(&physics, OverscrollMotion { distance: 0.0, velocity: physics.absorb_velocity(10_000.0) }, 300.0);
    assert_eq!(peak, 300.0);
}

#[test]
fn the_stretch_is_the_damped_vector_of_the_edge_effect() {
    // `dampStretchVector`: 0.016 x + 0.016 (1 - e^(-x e / 0.33)).
    let damp = |x: f64| 0.016 * x + 0.016 * (1.0 - (-x * std::f64::consts::E / 0.33).exp());
    for share in [0.1, 0.5, 1.0] {
        close(OverscrollEffect::stretch_scale(share * 1000.0, 1000.0), 1.0 + damp(share), 1e-12);
    }
    close(OverscrollEffect::stretch_scale(5000.0, 1000.0), 1.0 + damp(1.0), 1e-12);
    close(OverscrollEffect::stretch_scale(1000.0, 1000.0), 1.031_995_766, 1e-9);
    assert_eq!(OverscrollEffect::stretch_scale(0.0, 1000.0), 1.0);
}

#[test]
fn the_glow_follows_the_pull_of_the_edge_effect() {
    // `onPull`: the opacity grows by 0.8 per pulled height up to 0.15; the scale is
    // max(0, 1 - 1 / sqrt(pixels) - 0.3) / 0.7.
    close(OverscrollEffect::glow_opacity(100.0, 1000.0), 0.08, 1e-12);
    assert_eq!(OverscrollEffect::glow_opacity(500.0, 1000.0), 0.15);
    assert_eq!(OverscrollEffect::glow_opacity(0.0, 1000.0), 0.0);
    close(OverscrollEffect::glow_scale(100.0), (1.0 - 0.1 - 0.3) / 0.7, 1e-12);
    assert_eq!(OverscrollEffect::glow_scale(1.0), 0.0);
}

#[test]
fn platform_resolves_to_the_scrolling_of_the_target_system() {
    let _scope = crate::threading::Dispatcher::unit_test_scope();
    // Nothing registered: the constants of the target system (the host of the test).
    assert_eq!(PlatformScrolling::current(), PlatformScrolling::TARGET);
    assert_eq!(ScrollPhysicsKind::Platform.resolve(), PlatformScrolling::TARGET.physics);
    assert_eq!(OverscrollEffect::Platform.resolve(), PlatformScrolling::TARGET.overscroll_effect);
    {
        // The test hook: the desktop behaviour on any host.
        let _standard = PlatformScrolling::enter_scope(PlatformScrolling::STANDARD);
        assert_eq!(ScrollPhysicsKind::Platform.resolve(), ScrollPhysicsKind::Standard);
        assert_eq!(OverscrollEffect::Platform.resolve(), OverscrollEffect::None);
    }
    {
        // A registered `Platform` is the standard physics and no edge effect.
        let _reported = PlatformScrolling::enter_scope(PlatformScrolling {
            physics: ScrollPhysicsKind::Platform,
            overscroll_effect: OverscrollEffect::Platform,
            ..PlatformScrolling::STANDARD
        });
        assert_eq!(ScrollPhysicsKind::Platform.resolve(), ScrollPhysicsKind::Standard);
        assert_eq!(OverscrollEffect::Platform.resolve(), OverscrollEffect::None);
    }
    assert_eq!(PlatformScrolling::current(), PlatformScrolling::TARGET, "the scopes ended");
    assert_eq!(ScrollPhysicsKind::Android.resolve(), ScrollPhysicsKind::Android);
    assert_eq!(OverscrollEffect::Stretch.resolve(), OverscrollEffect::Stretch);
    assert_eq!(format!("{:?}", ScrollPhysicsKind::Apple.create_physics()), format!("{:?}", AppleScrollPhysics::default()));
}

#[test]
fn each_system_has_its_row_in_the_target_table() {
    // The values the platform settings of the backends reported before the table (#1841, #1842).
    assert_eq!(
        (PlatformScrolling::ANDROID.physics, PlatformScrolling::ANDROID.overscroll_effect),
        (ScrollPhysicsKind::Android, OverscrollEffect::Stretch)
    );
    assert_eq!(
        (PlatformScrolling::APPLE.physics, PlatformScrolling::APPLE.overscroll_effect),
        (ScrollPhysicsKind::Apple, OverscrollEffect::RubberBand)
    );
    assert_eq!(
        (PlatformScrolling::STANDARD.physics, PlatformScrolling::STANDARD.overscroll_effect),
        (ScrollPhysicsKind::Standard, OverscrollEffect::None)
    );
    let expected = if cfg!(target_os = "android") {
        PlatformScrolling::ANDROID
    } else if cfg!(any(target_os = "ios", target_os = "macos")) {
        PlatformScrolling::APPLE
    } else {
        PlatformScrolling::STANDARD
    };
    assert_eq!(PlatformScrolling::TARGET, expected);
}
