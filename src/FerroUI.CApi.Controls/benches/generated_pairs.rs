//! Generated functions against the hand-written calls of the same shape (#2096, #2108; the
//! performance gate compares the pairs): a generated function must cost what the hand-written
//! function of its shape costs. Each line prints the generated call, the hand-written call and the
//! same operation in Rust, in nanoseconds per operation (the median of `SAMPLES` samples of
//! `ITERATIONS` operations, after one sample of warm-up; values alternate so that no write is
//! skipped).
//!
//! - an enumeration written and read: `ferro_button_set_click_mode` and `ferro_button_click_mode`
//!   against `ferro_set_i64` and `ferro_get_i64` of `ClickMode`;
//! - a C struct written: `ferro_border_set_border_thickness` against the parsed form the generic
//!   calls have for a struct (`ferro_set_str` of `BorderThickness` with "1,2,3,4") and the scalar
//!   form of one number (`ferro_set_f64` of `MinWidth`), and read back;
//! - text read: `ferro_text_block_text` against `ferro_get_str` of `Text`.
//!
//! `cargo bench -p ferroui-capi-controls --bench generated_pairs`.

use ferroui_base::media::effects::library::SharpenEffect;
use ferroui_base::media::text_formatting::unicode::BidiAlgorithm;
use ferroui_base::media::{ColorMatrix, ColorMatrixAlphaMode};
use ferroui_base::Thickness;
use ferroui_capi::*;
use ferroui_capi_base::{
    ferro_bidi_algorithm_is_left_to_right_text, ferro_color_matrix_apply_to_rgba8,
    ferro_sharpen_effect_kernel, ferro_sharpen_effect_kernel_view, ferro_slice_release,
    FerroBaseColorMatrix, FerroBaseSharpenEffect, FerroBaseThickness, FerroSlice,
};
use ferroui_capi_controls::*;
use ferroui_controls::{Border, Button, ClickMode, TextBlock};
use std::ffi::{c_char, c_void, CStr};
use std::hint::black_box;
use std::time::Instant;

const ITERATIONS: u32 = 100_000;
const SAMPLES: usize = 9;

fn measure_n(iterations: u32, mut operation: impl FnMut(u32)) -> f64 {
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

fn measure(operation: impl FnMut(u32)) -> f64 {
    measure_n(ITERATIONS, operation)
}

extern "C" fn bench_click_callback(
    _user_data: *mut c_void,
    _sender: FerroHandle,
    _argument: i64,
) -> i64 {
    0
}

fn property(name: &CStr) -> i64 {
    // SAFETY: a NUL-terminated name.
    let id = unsafe { ferro_property_id(name.as_ptr(), -1) };
    assert!(id > 0, "{name:?}");
    id
}

fn object<T: ferroui_base::ObjectType>(handle: FerroHandle) -> ferroui_base::Ref<T> {
    object_of(handle)
        .and_then(|object| object.cast::<T>())
        .expect("an object of the class")
}

fn line(name: &str, generated: f64, hand_written: f64, rust: f64) {
    println!(
        "{name:<44} {generated:>9.1} {hand_written:>12.1} {rust:>8.1} {:>+9.1}",
        generated - hand_written
    );
}

fn main() {
    assert_eq!(ferro_init(), FERRO_OK);
    println!(
        "{:<44} {:>9} {:>12} {:>8} {:>9}",
        "ns per operation", "generated", "hand-written", "Rust", "gen-hand"
    );

    let button = ferro_create(ferro_type_button());
    let click_mode = property(c"ClickMode");
    let press = enums::click_mode_to(ClickMode::Press);
    let release = enums::click_mode_to(ClickMode::Release);
    let rust_button = object::<Button>(button);
    line(
        "enumeration write (ClickMode)",
        measure(|i| {
            black_box(ferro_button_set_click_mode(
                button,
                if i & 1 == 0 { press } else { release },
            ));
        }),
        measure(|i| {
            black_box(ferro_set_i64(
                button,
                click_mode,
                i64::from(if i & 1 == 0 { press } else { release }),
            ));
        }),
        measure(|i| {
            rust_button.set_click_mode(if i & 1 == 0 {
                ClickMode::Press
            } else {
                ClickMode::Release
            })
        }),
    );
    let mut value = 0i32;
    let mut wide = 0i64;
    line(
        "enumeration read (ClickMode)",
        measure(|_| {
            black_box(unsafe { ferro_button_click_mode(button, &mut value) });
        }),
        measure(|_| {
            black_box(unsafe { ferro_get_i64(button, click_mode, &mut wide) });
        }),
        measure(|_| {
            black_box(rust_button.click_mode());
        }),
    );

    let border = ferro_create(ferro_type_border());
    let rust_border = object::<Border>(border);
    let thickness = property(c"BorderThickness");
    let min_width = property(c"MinWidth");
    let a = FerroBaseThickness {
        left: 1.0,
        top: 2.0,
        right: 3.0,
        bottom: 4.0,
    };
    let b = FerroBaseThickness {
        left: 4.0,
        top: 3.0,
        right: 2.0,
        bottom: 1.0,
    };
    let (text_a, text_b) = ("1,2,3,4", "4,3,2,1");
    line(
        "C struct write (BorderThickness)",
        measure(|i| {
            black_box(ferro_border_set_border_thickness(
                border,
                if i & 1 == 0 { a } else { b },
            ));
        }),
        measure(|i| {
            let text = if i & 1 == 0 { text_a } else { text_b };
            black_box(unsafe {
                ferro_set_str(
                    border,
                    thickness,
                    text.as_ptr().cast::<c_char>(),
                    text.len() as i64,
                )
            });
        }),
        measure(|i| {
            rust_border.set_border_thickness(if i & 1 == 0 {
                Thickness::new(1.0, 2.0, 3.0, 4.0)
            } else {
                Thickness::new(4.0, 3.0, 2.0, 1.0)
            })
        }),
    );
    line(
        "C struct write, against one number (MinWidth)",
        measure(|i| {
            black_box(ferro_border_set_border_thickness(
                border,
                if i & 1 == 0 { a } else { b },
            ));
        }),
        measure(|i| {
            black_box(ferro_set_f64(
                border,
                min_width,
                if i & 1 == 0 { 1.0 } else { 2.0 },
            ));
        }),
        measure(|i| {
            rust_border.set_border_thickness(if i & 1 == 0 {
                Thickness::new(1.0, 2.0, 3.0, 4.0)
            } else {
                Thickness::new(4.0, 3.0, 2.0, 1.0)
            })
        }),
    );
    let mut read = a;
    let mut number = 0.0f64;
    line(
        "C struct read (BorderThickness)",
        measure(|_| {
            black_box(unsafe { ferro_border_border_thickness(border, &mut read) });
        }),
        measure(|_| {
            black_box(unsafe { ferro_get_f64(border, min_width, &mut number) });
        }),
        measure(|_| {
            black_box(rust_border.border_thickness());
        }),
    );

    let text_block = ferro_create(ferro_type_text_block());
    let text = property(c"Text");
    let hello = "Hello, generated C ABI";
    assert_eq!(
        unsafe { ferro_set_str(text_block, text, hello.as_ptr().cast(), hello.len() as i64) },
        FERRO_OK
    );
    let rust_text_block = object::<TextBlock>(text_block);
    let mut buffer = [0 as c_char; 64];
    let mut length = 0i64;
    let mut present = false;
    line(
        "text read (TextBlock.Text)",
        measure(|_| {
            black_box(unsafe {
                ferro_text_block_text(
                    text_block,
                    buffer.as_mut_ptr(),
                    buffer.len() as i64,
                    &mut length,
                    &mut present,
                )
            });
        }),
        measure(|_| {
            black_box(unsafe {
                ferro_get_str(
                    text_block,
                    text,
                    buffer.as_mut_ptr(),
                    buffer.len() as i64,
                    &mut length,
                )
            });
        }),
        measure(|_| {
            black_box(rust_text_block.text());
        }),
    );

    // Event subscription + raise pair: generated `ferro_button_subscribe_click` vs hand-written
    // `ferro_subscribe_data` (#2105).
    let click_event = unsafe { ferro_event_id(c"Click".as_ptr(), -1) };
    assert!(click_event > 0);
    let mut sub_id = 0i64;
    line(
        "event subscribe+raise+unsub (Click)",
        measure_n(10_000, |_| {
            let status = unsafe {
                ferro_button_subscribe_click(
                    button,
                    Some(bench_click_callback),
                    std::ptr::null_mut(),
                    None,
                    &mut sub_id,
                )
            };
            debug_assert_eq!(status, FERRO_OK);
            black_box(ferro_raise(button, click_event));
            black_box(ferro_unsubscribe(sub_id));
        }),
        measure_n(10_000, |_| {
            let id = ferro_subscribe_data(
                button,
                click_event,
                Some(bench_click_callback),
                std::ptr::null_mut(),
                None,
            );
            debug_assert!(id > 0);
            black_box(ferro_raise(button, click_event));
            black_box(ferro_unsubscribe(id));
        }),
        measure_n(10_000, |_| {
            black_box(ferro_raise(button, click_event));
        }),
    );

    // Memory-sharing throughput (#2105): borrowed slice in, in-place mutable buffer, and
    // sequence out (caller buffer vs zero-copy FerroSlice view + ferro_slice_release).
    println!();
    println!(
        "{:<44} {:>9} {:>12} {:>8} {:>9}",
        "memory-sharing (ns/op)", "generated", "alt / view", "Rust", "gen-alt"
    );

    let utf16: Vec<u16> = (0..65_536).map(|i| b'A' as u16 + (i % 26) as u16).collect();
    let mut is_ltr = false;
    let bidi_gen = measure_n(200, |_| {
        let code = unsafe {
            ferro_bidi_algorithm_is_left_to_right_text(
                utf16.as_ptr(),
                utf16.len() as i64,
                &mut is_ltr,
            )
        };
        debug_assert_eq!(code, FERRO_OK);
        black_box(is_ltr);
    });
    let bidi_rust = measure_n(200, |_| {
        black_box(BidiAlgorithm::is_left_to_right_text(&utf16));
    });
    line("borrowed slice in (128 KiB UTF-16)", bidi_gen, bidi_rust, bidi_rust);

    let matrix = ColorMatrix::saturation(0.5);
    let c_matrix = FerroBaseColorMatrix { rows: matrix.rows };
    let mut pixels_c = vec![0x80u8; 1024 * 1024];
    let mut pixels_rust = vec![0x80u8; 1024 * 1024];
    let straight = ferroui_capi_base::enums::color_matrix_alpha_mode_to(ColorMatrixAlphaMode::Straight);
    let cm_gen = measure_n(20, |_| {
        let code = unsafe {
            ferro_color_matrix_apply_to_rgba8(
                &c_matrix,
                straight,
                pixels_c.as_mut_ptr(),
                pixels_c.len() as i64,
            )
        };
        debug_assert_eq!(code, FERRO_OK);
        black_box(pixels_c[0]);
    });
    let cm_rust = measure_n(20, |_| {
        matrix.apply_to_rgba8(&mut pixels_rust, ColorMatrixAlphaMode::Straight);
        black_box(pixels_rust[0]);
    });
    line("in-place mutation (1 MiB RGBA8)", cm_gen, cm_rust, cm_rust);

    let sharpen = SharpenEffect { strength: 1.5 };
    let c_sharpen = FerroBaseSharpenEffect { strength: 1.5 };
    let mut kernel_buf = [0.0f32; 16];
    let mut kernel_count = 0i64;
    let mut slice = FerroSlice { data: std::ptr::null(), count: 0, item_size: 0, token: 0 };
    let seq_buf = measure_n(50_000, |_| {
        let code = unsafe {
            ferro_sharpen_effect_kernel(
                &c_sharpen,
                kernel_buf.as_mut_ptr(),
                kernel_buf.len() as i64,
                &mut kernel_count,
            )
        };
        debug_assert_eq!(code, FERRO_OK);
        black_box(kernel_buf[0]);
    });
    let seq_view = measure_n(50_000, |_| {
        let code = unsafe { ferro_sharpen_effect_kernel_view(&c_sharpen, &mut slice) };
        debug_assert_eq!(code, FERRO_OK);
        black_box(slice.data);
        debug_assert_eq!(ferro_slice_release(slice.token), FERRO_OK);
    });
    let seq_rust = measure_n(50_000, |_| {
        black_box(sharpen.kernel());
    });
    line("sequence out (caller buf vs FerroSlice)", seq_buf, seq_view, seq_rust);
}
