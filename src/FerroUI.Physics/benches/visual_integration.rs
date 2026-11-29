//! Live Visual integration costs, including the property/transform handoff.
//! Run with `cargo bench -p ferroui-physics --features ferroui --bench physics-visual-integration`.
//! Timing and allocation passes are separate; counts describe allocation
//! requests, not live or peak memory. No renderer, control template or GPU work
//! is included. Optional arguments: iteration count (default 300), rounds (5).

use ferroui_base::threading::Dispatcher;
use ferroui_base::{Rect, Ref, Visual};
use ferroui_physics::prelude::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

struct CountingAllocator;
static TRACK: AtomicBool = AtomicBool::new(false);
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn record(bytes: usize) {
    if TRACK.load(Ordering::Relaxed) {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(bytes, Ordering::Relaxed);
    }
}

// SAFETY: Unchanged pointer/layout pairs are delegated to the system allocator.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, bytes: usize) -> *mut u8 {
        record(bytes);
        unsafe { System.realloc(ptr, layout, bytes) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn visuals(count: usize) -> Vec<Ref<Visual>> {
    (0..count)
        .map(|index| {
            let visual = Visual::new();
            visual.set_bounds(Rect::new(
                (index % 16) as f64 * 140.0,
                (index / 16) as f64 * 80.0,
                100.0,
                40.0,
            ));
            visual
        })
        .collect()
}

fn measure(name: &str, bodies: usize, count: usize, rounds: usize, mut step: impl FnMut()) {
    for _ in 0..240 {
        step();
    }
    for round in 0..rounds {
        let start = Instant::now();
        for _ in 0..count {
            step();
        }
        let ns_per_step = start.elapsed().as_nanos() as f64 / count as f64;
        ALLOCATIONS.store(0, Ordering::Relaxed);
        BYTES.store(0, Ordering::Relaxed);
        TRACK.store(true, Ordering::Relaxed);
        for _ in 0..count {
            step();
        }
        TRACK.store(false, Ordering::Relaxed);
        println!(
            "{name},{round},{count},{ns_per_step:.3},{},{},{bodies}",
            ALLOCATIONS.load(Ordering::Relaxed),
            BYTES.load(Ordering::Relaxed)
        );
    }
}

fn main() {
    let count = std::env::args()
        .nth(1)
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(300)
        .max(1);
    let rounds = std::env::args()
        .nth(2)
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(5)
        .max(1);
    let _scope = Dispatcher::unit_test_scope();
    println!(
        "workload,round,iterations,ns_per_iteration,allocation_requests,requested_bytes,bodies"
    );

    let controls = visuals(256);
    let mut host = VisualPhysicsHost::default();
    for visual in &controls {
        host.attach_visual(visual, None, VisualBodyOptions::elastic_card(3.0, 0.85));
    }
    measure(
        "elastic_idle_256",
        host.world.body_count(),
        count,
        rounds,
        || {
            black_box(host.step_and_sync(1.0 / 60.0));
        },
    );
    measure(
        "unchanged_layout_256",
        host.world.body_count(),
        count,
        rounds,
        || {
            host.refresh_rest_layout();
            black_box(host.last_stats());
        },
    );
    drop(host);

    let mut driver = VisualSpringDriver::new();
    for visual in &controls {
        let id = driver.attach(visual, SpringConfig::default());
        driver.configure_magnetic_hover(id, 120.0, 12.0, 0.05);
    }
    measure("spring_idle_256", 0, count, rounds, || {
        black_box(driver.step(1.0 / 60.0));
    });
    measure("stationary_pointer_256", 0, count, rounds, || {
        driver.update_pointer_in_parent(Vec2::new(-1000.0, -1000.0));
        black_box(driver.step(1.0 / 60.0));
    });
    drop(driver);

    // A long-lived virtualized list: ten thousand historical IDs, sixteen live
    // rows. The driver must not scan tombstones on each settled frame.
    let mut driver = VisualSpringDriver::new();
    for _ in 0..10_000 {
        let id = driver.attach(&controls[0], SpringConfig::default());
        assert!(driver.detach(id));
    }
    for visual in controls.iter().take(16) {
        driver.attach(visual, SpringConfig::default());
    }
    measure(
        "spring_churn_16_live_10000_retired",
        0,
        count,
        rounds,
        || {
            black_box(driver.step(1.0 / 60.0));
        },
    );
}
