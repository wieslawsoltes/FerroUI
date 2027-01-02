//! Micro-benchmark measuring STR bulk load, frustum culling, hit-testing, and LOD
//! classification across 100,000 spatial items.

use ferroui_spatial_canvas::prelude::*;
use rustc_hash::FxHashSet;
use std::time::Instant;

fn main() {
    let count = 100_000usize;
    let cols = 316usize;
    let mut items = Vec::with_capacity(count);
    for i in 0..count {
        let gx = (i % cols) as f64;
        let gy = (i / cols) as f64;
        items.push(
            SpatialItem::new(
                SpatialId::new(i as u64 + 1),
                WorldRect::new(gx * 160.0, gy * 120.0, 120.0, 72.0),
            )
            .with_z_index((i % 8) as i32),
        );
    }

    let t0 = Instant::now();
    let mut index = SpatialIndex::new();
    index.bulk_load(items);
    let build_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let camera = SpatialCamera::new(WorldPoint::new(25_000.0, 19_000.0), 1.0);
    let viewport = ScreenSize::new(1920.0, 1080.0);
    let policy = LodPolicy::default();
    let mut culler = CullingEngine::new();
    let mut plan = VirtualizationPlan::default();
    let mounted = FxHashSet::default();
    let pinned = FxHashSet::default();

    let iterations = 1_000usize;
    let t1 = Instant::now();
    for _ in 0..iterations {
        culler.compute_plan(
            CullingContext {
                index: &index,
                camera: &camera,
                viewport,
                policy: &policy,
                currently_mounted: &mounted,
                pinned_ids: &pinned,
            },
            &mut plan,
        );
    }
    let cull_us = t1.elapsed().as_secs_f64() * 1_000_000.0 / iterations as f64;

    let t2 = Instant::now();
    let mut hits = 0usize;
    for i in 0..iterations {
        let p = WorldPoint::new(25_000.0 + (i % 50) as f64, 19_000.0 + (i % 30) as f64);
        if index.hit_test(p, true).is_some() {
            hits += 1;
        }
    }
    let hit_us = t2.elapsed().as_secs_f64() * 1_000_000.0 / iterations as f64;

    println!(
        "SpatialIndex STR bulk_load({count} items): {build_ms:.2} ms\n\
         CullingEngine avg ({visible}/{total} visible, {culled} culled): {cull_us:.1} us/frame\n\
         HitTest avg ({hits}/{iterations} hits): {hit_us:.2} us/query",
        visible = plan.stats.visible_count,
        total = plan.stats.total_items,
        culled = plan.stats.culled_count,
    );
}
