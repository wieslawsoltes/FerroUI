//! Port of `Media/TextFormatting/HarfbuzzTextShaperTests.cs` of the base unit tests: the shaper is in this crate,
//! so its tests are too.
//!
//! The typeface is created from the Inter of the test assets of the base crate, the font upstream loads from the
//! assets of its test project, through the platform typeface of the font tests of the base crate (upstream's
//! `CustomPlatformTypeface` over the stream of the asset).

use crate::HarfBuzzTextShaper;
use ferroui_base::media::fonts::testing::TestPlatformTypeface;
use ferroui_base::media::text_formatting::TextShaperOptions;
use ferroui_base::media::{FontSimulations, GlyphTypeface};
use ferroui_base::platform::ITextShaperImpl;
use ferroui_base::utilities::ReadOnlyMemory;
use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
use std::rc::Rc;

const INTER_FONT: &[u8] = include_bytes!("../../FerroUI.Base/test_assets/fonts/Inter-Regular.ttf");

/// The fixture of upstream's test class: the shaper, and an application whose text shaper it is.
fn start() -> (Rc<HarfBuzzTextShaper>, UnitTestApplicationScope) {
    let shaper = Rc::new(HarfBuzzTextShaper::new());
    let services = TestServices::mock_threading_interface().with_text_shaper_impl(shaper.clone());
    (shaper, UnitTestApplication::start(services))
}

fn create_text_shaper_options() -> TextShaperOptions {
    let bidi_level = 0;
    let letter_spacing = 0.0;
    let font_size = 16.0;

    let platform_typeface =
        TestPlatformTypeface::from_bytes(INTER_FONT.to_vec(), FontSimulations::None).expect("the font loads");
    let typeface = GlyphTypeface::new(platform_typeface, FontSimulations::None).expect("the font has its tables");

    TextShaperOptions::with_all(typeface, font_size, bidi_level, None, 0.0, letter_spacing, None)
}

fn utf16(text: &str) -> ReadOnlyMemory<u16> {
    ReadOnlyMemory::from_vec(text.encode_utf16().collect())
}

#[test]
fn shape_text_with_valid_input_returns_shaped_buffer() {
    let (shaper, _app) = start();
    let text = utf16("Hello World");
    let options = create_text_shaper_options();

    let result = shaper.shape_text(&text, &options);

    assert_eq!(text.len(), result.length());
}

#[test]
fn shape_text_with_empty_string_returns_empty_shaped_buffer() {
    let (shaper, _app) = start();
    let text = utf16("");
    let options = create_text_shaper_options();

    let result = shaper.shape_text(&text, &options);

    assert_eq!(0, result.length());
}

#[test]
fn shape_text_with_tab_character_replaces_with_space() {
    let (shaper, _app) = start();
    let text = utf16("Hello\tWorld");
    let options = create_text_shaper_options();

    let result = shaper.shape_text(&text, &options);

    assert!(result.length() == 11);
}

#[test]
fn shape_text_with_crlf_merges_break_pair() {
    let (shaper, _app) = start();
    let text = utf16("Line1\r\nLine2");
    let options = create_text_shaper_options();

    let result = shaper.shape_text(&text, &options);

    assert_ne!(0.0, result.glyph_infos()[5].glyph_advance);
}

#[test]
fn shape_text_end_with_crlf_merges_break_pair() {
    let (shaper, _app) = start();
    let text = utf16("Line1\r\n");
    let options = create_text_shaper_options();

    let result = shaper.shape_text(&text, &options);

    assert_eq!(0.0, result.glyph_infos()[5].glyph_advance);
}

#[test]
fn shape_text_with_sliced_memory_cluster_values_are_slice_relative() {
    let (shaper, _app) = start();
    let full_string = "A".repeat(1000) + "Hello" + &"B".repeat(1000);
    let sliced = utf16(&full_string).slice(1000, 5);

    let options = create_text_shaper_options();

    let result = shaper.shape_text(&sliced, &options);

    assert_eq!(5, result.length());

    for (i, glyph_info) in result.glyph_infos().iter().enumerate() {
        assert!(
            glyph_info.glyph_cluster >= 0 && glyph_info.glyph_cluster < 5,
            "Glyph cluster at index {i} was {}, expected a value in [0, 5).",
            glyph_info.glyph_cluster
        );
    }
}

#[test]
fn a_plain_text_shaped_into_a_list_has_the_glyphs_of_its_buffer() {
    // Kerning pairs, ligatures, contextual forms and digits; a font with much of it and one with
    // little; short texts and texts longer than the shaper keeps.
    const PIECES: &[&str] = &["AV", "Ta", "office", "->", "<=", "12:30", " ", "fj", "~x!", "WAVE", "1/2", "tt", "...", "a"];
    const SOURCE_SANS: &[u8] =
        include_bytes!("../../../samples/ControlCatalog/Assets/Fonts/SourceSansPro-Regular.ttf");
    let (shaper, _app) = start();
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut below = |count: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % count as u64) as usize
    };
    let mut ligatures = 0;

    for font in [INTER_FONT, SOURCE_SANS] {
        let platform_typeface =
            TestPlatformTypeface::from_bytes(font.to_vec(), FontSimulations::None).expect("the font loads");
        let typeface = GlyphTypeface::new(platform_typeface, FontSimulations::None).expect("the font has its tables");
        for (font_size, letter_spacing) in [(16.0, 0.0), (12.0, 1.5), (13.3, 0.0), (9.0, -0.25)] {
            let options = TextShaperOptions::with_all(typeface.clone(), font_size, 0, None, 0.0, letter_spacing, None);
            for case in 0..200 {
                let count = 1 + below(if case % 20 == 0 { 90 } else { 9 });
                let text: String = (0..count).map(|_| PIECES[below(PIECES.len())]).collect();

                let mut glyphs = Vec::new();
                shaper.shape_ascii(text.as_bytes(), &options, &mut glyphs);

                let shaped_buffer = shaper.shape_text(&utf16(&text), &options);
                assert_eq!(glyphs, shaped_buffer.glyph_infos().to_vec(), "{text:?} at {font_size}");
                ligatures += usize::from(glyphs.len() < text.len());
            }
        }
    }
    assert!(ligatures > 0, "no text of the test has a ligature");
}

/// Not an upstream test: a text is as wide as its parts, wherever it is split, to the last bit
/// (docs/porting/desktop-performance.md, section 9.151).
#[test]
fn a_text_is_as_wide_as_its_parts() {
    let (shaper, _app) = start();
    let typeface = create_text_shaper_options().glyph_typeface().clone();
    // The first two are shaped from the table of the ASCII characters, the last by HarfBuzz.
    for text in ["The quick brown fox jumps over the lazy dog", "AVATAR To. Ty, 0123456789", "\u{5d0}\u{5d1}\u{5d2} \u{e4}\u{f6}\u{fc}\tV"] {
        for (size, spacing) in [(11.0, 0.0), (12.0, 0.0), (13.37, 0.1), (17.0 / 3.0, 1.0 / 3.0)] {
            let options = TextShaperOptions::with_all(typeface.clone(), size, 0, None, 0.0, spacing, None);
            let result = shaper.shape_text(&utf16(text), &options);
            let advances: Vec<f64> = result.glyph_infos().iter().map(|glyph| glyph.glyph_advance).collect();
            let width: f64 = advances.iter().sum();
            assert_eq!(width, advances.iter().rev().sum::<f64>(), "{text:?} from its end, at {size}");
            for (start, end) in (0..advances.len()).flat_map(|end| (0..=end).map(move |start| (start, end))) {
                let parts = [&advances[..start], &advances[start..end], &advances[end..]];
                assert_eq!(width, parts.iter().map(|part| part.iter().sum::<f64>()).sum(), "{text:?} at {start} and {end}, at {size}");
                let before: f64 = advances[..start].iter().sum();
                let to_end: f64 = advances[..end].iter().sum();
                assert_eq!(to_end - before, advances[start..end].iter().sum::<f64>());
            }
        }
    }
}
