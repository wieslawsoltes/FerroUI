//! The memory shapes of the generated functions against the copying form of the same data
//! (#2097, docs/c-abi-generator.md, section 8.3), in nanoseconds per call (the median of `SAMPLES`
//! samples, after one of warm-up):
//!
//! - a sequence in, 65,536 UTF-16 units: the borrowed view of the generated function
//!   (`ferro_bidi_algorithm_is_left_to_right_text`) against the copying form (the units copied into
//!   a vector first, as a by-value parameter or a marshalling binding does) and against Rust;
//! - a sequence changed in place, 1 MiB of pixels: `ferro_color_matrix_apply_to_rgba8` on the
//!   caller's memory against the copying form (copied in, changed, copied back);
//! - a sequence out, the nine numbers of a kernel: the caller's buffer against a view and its
//!   release, and against Rust.
//!
//! `cargo bench -p ferroui-capi-base --bench memory_shapes`.

use ferroui_base::media::effects::library::SharpenEffect;
use ferroui_base::media::text_formatting::unicode::BidiAlgorithm;
use ferroui_base::media::{ColorMatrix, ColorMatrixAlphaMode};
use ferroui_capi_base::*;
use std::hint::black_box;
use std::time::Instant;

const SAMPLES: usize = 9;

fn measure(iterations: u32, mut operation: impl FnMut(u32)) -> f64 {
    for i in 0..iterations {
        operation(i);
    }
    let mut samples: Vec<f64> = (0..SAMPLES)
        .map(|_| {
            let start = Instant::now();
            for i in 0..iterations {
                operation(black_box(i));
            }
            start.elapsed().as_nanos() as f64 / f64::from(iterations)
        })
        .collect();
    samples.sort_by(f64::total_cmp);
    samples[SAMPLES / 2]
}

fn line(name: &str, shared: f64, copying: f64, rust: f64) {
    println!(
        "{name:<44} {shared:>12.1} {copying:>12.1} {rust:>10.1} {:>8.2}x",
        copying / shared
    );
}

fn main() {
    println!(
        "{:<44} {:>12} {:>12} {:>10} {:>9}",
        "ns per call", "no copy", "copying", "Rust", "saved"
    );

    let units: Vec<u16> = "plain text, written left to right "
        .encode_utf16()
        .cycle()
        .take(65_536)
        .collect();
    let mut answer = false;
    line(
        "sequence in, 65,536 UTF-16 units",
        measure(2_000, |_| {
            black_box(unsafe {
                ferro_bidi_algorithm_is_left_to_right_text(
                    units.as_ptr(),
                    units.len() as i64,
                    &mut answer,
                )
            });
        }),
        measure(2_000, |_| {
            let copy = black_box(units.to_vec());
            black_box(unsafe {
                ferro_bidi_algorithm_is_left_to_right_text(
                    copy.as_ptr(),
                    copy.len() as i64,
                    &mut answer,
                )
            });
        }),
        measure(2_000, |_| {
            black_box(BidiAlgorithm::is_left_to_right_text(black_box(&units)));
        }),
    );

    let matrix = ColorMatrix::default();
    let c_matrix = FerroBaseColorMatrix::from_rust(&matrix);
    let mode = enums::color_matrix_alpha_mode_to(ColorMatrixAlphaMode::Straight);
    let mut pixels = vec![0x40u8; 1 << 20];
    let mut copy_back = vec![0u8; 1 << 20];
    let shared = measure(50, |_| {
        black_box(unsafe {
            ferro_color_matrix_apply_to_rgba8(
                &c_matrix,
                mode,
                pixels.as_mut_ptr(),
                pixels.len() as i64,
            )
        });
    });
    let copying = measure(50, |_| {
        let mut copy = black_box(pixels.to_vec());
        black_box(unsafe {
            ferro_color_matrix_apply_to_rgba8(&c_matrix, mode, copy.as_mut_ptr(), copy.len() as i64)
        });
        copy_back.copy_from_slice(&copy);
    });
    let rust = measure(50, |_| {
        matrix.apply_to_rgba8(black_box(&mut pixels), ColorMatrixAlphaMode::Straight)
    });
    line("sequence in place, 1 MiB of pixels", shared, copying, rust);

    let effect = FerroBaseSharpenEffect { strength: 1.0 };
    let mut buffer = [0.0f32; 9];
    let mut count = 0i64;
    let mut slice = FerroSlice {
        data: std::ptr::null(),
        count: 0,
        item_size: 0,
        token: 0,
    };
    line(
        "sequence out, 9 numbers: buffer / view",
        measure(100_000, |_| {
            black_box(unsafe {
                ferro_sharpen_effect_kernel(&effect, buffer.as_mut_ptr(), 9, &mut count)
            });
        }),
        measure(100_000, |_| {
            black_box(unsafe { ferro_sharpen_effect_kernel_view(&effect, &mut slice) });
            black_box(ferro_slice_release(slice.token));
        }),
        measure(100_000, |_| {
            black_box(SharpenEffect { strength: 1.0 }.kernel());
        }),
    );
}
