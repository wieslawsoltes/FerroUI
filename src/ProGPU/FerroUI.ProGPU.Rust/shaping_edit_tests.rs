//! An edited text shaped from the shaping of the text before (`TextShaper::shape_edited_text`)
//! with the shaper of the engine: the shaper records the glyphs' unsafe-to-break and
//! unsafe-to-concat flags, and the glyphs of an edit are those a shaping of the whole text gives,
//! as `shaping_edit_tests` of the HarfBuzz shaper checks for HarfBuzz.

use crate::{ProGpuFontManager, ProGpuTextShaper};
use ferroui_base::media::text_formatting::{GlyphInfo, ShapedBuffer, TextShaper, TextShaperOptions};
use ferroui_base::media::{FontSimulations, GlyphTypeface};
use ferroui_base::platform::{IFontManagerImpl, ITextShaperImpl};
use ferroui_base::utilities::ReadOnlyMemory;
use ferroui_base::FerroLocator;
use std::rc::Rc;

const INTER: &[u8] = include_bytes!("../../Skia/FerroUI.Skia/test_assets/assets/Inter-Regular.ttf");
const INTER_VARIABLE: &[u8] = include_bytes!("../../Skia/FerroUI.Skia/test_assets/assets/InterVariable.ttf");
/// A font whose lookups leave the glyphs of a Latin text clear of the flags, so that edits keep
/// glyphs.
const SOURCE_SANS: &[u8] = include_bytes!("../../../samples/ControlCatalog/Assets/Fonts/SourceSansPro-Regular.ttf");

const WORDS: &[&str] = &[
    "office", "efficient", "AVATAR", "Today", "Wave", "flow", "first", "1234", "00042", "->", "<=", "e\u{301}t\u{e9}",
    "Ta", "Yo", "LT", "fjord", "(quoted)", "x", "tt", "\u{2014}", "1/2", "A.V.", "WAVE", "Kerning", "office->",
];

/// Runs `f` with the shaper of the engine registered.
fn with_engine_shaper<R>(f: impl FnOnce(&TextShaper) -> R) -> R {
    let scope = FerroLocator::enter_scope();
    let text_shaper: Rc<dyn ITextShaperImpl> = Rc::new(ProGpuTextShaper::new());
    FerroLocator::current_mutable().bind::<dyn ITextShaperImpl>().to_constant(text_shaper);
    let result = f(&TextShaper::current());
    scope.dispose();
    result
}

fn options(font: &[u8], size: f64) -> TextShaperOptions {
    let typeface =
        ProGpuFontManager::new().try_create_glyph_typeface_from_stream(&mut &font[..], FontSimulations::None).expect("the font is read");
    let glyph_typeface = GlyphTypeface::new(typeface, FontSimulations::None).expect("the tables of the font are read");
    TextShaperOptions::with_all(glyph_typeface, size, 0, None, 0.0, 0.0, None)
}

fn utf16(text: &str) -> ReadOnlyMemory<u16> {
    ReadOnlyMemory::from_vec(text.encode_utf16().collect())
}

fn glyphs(buffer: &ShapedBuffer) -> Vec<GlyphInfo> {
    buffer.glyph_infos().to_vec()
}

/// Fails with the first glyph at which `edited` and `whole` differ, the glyphs around it and the
/// flags of the whole shaping there.
fn assert_same(edited: &ShapedBuffer, whole: &ShapedBuffer, case: &str, text: &str) {
    let (a, b) = (glyphs(edited), glyphs(whole));
    let Some(at) = (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i)) else { return };
    let around = |g: &[GlyphInfo]| {
        g[at.saturating_sub(3)..(at + 3).min(g.len())]
            .iter()
            .map(|g| format!("{}@{}+{:.3}", g.glyph_index, g.glyph_cluster, g.glyph_advance))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let cluster = b.get(at).or(a.get(at)).map_or(0, |g| g.glyph_cluster.max(0) as usize);
    let units: Vec<u16> = text.encode_utf16().collect();
    let piece = String::from_utf16_lossy(&units[cluster.saturating_sub(12)..(cluster + 12).min(units.len())]);
    panic!(
        "{case}: glyph {at} of {} / {} differs at cluster {cluster} ({piece:?})\n edited: {}\n whole:  {}",
        a.len(),
        b.len(),
        around(&a),
        around(&b)
    );
}

struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below.max(1) as u64) as usize
    }
}

fn edit(random: &mut Xorshift, words: &mut Vec<String>) {
    let at = random.next(words.len());
    match random.next(5) {
        0 => words[at] = WORDS[random.next(WORDS.len())].to_string(),
        1 => words.insert(at, WORDS[random.next(WORDS.len())].to_string()),
        2 if words.len() > 60 => {
            words.remove(at);
        }
        3 => {
            let word = &mut words[at];
            let cut = word.char_indices().map(|(index, _)| index).nth(random.next(word.chars().count())).unwrap_or(0);
            word.insert_str(cut, WORDS[random.next(WORDS.len())]);
        }
        _ => words.push(WORDS[random.next(WORDS.len())].to_string()),
    }
}

#[test]
fn the_engine_shaper_records_the_concatenation_flags_when_asked() {
    with_engine_shaper(|shaper| {
        let options = options(INTER, 16.0);
        let text = utf16("Today the office was efficient.");
        assert!(shaper.shape_text(&text, &options).concat_flags().is_none());
        let flagged = shaper.shape_text(&text, &options.clone().with_concat_flags(true));
        let flags = flagged.concat_flags().expect("the flags were asked for");
        assert_eq!(flags.len(), flagged.glyph_infos().len());
    });
}

#[test]
fn an_edited_text_is_shaped_by_the_engine_as_the_whole_text_is() {
    with_engine_shaper(|shaper| {
        let mut random = Xorshift(0x9E37_79B9_7F4A_7C15);
        let (mut kept, mut edits) = (0, 0);
        for (font, size) in [(INTER, 16.0), (INTER_VARIABLE, 13.5), (SOURCE_SANS, 15.0)] {
            let options = options(font, size);
            let counts = font.as_ptr() == SOURCE_SANS.as_ptr();
            for case in 0..40 {
                let count = 60 + random.next(80);
                let mut words: Vec<String> = (0..count).map(|_| WORDS[random.next(WORDS.len())].to_string()).collect();
                let mut previous = shaper.shape_text(&utf16(&words.join(" ")), &options.clone().with_concat_flags(true));
                for step in 0..8 {
                    let before = words.join(" ");
                    edit(&mut random, &mut words);
                    let text = utf16(&words.join(" "));
                    let whole = shaper.shape_text(&text, &options);
                    edits += usize::from(counts);
                    previous = match shaper.shape_edited_text(&previous, &text, &options) {
                        Some(edited) => {
                            kept += usize::from(counts);
                            assert_same(&edited, &whole, &format!("case {case}, step {step}, from {before:?}"), &words.join(" "));
                            edited
                        }
                        None => shaper.shape_text(&text, &options.clone().with_concat_flags(true)),
                    };
                }
            }
        }
        assert!(kept * 10 >= edits * 8, "{kept} of {edits} edits kept glyphs");
    });
}

#[test]
fn a_word_replaced_in_a_long_paragraph_keeps_the_rest_with_the_engine() {
    // The paragraph scene of the frame gate: five-digit words, one replaced.
    with_engine_shaper(|shaper| {
        let options = options(SOURCE_SANS, 10.0);
        let words = |changed: usize, value: usize| -> String {
            let word = |word: usize| format!("{:05}", if word == changed { value } else { word });
            (0..2_000).map(word).collect::<Vec<_>>().join(" ")
        };
        let mut previous = shaper.shape_text(&utf16(&words(5, 5)), &options.clone().with_concat_flags(true));
        for frame in 1..40 {
            let text = utf16(&words((frame * 37) % 2_000, frame));
            let edited = shaper.shape_edited_text(&previous, &text, &options).expect("the edit keeps glyphs");
            assert_eq!(glyphs(&edited), glyphs(&shaper.shape_text(&text, &options)), "frame {frame}");
            previous = edited;
        }
    });
}
