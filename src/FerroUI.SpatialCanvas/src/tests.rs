//! Comprehensive test suite for `ferroui-spatial-canvas`.
//!
//! Covers:
//! - Headless core (`--no-default-features` and `default`): geometry precision, camera & spring
//!   physics, kinetic fling inertia, LOD hysteresis & mount pacing, dynamic R-Tree vs brute-force
//!   oracle, culling retain rings, multi-scale crisp grid & DPI snapping, smart alignment &
//!   equal-spacing snapping, directional marquee, multi-selection, and alignment/distribution.
//! - ProGPU & FerroUI controls (`feature = "ferroui"`): WGSL validation via `naga` & GLSL ES 3.0
//!   translation, uniform layout reflection parity, CPU shader reference across all grid styles,
//!   `SpatialBatchOp` `UiPrimitiveBatch` submission & camera-relative f32 stability, `SpatialCanvas`
//!   property coercion, `SpatialVisualPool` control recycling & zoom-out LOD demotion, pinch
//!   gestures, `SpatialMinimap`, and `SpatialCanvasAutomationPeer` (`IScrollProvider`).

use crate::camera::{
    critically_damped_spring, normalize_angle, shortest_angle_delta, CameraPhysics,
    CameraPhysicsConfig, CameraPose, PointerVelocitySampler, SpatialCamera,
};
use crate::controller::SpatialCanvasController;
use crate::geometry::{
    LayerId, ScreenPoint, ScreenRect, ScreenSize, SpatialId, WorldPoint, WorldRect, WorldVec,
};
use crate::grid::{snap_dip_to_device_pixel, GridConfig};
use crate::lod::{LodLevel, LodOverride, LodPolicy, LodTracker};
use crate::selection::{
    compute_alignment_moves, MarqueeMode, MarqueeSession, ResizeHandle, SelectionMode,
    SelectionModel, SelectionModifierScheme, SpatialAlignMode,
};
use crate::snapping::{SnapAxis, SnapConfig, SnapContext, SnapEngine, SnapGuideKind};
use crate::spatial_index::{
    CullingContext, CullingEngine, SpatialIndex, SpatialItem, SpatialItemFlags, VirtualizationPlan,
};
use rustc_hash::FxHashSet;

fn close(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

// =============================================================================
// 1. Geometry & Far-From-Origin Precision
// =============================================================================

#[test]
fn geometry_rect_and_affine_operations_are_exact() {
    let a = WorldRect::new(10.0, 20.0, 40.0, 30.0);
    let b = WorldRect::new(30.0, 35.0, 50.0, 40.0);
    assert!(a.intersects(b));
    let inter = a.intersection(b).expect("overlapping rects intersect");
    assert_eq!(inter, WorldRect::new(30.0, 35.0, 20.0, 15.0));
    let uni = a.union(b);
    assert_eq!(uni, WorldRect::new(10.0, 20.0, 70.0, 55.0));
    assert!(uni.contains_rect(a));
    assert!(uni.contains_rect(b));
    assert!(!a.contains_rect(b));
    assert!(a.contains_point(WorldPoint::new(10.0, 20.0)));
    assert!(a.contains_point(WorldPoint::new(50.0, 50.0)));
    assert!(!a.contains_point(WorldPoint::new(50.1, 50.0)));
    assert_eq!(a.inflate(5.0, 10.0), WorldRect::new(5.0, 10.0, 50.0, 50.0));
    assert_eq!(
        WorldRect::from_points(WorldPoint::new(50.0, 40.0), WorldPoint::new(10.0, 15.0)),
        WorldRect::new(10.0, 15.0, 40.0, 25.0)
    );

    // Affine2D world-to-screen matrix matches camera transform and round-trips cleanly.
    let viewport = ScreenSize::new(1200.0, 800.0);
    let cam = SpatialCamera {
        allow_rotation: true,
        center: WorldPoint::new(125.0, -48.0),
        zoom: 2.5,
        rotation: 0.63,
        ..SpatialCamera::default()
    };
    let tf = cam.world_to_screen_matrix(viewport);
    let inv = tf.inverse().expect("invertible world_to_screen matrix");
    let p = WorldPoint::new(312.4, -99.8);
    let q = tf.transform_point(p.x, p.y);
    let q_direct = cam.world_to_screen(p, viewport);
    assert!(close(q.0, q_direct.x, 1e-9) && close(q.1, q_direct.y, 1e-9));
    let back = inv.transform_point(q.0, q.1);
    assert!(close(back.0, p.x, 1e-9) && close(back.1, p.y, 1e-9));
}

#[test]
fn camera_roundtrip_preserves_precision_far_from_origin() {
    let viewport = ScreenSize::new(1920.0, 1080.0);
    let cam = SpatialCamera {
        allow_rotation: true,
        center: WorldPoint::new(1_000_000_000.25, -750_000_000.75),
        zoom: 16.0,
        rotation: 0.42,
        ..SpatialCamera::default()
    };

    let world = WorldPoint::new(1_000_000_012.5, -749_999_994.25);
    let screen = cam.world_to_screen(world, viewport);
    let roundtrip = cam.screen_to_world(screen, viewport);
    assert!(close(roundtrip.x, world.x, 1e-6), "{roundtrip:?} vs {world:?}");
    assert!(close(roundtrip.y, world.y, 1e-6), "{roundtrip:?} vs {world:?}");
}

// =============================================================================
// 2. Camera Transforms, Anchors, NodeGraph Pan Parity & Physics
// =============================================================================

#[test]
fn camera_zoom_and_rotation_preserve_screen_anchor_invariance() {
    let viewport = ScreenSize::new(1280.0, 720.0);
    let mut cam = SpatialCamera {
        allow_rotation: true,
        center: WorldPoint::new(240.0, -180.0),
        zoom: 1.25,
        rotation: 0.35,
        ..SpatialCamera::default()
    };

    let anchor = ScreenPoint::new(910.0, 215.0);
    let world_before = cam.screen_to_world(anchor, viewport);

    cam.zoom_at(4.75, anchor, viewport);
    let screen_after_zoom = cam.world_to_screen(world_before, viewport);
    assert!(
        close(screen_after_zoom.x, anchor.x, 1e-9) && close(screen_after_zoom.y, anchor.y, 1e-9),
        "zoom_at shifted anchor: {screen_after_zoom:?} vs {anchor:?}"
    );

    cam.rotate_about(1.15, anchor, viewport);
    let screen_after_rot = cam.world_to_screen(world_before, viewport);
    assert!(
        close(screen_after_rot.x, anchor.x, 1e-9) && close(screen_after_rot.y, anchor.y, 1e-9),
        "rotate_about shifted anchor: {screen_after_rot:?} vs {anchor:?}"
    );

    // Angle wrapping helpers.
    assert!(close(normalize_angle(3.0 * std::f64::consts::PI), std::f64::consts::PI, 1e-12));
    let delta = shortest_angle_delta(3.0, -3.0);
    assert!(delta > 0.0 && delta < 0.3, "expected short wrap across PI: {delta}");
}

#[test]
fn camera_pan_offset_matches_nodegraph_top_left_convention() {
    let viewport = ScreenSize::new(1000.0, 600.0);
    let mut cam = SpatialCamera::default();
    cam.set_from_pan_zoom([140.0, -85.0], 1.75, viewport);

    let p_world = WorldPoint::new(32.0, 48.0);
    let s = cam.world_to_screen(p_world, viewport);
    assert!(close(s.x, 32.0 * 1.75 + 140.0, 1e-9));
    assert!(close(s.y, 48.0 * 1.75 - 85.0, 1e-9));

    let pan = cam.pan_offset(viewport);
    assert!(close(pan[0], 140.0, 1e-9));
    assert!(close(pan[1], -85.0, 1e-9));
}

#[test]
fn velocity_sampler_extracts_linear_drag_speed_and_suppresses_paused_releases() {
    let mut sampler = PointerVelocitySampler::default();
    // Constant drag at (+600 px/s, -300 px/s) across 6 frames at 60 Hz.
    for i in 0..6 {
        let t = i as f64 / 60.0;
        sampler.record(t, 100.0 + 600.0 * t, 200.0 - 300.0 * t);
    }
    let (vx, vy) = sampler.estimate_velocity(5.0 / 60.0);
    assert!(close(vx, 600.0, 1e-3), "vel=({vx}, {vy})");
    assert!(close(vy, -300.0, 1e-3), "vel=({vx}, {vy})");

    // Pausing for 150ms before release cancels fling velocity cleanly.
    let paused = sampler.estimate_velocity(5.0 / 60.0 + 0.15);
    assert_eq!(paused, (0.0, 0.0));
}

#[test]
fn camera_physics_fling_is_framerate_independent_and_settles() {
    let viewport = ScreenSize::new(1200.0, 800.0);

    let run_sim = |steps_per_60hz: usize| -> SpatialCamera {
        let mut cam = SpatialCamera::default();
        let mut phys = CameraPhysics::new(CameraPhysicsConfig::default());
        phys.begin_pan(0.0, ScreenPoint::new(0.0, 0.0));
        for i in 1..=5 {
            let t = i as f64 * (1.0 / 60.0);
            phys.sample_pan(t, ScreenPoint::new(t * 900.0, t * -450.0));
        }
        assert!(phys.end_pan(5.0 / 60.0));
        let dt = (1.0 / 60.0) / steps_per_60hz as f64;
        for _ in 0..(30 * steps_per_60hz) {
            phys.step(&mut cam, viewport, dt);
        }
        cam
    };

    let cam_60 = run_sim(1);
    let cam_120 = run_sim(2);
    assert!(
        close(cam_60.center.x, cam_120.center.x, 1e-6)
            && close(cam_60.center.y, cam_120.center.y, 1e-6),
        "60Hz={:?} vs 120Hz={:?}",
        cam_60.center,
        cam_120.center
    );
    // Dragging right (+x screen) pulls world content right, so camera center moves left (-x).
    assert!(cam_60.center.x < -50.0 && cam_60.center.y > 25.0);

    // Run until settled to zero velocity.
    let mut cam = cam_60;
    let mut phys = CameraPhysics::new(CameraPhysicsConfig::default());
    phys.begin_pan(0.0, ScreenPoint::ZERO);
    phys.sample_pan(0.016, ScreenPoint::new(20.0, 0.0));
    phys.end_pan(0.016);
    for _ in 0..300 {
        phys.step(&mut cam, viewport, 1.0 / 60.0);
    }
    assert!(!phys.is_active(), "fling should settle cleanly");
}

#[test]
fn camera_physics_log_zoom_spring_preserves_anchor_every_step() {
    let viewport = ScreenSize::new(1000.0, 700.0);
    let mut cam = SpatialCamera {
        center: WorldPoint::new(120.0, 80.0),
        ..SpatialCamera::default()
    };
    let mut phys = CameraPhysics::new(CameraPhysicsConfig::default());

    let anchor = ScreenPoint::new(720.0, 210.0);
    let anchor_world = cam.screen_to_world(anchor, viewport);

    phys.zoom_wheel(&mut cam, 3.0, anchor, viewport);
    assert!(phys.is_active());

    for _ in 0..90 {
        let step = phys.step(&mut cam, viewport, 1.0 / 60.0);
        let projected = cam.world_to_screen(anchor_world, viewport);
        assert!(
            close(projected.x, anchor.x, 1e-6) && close(projected.y, anchor.y, 1e-6),
            "anchor drifted during zoom spring: {projected:?} vs {anchor:?}"
        );
        if !step.is_active {
            break;
        }
    }
    assert!(!phys.is_active());
    assert!(cam.zoom > 1.35, "zoom={}", cam.zoom);
}

#[test]
fn camera_physics_fly_to_converges_without_overshoot_and_elastic_bounds_pull_back() {
    let viewport = ScreenSize::new(1000.0, 600.0);
    let mut cam = SpatialCamera {
        allow_rotation: true,
        rotation: 3.0, // near +PI
        ..SpatialCamera::default()
    };

    let mut phys = CameraPhysics::new(CameraPhysicsConfig::default());
    let target = CameraPose {
        center: WorldPoint::new(400.0, -250.0),
        zoom: 2.5,
        rotation: -3.0, // short wrap across PI!
    };
    phys.fly_to(&mut cam, target);
    let mut max_x = cam.center.x;
    for _ in 0..180 {
        let res = phys.step(&mut cam, viewport, 1.0 / 60.0);
        max_x = max_x.max(cam.center.x);
        if !res.is_active {
            break;
        }
    }
    assert!(close(cam.center.x, 400.0, 0.25), "center={:?}", cam.center);
    assert!(close(cam.center.y, -250.0, 0.25), "center={:?}", cam.center);
    assert!(close(cam.zoom, 2.5, 1e-3), "zoom={}", cam.zoom);
    assert!(
        shortest_angle_delta(cam.rotation, -3.0).abs() < 1e-2,
        "rot={}",
        cam.rotation
    );
    assert!(max_x <= 400.05, "critically damped spring overshot: max_x={max_x}");

    // Critically damped spring analytical check: monotonic without overshoot.
    let mut pos = 0.0;
    let mut vel = 0.0;
    for _ in 0..120 {
        (pos, vel) = critically_damped_spring(pos, 100.0, vel, 12.0, 1.0 / 60.0);
        assert!(pos <= 100.001, "spring overshot: {pos}");
    }
    assert!(close(pos, 100.0, 1e-2));

    // Elastic world_bounds pulls an out-of-bounds camera back inside.
    let mut bounded = SpatialCamera {
        world_bounds: Some(WorldRect::new(-100.0, -100.0, 200.0, 200.0)),
        center: WorldPoint::new(500.0, 0.0),
        ..SpatialCamera::default()
    };
    let mut bounded_phys = CameraPhysics::new(CameraPhysicsConfig::default());
    for _ in 0..120 {
        bounded_phys.step(&mut bounded, viewport, 1.0 / 60.0);
    }
    assert!(
        bounded.center.x <= 101.0,
        "elastic bounds did not pull back: {}",
        bounded.center.x
    );
}

// =============================================================================
// 3. Multi-Tier LOD Switching & Hysteresis
// =============================================================================

#[test]
fn lod_switches_by_zoom_and_screen_size_with_hysteresis_and_overrides() {
    let policy = LodPolicy::default();
    let mut tracker = LodTracker::default();

    let big_artboard = WorldRect::new(0.0, 0.0, 1200.0, 800.0);
    let tiny_resistor = WorldRect::new(0.0, 0.0, 8.0, 4.0);

    // At zoom 0.25x: artboard projects to 300px -> Full; resistor projects to 2px -> Dot.
    let art_lod = tracker.update(SpatialId::new(1), big_artboard, 0.25, LodOverride::Auto, &policy);
    let res_lod = tracker.update(SpatialId::new(2), tiny_resistor, 0.25, LodOverride::Auto, &policy);
    assert_eq!(art_lod, LodLevel::Full);
    assert_eq!(res_lod, LodLevel::Dot);

    // Hysteresis prevents rapid flip-flop across the Full boundary (0.55 zoom, 72px screen).
    let card = WorldRect::new(0.0, 0.0, 150.0, 90.0);
    let id = SpatialId::new(3);
    assert_eq!(tracker.update(id, card, 0.70, LodOverride::Auto, &policy), LodLevel::Full);
    // Just below 0.55 zoom (within 10% hysteresis band: 0.51 >= 0.495, 76.5px >= 64.8px) stays Full!
    assert_eq!(tracker.update(id, card, 0.51, LodOverride::Auto, &policy), LodLevel::Full);
    // Dropping well below the hysteresis exit threshold demotes to Detailed/Simplified.
    let demoted = tracker.update(id, card, 0.35, LodOverride::Auto, &policy);
    assert!(demoted < LodLevel::Full, "expected demotion, got {demoted:?}");

    // Explicit overrides bypass automatic policy.
    assert_eq!(
        tracker.update(SpatialId::new(4), tiny_resistor, 0.01, LodOverride::AlwaysMounted, &policy),
        LodLevel::Full
    );
    assert_eq!(
        tracker.update(
            SpatialId::new(5),
            big_artboard,
            2.0,
            LodOverride::Pinned(LodLevel::Simplified),
            &policy
        ),
        LodLevel::Simplified
    );
}

// =============================================================================
// 4. Dynamic Arena R-Tree SpatialIndex vs Brute-Force Oracle & CullingEngine
// =============================================================================

#[test]
fn spatial_index_str_bulk_load_and_dynamic_mutations_match_brute_force_oracle() {
    // Deterministic LCG generator so test is 100% reproducible.
    let mut seed = 0x5EED_CAFE_1234_5678u64;
    let mut next_f64 = || -> f64 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 11) as f64) / ((1u64 << 53) as f64)
    };

    let mut items = Vec::with_capacity(5_000);
    for i in 1..=5_000u64 {
        let x = (next_f64() - 0.5) * 20_000.0;
        let y = (next_f64() - 0.5) * 20_000.0;
        let w = 10.0 + next_f64() * 140.0;
        let h = 10.0 + next_f64() * 100.0;
        let mut item = SpatialItem::new(SpatialId::new(i), WorldRect::new(x, y, w, h))
            .with_z_index((i % 7) as i32);
        if i % 10 == 0 {
            item = item.with_layer(LayerId::new(1));
        }
        items.push(item);
    }

    let mut index = SpatialIndex::new();
    index.bulk_load(items.clone());
    assert_eq!(index.len(), 5_000);

    // Dynamic insert, update_bounds, translate_items, and massive removal (>60% underflow).
    for i in 5_001..=5_250u64 {
        let item = SpatialItem::new(
            SpatialId::new(i),
            WorldRect::new((i as f64 - 5_100.0) * 15.0, -300.0, 60.0, 40.0),
        );
        index.insert(item);
        items.push(item);
    }
    for i in (1..=3_200u64).step_by(2) {
        assert!(index.remove(SpatialId::new(i)).is_some());
    }
    items.retain(|it| !(it.id.0 <= 3_200 && it.id.0 % 2 == 1));
    assert_eq!(index.len(), items.len());

    // Move a few items and verify index stays consistent with oracle.
    let moved_ids: Vec<SpatialId> = items.iter().take(25).map(|it| it.id).collect();
    index.translate_items(&moved_ids, WorldVec::new(125.0, -75.0));
    for it in items.iter_mut().take(25) {
        it.bounds = it.bounds.translate(WorldVec::new(125.0, -75.0));
    }

    // Hide layer 1 and verify both query_rect and hit_test respect layer visibility.
    index.set_layer_visible(LayerId::new(1), false);

    let queries = [
        WorldRect::new(-1500.0, -1500.0, 3000.0, 3000.0),
        WorldRect::new(2000.0, -4000.0, 2500.0, 2500.0),
        WorldRect::new(-9000.0, 4000.0, 1200.0, 1800.0),
    ];
    for q in queries {
        let mut got = Vec::new();
        index.query_rect(q, &mut got);
        let got_set: FxHashSet<_> = got.into_iter().collect();
        let expected_set: FxHashSet<_> = items
            .iter()
            .filter(|it| it.layer != LayerId::new(1) && it.bounds.intersects(q))
            .map(|it| it.id)
            .collect();
        assert_eq!(got_set, expected_set, "query_rect mismatch for {q:?}");

        let mut got_contained = Vec::new();
        index.query_contained(q, &mut got_contained);
        let got_c: FxHashSet<_> = got_contained.into_iter().collect();
        let exp_c: FxHashSet<_> = items
            .iter()
            .filter(|it| it.layer != LayerId::new(1) && q.contains_rect(it.bounds))
            .map(|it| it.id)
            .collect();
        assert_eq!(got_c, exp_c, "query_contained mismatch for {q:?}");
    }

    // Verify front-to-back z_index hit testing.
    let top_a = SpatialItem::new(SpatialId::new(90_001), WorldRect::new(0.0, 0.0, 100.0, 100.0))
        .with_z_index(10);
    let top_b = SpatialItem::new(SpatialId::new(90_002), WorldRect::new(20.0, 20.0, 100.0, 100.0))
        .with_z_index(25);
    index.insert(top_a);
    index.insert(top_b);
    let hits = index.hit_test_all(WorldPoint::new(50.0, 50.0));
    assert_eq!(hits[0], SpatialId::new(90_002));
    assert_eq!(index.hit_test(WorldPoint::new(50.0, 50.0), false), Some(SpatialId::new(90_002)));
}

#[test]
fn culling_engine_retains_hysteresis_ring_pinned_items_and_paces_mounts() {
    let mut index = SpatialIndex::new();
    for i in 0..30u64 {
        let mut item = SpatialItem::new(
            SpatialId::new(i + 1),
            WorldRect::new(i as f64 * 110.0, 0.0, 100.0, 60.0),
        );
        if i == 29 {
            // Far offscreen item pinned to stay mounted (e.g. active text editor).
            item.flags |= SpatialItemFlags::PIN_VISUAL;
        }
        index.insert(item);
    }

    let viewport = ScreenSize::new(800.0, 600.0);
    let mut cam = SpatialCamera {
        center: WorldPoint::new(400.0, 25.0),
        zoom: 1.0,
        ..SpatialCamera::default()
    };

    let policy = LodPolicy {
        preload_margin_px: 50.0,
        retain_hysteresis_px: 180.0,
        max_mounts_per_frame: 4,
        ..LodPolicy::default()
    };

    let mut culling = CullingEngine::new();
    let mut mounted = FxHashSet::default();
    let pinned: FxHashSet<_> = [SpatialId::new(30)].into_iter().collect();
    let mut plan = VirtualizationPlan::default();

    // Frame 1: pacing limits new mounts to 4 (plus pinned), deferring the rest into proxy fallback.
    culling.compute_plan(
        CullingContext {
            index: &index,
            camera: &cam,
            viewport,
            policy: &policy,
            currently_mounted: &mounted,
            pinned_ids: &pinned,
        },
        &mut plan,
    );
    assert_eq!(plan.mounted_entries.len(), 5, "4 paced + 1 pinned = 5");
    assert!(plan.stats.deferred_mount_count > 0);
    assert!(
        plan.mounted_entries.iter().any(|e| e.id == SpatialId::new(30)),
        "pinned must stay mounted"
    );
    // Deferred items should appear in proxy_entries as Simplified so nothing disappears during pacing!
    assert!(!plan.proxy_entries.is_empty());

    // Simulate draining mounts across frames.
    for _ in 0..6 {
        culling.compute_plan(
            CullingContext {
                index: &index,
                camera: &cam,
                viewport,
                policy: &policy,
                currently_mounted: &mounted,
                pinned_ids: &pinned,
            },
            &mut plan,
        );
        mounted = plan.mounted_entries.iter().map(|e| e.id).collect();
    }
    assert_eq!(plan.stats.deferred_mount_count, 0);

    // Move camera slightly so leftmost item exits preload ring but stays inside retain ring.
    // Item 1 is at x=[0..100]. At center=580, viewport=[180..980], preload=[130..1030], retain=[-50..1210].
    cam.center = WorldPoint::new(580.0, 25.0);
    culling.compute_plan(
        CullingContext {
            index: &index,
            camera: &cam,
            viewport,
            policy: &policy,
            currently_mounted: &mounted,
            pinned_ids: &pinned,
        },
        &mut plan,
    );
    assert!(
        plan.mounted_entries.iter().any(|e| e.id == SpatialId::new(1)),
        "item inside retain hysteresis ring must stay mounted to prevent edge churn"
    );
}

// =============================================================================
// 5. Crisp Multi-Scale Grid & Smart Snapping
// =============================================================================

#[test]
fn grid_adapts_smoothly_across_six_orders_of_magnitude_and_snaps_to_device_pixels() {
    for preset in [
        GridConfig::design_studio(),
        GridConfig::node_graph(),
        GridConfig::pcb_metric_mm(),
        GridConfig::blender_drafting(),
        GridConfig::dot_matrix(),
    ] {
        for &zoom in &[0.01, 0.05, 0.25, 1.0, 4.0, 25.0, 100.0] {
            let m = preset.compute_metrics(zoom, 2.0);
            assert!(m.minor_world_step > 0.0 && m.major_world_step > m.minor_world_step);
            if preset.adaptive_subdivision {
                assert!(m.minor_screen_px >= preset.min_screen_spacing_px - 1e-6);
                assert!(m.major_screen_px >= preset.min_screen_spacing_px - 1e-6);
            } else {
                // Non-adaptive grids (e.g. NodeGraph fixed 20-unit spacing) fade minor lines out when dense.
                assert_eq!(m.minor_world_step, preset.base_spacing);
            }
            assert!((0.0..=1.0).contains(&m.minor_alpha));
            assert!(close(m.hairline_dip, 0.5, 1e-9), "at 2x DPI hairline is 0.5 DIP");
        }
    }

    // Physical pixel-edge snapping across common fractional & integer DPI scales
    // (a 1-device-pixel quad at [k, k + 1] renders crisply with zero subpixel blur).
    for &dpi in &[1.0, 1.25, 1.5, 2.0, 3.0] {
        let snapped = snap_dip_to_device_pixel(123.37, dpi);
        let phys = snapped * dpi;
        assert!(
            close(phys, phys.round(), 1e-9),
            "dpi={dpi}, snapped={snapped}, phys={phys}"
        );
    }
}

#[test]
fn snap_engine_handles_grid_edges_centers_equal_spacing_origin_and_angle_constraint() {
    let mut index = SpatialIndex::new();
    // Anchor item A at [0..100, 0..60], item B at [200..300, 0..60] (gap = 100).
    let a = SpatialId::new(1);
    let b = SpatialId::new(2);
    let c = SpatialId::new(3);
    index.insert(SpatialItem::new(a, WorldRect::new(0.0, 0.0, 100.0, 60.0)));
    index.insert(SpatialItem::new(b, WorldRect::new(200.0, 0.0, 100.0, 60.0)));
    index.insert(SpatialItem::new(c, WorldRect::new(500.0, 300.0, 100.0, 60.0)));

    let excluded: FxHashSet<_> = [c].into_iter().collect();
    let grid = GridConfig::design_studio(); // base 16
    let cam = SpatialCamera::default();
    let viewport = ScreenSize::new(1600.0, 1000.0);

    // 1. Grid snap only.
    let cfg = SnapConfig {
        snap_to_grid: true,
        snap_to_objects: false,
        snap_to_centers: false,
        snap_to_equal_spacing: false,
        snap_to_origin: false,
        ..SnapConfig::default()
    };
    let res = SnapEngine::snap_drag_bounds(
        WorldRect::new(500.0, 300.0, 100.0, 60.0),
        WorldVec::new(15.0, -17.0),
        &SnapContext {
            config: &cfg,
            grid: &grid,
            camera: &cam,
            viewport,
            index: &index,
            excluded_ids: &excluded,
        },
        false,
    );
    // 500 + 15 = 515 -> snaps to 512 (32 * 16); 300 - 17 = 283 -> snaps to 288 (18 * 16).
    assert_eq!(res.delta, WorldVec::new(12.0, -12.0));

    // 2. Object edge alignment + equal spacing extension:
    // Drag C near x = 402 (so gap B->C is ~102, within snap threshold of gap A->B = 100!)
    // and y = 2 (aligns top edge with A/B at y = 0).
    let obj_cfg = SnapConfig {
        snap_to_grid: false,
        snap_to_objects: true,
        snap_to_equal_spacing: true,
        ..SnapConfig::default()
    };
    let res_eq = SnapEngine::snap_drag_bounds(
        WorldRect::new(500.0, 300.0, 100.0, 60.0),
        WorldVec::new(-98.0, -298.0), // raw rect at x=402, y=2
        &SnapContext {
            config: &obj_cfg,
            grid: &grid,
            camera: &cam,
            viewport,
            index: &index,
            excluded_ids: &excluded,
        },
        false,
    );
    assert!(
        close(500.0 + res_eq.delta.x, 400.0, 1e-6),
        "expected equal-gap snap to x=400, got {:?}",
        res_eq
    );
    assert!(
        close(300.0 + res_eq.delta.y, 0.0, 1e-6),
        "expected top-edge snap to y=0, got {:?}",
        res_eq
    );
    assert!(
        res_eq.guides.iter().any(|g| g.kind == SnapGuideKind::EqualSpacing),
        "expected EqualSpacing guide: {:?}",
        res_eq.guides
    );
    assert!(
        res_eq
            .guides
            .iter()
            .any(|g| g.axis == SnapAxis::Horizontal && close(g.world_coord, 0.0, 1e-6)),
        "expected Horizontal edge guide at y=0: {:?}",
        res_eq.guides
    );

    // 3. Equal-spacing centered BETWEEN A [0..100] and B [200..300] (midpoint x = 125 for width 50).
    let mid_id = SpatialId::new(4);
    index.insert(SpatialItem::new(mid_id, WorldRect::new(100.0, 100.0, 50.0, 60.0)));
    let excl_mid: FxHashSet<_> = [mid_id].into_iter().collect();
    let res_mid = SnapEngine::snap_drag_bounds(
        WorldRect::new(100.0, 100.0, 50.0, 60.0),
        WorldVec::new(27.0, -100.0), // raw x = 127 -> centered between 100 and 200 is x = 125!
        &SnapContext {
            config: &obj_cfg,
            grid: &grid,
            camera: &cam,
            viewport,
            index: &index,
            excluded_ids: &excl_mid,
        },
        false,
    );
    assert!(close(100.0 + res_mid.delta.x, 125.0, 1e-6), "res_mid={res_mid:?}");
    assert!(res_mid.guides.iter().any(|g| g.kind == SnapGuideKind::EqualSpacing));

    // 4. Shift angle constraint locks drag to exact 45-degree diagonal.
    let angle_cfg = SnapConfig {
        snap_to_objects: false,
        snap_to_centers: false,
        snap_to_equal_spacing: false,
        snap_to_origin: false,
        ..SnapConfig::default()
    };
    let res_angle = SnapEngine::snap_drag_bounds(
        WorldRect::new(500.0, 300.0, 100.0, 60.0),
        WorldVec::new(100.0, 88.0),
        &SnapContext {
            config: &angle_cfg,
            grid: &grid,
            camera: &cam,
            viewport,
            index: &index,
            excluded_ids: &excluded,
        },
        true,
    );
    assert!(
        close(res_angle.delta.x.abs(), res_angle.delta.y.abs(), 1e-9),
        "expected 45-degree constrained vector, got {:?}",
        res_angle.delta
    );
}

// =============================================================================
// 6. Multi-Selection, Directional Marquee, Alignment & Controller Drag Rollback
// =============================================================================

#[test]
fn selection_schemes_directional_marquee_and_alignment_distribute_work() {
    // Modifier schemes: CAD/Grasshopper vs Figma/Blender.
    assert_eq!(
        SelectionMode::from_modifier_flags(true, false, SelectionModifierScheme::CadGrasshopper),
        SelectionMode::Add
    );
    assert_eq!(
        SelectionMode::from_modifier_flags(false, true, SelectionModifierScheme::CadGrasshopper),
        SelectionMode::Remove
    );
    assert_eq!(
        SelectionMode::from_modifier_flags(true, false, SelectionModifierScheme::FigmaBlender),
        SelectionMode::Toggle
    );

    let mut index = SpatialIndex::new();
    let id1 = SpatialId::new(1);
    let id2 = SpatialId::new(2);
    let id3 = SpatialId::new(3);
    index.insert(SpatialItem::new(id1, WorldRect::new(0.0, 10.0, 40.0, 30.0)));
    index.insert(SpatialItem::new(id2, WorldRect::new(120.0, 50.0, 40.0, 30.0)));
    index.insert(SpatialItem::new(id3, WorldRect::new(300.0, 90.0, 40.0, 30.0)));

    let mut cam = SpatialCamera::default();
    let vp = ScreenSize::new(800.0, 600.0);
    cam.set_from_pan_zoom([0.0, 0.0], 1.0, vp);

    let mut sel = SelectionModel::new();
    // Directional marquee: left->right requires full containment.
    let mut marquee = MarqueeSession::begin(
        ScreenPoint::new(0.0, 0.0),
        &cam,
        vp,
        SelectionMode::Replace,
        MarqueeMode::Directional,
        &sel,
    );
    marquee.update(ScreenPoint::new(140.0, 100.0), &cam, vp, &index, &mut sel);
    assert!(!marquee.is_crossing());
    assert_eq!(sel.to_vec(), vec![id1], "window marquee should select only fully contained id1");

    // Drag right->left across same area: crossing selects both id1 and id2!
    sel.clear();
    let mut cross = MarqueeSession::begin(
        ScreenPoint::new(140.0, 100.0),
        &cam,
        vp,
        SelectionMode::Replace,
        MarqueeMode::Directional,
        &sel,
    );
    cross.update(ScreenPoint::new(0.0, 0.0), &cam, vp, &index, &mut sel);
    assert!(cross.is_crossing());
    let hit_set: FxHashSet<_> = sel.iter().collect();
    assert_eq!(hit_set, [id1, id2].into_iter().collect());

    // Cancel rolls back selection to pre-marquee snapshot.
    assert!(cross.cancel(&mut sel));
    assert!(sel.is_empty());

    // Distribute horizontally across id1(0..40), id2(120..160), id3(300..340):
    // Total span = 340, sum of widths = 120, free gap = 220 -> gap = 110 -> id2 moves to x = 150!
    sel.select_all(&index);
    let dist_moves = compute_alignment_moves(&index, &sel, SpatialAlignMode::DistributeHorizontal);
    assert_eq!(dist_moves.len(), 1);
    assert_eq!(dist_moves[0].0, id2);
    assert!(close(dist_moves[0].1.x, 150.0, 1e-9), "{dist_moves:?}");
    for &(id, new_origin) in &dist_moves {
        let cur = index.get(id).unwrap().bounds;
        index.update_bounds(id, WorldRect::new(new_origin.x, new_origin.y, cur.width, cur.height));
    }
    // Second distribute must be an exact idempotent no-op!
    assert!(
        compute_alignment_moves(&index, &sel, SpatialAlignMode::DistributeHorizontal).is_empty()
    );

    // Align Top moves id2 and id3 to y = 10.
    let top_moves = compute_alignment_moves(&index, &sel, SpatialAlignMode::Top);
    assert_eq!(top_moves.len(), 2);
    assert!(top_moves.iter().all(|(_, pt)| close(pt.y, 10.0, 1e-9)));
}

#[test]
fn controller_multi_item_drag_preserves_relative_offsets_and_escape_rolls_back() {
    let mut ctrl = SpatialCanvasController::new();
    ctrl.set_viewport(ScreenSize::new(1000.0, 700.0), 1.0);
    ctrl.snap.snap_to_grid = true;
    ctrl.snap.snap_to_objects = false;
    ctrl.grid.base_spacing = 20.0;

    let id1 = SpatialId::new(1);
    let id2 = SpatialId::new(2);
    ctrl.insert_item(SpatialItem::new(id1, WorldRect::new(10.0, 10.0, 50.0, 40.0)));
    ctrl.insert_item(SpatialItem::new(id2, WorldRect::new(115.0, 75.0, 50.0, 40.0)));
    ctrl.selection.select_all(&ctrl.index);

    assert!(ctrl.begin_item_drag(WorldPoint::new(20.0, 20.0)));
    assert!(ctrl.update_item_drag(WorldPoint::new(53.0, 47.0), false));
    let b1 = ctrl.index.get(id1).unwrap().bounds;
    let b2 = ctrl.index.get(id2).unwrap().bounds;
    // Relative vector between id1 and id2 must remain IDENTICAL (105, 65) after snapped drag!
    assert!(close(b2.x - b1.x, 105.0, 1e-9));
    assert!(close(b2.y - b1.y, 65.0, 1e-9));

    // Escape rollback restores original bounds cleanly.
    assert!(ctrl.cancel_item_drag());
    assert_eq!(ctrl.index.get(id1).unwrap().bounds.origin(), WorldPoint::new(10.0, 10.0));
    assert_eq!(ctrl.index.get(id2).unwrap().bounds.origin(), WorldPoint::new(115.0, 75.0));

    // Minimap jump repositions camera center onto clicked world point.
    let map_rect = ScreenRect::new(0.0, 0.0, 200.0, 140.0);
    assert!(ctrl.jump_from_minimap(ScreenPoint::new(100.0, 70.0), map_rect));
}

#[test]
fn rotated_camera_marquee_uses_exact_obb_and_sat_without_collapsing() {
    let mut index = SpatialIndex::new();
    let vp = ScreenSize::new(800.0, 600.0);
    let cam = SpatialCamera {
        center: WorldPoint::ZERO,
        zoom: 1.0,
        rotation: std::f64::consts::FRAC_PI_4, // 45 degrees!
        allow_rotation: true,
        ..SpatialCamera::default()
    };

    // Place item A centered at world (0,0) -> screen (400,300), size 40x40 (fits strictly inside [300..500, 200..400]).
    let id_inside = SpatialId::new(1);
    index.insert(SpatialItem::new(
        id_inside,
        WorldRect::new(-20.0, -20.0, 40.0, 40.0),
    ));

    // Place item B crossing the right edge of screen marquee [300..500, 200..400].
    let edge_world = cam.screen_to_world(ScreenPoint::new(505.0, 300.0), vp);
    let id_crossing = SpatialId::new(2);
    index.insert(SpatialItem::new(
        id_crossing,
        WorldRect::new(edge_world.x - 25.0, edge_world.y - 25.0, 50.0, 50.0),
    ));

    // Place item C outside top-left corner of marquee (inside rotated world AABB, outside screen rect!).
    let corner_out = cam.screen_to_world(ScreenPoint::new(260.0, 160.0), vp);
    let id_outside = SpatialId::new(3);
    index.insert(SpatialItem::new(
        id_outside,
        WorldRect::new(corner_out.x - 10.0, corner_out.y - 10.0, 20.0, 20.0),
    ));

    // Left->Right diagonal drag (300,200) -> (500,400): previously collapsed world_rect to 0 width!
    let mut sel = SelectionModel::new();
    let mut window_marquee = MarqueeSession::begin(
        ScreenPoint::new(300.0, 200.0),
        &cam,
        vp,
        SelectionMode::Replace,
        MarqueeMode::Directional,
        &sel,
    );
    window_marquee.update(ScreenPoint::new(500.0, 400.0), &cam, vp, &index, &mut sel);
    assert!(!window_marquee.is_crossing());
    assert_eq!(
        sel.to_vec(),
        vec![id_inside],
        "45-deg window marquee must select only fully contained item"
    );

    // Right->Left diagonal drag (500,400) -> (300,200): crossing mode selects inside + crossing, excludes corner-outside!
    sel.clear();
    let mut cross_marquee = MarqueeSession::begin(
        ScreenPoint::new(500.0, 400.0),
        &cam,
        vp,
        SelectionMode::Replace,
        MarqueeMode::Directional,
        &sel,
    );
    cross_marquee.update(ScreenPoint::new(300.0, 200.0), &cam, vp, &index, &mut sel);
    assert!(cross_marquee.is_crossing());
    let hit_set: FxHashSet<_> = sel.iter().collect();
    assert_eq!(
        hit_set,
        [id_inside, id_crossing].into_iter().collect(),
        "45-deg crossing marquee must use SAT to include crossing item and reject outside corner"
    );
}

#[test]
fn equal_spacing_snaps_symmetrically_on_left_and_top_edges() {
    let grid = GridConfig::design_studio();
    let cam = SpatialCamera::default();
    let vp = ScreenSize::new(1200.0, 900.0);
    let cfg = SnapConfig {
        snap_to_grid: false,
        snap_to_objects: true,
        snap_to_centers: false,
        snap_to_equal_spacing: true,
        snap_to_origin: false,
        ..SnapConfig::default()
    };

    // Horizontal row: A=[100..160, 0..40], B=[200..260, 0..40] (gap = 40).
    // Extending to the LEFT of A places a 60-wide candidate at x = 100 - 40 - 60 = 0!
    let mut index = SpatialIndex::new();
    let a = SpatialId::new(1);
    let b = SpatialId::new(2);
    let c = SpatialId::new(3);
    index.insert(SpatialItem::new(a, WorldRect::new(100.0, 0.0, 60.0, 40.0)));
    index.insert(SpatialItem::new(b, WorldRect::new(200.0, 0.0, 60.0, 40.0)));
    index.insert(SpatialItem::new(c, WorldRect::new(50.0, 0.0, 60.0, 40.0)));
    let excl: FxHashSet<_> = [c].into_iter().collect();
    let res_left = SnapEngine::snap_drag_bounds(
        WorldRect::new(50.0, 0.0, 60.0, 40.0),
        WorldVec::new(-48.0, 0.0), // raw x = 2, within snap radius of x = 0!
        &SnapContext {
            config: &cfg,
            grid: &grid,
            camera: &cam,
            viewport: vp,
            index: &index,
            excluded_ids: &excl,
        },
        false,
    );
    assert!(close(50.0 + res_left.delta.x, 0.0, 1e-6), "res_left={res_left:?}");
    assert!(
        res_left.guides.iter().any(|g| g.kind == SnapGuideKind::EqualSpacing && g.spacing_value == Some(40.0)),
        "expected left-extension EqualSpacing guide: {:?}",
        res_left.guides
    );

    // Vertical column: D=[0..40, 100..160], E=[0..40, 200..260] (gap = 40).
    // Extending ABOVE D places a 60-tall candidate at y = 100 - 40 - 60 = 0!
    let mut vindex = SpatialIndex::new();
    let d = SpatialId::new(11);
    let e = SpatialId::new(12);
    let f = SpatialId::new(13);
    vindex.insert(SpatialItem::new(d, WorldRect::new(0.0, 100.0, 40.0, 60.0)));
    vindex.insert(SpatialItem::new(e, WorldRect::new(0.0, 200.0, 40.0, 60.0)));
    vindex.insert(SpatialItem::new(f, WorldRect::new(0.0, 50.0, 40.0, 60.0)));
    let vexcl: FxHashSet<_> = [f].into_iter().collect();
    let res_top = SnapEngine::snap_drag_bounds(
        WorldRect::new(0.0, 50.0, 40.0, 60.0),
        WorldVec::new(0.0, -52.0), // raw y = -2, within snap radius of y = 0!
        &SnapContext {
            config: &cfg,
            grid: &grid,
            camera: &cam,
            viewport: vp,
            index: &vindex,
            excluded_ids: &vexcl,
        },
        false,
    );
    assert!(close(50.0 + res_top.delta.y, 0.0, 1e-6), "res_top={res_top:?}");
    assert!(
        res_top.guides.iter().any(|g| g.kind == SnapGuideKind::EqualSpacing && g.spacing_value == Some(40.0)),
        "expected top-extension EqualSpacing guide: {:?}",
        res_top.guides
    );
}

#[test]
fn elastic_world_bounds_activates_after_zero_velocity_release() {
    let vp = ScreenSize::new(800.0, 600.0);
    let mut cam = SpatialCamera {
        center: WorldPoint::new(260.0, 0.0),
        world_bounds: Some(WorldRect::new(-100.0, -100.0, 200.0, 200.0)),
        ..SpatialCamera::default()
    };
    let mut phys = CameraPhysics::new(CameraPhysicsConfig::default());
    // Zero velocity, no spring/fly target: is_active() alone is false, but is_active_for(&cam) MUST be true!
    assert!(!phys.is_active());
    assert!(CameraPhysics::is_outside_bounds(&cam));
    assert!(phys.is_active_for(&cam));

    let mut settled = false;
    for _ in 0..300 {
        let step = phys.step(&mut cam, vp, 1.0 / 60.0);
        if !step.is_active {
            settled = true;
            break;
        }
    }
    assert!(settled, "elastic bounds return should converge cleanly");
    assert!(
        cam.center.x <= 100.5 && cam.center.x >= -100.5,
        "camera center should return inside world_bounds: {:?}",
        cam.center
    );
}

#[test]
fn interactive_eight_handle_resize_aspect_center_snap_multi_and_rollback() {
    let mut ctrl = SpatialCanvasController::new();
    ctrl.set_viewport(ScreenSize::new(1000.0, 700.0), 1.0);
    ctrl.snap.snap_to_objects = true;
    ctrl.snap.snap_to_origin = false;
    ctrl.snap.snap_to_grid = false;

    let id1 = SpatialId::new(1);
    let id2 = SpatialId::new(2);
    let anchor_neighbor = SpatialId::new(3);
    ctrl.insert_item(SpatialItem::new(id1, WorldRect::new(100.0, 100.0, 100.0, 50.0)));
    ctrl.insert_item(SpatialItem::new(anchor_neighbor, WorldRect::new(300.0, 200.0, 80.0, 40.0)));
    ctrl.selection.select_one(id1, SelectionMode::Replace);

    // 1. Screen-space handle hit test at 0 deg and 45 deg rotation.
    let bounds = ctrl.selection.bounds(&ctrl.index).unwrap();
    let positions = ResizeHandle::screen_positions(bounds, &ctrl.camera, ctrl.viewport);
    assert_eq!(positions.len(), 8);
    let br_screen = positions
        .iter()
        .find(|(h, _)| *h == ResizeHandle::BottomRight)
        .unwrap()
        .1;
    assert_eq!(
        ResizeHandle::hit_test(br_screen, bounds, &ctrl.camera, ctrl.viewport, 7.5),
        Some(ResizeHandle::BottomRight)
    );
    let rotated_cam = SpatialCamera {
        rotation: std::f64::consts::FRAC_PI_4,
        allow_rotation: true,
        ..ctrl.camera
    };
    let rot_br = rotated_cam.world_to_screen(ResizeHandle::BottomRight.world_position(bounds), ctrl.viewport);
    assert_eq!(
        ResizeHandle::hit_test(rot_br, bounds, &rotated_cam, ctrl.viewport, 7.5),
        Some(ResizeHandle::BottomRight)
    );

    // 2. Single-item resize with Shift aspect lock (2:1) & Alt center scaling & min-size clamp.
    assert!(ctrl.begin_item_resize(ResizeHandle::BottomRight, WorldPoint::new(200.0, 150.0), 12.0));
    ctrl.update_item_resize(WorldPoint::new(250.0, 160.0), true, false);
    let aspect_b = ctrl.index.get(id1).unwrap().bounds;
    assert!(close(aspect_b.width / aspect_b.height, 2.0, 1e-6), "aspect_b={aspect_b:?}");
    assert!(close(aspect_b.x, 100.0, 1e-6) && close(aspect_b.y, 100.0, 1e-6));

    // Alt from_center preserves exact center (150, 125).
    ctrl.update_item_resize(WorldPoint::new(240.0, 170.0), false, true);
    let center_b = ctrl.index.get(id1).unwrap().bounds;
    assert!(close(center_b.center().x, 150.0, 1e-6) && close(center_b.center().y, 125.0, 1e-6));
    assert!(close(center_b.width, 180.0, 1e-6) && close(center_b.height, 90.0, 1e-6));

    // Dragging past TopLeft clamps to min_size (12.0) without flipping.
    ctrl.update_item_resize(WorldPoint::new(0.0, 0.0), false, false);
    let clamped_b = ctrl.index.get(id1).unwrap().bounds;
    assert!(clamped_b.width >= 12.0 - 1e-6 && clamped_b.height >= 12.0 - 1e-6);

    // Smart edge snap: dragging right edge to x=298 snaps to anchor_neighbor.min_x = 300!
    ctrl.update_item_resize(WorldPoint::new(298.0, 150.0), false, false);
    let snapped_b = ctrl.index.get(id1).unwrap().bounds;
    assert!(close(snapped_b.max_x(), 300.0, 1e-6), "snapped_b={snapped_b:?}");
    assert!(!ctrl.active_snap_guides().is_empty());

    // Escape rollback restores exact starting bounds!
    assert!(ctrl.cancel_item_resize());
    assert_eq!(ctrl.index.get(id1).unwrap().bounds, WorldRect::new(100.0, 100.0, 100.0, 50.0));
    assert!(ctrl.active_snap_guides().is_empty());

    // 3. Proportional multi-item resize & commit records.
    ctrl.snap.snap_to_objects = false;
    ctrl.insert_item(SpatialItem::new(id2, WorldRect::new(250.0, 100.0, 100.0, 50.0)));
    ctrl.selection.set_from_iter([id1, id2]); // union = [100..350, 100..150] (w=250)
    assert!(ctrl.begin_item_resize(ResizeHandle::Right, WorldPoint::new(350.0, 125.0), 8.0));
    ctrl.update_item_resize(WorldPoint::new(600.0, 125.0), false, false); // 2x width (w=500)
    let records = ctrl.finish_item_resize();
    assert_eq!(records.len(), 2);
    let b1 = ctrl.index.get(id1).unwrap().bounds;
    let b2 = ctrl.index.get(id2).unwrap().bounds;
    assert!(close(b1.x, 100.0, 1e-6) && close(b1.width, 200.0, 1e-6), "b1={b1:?}");
    assert!(close(b2.x, 400.0, 1e-6) && close(b2.width, 200.0, 1e-6), "b2={b2:?}");
}

#[test]
fn layer_locking_z_order_stack_hover_and_edge_auto_pan() {
    let mut ctrl = SpatialCanvasController::new();
    ctrl.set_viewport(ScreenSize::new(800.0, 600.0), 1.0);
    ctrl.camera.center = WorldPoint::new(100.0, 100.0);

    let id1 = SpatialId::new(1);
    let id2 = SpatialId::new(2);
    let id3 = SpatialId::new(3);
    let locked_layer = LayerId(2);
    ctrl.insert_item(SpatialItem::new(id1, WorldRect::new(0.0, 0.0, 80.0, 80.0)).with_z_index(0));
    ctrl.insert_item(SpatialItem::new(id2, WorldRect::new(20.0, 20.0, 80.0, 80.0)).with_z_index(1));
    ctrl.insert_item(
        SpatialItem::new(id3, WorldRect::new(40.0, 40.0, 80.0, 80.0))
            .with_z_index(5)
            .with_layer(locked_layer),
    );

    // Content bounds cache reflects inserts, updates, and removals accurately.
    assert_eq!(ctrl.index.content_bounds(), Some(WorldRect::new(0.0, 0.0, 120.0, 120.0)));
    ctrl.set_item_bounds(id3, WorldRect::new(40.0, 40.0, 160.0, 80.0));
    assert_eq!(ctrl.index.content_bounds(), Some(WorldRect::new(0.0, 0.0, 200.0, 120.0)));

    // Locking Layer 2 deselects id3 and blocks hit-test/select_all/move, while keeping it visible.
    ctrl.selection.select_all(&ctrl.index);
    assert!(ctrl.selection.contains(id3));
    assert!(ctrl.set_layer_locked(locked_layer, true));
    assert!(!ctrl.selection.contains(id3), "locking a layer must deselect its items");
    assert!(ctrl.is_layer_visible(locked_layer));
    assert!(ctrl.is_layer_locked(locked_layer));
    assert_ne!(ctrl.index.hit_test(WorldPoint::new(150.0, 60.0), true), Some(id3));
    ctrl.selection.select_all(&ctrl.index);
    assert!(!ctrl.selection.contains(id3), "select_all must skip locked layers");

    // Z-order stack operations on id1 & id2.
    ctrl.selection.select_one(id1, SelectionMode::Replace);
    assert!(ctrl.bring_selection_to_front());
    assert!(ctrl.index.get(id1).unwrap().z_index > ctrl.index.get(id2).unwrap().z_index);
    assert!(ctrl.send_selection_to_back());
    assert!(ctrl.index.get(id1).unwrap().z_index < ctrl.index.get(id2).unwrap().z_index);
    let z_before = ctrl.index.get(id1).unwrap().z_index;
    assert!(ctrl.bring_selection_forward());
    assert_eq!(ctrl.index.get(id1).unwrap().z_index, z_before + 1);
    assert!(ctrl.send_selection_backward());
    assert_eq!(ctrl.index.get(id1).unwrap().z_index, z_before);

    // Hover tracking.
    let s1 = ctrl.camera.world_to_screen(WorldPoint::new(10.0, 10.0), ctrl.viewport);
    assert!(ctrl.update_hover(s1));
    assert_eq!(ctrl.hovered_item(), Some(id1));
    assert!(!ctrl.update_hover(s1), "same hovered item returns false");
    assert!(ctrl.clear_hover());
    assert_eq!(ctrl.hovered_item(), None);

    // Edge auto-panning: zero inside interior, opposite-direction pan near each viewport edge.
    assert_eq!(ctrl.compute_edge_auto_pan(ScreenPoint::new(400.0, 300.0), 32.0, 480.0, 0.016), (0.0, 0.0));
    let (dx_l, dy_l) = ctrl.compute_edge_auto_pan(ScreenPoint::new(8.0, 300.0), 32.0, 480.0, 0.016);
    assert!(dx_l > 0.0 && dy_l == 0.0);
    let (dx_r, dy_r) = ctrl.compute_edge_auto_pan(ScreenPoint::new(792.0, 300.0), 32.0, 480.0, 0.016);
    assert!(dx_r < 0.0 && dy_r == 0.0);
    let (dx_t, dy_t) = ctrl.compute_edge_auto_pan(ScreenPoint::new(400.0, 4.0), 32.0, 480.0, 0.016);
    assert!(dx_t == 0.0 && dy_t > 0.0);
    let (dx_b, dy_b) = ctrl.compute_edge_auto_pan(ScreenPoint::new(400.0, 596.0), 32.0, 480.0, 0.016);
    assert!(dx_b == 0.0 && dy_b < 0.0);
}

// =============================================================================
// 7. ProGPU WGSL/SkSL Shader Validation, `UiPrimitiveBatch`, Virtualization & UI Tests
// =============================================================================

#[cfg(feature = "ferroui")]
mod ferroui_tests {
    use super::*;
    use crate::automation::SpatialCanvasAutomationPeer;
    use crate::batch_render::SpatialBatchBuilder;
    use crate::canvas_control::{CanvasInputPolicy, SpatialCanvas};
    use crate::grid::{GridRenderMode, GridStyle, SpatialThemePalette};
    use crate::minimap::SpatialMinimap;
    use crate::register_types;
    use crate::shader::SpatialGridShaderEffect;
    use crate::visual_pool::ISpatialVisualFactory;
    use ferroui_base::media::effects::{CustomEffect, CustomEffectRegistry, ImmutableCustomEffect};
    use ferroui_base::media::{DrawingContext, ImmediateDrawingContext, PlatformDrawingContext};
    use ferroui_base::rendering::scene_graph::ICustomDrawOperation;
    use ferroui_base::rendering::testing::{DrawingLog, MockDrawingContextImpl};
    use ferroui_base::{Point, Rect, Ref, Size, VisualImpl};
    use ferroui_controls::automation::peers::AutomationControlType;
    use ferroui_controls::automation::provider::{IScrollProvider, ScrollAmount};
    use ferroui_controls::automation::ScrollPatternIdentifiers;
    use ferroui_controls::testing::{TestServices, UnitTestApplication};
    use ferroui_controls::{Border, Canvas, Control};
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn spatial_grid_wgsl_validates_with_naga_and_matches_uniform_layout() {
        let effect = ImmutableCustomEffect::new(SpatialGridShaderEffect::default());
        let desc = effect.shader().expect("SpatialGridShaderEffect must provide a shader");
        let wgsl_module = desc.wgsl_module();

        // Full naga parse + zero-capability validation + WebGL2 GLSL ES 3.0 translation!
        let glsl = ferroui_rendering_contracts::shader_effects::translate_shader_effect_module(
            &wgsl_module,
        )
        .unwrap_or_else(|e| panic!("WGSL validation/translation failed: {e}\n{wgsl_module}"));

        assert!(!glsl.vertex.is_empty());
        assert!(!glsl.fragment.is_empty());
        assert!(
            glsl.uniform_blocks.iter().any(|(binding, _)| *binding == 0),
            "uniforms block must bind at binding 0: {:?}",
            glsl.uniform_blocks
        );

        // Verify every CustomEffect parameter has a monotonically increasing WGSL Uniforms offset.
        let layout = effect.shader_uniform_layout();
        assert_eq!(
            layout.len(),
            glsl.uniform_offsets.len(),
            "layout={layout:?} offsets={:?}",
            glsl.uniform_offsets
        );
        for pair in glsl.uniform_offsets.windows(2) {
            assert!(
                pair[1] > pair[0],
                "uniform offsets must strictly increase: {:?}",
                glsl.uniform_offsets
            );
        }
        assert!(glsl.uniforms_size > *glsl.uniform_offsets.last().unwrap());

        // Parameter roundtrip across all 13 properties.
        let src = SpatialGridShaderEffect {
            origin_x: 123.5,
            origin_y: -45.25,
            cos_rot: 0.866,
            sin_rot: 0.5,
            minor_spacing: 18.0,
            subdivisions: 4,
            minor_alpha: 0.65,
            style: 3,
            show_axes: false,
            ..SpatialGridShaderEffect::default()
        };
        let mut dst = SpatialGridShaderEffect::default();
        src.for_each_parameter(&mut |name, val| {
            assert!(dst.set_parameter(name, val), "set_parameter failed for {name}");
        });
        assert_eq!(src, dst);
        assert!(!dst.set_parameter("nonexistent", 1.0.into()));
    }

    #[test]
    fn spatial_grid_shader_cpu_reference_renders_all_styles_and_neutral_is_identity() {
        let width = 32;
        let height = 32;
        let bg = [18u8, 20, 24, 255].repeat(width * height);

        // Neutral effect leaves pixels byte-for-byte identical.
        let neutral = SpatialGridShaderEffect::neutral().expect("neutral effect");
        let mut neutral_px = bg.clone();
        assert!(neutral.cpu_reference(&mut neutral_px, width, height, 1.0));
        assert_eq!(neutral_px, bg);

        let viewport = ScreenSize::new(width as f64, height as f64);
        let pal = SpatialThemePalette::dark();
        let mut cam = SpatialCamera {
            allow_rotation: true,
            ..SpatialCamera::default()
        };

        for style in [
            GridStyle::Lines,
            GridStyle::Dots,
            GridStyle::Crosshairs,
            GridStyle::Isometric,
        ] {
            let mut grid = GridConfig::design_studio();
            grid.style = style;
            grid.base_spacing = 8.0;
            grid.subdivisions = 2;
            grid.show_origin_axes = true;
            cam.rotation = if style == GridStyle::Isometric { 0.0 } else { 0.2 };
            let eff = SpatialGridShaderEffect::from_camera(&cam, viewport, 1.0, &grid, &pal);
            let mut pixels = bg.clone();
            assert!(eff.cpu_reference(&mut pixels, width, height, 1.0));
            let changed = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .zip(bg.as_chunks::<4>().0.iter())
                .filter(|(a, b)| a != b)
                .count();
            assert!(changed > 0, "style {style:?} produced no visible grid pixels");
        }
    }

    #[test]
    fn spatial_batch_op_emits_progpu_quads_shadows_and_handles_far_world_coords() {
        let viewport = ScreenSize::new(800.0, 600.0);
        let mut cam = SpatialCamera {
            center: WorldPoint::new(100_000_000.0, -100_000_000.0),
            zoom: 1.0,
            ..SpatialCamera::default()
        };

        let pal = SpatialThemePalette::dark();
        let mut builder = SpatialBatchBuilder::with_capacity(64, 4);
        builder.encode_grid(&cam, viewport, 2.0, &GridConfig::design_studio(), &pal);

        // Add a Simplified proxy with drop shadow + a Dot proxy at 1e8 world coords.
        let mut index = SpatialIndex::new();
        let id_simp = SpatialId::new(1);
        let id_dot = SpatialId::new(2);
        index.insert(SpatialItem::new(
            id_simp,
            WorldRect::new(99_999_950.0, -100_000_040.0, 120.0, 80.0),
        ));
        index.insert(SpatialItem::new(
            id_dot,
            WorldRect::new(100_000_120.0, -100_000_010.0, 4.0, 4.0),
        ));
        let simp_style = crate::spatial_index::SpatialProxyStyle {
            shadow_blur: 8.0,
            shadow_color: crate::geometry::ColorRgba::rgba(0, 0, 0, 96),
            ..crate::spatial_index::SpatialProxyStyle::default()
        };
        let entries = vec![
            crate::spatial_index::VisibleSpatialEntry {
                id: id_simp,
                bounds: index.get(id_simp).unwrap().bounds,
                lod: LodLevel::Simplified,
                z_index: 0,
                layer: LayerId::DEFAULT,
                visual_bucket: 0,
                proxy_style: simp_style,
                in_viewport: true,
            },
            crate::spatial_index::VisibleSpatialEntry {
                id: id_dot,
                bounds: index.get(id_dot).unwrap().bounds,
                lod: LodLevel::Dot,
                z_index: 1,
                layer: LayerId::DEFAULT,
                visual_bucket: 0,
                proxy_style: crate::spatial_index::SpatialProxyStyle::default(),
                in_viewport: true,
            },
        ];
        let sel = SelectionModel::new();
        builder.encode_proxy_entries(&entries, &cam, viewport, &sel, &pal);

        let op = builder.finish(Rect::new(0.0, 0.0, 800.0, 600.0));
        assert!(!op.is_empty());
        assert!(op.quads().len() > 10, "expected grid + proxy quads");
        assert_eq!(op.shadows().len(), 1, "expected 1 analytic GPU shadow");
        // Verify camera-relative f32 transform stays tiny & accurate around viewport center (400, 300).
        let shadow_tx = op.shadows()[0].transform;
        assert!(shadow_tx[4].is_finite() && (shadow_tx[4] - 350.0).abs() < 1.0, "{shadow_tx:?}");
        assert!(shadow_tx[5].is_finite() && (shadow_tx[5] - 260.0).abs() < 1.0, "{shadow_tx:?}");

        // Execute through ImmediateDrawingContext with both identity and translated transforms.
        let log = DrawingLog::new();
        let mut mock = MockDrawingContextImpl::new(log.clone());
        {
            let mut imm = ImmediateDrawingContext::borrowed(&mut mock);
            op.render(&mut imm);
            let _push = imm.push_pre_transform(ferroui_base::Matrix::create_translation(12.0, 24.0));
            op.render(&mut imm);
        }
        assert!(!log.entries().is_empty(), "SpatialBatchOp should record primitive batches");

        // Also exercise Dots, Crosshairs, Isometric, and rotated Lines grid styles.
        cam.allow_rotation = true;
        cam.rotation = 0.4;
        for style in [
            GridStyle::Lines,
            GridStyle::Dots,
            GridStyle::Crosshairs,
            GridStyle::Isometric,
            GridStyle::None,
        ] {
            let mut g = GridConfig::design_studio();
            g.style = style;
            g.show_origin_axes = style != GridStyle::None;
            let mut b = SpatialBatchBuilder::default();
            b.encode_grid(&cam, viewport, 1.0, &g, &pal);
            let res = b.finish(Rect::new(0.0, 0.0, 800.0, 600.0));
            if style == GridStyle::None {
                assert!(res.is_empty());
            } else {
                assert!(!res.is_empty(), "style {style:?} should emit quads");
            }
        }
    }

    struct CountingFactory {
        created: Cell<usize>,
        bound: Cell<usize>,
        unbound: Cell<usize>,
    }

    impl CountingFactory {
        fn new() -> Rc<Self> {
            Rc::new(Self {
                created: Cell::new(0),
                bound: Cell::new(0),
                unbound: Cell::new(0),
            })
        }
    }

    impl ISpatialVisualFactory for CountingFactory {
        fn create_visual(&self, _id: SpatialId, _lod: LodLevel) -> Option<Ref<Control>> {
            self.created.set(self.created.get() + 1);
            Some(Border::new().upcast())
        }

        fn bind_visual(&self, _id: SpatialId, _lod: LodLevel, _control: &Ref<Control>) {
            self.bound.set(self.bound.get() + 1);
        }

        fn unbind_visual(&self, _id: SpatialId, _control: &Ref<Control>) {
            self.unbound.set(self.unbound.get() + 1);
        }
    }

    #[test]
    fn spatial_canvas_virtualization_recycles_controls_and_demotes_on_zoom_out() {
        let _app = UnitTestApplication::start(TestServices::styled_window());
        register_types();
        assert!(CustomEffectRegistry::names().contains(&SpatialGridShaderEffect::NAME));

        let canvas = SpatialCanvas::new();
        // Property coercion check.
        canvas.set_min_zoom(0.05);
        canvas.set_max_zoom(10.0);
        canvas.set_zoom(50.0);
        assert!(close(canvas.zoom(), 10.0, 1e-9));
        canvas.set_max_zoom(4.0);
        assert!(close(canvas.zoom(), 4.0, 1e-9));
        canvas.set_zoom(1.0);

        let factory = CountingFactory::new();
        canvas.set_visual_factory(Some(factory.clone()));

        // Bulk load 400 items spread across a 20x20 grid (each 120x80, spaced by 200x160).
        let mut items = Vec::with_capacity(400);
        for row in 0..20u64 {
            for col in 0..20u64 {
                let id = SpatialId::new(row * 20 + col + 1);
                let mut item = SpatialItem::new(
                    id,
                    WorldRect::new(col as f64 * 200.0, row as f64 * 160.0, 120.0, 80.0),
                )
                .with_visual_bucket(col % 2)
                .with_z_index((row * 20 + col) as i32);
                if id.0 == 1 {
                    item.flags |= SpatialItemFlags::PIN_VISUAL;
                }
                items.push(item);
            }
        }
        canvas.bulk_load_items(items);
        canvas.pin_item(SpatialId::new(1));

        // Arrange viewport 800x600 at center (400, 300), zoom 1.0.
        canvas.set_center_x(400.0);
        canvas.set_center_y(300.0);
        canvas.measure(Size::new(800.0, 600.0));
        canvas.arrange(Rect::new(0.0, 0.0, 800.0, 600.0));

        let host = canvas.world_host().expect("world_host");
        let mounted_initial = host.children().count();
        assert!(
            mounted_initial > 4 && mounted_initial < 60,
            "virtualization should mount only visible neighborhood, got {mounted_initial}/400"
        );
        // Verify mounted control received exact finite Canvas.Left/Top/Width/Height & ZIndex!
        let vis1 = canvas.mounted_visual(SpatialId::new(1)).expect("item 1 mounted");
        assert_eq!(Canvas::get_left(&vis1), 0.0);
        assert_eq!(Canvas::get_top(&vis1), 0.0);
        assert_eq!(vis1.width(), 120.0);
        assert_eq!(vis1.height(), 80.0);
        assert_eq!(vis1.z_index(), 0);

        let created_after_initial = factory.created.get();
        // Pan far away to (3000, 2400): old items detach into recycle pool & new items REUSE them!
        canvas.set_center_x(3000.0);
        canvas.set_center_y(2400.0);
        let _stats_after_pan = canvas.reconcile_virtualization(true);
        assert!(
            factory.unbound.get() > 0,
            "offscreen visuals should detach and unbind"
        );
        assert!(
            factory.created.get() < created_after_initial + mounted_initial,
            "recycled pool should satisfy most/all mounts without creating a whole new set (created {} vs initial {})",
            factory.created.get(),
            created_after_initial
        );
        assert!(
            canvas.mounted_visual(SpatialId::new(1)).is_some(),
            "pinned item 1 must stay mounted even when panned far offscreen"
        );

        // Zoom way out to 0.08x: non-pinned controls demote to ProGPU proxy batches!
        canvas.set_zoom(0.08);
        canvas.reconcile_virtualization(true);
        assert_eq!(
            host.children().count(),
            1,
            "only pinned item should remain mounted as a FerroUI Control at 0.08x zoom"
        );
        let cull_stats = canvas.culling_stats();
        assert!(cull_stats.dot_count + cull_stats.simplified_count > 100);
    }

    #[test]
    fn spatial_canvas_renders_batched_shader_hooks_minimap_pinch_and_automation() {
        let _app = UnitTestApplication::start(TestServices::styled_window());
        register_types();

        let canvas = SpatialCanvas::new();
        canvas.set_enable_camera_physics(false);
        canvas.set_show_hud(true);
        canvas.set_show_selection_handles(true);
        canvas.set_input_policy(CanvasInputPolicy {
            allow_rotation: true,
            ..CanvasInputPolicy::default()
        });
        canvas.insert_item(SpatialItem::new(
            SpatialId::new(1),
            WorldRect::new(-50.0, -30.0, 100.0, 60.0),
        ));
        canvas.insert_item(SpatialItem::new(
            SpatialId::new(2),
            WorldRect::new(150.0, 80.0, 120.0, 70.0),
        ));
        canvas.select_all();
        canvas.measure(Size::new(640.0, 480.0));
        canvas.arrange(Rect::new(0.0, 0.0, 640.0, 480.0));

        // Verify hooks run during both BatchedAnalytic and GpuShader render passes.
        let bg_hits = Rc::new(Cell::new(0usize));
        let world_hits = Rc::new(Cell::new(0usize));
        let bg_c = bg_hits.clone();
        let w_c = world_hits.clone();
        canvas.set_background_batch_hook(Some(Rc::new(move |_, batch, pal| {
            bg_c.set(bg_c.get() + 1);
            batch.push_screen_rect(4.0, 4.0, 12.0, 12.0, pal.selection_accent, 2.0);
        })));
        canvas.set_world_render_hook(Some(Rc::new(move |_, _, _, _| {
            w_c.set(w_c.get() + 1);
        })));

        for mode in [GridRenderMode::BatchedAnalytic, GridRenderMode::GpuShader] {
            canvas.set_grid_render_mode(mode);
            let log = DrawingLog::new();
            let mut mock = MockDrawingContextImpl::new(log.clone());
            let mut core = PlatformDrawingContext::borrowed(&mut mock);
            let mut dc = DrawingContext::new(&mut core);
            <SpatialCanvas as VisualImpl>::render(&canvas, &mut dc);
            assert!(!log.entries().is_empty());
        }
        assert_eq!(bg_hits.get(), 2);
        assert_eq!(world_hits.get(), 2);

        // Two-finger pinch zoom + rotation preserves contact anchor.
        let origin = Point::new(220.0, 180.0);
        let under = canvas.screen_to_world(ScreenPoint::from_ferro_point(origin));
        canvas.handle_pinch(2.0, origin, 30.0);
        assert!(close(canvas.zoom(), 2.0, 1e-6));
        assert!(close(canvas.rotation(), 30.0, 1e-6));
        let projected = canvas.world_to_screen(under);
        assert!(
            close(projected.x, origin.x, 1e-5) && close(projected.y, origin.y, 1e-5),
            "pinch drifted anchor: {projected:?} vs {origin:?}"
        );

        // SpatialMinimap renders with rotated camera frustum without error.
        let minimap = SpatialMinimap::new();
        minimap.bind(&canvas);
        minimap.measure(Size::new(180.0, 120.0));
        minimap.arrange(Rect::new(0.0, 0.0, 180.0, 120.0));
        {
            let log = DrawingLog::new();
            let mut mock = MockDrawingContextImpl::new(log.clone());
            let mut core = PlatformDrawingContext::borrowed(&mut mock);
            let mut dc = DrawingContext::new(&mut core);
            <SpatialMinimap as VisualImpl>::render(&minimap, &mut dc);
            assert!(!log.entries().is_empty());
        }

        // SpatialCanvasAutomationPeer exposes IScrollProvider.
        let peer = SpatialCanvasAutomationPeer::new(&canvas);
        assert_eq!(peer.get_automation_control_type(), AutomationControlType::Pane);
        assert_eq!(peer.get_class_name(), "SpatialCanvas");
        let scroll = peer
            .get_provider::<dyn IScrollProvider>()
            .expect("IScrollProvider must be exposed");
        assert!(scroll.horizontally_scrollable() && scroll.vertically_scrollable());
        let x0 = canvas.camera().center.x;
        scroll
            .scroll(ScrollAmount::SmallIncrement, ScrollAmount::NoAmount)
            .expect("scroll succeeds");
        assert!(canvas.camera().center.x != x0);
        scroll
            .set_scroll_percent(50.0, ScrollPatternIdentifiers::NO_SCROLL)
            .expect("set_scroll_percent succeeds");
        assert!(scroll.set_scroll_percent(150.0, 0.0).is_err());

        // Disabling panning disables IScrollProvider cleanly.
        canvas.set_input_policy(CanvasInputPolicy {
            allow_pan: false,
            ..CanvasInputPolicy::default()
        });
        assert!(!scroll.horizontally_scrollable());
        assert!(scroll.scroll(ScrollAmount::SmallIncrement, ScrollAmount::NoAmount).is_err());

        // Exercise SpatialOverlayLayer render with selection handles, snap guides, marquee & HUD.
        let overlay_hits = Rc::new(Cell::new(0usize));
        let ov_c = overlay_hits.clone();
        canvas.set_overlay_render_hook(Some(Rc::new(move |_, _, _| {
            ov_c.set(ov_c.get() + 1);
        })));
        canvas
            .controller()
            .borrow_mut()
            .begin_marquee(ScreenPoint::new(10.0, 10.0), SelectionMode::Replace);
        canvas
            .controller()
            .borrow_mut()
            .update_marquee(ScreenPoint::new(220.0, 180.0));
        // Overlay is visual child 1 (above world_host at index 0).
        let overlay_visual = canvas.visual_children().get(1);
        {
            let log = DrawingLog::new();
            let mut mock = MockDrawingContextImpl::new(log.clone());
            let mut core = PlatformDrawingContext::borrowed(&mut mock);
            let mut dc = DrawingContext::new(&mut core);
            overlay_visual.render(&mut dc);
            assert!(!log.entries().is_empty());
        }
        assert_eq!(overlay_hits.get(), 1);
    }

    #[test]
    fn spatial_batch_op_preserves_ancestor_container_transform_and_painter_order_shadows() {
        use ferroui_rendering_contracts::IDrawingContextImpl;
        use ferroui_base::Matrix;

        let viewport = ScreenSize::new(800.0, 600.0);
        let cam = SpatialCamera::default();
        let pal = SpatialThemePalette::dark();

        // 1. Interleaved shadowed proxies preserve strict painter order (S0, Q0, S1, Q1, Q2 -> 5 slices).
        let shadow_style = crate::spatial_index::SpatialProxyStyle {
            shadow_blur: 6.0,
            shadow_color: crate::geometry::ColorRgba::rgba(0, 0, 0, 96),
            ..crate::spatial_index::SpatialProxyStyle::default()
        };
        let flat_style = crate::spatial_index::SpatialProxyStyle::default();
        let entries = vec![
            crate::spatial_index::VisibleSpatialEntry {
                id: SpatialId::new(1),
                bounds: WorldRect::new(-80.0, -40.0, 100.0, 60.0),
                lod: LodLevel::Simplified,
                z_index: 0,
                layer: LayerId::DEFAULT,
                visual_bucket: 0,
                proxy_style: shadow_style,
                in_viewport: true,
            },
            crate::spatial_index::VisibleSpatialEntry {
                id: SpatialId::new(2),
                bounds: WorldRect::new(-20.0, -10.0, 100.0, 60.0),
                lod: LodLevel::Simplified,
                z_index: 1,
                layer: LayerId::DEFAULT,
                visual_bucket: 0,
                proxy_style: shadow_style,
                in_viewport: true,
            },
            crate::spatial_index::VisibleSpatialEntry {
                id: SpatialId::new(3),
                bounds: WorldRect::new(40.0, 20.0, 80.0, 50.0),
                lod: LodLevel::Simplified,
                z_index: 2,
                layer: LayerId::DEFAULT,
                visual_bucket: 0,
                proxy_style: flat_style,
                in_viewport: true,
            },
        ];
        let sel = SelectionModel::new();
        let mut builder = SpatialBatchBuilder::with_capacity(16, 4);
        builder.encode_proxy_entries(&entries, &cam, viewport, &sel, &pal);
        let op = builder.finish(Rect::new(0.0, 0.0, 800.0, 600.0));
        assert_eq!(op.shadows().len(), 2);
        // S0 -> Q0 (fill+border+header coalesced) -> S1 -> Q1+Q2 (coalesced) = 4 slices!
        assert_eq!(
            op.batch_slice_count(),
            4,
            "overlapping shadowed items must interleave shadows and coalesce contiguous quads"
        );

        // Pure shadowless items coalesce into a single Quads slice.
        let mut flat_builder = SpatialBatchBuilder::with_capacity(16, 0);
        let flat_entries: Vec<_> = entries
            .iter()
            .map(|e| crate::spatial_index::VisibleSpatialEntry {
                proxy_style: flat_style,
                ..*e
            })
            .collect();
        flat_builder.encode_proxy_entries(&flat_entries, &cam, viewport, &sel, &pal);
        let flat_op = flat_builder.finish(Rect::new(0.0, 0.0, 800.0, 600.0));
        assert_eq!(flat_op.batch_slice_count(), 1);

        // 2. Simulate rendering inside an offset parent container (240, 48):
        //    `ImmediateDrawingContext::borrowed` has `current_transform == IDENTITY`,
        //    while `platform.transform()` holds the container translation `(240, 48)`.
        let container_tx = Matrix::create_translation(240.0, 48.0);
        let log = DrawingLog::new();
        let mut mock = MockDrawingContextImpl::new(log.clone());
        mock.set_transform(container_tx);
        {
            let mut imm = ImmediateDrawingContext::borrowed(&mut mock);
            assert_eq!(imm.current_transform(), Matrix::IDENTITY);
            op.render(&mut imm);
        }
        // Platform transform must be restored back to the exact container transform.
        assert_eq!(mock.transform(), container_tx);
        // Verify recorded primitive batch transforms actually include the (240, 48) parent offset!
        let set_transforms: Vec<String> = log
            .entries()
            .into_iter()
            .filter(|e| e.starts_with("SetTransform "))
            .collect();
        assert!(
            set_transforms.len() >= 4,
            "expected multiple SetTransform records, got {set_transforms:?}"
        );
        // Item 1 at world (-80, -40) maps to local screen (320, 260) -> with container (240, 48) => (560, 308)!
        assert!(
            set_transforms
                .iter()
                .any(|e| e.contains("560") && e.contains("308")),
            "expected composed container offset (560, 308) in SetTransform log: {set_transforms:?}"
        );

        // 3. Rotated GridStyle::Lines emits minor grid lines before major grid lines.
        let rotated_cam = SpatialCamera {
            rotation: 0.35,
            allow_rotation: true,
            ..SpatialCamera::default()
        };
        let mut g = GridConfig::design_studio();
        g.style = GridStyle::Lines;
        g.show_origin_axes = false;
        let mut gb = SpatialBatchBuilder::default();
        gb.encode_grid(&rotated_cam, viewport, 1.0, &g, &pal);
        let gop = gb.finish(Rect::new(0.0, 0.0, 800.0, 600.0));
        assert!(gop.quads().len() > 8);
        assert_eq!(gop.batch_slice_count(), 1);
    }

    #[test]
    fn spatial_canvas_wheel_modes_rulers_hover_resize_click_collapse_and_shortcuts() {
        use crate::canvas_control::WheelNavigationMode;
        use ferroui_base::input::{
            IPointer, InputElement, InputElementImpl, Key, KeyEventArgs, KeyModifiers, MouseButton,
            Pointer, PointerEventArgs, PointerPointProperties, PointerPressedEventArgs,
            PointerReleasedEventArgs, PointerType, PointerWheelEventArgs,
        };
        use ferroui_base::layout::ILayoutManager;
        use ferroui_controls::Window;
        use ferroui_base::metadata::MarkupTyped;
        use ferroui_base::Vector;

        let _app = UnitTestApplication::start(TestServices::styled_window());
        register_types();
        assert_eq!(
            <WheelNavigationMode as MarkupTyped>::MARKUP.name,
            "WheelNavigationMode"
        );

        let canvas = SpatialCanvas::new();
        canvas.set_enable_camera_physics(false);
        canvas.set_snap_to_grid(false);
        canvas.set_snap_to_objects(false);
        canvas.set_show_selection_handles(true);
        canvas.set_show_rulers(true);
        canvas.set_input_policy(CanvasInputPolicy {
            allow_rotation: true,
            ..CanvasInputPolicy::default()
        });

        let id1 = SpatialId::new(1);
        let id2 = SpatialId::new(2);
        canvas.insert_item(SpatialItem::new(id1, WorldRect::new(0.0, 0.0, 100.0, 60.0)));
        canvas.insert_item(SpatialItem::new(id2, WorldRect::new(160.0, 0.0, 100.0, 60.0)));

        let window = Window::new();
        window.set_width(800.0);
        window.set_height(600.0);
        window.set_content(Some(Control::boxed(canvas.clone())));
        window.show();
        window.layout_manager().execute_layout_pass();
        canvas.set_center_x(100.0);
        canvas.set_center_y(30.0);

        let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);

        // 1. WheelNavigationMode::Zoom vs PanWithCtrlZoom.
        let zoom_before = canvas.zoom();
        let wheel_zoom = PointerWheelEventArgs::new(
            canvas.clone(),
            pointer.clone(),
            &window,
            Point::new(400.0, 300.0),
            1,
            PointerPointProperties::default(),
            KeyModifiers::empty(),
            Vector::new(0.0, 1.0),
        );
        <SpatialCanvas as InputElementImpl>::on_pointer_wheel_changed(&canvas, &wheel_zoom);
        assert!(wheel_zoom.handled());
        assert!(canvas.zoom() > zoom_before, "Zoom mode wheel up must zoom in");

        canvas.set_zoom(1.0);
        canvas.set_wheel_navigation_mode(WheelNavigationMode::PanWithCtrlZoom);
        let center_before = canvas.camera().center;
        let wheel_pan = PointerWheelEventArgs::new(
            canvas.clone(),
            pointer.clone(),
            &window,
            Point::new(400.0, 300.0),
            2,
            PointerPointProperties::default(),
            KeyModifiers::empty(),
            Vector::new(2.0, -1.0),
        );
        <SpatialCanvas as InputElementImpl>::on_pointer_wheel_changed(&canvas, &wheel_pan);
        assert!(wheel_pan.handled());
        assert!(close(canvas.zoom(), 1.0, 1e-9), "PanWithCtrlZoom unmodified wheel must not zoom");
        assert_ne!(canvas.camera().center, center_before, "PanWithCtrlZoom unmodified wheel must pan");

        let wheel_ctrl_zoom = PointerWheelEventArgs::new(
            canvas.clone(),
            pointer.clone(),
            &window,
            Point::new(400.0, 300.0),
            3,
            PointerPointProperties::default(),
            KeyModifiers::CONTROL,
            Vector::new(0.0, 1.0),
        );
        <SpatialCanvas as InputElementImpl>::on_pointer_wheel_changed(&canvas, &wheel_ctrl_zoom);
        assert!(canvas.zoom() > 1.0, "PanWithCtrlZoom + Ctrl wheel must zoom");
        canvas.set_zoom(1.0);
        canvas.set_center_x(100.0);
        canvas.set_center_y(30.0);

        // 2. Hover tracking via PointerMoved + PointerExited + callback.
        let hover_events: Rc<std::cell::RefCell<Vec<Option<SpatialId>>>> =
            Rc::new(std::cell::RefCell::new(Vec::new()));
        let hover_c = hover_events.clone();
        canvas.on_hover_changed(Rc::new(move |id| hover_c.borrow_mut().push(id)));

        let s_id1 = canvas.world_to_screen(WorldPoint::new(50.0, 30.0)).to_ferro_point();
        let move_over = PointerEventArgs::new::<PointerEventArgs>(
            None,
            canvas.clone(),
            pointer.clone(),
            Some(&window),
            s_id1,
            4,
            PointerPointProperties::default(),
            KeyModifiers::empty(),
        );
        <SpatialCanvas as InputElementImpl>::on_pointer_moved(&canvas, &move_over);
        assert_eq!(canvas.hovered_item(), Some(id1));

        let exit_ev = PointerEventArgs::new::<PointerEventArgs>(
            None,
            canvas.clone(),
            pointer.clone(),
            Some(&window),
            Point::new(0.0, 0.0),
            5,
            PointerPointProperties::default(),
            KeyModifiers::empty(),
        );
        <SpatialCanvas as InputElementImpl>::on_pointer_exited(&canvas, &exit_ev);
        assert_eq!(canvas.hovered_item(), None);
        assert_eq!(*hover_events.borrow(), vec![Some(id1), None]);

        // 3. Multi-select click-without-drag collapses selection to clicked item on release!
        canvas.select_all();
        assert_eq!(canvas.selected_ids().len(), 2);
        let press_id1 = PointerPressedEventArgs::new(
            canvas.clone(),
            pointer.clone(),
            &window,
            s_id1,
            6,
            PointerPointProperties {
                is_left_button_pressed: true,
                ..PointerPointProperties::default()
            },
            KeyModifiers::empty(),
            1,
        );
        <SpatialCanvas as InputElementImpl>::on_pointer_pressed(&canvas, &press_id1);
        // Still both selected during press so user COULD drag the whole group.
        assert_eq!(canvas.selected_ids().len(), 2);
        let rel_id1 = PointerReleasedEventArgs::new(
            canvas.clone(),
            pointer.clone(),
            &window,
            s_id1,
            7,
            PointerPointProperties::default(),
            KeyModifiers::empty(),
            MouseButton::Left,
        );
        <SpatialCanvas as InputElementImpl>::on_pointer_released(&canvas, &rel_id1);
        assert_eq!(
            canvas.selected_ids(),
            vec![id1],
            "clicking an already-selected item in a multi-selection without dragging must collapse to it"
        );

        // 4. Interactive 8-handle resize via pointer press/move/Escape rollback + committed resize callback.
        let resized_live = Rc::new(Cell::new(0usize));
        let resized_committed = Rc::new(Cell::new(0usize));
        let rl_c = resized_live.clone();
        let rc_c = resized_committed.clone();
        canvas.on_items_resized(Rc::new(move |_| rl_c.set(rl_c.get() + 1)));
        canvas.on_items_resize_committed(Rc::new(move |_| rc_c.set(rc_c.get() + 1)));

        let br_handle = canvas.world_to_screen(WorldPoint::new(100.0, 60.0)).to_ferro_point();
        let press_handle = PointerPressedEventArgs::new(
            canvas.clone(),
            pointer.clone(),
            &window,
            br_handle,
            8,
            PointerPointProperties {
                is_left_button_pressed: true,
                ..PointerPointProperties::default()
            },
            KeyModifiers::empty(),
            1,
        );
        <SpatialCanvas as InputElementImpl>::on_pointer_pressed(&canvas, &press_handle);
        assert!(press_handle.handled());
        let drag_to = canvas.world_to_screen(WorldPoint::new(150.0, 90.0)).to_ferro_point();
        let move_handle = PointerEventArgs::new::<PointerEventArgs>(
            None,
            canvas.clone(),
            pointer.clone(),
            Some(&window),
            drag_to,
            9,
            PointerPointProperties {
                is_left_button_pressed: true,
                ..PointerPointProperties::default()
            },
            KeyModifiers::empty(),
        );
        <SpatialCanvas as InputElementImpl>::on_pointer_moved(&canvas, &move_handle);
        assert!(resized_live.get() >= 1);
        assert!(close(canvas.controller().borrow().index.get(id1).unwrap().bounds.width, 150.0, 1e-6));

        // Escape cancels resize cleanly and restores original 100x60 bounds!
        let mut esc = KeyEventArgs::new();
        esc.key = Key::Escape;
        <SpatialCanvas as InputElementImpl>::on_key_down(&canvas, &esc);
        assert!(esc.handled());
        assert!(pointer.captured().is_none());
        assert_eq!(
            canvas.controller().borrow().index.get(id1).unwrap().bounds,
            WorldRect::new(0.0, 0.0, 100.0, 60.0)
        );
        assert_eq!(resized_committed.get(), 0);

        // Now press, drag, and release to commit!
        let press_handle2 = PointerPressedEventArgs::new(
            canvas.clone(),
            pointer.clone(),
            &window,
            br_handle,
            10,
            PointerPointProperties {
                is_left_button_pressed: true,
                ..PointerPointProperties::default()
            },
            KeyModifiers::empty(),
            1,
        );
        <SpatialCanvas as InputElementImpl>::on_pointer_pressed(&canvas, &press_handle2);
        <SpatialCanvas as InputElementImpl>::on_pointer_moved(&canvas, &move_handle);
        let rel_handle = PointerReleasedEventArgs::new(
            canvas.clone(),
            pointer.clone(),
            &window,
            drag_to,
            11,
            PointerPointProperties::default(),
            KeyModifiers::empty(),
            MouseButton::Left,
        );
        <SpatialCanvas as InputElementImpl>::on_pointer_released(&canvas, &rel_handle);
        assert_eq!(resized_committed.get(), 1);
        assert!(close(canvas.controller().borrow().index.get(id1).unwrap().bounds.width, 150.0, 1e-6));

        // 5. Keyboard shortcuts: Ctrl+Shift+I (invert), Delete (callback), idle Escape (deselect).
        let mut invert_key = KeyEventArgs::new();
        invert_key.key = Key::I;
        invert_key.key_modifiers = KeyModifiers::CONTROL | KeyModifiers::SHIFT;
        <SpatialCanvas as InputElementImpl>::on_key_down(&canvas, &invert_key);
        assert!(invert_key.handled());
        assert_eq!(canvas.selected_ids(), vec![id2]);

        let deleted_ids: Rc<std::cell::RefCell<Vec<SpatialId>>> =
            Rc::new(std::cell::RefCell::new(Vec::new()));
        let del_c = deleted_ids.clone();
        canvas.on_delete_requested(Rc::new(move |ids| del_c.borrow_mut().extend_from_slice(ids)));
        let mut del_key = KeyEventArgs::new();
        del_key.key = Key::Delete;
        <SpatialCanvas as InputElementImpl>::on_key_down(&canvas, &del_key);
        assert!(del_key.handled());
        assert_eq!(*deleted_ids.borrow(), vec![id2]);

        // Idle Escape clears selection cleanly!
        let mut idle_esc = KeyEventArgs::new();
        idle_esc.key = Key::Escape;
        <SpatialCanvas as InputElementImpl>::on_key_down(&canvas, &idle_esc);
        assert!(idle_esc.handled());
        assert!(canvas.selected_ids().is_empty());

        // 6. SpatialOverlayLayer renders rulers + rotated 4-corner selection quad without panicking.
        canvas.select_all();
        canvas.set_rotation(30.0);
        let overlay_visual = canvas.visual_children().get(1);
        {
            let log = DrawingLog::new();
            let mut mock = MockDrawingContextImpl::new(log.clone());
            let mut core = PlatformDrawingContext::borrowed(&mut mock);
            let mut dc = DrawingContext::new(&mut core);
            overlay_visual.render(&mut dc);
            assert!(log.entries().len() > 10, "expected rulers + rotated selection draw calls");
        }

        // 7. SpatialMinimap Escape releases pointer capture and restores camera center.
        let minimap = SpatialMinimap::new();
        minimap.bind(&canvas);
        minimap.measure(Size::new(180.0, 120.0));
        minimap.arrange(Rect::new(0.0, 0.0, 180.0, 120.0));
        let orig_center = canvas.camera().center;
        let mp_press = PointerPressedEventArgs::new(
            minimap.clone(),
            pointer.clone(),
            &minimap,
            Point::new(30.0, 20.0),
            12,
            PointerPointProperties {
                is_left_button_pressed: true,
                ..PointerPointProperties::default()
            },
            KeyModifiers::empty(),
            1,
        );
        <SpatialMinimap as InputElementImpl>::on_pointer_pressed(&minimap, &mp_press);
        assert_eq!(pointer.captured(), Some(minimap.clone().upcast::<InputElement>()));
        let mut mp_esc = KeyEventArgs::new();
        mp_esc.key = Key::Escape;
        <SpatialMinimap as InputElementImpl>::on_key_down(&minimap, &mp_esc);
        assert!(mp_esc.handled());
        assert!(
            pointer.captured().is_none(),
            "SpatialMinimap Escape must release captured pointer"
        );
        assert_eq!(canvas.camera().center, orig_center);
        window.close();
    }

    #[test]
    fn spatial_canvas_far_origin_shader_overflow_safety_and_focus_loss_reset() {
        use ferroui_base::input::{
            FocusChangedEventArgs, InputElement, InputElementImpl, Key, KeyEventArgs, KeyModifiers,
            Pointer, PointerPointProperties, PointerPressedEventArgs, PointerType,
        };
        use ferroui_base::layout::ILayoutManager;
        use ferroui_controls::Window;

        let _app = UnitTestApplication::start(TestServices::styled_window());
        register_types();

        // 1. GpuShader far-from-origin wrapping: center=(1e9, -1e9) keeps origin_x/origin_y tiny & crisp!
        let vp = ScreenSize::new(64.0, 64.0);
        let pal = SpatialThemePalette::dark();
        for style in [GridStyle::Lines, GridStyle::Isometric] {
            let mut g = GridConfig::design_studio();
            g.style = style;
            g.base_spacing = 16.0;
            g.subdivisions = 4;
            g.show_origin_axes = true;
            let metrics = g.compute_metrics(1.0, 1.0);
            let (px, py) = if style == GridStyle::Isometric {
                (
                    2.0 * metrics.major_world_step,
                    2.0 * metrics.major_world_step * 0.866_025_403_784_438_6,
                )
            } else {
                (metrics.major_world_step, metrics.major_world_step)
            };
            let cam_far = SpatialCamera {
                center: WorldPoint::new(15_625_000.0 * px + 3.0, -15_625_000.0 * py - 5.0),
                zoom: 1.0,
                ..SpatialCamera::default()
            };
            let eff_far = SpatialGridShaderEffect::from_camera(&cam_far, vp, 1.0, &g, &pal);
            assert!(
                eff_far.origin_x.abs() < 512.0 && eff_far.origin_y.abs() < 512.0,
                "far-origin shader must wrap origin near viewport for {style:?}: ({}, {})",
                eff_far.origin_x,
                eff_far.origin_y
            );
            assert!(!eff_far.show_axes, "offscreen world axes should be disabled when wrapped");

            // Compare rendered pixels against equivalent near-origin camera (without axes)!
            let mut g_no_axes = g;
            g_no_axes.show_origin_axes = false;
            let cam_near = SpatialCamera {
                center: WorldPoint::new(3.0, -5.0),
                zoom: 1.0,
                ..SpatialCamera::default()
            };
            let eff_near = SpatialGridShaderEffect::from_camera(&cam_near, vp, 1.0, &g_no_axes, &pal);
            let mut px_far = [20u8, 22, 26, 255].repeat(64 * 64);
            let mut px_near = px_far.clone();
            assert!(eff_far.cpu_reference(&mut px_far, 64, 64, 1.0));
            assert!(eff_near.cpu_reference(&mut px_near, 64, 64, 1.0));
            assert_eq!(
                px_far, px_near,
                "wrapped far-origin {style:?} shader must match near-origin pixels exactly"
            );
        }

        // 2. Extreme f64 world coordinates (1e18) must never overflow i64 in batch grid or rulers.
        let extreme_cam = SpatialCamera {
            center: WorldPoint::new(1e18, -1e18),
            zoom: 1.0,
            rotation: 0.3,
            allow_rotation: true,
            ..SpatialCamera::default()
        };
        for style in [GridStyle::Lines, GridStyle::Dots, GridStyle::Crosshairs] {
            let mut g = GridConfig::design_studio();
            g.style = style;
            g.adaptive_subdivision = false;
            let mut b = SpatialBatchBuilder::default();
            b.encode_grid(&extreme_cam, ScreenSize::new(800.0, 600.0), 1.0, &g, &pal);
            let _ = b.finish(Rect::new(0.0, 0.0, 800.0, 600.0));
        }

        let canvas = SpatialCanvas::new();
        canvas.set_enable_camera_physics(false);
        canvas.set_show_rulers(true);
        canvas.set_center_x(1e18);
        canvas.set_center_y(-1e18);
        let window = Window::new();
        window.set_width(800.0);
        window.set_height(600.0);
        window.set_content(Some(Control::boxed(canvas.clone())));
        window.show();
        window.layout_manager().execute_layout_pass();
        let overlay_visual = canvas.visual_children().get(1);
        {
            let log = DrawingLog::new();
            let mut mock = MockDrawingContextImpl::new(log.clone());
            let mut core = PlatformDrawingContext::borrowed(&mut mock);
            let mut dc = DrawingContext::new(&mut core);
            overlay_visual.render(&mut dc);
            assert!(!log.entries().is_empty());
        }

        // 3. Holding Space then losing focus resets space_pressed so left-click does NOT stay stuck panning.
        canvas.set_center_x(0.0);
        canvas.set_center_y(0.0);
        let mut space_down = KeyEventArgs::new();
        space_down.key = Key::Space;
        <SpatialCanvas as InputElementImpl>::on_key_down(&canvas, &space_down);
        assert!(space_down.handled());

        let lost = FocusChangedEventArgs::new(InputElement::lost_focus_event());
        <SpatialCanvas as InputElementImpl>::on_lost_focus(&canvas, &lost);

        let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);
        let press = PointerPressedEventArgs::new(
            canvas.clone(),
            pointer.clone(),
            &window,
            Point::new(100.0, 100.0),
            1,
            PointerPointProperties {
                is_left_button_pressed: true,
                ..PointerPointProperties::default()
            },
            KeyModifiers::empty(),
            1,
        );
        <SpatialCanvas as InputElementImpl>::on_pointer_pressed(&canvas, &press);
        assert!(
            canvas.controller().borrow().active_marquee().is_some(),
            "after losing focus, Space pan must be cleared so blank left-press starts marquee"
        );
        canvas.cancel_interaction();
        window.close();
    }

    #[cfg(feature = "view")]
    #[test]
    fn spatial_canvas_and_minimap_implement_ferroui_view_class() {
        use ferroui_view::ViewClass;
        let _app = UnitTestApplication::start(TestServices::styled_window());
        register_types();
        let canvas = <SpatialCanvas as ViewClass>::create();
        let minimap = <SpatialMinimap as ViewClass>::create();
        minimap.bind(&canvas);
        assert!(canvas.world_host().is_some());
    }
}
