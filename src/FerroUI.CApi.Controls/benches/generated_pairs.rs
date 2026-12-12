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

use ferroui_base::Thickness;
use ferroui_capi::*;
use ferroui_capi_base::FerroBaseThickness;
use ferroui_capi_controls::*;
use ferroui_controls::{Border, Button, ClickMode, TextBlock};
use std::ffi::{c_char, CStr};
use std::hint::black_box;
use std::time::Instant;

const ITERATIONS: u32 = 100_000;
const SAMPLES: usize = 9;

fn measure(mut operation: impl FnMut(u32)) -> f64 {
    for i in 0..ITERATIONS {
        operation(i);
    }
    let mut samples: Vec<f64> = (0..SAMPLES)
        .map(|_| {
            let start = Instant::now();
            for i in 0..ITERATIONS {
                operation(black_box(i));
            }
            start.elapsed().as_nanos() as f64 / f64::from(ITERATIONS)
        })
        .collect();
    samples.sort_by(f64::total_cmp);
    samples[SAMPLES / 2]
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
}
