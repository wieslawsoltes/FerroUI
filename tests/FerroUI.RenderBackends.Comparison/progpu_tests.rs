//! Skia vs ProGPU / ProGPU.Rust pixel parity and determinism tests.
//!
//! Run with:
//! ```sh
//! cargo test -p ferroui-render-backends-comparison --features progpu,progpu-rust progpu_ -- --nocapture
//! ```

use crate::effect_scenes::{scenes as effect_scenes, SCENE_SIZE as EFFECT_SCENE_SIZE};
use crate::scenes::{scenes, SCENE_SIZE};
use crate::{compare, render, Backend, TOLERANCE};

fn require_gpu_tests() -> bool {
    matches!(
        std::env::var("FERROUI_PROGPU_TEST_REQUIRE").ok().as_deref(),
        Some("1" | "true" | "TRUE" | "yes")
    )
}

fn check_backend_against_skia(backend: &Backend, max_share_multiplier: f64, min_bound: f64) {
    let skia = Backend::skia();
    let mut failures = Vec::new();
    let (mut share_sum, mut count) = (0.0, 0usize);

    println!(
        "| Scene | Pixels > {TOLERANCE}/255 ({} vs {}) | Largest | Mean | Bound |",
        backend.name, skia.name
    );
    println!("|---|---|---|---|---|");

    for scene in scenes() {
        let reference = render(&skia, SCENE_SIZE, &scene.draw);
        let tested = render(backend, SCENE_SIZE, &scene.draw);
        let diff = compare(&reference, &tested);
        let bound = (scene.bound * max_share_multiplier).max(min_bound);

        println!(
            "| `{}` | {:.3} % | {} | {:.3} | {:.2} % |",
            scene.name, diff.share, diff.largest, diff.mean, bound
        );

        share_sum += diff.share;
        count += 1;

        if diff.share > bound {
            failures.push(format!(
                "{}: {} differs from {} in {:.3} % of pixels (bound {:.2} %, max delta {}, mean {:.3})",
                scene.name, backend.name, skia.name, diff.share, bound, diff.largest, diff.mean
            ));
        }
    }

    println!("| all {count} scenes | {:.3} % | | | |", share_sum / count.max(1) as f64);
    println!();

    assert!(
        failures.is_empty(),
        "{} regressed against {}:\n{}",
        backend.name,
        skia.name,
        failures.join("\n")
    );
}

/// Known per-scene effect bounds for ProGPU/ProGPU.Rust where an engine capability is not yet
/// implemented (measured value + tight margin so regressions still fail):
/// - `interpolation_{medium,high}_downscaled`: bilinear sampling without mipmap/box downscaling
/// - `shadows_{outset_elliptical,inset_*,combined}`: inset and per-corner elliptical box shadows
const PROGPU_EFFECT_BOUNDS: &[(&str, f64)] = &[
    ("interpolation_medium_downscaled", 45.0),
    ("interpolation_high_downscaled", 45.0),
    ("shadows_outset_elliptical", 12.0),
    ("shadows_inset_rectangle", 11.0),
    ("shadows_inset_rounded", 11.0),
    ("shadows_inset_elliptical", 11.0),
    ("shadows_combined", 11.0),
];

fn effect_bound(scene: &crate::effect_scenes::EffectScene, max_share_multiplier: f64, min_bound: f64) -> f64 {
    PROGPU_EFFECT_BOUNDS
        .iter()
        .find(|(name, _)| *name == scene.name)
        .map_or((scene.share_bound * max_share_multiplier).max(min_bound), |(_, bound)| *bound)
}

fn check_effects_against_skia(backend: &Backend, max_share_multiplier: f64, min_bound: f64) {
    let skia = Backend::skia();
    let mut failures = Vec::new();
    let (mut share_sum, mut count) = (0.0, 0usize);

    println!(
        "| Effect scene | Pixels > {TOLERANCE}/255 ({} vs {}) | Largest | Mean | Bound |",
        backend.name, skia.name
    );
    println!("|---|---|---|---|---|");

    for scene in effect_scenes() {
        let reference = render(&skia, EFFECT_SCENE_SIZE, &scene.draw);
        let tested = render(backend, EFFECT_SCENE_SIZE, &scene.draw);
        let diff = compare(&reference, &tested);
        let bound = effect_bound(&scene, max_share_multiplier, min_bound);

        println!(
            "| `{}` | {:.3} % | {} | {:.3} | {:.2} % |",
            scene.name, diff.share, diff.largest, diff.mean, bound
        );

        share_sum += diff.share;
        count += 1;

        if diff.share > bound {
            failures.push(format!(
                "{}: {} differs from {} in {:.3} % of pixels (bound {:.2} %, max delta {}, mean {:.3})",
                scene.name, backend.name, skia.name, diff.share, bound, diff.largest, diff.mean
            ));
        }
    }

    println!("| all {count} effect scenes | {:.3} % | | | |", share_sum / count.max(1) as f64);
    println!();

    assert!(
        failures.is_empty(),
        "{} effect scenes regressed against {}:\n{}",
        backend.name,
        skia.name,
        failures.join("\n")
    );
}

#[cfg(feature = "progpu")]
#[test]
fn progpu_scenes_match_skia() {
    if let Err(error) = ferroui_progpu::ProGpuDevice::new() {
        if require_gpu_tests() {
            panic!("FERROUI_PROGPU_TEST_REQUIRE=1: ProGPU device unavailable: {error}");
        }
        eprintln!("skipped: {error}");
        return;
    }
    let backend = Backend::progpu();
    check_backend_against_skia(&backend, 1.5, 5.0);
}

#[cfg(feature = "progpu")]
#[test]
fn progpu_effects_match_skia() {
    if let Err(error) = ferroui_progpu::ProGpuDevice::new() {
        if require_gpu_tests() {
            panic!("FERROUI_PROGPU_TEST_REQUIRE=1: ProGPU device unavailable: {error}");
        }
        eprintln!("skipped: {error}");
        return;
    }
    let backend = Backend::progpu();
    check_effects_against_skia(&backend, 1.5, 8.0);
}

#[cfg(feature = "progpu-rust")]
#[test]
fn progpu_rust_scenes_match_skia() {
    if let Err(error) = ferroui_progpu_rust::ProGpuDevice::new() {
        if require_gpu_tests() {
            panic!("FERROUI_PROGPU_TEST_REQUIRE=1: ProGPU.Rust device unavailable: {error}");
        }
        eprintln!("skipped: {error}");
        return;
    }
    let backend = Backend::progpu_rust();
    check_backend_against_skia(&backend, 1.5, 5.0);
}

#[cfg(feature = "progpu-rust")]
#[test]
fn progpu_rust_effects_match_skia() {
    if let Err(error) = ferroui_progpu_rust::ProGpuDevice::new() {
        if require_gpu_tests() {
            panic!("FERROUI_PROGPU_TEST_REQUIRE=1: ProGPU.Rust device unavailable: {error}");
        }
        eprintln!("skipped: {error}");
        return;
    }
    let backend = Backend::progpu_rust();
    check_effects_against_skia(&backend, 1.5, 8.0);
}
