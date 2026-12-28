//! What a layout of a text costs with a real font, in instructions of the thread, which do not move with what else the machine does:
//! `cargo test --profile fast-release -p ferroui-harfbuzz --lib text_cost -- --ignored --nocapture`. With `COST_OF` the case that contains it runs
//! for ten seconds, for a sample of the process.

use crate::HarfBuzzTextShaper;
use ferroui_base::media::fonts::testing::{TestFontManagerImpl, TestPlatformTypeface};
use ferroui_base::media::{FontSimulations, TextWrapping};
use ferroui_base::{Rect, Ref, Size};
use ferroui_controls::presenters::TextPresenter;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Control, TextBlock};
use std::rc::Rc;

const SOURCE_SANS: &[u8] = include_bytes!("../../../samples/ControlCatalog/Assets/Fonts/SourceSansPro-Regular.ttf");

/// The instructions the calling thread retired up to now, where the system counts them for a thread (macOS on Apple silicon), else zero.
#[cfg(target_os = "macos")]
fn instructions() -> u64 {
    /// Asks for the pair of the instructions and the cycles.
    const INSTRUCTIONS_AND_CYCLES: i32 = 1;
    unsafe extern "C" {
        fn thread_selfcounts(kind: i32, buffer: *mut u64, bytes: usize) -> i32;
    }
    let mut counts = [0_u64; 2];
    // SAFETY: the call writes the two 64-bit counts it is asked for, and the buffer has room for both.
    let status = unsafe { thread_selfcounts(INSTRUCTIONS_AND_CYCLES, counts.as_mut_ptr(), std::mem::size_of_val(&counts)) };
    if status == 0 { counts[0] } else { 0 }
}

#[cfg(not(target_os = "macos"))]
fn instructions() -> u64 {
    0
}

fn lay_out(control: &Ref<Control>, width: f64) {
    control.measure(Size::new(width, f64::INFINITY));
    control.arrange(Rect::from_size(Size::new(width, control.desired_size().height)));
}

/// The mean of 40 changes with the layout after each, once a few are made.
fn print(name: &str, mut change: impl FnMut(usize)) {
    if let Ok(case) = std::env::var("COST_OF") {
        if name.contains(&case) {
            let started = std::time::Instant::now();
            for i in 0.. {
                change(i);
                if started.elapsed().as_secs() >= 10 {
                    return;
                }
            }
        }
        return;
    }
    let mut before = 0;
    for i in 0..50 {
        if i == 10 {
            before = instructions();
        }
        change(i);
    }
    println!("COST {name}: {} instructions", (instructions() - before) / 40);
}

#[test]
#[ignore = "prints what a change costs"]
fn report() {
    let family = "Source Sans Pro";
    let font_manager = TestFontManagerImpl::new(family);
    font_manager.add_font(
        TestPlatformTypeface::from_bytes(SOURCE_SANS.to_vec(), FontSimulations::None).expect("the font loads"),
    );
    let _app = UnitTestApplication::start(
        TestServices::mock_platform_render_interface()
            .with_font_manager_impl(font_manager)
            .with_text_shaper_impl(Rc::new(HarfBuzzTextShaper::new())),
    );
    let block = |wrapping, text: &str| {
        let block = TextBlock::new();
        block.set_font_size(10.0);
        block.set_text_wrapping(wrapping);
        block.set_text(Some(text));
        block
    };

    let short = block(TextWrapping::NoWrap, "");
    let control: Ref<Control> = short.clone().upcast();
    print("a short text, another one", |i| {
        short.set_text(Some(&format!("{}.{:02}", 10 + i / 100, i % 100)));
        lay_out(&control, 300.0);
    });

    let words = |changed: usize| -> String {
        (0..6_000).map(|word| format!("{:05} ", if word == changed { word + 7 } else { word })).collect()
    };
    let texts: Vec<String> = (0..64).map(|i| words(i * 37 % 6_000)).collect();
    let long = block(TextWrapping::Wrap, &texts[0]);
    let control: Ref<Control> = long.clone().upcast();
    print("a paragraph of 6,000 words, another word", |i| {
        long.set_text(Some(&texts[i % texts.len()]));
        lay_out(&control, 1_268.0);
    });
    print("a paragraph of 6,000 words, another width", |i| lay_out(&control, 1_200.0 + (i % 60) as f64));

    let paragraphs = |changed: usize| -> String {
        (0..400).map(|i| format!("Paragraph {i} with a few words{}\n", if i == changed { "s" } else { "" })).collect()
    };
    let texts: Vec<String> = (0..64).map(|i| paragraphs(i * 37 % 400)).collect();
    let block = block(TextWrapping::Wrap, &texts[0]);
    let control: Ref<Control> = block.clone().upcast();
    print("400 paragraphs, another letter", |i| {
        block.set_text(Some(&texts[i % texts.len()]));
        lay_out(&control, 300.0);
    });
    print("400 paragraphs, another width", |i| lay_out(&control, 200.0 + (i % 60) as f64));

    let presenter = TextPresenter::new();
    presenter.set_text_wrapping(TextWrapping::Wrap);
    let control: Ref<Control> = presenter.clone().upcast();
    print("400 paragraphs in a text box, another letter", |i| {
        presenter.set_text(Some(&texts[i % texts.len()]));
        presenter.set_caret_index((i * 37 % 400 * 31) as i32);
        lay_out(&control, 300.0);
    });
}
