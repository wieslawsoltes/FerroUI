//! The data path of text measurement for custom drawing (docs/c-abi.md, section 22; #2074): a line
//! measured through the ABI (`ferro_text_measure`), and a layout made, its size read and released,
//! against `TextLayout` in Rust. The fonts are those of the text tests (fixed advances, no shaping
//! of a platform): the lines measure the ABI around the layout.

use crate::harness::{measure, Measured};
use ferroui_base::media::text_formatting::testing::TextTestScope;
use ferroui_base::media::text_formatting::{TextLayout, TextLayoutOptions};
use ferroui_base::media::Typeface;
use ferroui_capi::*;
use std::hint::black_box;

const LINES: [&str; 2] = ["Hello, World!", "Clicked 1 time"];

/// A layout of each line in Rust, its width and height: what both ABI cases come down to.
fn rust() -> f64 {
    measure(|i| {
        let options = TextLayoutOptions { font_size: 14.0, ..TextLayoutOptions::default() };
        let layout = TextLayout::new(LINES[(i & 1) as usize], Typeface::default_typeface(), options);
        black_box((layout.width_including_trailing_whitespace(), layout.height()));
    })
}

/// `text/measure a line (ferro_text_measure)`.
pub fn measure_a_line() -> Measured {
    let _fonts = TextTestScope::new();
    let rust = rust();
    let abi = measure(|i| {
        let line = LINES[(i & 1) as usize];
        let (mut width, mut height) = (0.0, 0.0);
        // SAFETY: a pointer and the length of a Rust string; pointers to locals.
        let code = unsafe { ferro_text_measure(line.as_ptr().cast(), line.len() as i64, 14.0, &mut width, &mut height) };
        debug_assert_eq!(code, FERRO_OK);
        black_box((width, height));
    });
    Measured::Line { rust: Some(rust), abi }
}

/// `text/a layout, its size and its release`.
pub fn a_layout() -> Measured {
    let _fonts = TextTestScope::new();
    let rust = rust();
    let abi = measure(|i| {
        let line = LINES[(i & 1) as usize];
        // SAFETY: a pointer and the length of a Rust string; NULL is the default family.
        let layout = unsafe {
            ferro_text_layout_create(line.as_ptr().cast(), line.len() as i64, std::ptr::null(), 0, 14.0, 400, FERRO_FONT_NORMAL)
        };
        debug_assert_ne!(layout, 0);
        black_box((ferro_text_layout_width(layout), ferro_text_layout_height(layout)));
        let code = ferro_release(layout);
        debug_assert_eq!(code, FERRO_OK);
    });
    Measured::Line { rust: Some(rust), abi }
}
