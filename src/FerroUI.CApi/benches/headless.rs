//! The cost of the headless API's capture and comparison (docs/c-abi.md, section 26; #2042):
//!
//! - **lock a frame**: `ferro_buffer_lock` and `ferro_buffer_release` of the last frame of a
//!   window, which share the frame's memory (no copy, whatever its size);
//! - **render and lock**: a change of the content, `ferro_headless_render` and the lock, the cost
//!   of one captured frame;
//! - **compare equal / different**: `ferro_headless_compare` of two frames in place, exact, when
//!   they are equal and when every row differs;
//! - **compare with a diff image**: the same with the image of the differences;
//! - **PNG encode**: `ferro_headless_png_encode` of a frame, the one copy, for a file.
//!
//! Frames of 800 by 600 pixels. `cargo bench -p ferroui-capi --bench headless`; the median of
//! `SAMPLES` samples is printed in microseconds.

use ferroui_capi::*;
use std::ffi::c_char;
use std::hint::black_box;
use std::time::Instant;

const SAMPLES: usize = 9;

fn measure(iterations: u32, mut operation: impl FnMut(u32)) -> f64 {
    for i in 0..iterations.min(3) {
        operation(i);
    }
    let mut samples: Vec<f64> = (0..SAMPLES)
        .map(|_| {
            let start = Instant::now();
            for i in 0..iterations {
                operation(black_box(i));
            }
            start.elapsed().as_nanos() as f64 / f64::from(iterations) / 1000.0
        })
        .collect();
    samples.sort_by(f64::total_cmp);
    samples[SAMPLES / 2]
}

fn id(lookup: unsafe extern "C" fn(*const c_char, i64) -> i64, name: &str) -> i64 {
    // SAFETY: a pointer and the length of a Rust string.
    let id = unsafe { lookup(name.as_ptr().cast(), name.len() as i64) };
    assert!(id > 0, "{name}");
    id
}

fn set_str(object: FerroHandle, property: i64, value: &str) {
    // SAFETY: a pointer and the length of a Rust string.
    assert_eq!(unsafe { ferro_set_str(object, property, value.as_ptr().cast(), value.len() as i64) }, FERRO_OK);
}

/// A shown window of 800 by 600 units with a text block, rendered, and the text block.
fn window(text: &str) -> (FerroHandle, FerroHandle) {
    let block = ferro_create(id(ferro_type_id, "TextBlock"));
    set_str(block, id(ferro_property_id, "Text"), text);
    let window = ferro_create(id(ferro_type_id, "Window"));
    assert_eq!(ferro_set_handle(window, id(ferro_property_id, "Content"), block), FERRO_OK);
    assert_eq!(ferro_show(window), FERRO_OK);
    assert_eq!(ferro_headless_resize(window, 800.0, 600.0, 1.0), FERRO_OK);
    assert!(ferro_headless_render(window) >= 1);
    (window, block)
}

fn main() {
    assert_eq!(ferro_headless_init(FERRO_THEME_LIGHT, 0), FERRO_OK);
    let (first, block) = window("The headless frames of the benchmark");
    let (second, _) = window("The headless frames of the benchmark");
    let (other, _) = window("Other frames of the benchmark, which differ");

    let mut buffer = std::mem::MaybeUninit::<FerroBuffer>::uninit();
    let lock = measure(10_000, |_| {
        // SAFETY: a pointer to a `FerroBuffer`.
        let token = unsafe { ferro_buffer_lock(first, FERRO_BUFFER_READ, buffer.as_mut_ptr()) };
        assert!(token > 0);
        assert_eq!(ferro_buffer_release(token), FERRO_OK);
    });
    let text = id(ferro_property_id, "Text");
    let render = measure(20, |i| {
        set_str(
            block,
            text,
            if i % 2 == 0 { "The headless frames, changed" } else { "The headless frames of the benchmark" },
        );
        assert!(ferro_headless_render(first) >= 1);
        // SAFETY: a pointer to a `FerroBuffer`.
        let token = unsafe { ferro_buffer_lock(first, FERRO_BUFFER_READ, buffer.as_mut_ptr()) };
        assert_eq!(ferro_buffer_release(token), FERRO_OK);
    });
    set_str(block, text, "The headless frames of the benchmark");
    assert!(ferro_headless_render(first) >= 1);
    // SAFETY (all three): no diff, or a pointer to a `FerroHandle`.
    let equal =
        measure(50, |_| assert_eq!(unsafe { ferro_headless_compare(first, second, 0, std::ptr::null_mut()) }, 0));
    let different =
        measure(50, |_| assert!(unsafe { ferro_headless_compare(first, other, 0, std::ptr::null_mut()) } > 0));
    let with_diff = measure(20, |_| {
        let mut diff: FerroHandle = 0;
        assert!(unsafe { ferro_headless_compare(first, other, 0, &mut diff) } > 0);
        assert_eq!(ferro_release(diff), FERRO_OK);
    });
    let mut png = vec![0u8; 8 << 20];
    let encode = measure(10, |_| {
        let mut length = 0i64;
        // SAFETY: the buffer has its length in bytes.
        let status = unsafe { ferro_headless_png_encode(first, png.as_mut_ptr(), png.len() as i64, &mut length) };
        assert_eq!(status, FERRO_OK);
    });

    println!("headless, 800x600 frames (median of {SAMPLES} samples, microseconds)");
    println!("{:<34} {:>12.3}", "lock a frame", lock);
    println!("{:<34} {:>12.1}", "render and lock", render);
    println!("{:<34} {:>12.1}", "compare equal", equal);
    println!("{:<34} {:>12.1}", "compare different", different);
    println!("{:<34} {:>12.1}", "compare with a diff image", with_diff);
    println!("{:<34} {:>12.1}", "PNG encode", encode);
}
