//! The check that a declared web font draws the text, on the backend of a platform (#1205).
//!
//! A web font collection over the font manager of the backend declares three families from the
//! fonts of this repository: a WOFF2 face (Inter, encoded at run time with the encoder of the tests
//! of the decoder), a variable face (Inter's variable font, weights 100 to 900) and a family whose
//! first source is missing and whose second is Inter. The text is shaped by the shaper of the
//! backend. A family drew the text when the face found for it is Inter and its shaping (glyphs and
//! advances) is the shaping of Inter loaded directly through the same backend. The control text: a
//! family no style sheet declares gets no face from the collection, and the default family of the
//! backend (where it has system fonts) shapes the text differently from Inter. The variable face
//! is checked at weight 700: the collection makes an instance without a simulated bold, and its
//! text is wider than at 400, so the shaper of the backend applies the `wght` axis. Where the
//! backend reports the variations of a typeface, the axis value is part of the evidence.

use ferroui_base::media::fonts::IFontCollection;
use ferroui_base::media::text_formatting::TextShaperOptions;
use ferroui_base::media::{FontSimulations, FontStretch, FontStyle, FontWeight, GlyphTypeface};
use ferroui_base::platform::{IFontManagerImpl, ITextShaperImpl};
use ferroui_base::utilities::ReadOnlyMemory;
use ferroui_base::FerroLocator;
use ferroui_fonts_web::core::woff2::testing::{encode_woff2, stored_brotli, EncodeOptions};
use ferroui_fonts_web::{FontFetchError, FontFetchResult, IFontFaceFetcher, WebFontCollection};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub const INTER: &[u8] = include_bytes!("../../src/FerroUI.Rendering.Contracts/test_assets/fonts/Inter-Regular.ttf");
pub const INTER_VARIABLE: &[u8] = include_bytes!("../../src/FerroUI.Rendering.Contracts/test_assets/fonts/InterVariable.ttf");
const TEXT: &str = "Hamburgefonstiv 0123";
const SIZE: f64 = 16.0;

/// One check of a backend.
pub struct Outcome {
    pub check: &'static str,
    pub passed: bool,
    pub evidence: String,
}

type Completion = Box<dyn FnOnce(FontFetchResult)>;

/// Answers the fetches of the collection from the fonts in memory, when the check says so.
struct Fetcher {
    files: HashMap<&'static str, Vec<u8>>,
    pending: RefCell<Vec<(String, Completion)>>,
}

impl IFontFaceFetcher for Fetcher {
    fn fetch(&self, url: &str, completion: Completion) {
        self.pending.borrow_mut().push((url.to_owned(), completion));
    }
}

/// The glyphs and the total advance of the text in a typeface.
#[derive(Debug, PartialEq)]
struct Shaped {
    glyphs: Vec<u16>,
    advance: f64,
}

fn shape(shaper: &dyn ITextShaperImpl, typeface: &Rc<GlyphTypeface>) -> Shaped {
    let options = TextShaperOptions::with_all(typeface.clone(), SIZE, 0, None, 0.0, 0.0, None);
    let text = ReadOnlyMemory::from_vec(TEXT.encode_utf16().collect());
    let buffer = shaper.shape_text(&text, &options);
    let infos = buffer.glyph_infos();
    Shaped { glyphs: infos.iter().map(|info| info.glyph_index).collect(), advance: infos.iter().map(|info| info.glyph_advance).sum() }
}

fn same(a: &Shaped, b: &Shaped) -> bool {
    a.glyphs == b.glyphs && (a.advance - b.advance).abs() < 0.01
}

fn weight_axis(typeface: &GlyphTypeface) -> Option<f64> {
    let wght = u32::from_be_bytes(*b"wght");
    typeface.platform_typeface().variation_settings().variations().iter().find(|axis| axis.tag.value() == wght).map(|axis| axis.value)
}

/// Runs the check on the backend of `font_manager`, shaping with `shaper` (bound as the shaper of
/// the thread, as an application binds it).
pub fn run(font_manager: Rc<dyn IFontManagerImpl>, shaper: Rc<dyn ITextShaperImpl>) -> Vec<Outcome> {
    FerroLocator::current_mutable().bind::<dyn ITextShaperImpl>().to_constant(shaper.clone());
    let woff2 = encode_woff2(INTER, EncodeOptions { transform_glyf: true, transform_hmtx: true }, &stored_brotli);
    let fetcher = Rc::new(Fetcher {
        files: HashMap::from([("inter.woff2", woff2), ("inter.ttf", INTER.to_vec()), ("inter-variable.ttf", INTER_VARIABLE.to_vec())]),
        pending: RefCell::default(),
    });
    let collection = WebFontCollection::with_parts(font_manager.clone(), Some(fetcher.clone()), Box::new(|| 1000));
    collection.add_style_sheet(
        "@font-face { font-family: WebWoff2; src: url(inter.woff2) format(woff2) }
         @font-face { font-family: WebVariable; src: url(inter-variable.ttf); font-weight: 100 900 }
         @font-face { font-family: WebFallback; src: url(missing.ttf), url(inter.ttf) }",
    );
    let lookup = |family: &str, weight: FontWeight| {
        collection.try_get_glyph_typeface(family, FontStyle::Normal, weight, FontStretch::Normal)
    };
    let requests = [
        ("WebWoff2", FontWeight::Normal),
        ("WebVariable", FontWeight::Normal),
        ("WebVariable", FontWeight::Bold),
        ("WebFallback", FontWeight::Normal),
    ];
    // Ask for the faces and answer their fetches until none is pending (the fallback fetches its
    // second source after the first failed).
    for _ in 0..6 {
        for (family, weight) in requests {
            let _ = lookup(family, weight);
        }
        let pending: Vec<_> = fetcher.pending.borrow_mut().drain(..).collect();
        if pending.is_empty() {
            break;
        }
        for (url, completion) in pending {
            completion(fetcher.files.get(url.as_str()).cloned().ok_or(FontFetchError::NotFound));
        }
        collection.run_pending_work();
    }

    let reference = font_manager
        .try_create_glyph_typeface_from_stream(&mut std::io::Cursor::new(INTER), FontSimulations::None)
        .and_then(|typeface| GlyphTypeface::try_create(typeface, FontSimulations::None));
    let default_family = font_manager.get_default_font_family_name();
    let control = font_manager
        .try_create_glyph_typeface(&default_family, FontStyle::Normal, FontWeight::Normal, FontStretch::Normal)
        .and_then(|typeface| GlyphTypeface::try_create(typeface, FontSimulations::None));
    let Some(reference) = reference else {
        return vec![Outcome { check: "reference", passed: false, evidence: "the backend made no typeface of Inter".into() }];
    };
    let inter = shape(&*shaper, &reference);
    let mut outcomes = Vec::new();

    for (check, family) in [("WOFF2 face", "WebWoff2"), ("fallback to the second source", "WebFallback")] {
        let outcome = match lookup(family, FontWeight::Normal) {
            Some(typeface) => {
                let shaped = shape(&*shaper, &typeface);
                Outcome {
                    check,
                    passed: typeface.family_name().contains("Inter") && same(&shaped, &inter),
                    evidence: format!(
                        "{family}: face '{}', {} glyphs, advance {:.2} (Inter directly: {:.2})",
                        typeface.family_name(),
                        shaped.glyphs.len(),
                        shaped.advance,
                        inter.advance
                    ),
                }
            }
            None => Outcome { check, passed: false, evidence: format!("{family}: no face was found") },
        };
        outcomes.push(outcome);
    }

    outcomes.push(match (lookup("WebVariable", FontWeight::Normal), lookup("WebVariable", FontWeight::Bold)) {
        (Some(regular), Some(bold)) => {
            let (regular_text, bold_text) = (shape(&*shaper, &regular), shape(&*shaper, &bold));
            let axis = weight_axis(&bold);
            Outcome {
                check: "variable face",
                passed: bold.family_name().contains("Inter")
                    && bold.font_simulations() == FontSimulations::None
                    && matches!(axis, None | Some(700.0))
                    && bold_text.advance > regular_text.advance,
                evidence: format!(
                    "WebVariable: face '{}', simulations {:?}, wght reported {axis:?}, advance at 400 {:.2}, at 700 {:.2}",
                    bold.family_name(),
                    bold.font_simulations(),
                    regular_text.advance,
                    bold_text.advance
                ),
            }
        }
        _ => Outcome { check: "variable face", passed: false, evidence: "WebVariable: no face was found".into() },
    });

    // The control text: a family no style sheet declares gets no face from the collection (the
    // faces above came from the declarations), and the default family of the backend, where it has
    // one, shapes the text differently. A module in the browser has no system fonts: an application
    // there gives its default family through the font manager options.
    let undeclared = lookup("NotAWebFont", FontWeight::Normal);
    outcomes.push(match control {
        Some(control) => {
            let shaped = shape(&*shaper, &control);
            Outcome {
                check: "control text without a web font",
                passed: undeclared.is_none() && !control.family_name().contains("Inter") && !same(&shaped, &inter),
                evidence: format!(
                    "undeclared family: {}; default family '{default_family}': face '{}', advance {:.2} (Inter: {:.2})",
                    if undeclared.is_none() { "no face" } else { "a face" },
                    control.family_name(),
                    shaped.advance,
                    inter.advance
                ),
            }
        }
        None => Outcome {
            check: "control text without a web font",
            passed: undeclared.is_none(),
            evidence: format!(
                "undeclared family: {}; the backend has no system font (default family '{default_family}')",
                if undeclared.is_none() { "no face" } else { "a face" }
            ),
        },
    });
    outcomes
}

/// The outcomes as lines: `WEBFONTS <backend> PASS|FAIL <check>: <evidence>`.
pub fn report(backend: &str, outcomes: &[Outcome]) -> String {
    outcomes
        .iter()
        .map(|outcome| {
            format!("WEBFONTS {backend} {} {}: {}\n", if outcome.passed { "PASS" } else { "FAIL" }, outcome.check, outcome.evidence)
        })
        .collect()
}

/// The check on the ProGPU backend, with the ProGPU text shaper.
#[cfg(feature = "progpu")]
pub fn run_progpu() -> Vec<Outcome> {
    run(Rc::new(ferroui_progpu::ProGpuFontManager::new()), Rc::new(ferroui_progpu::ProGpuTextShaper::new()))
}

/// The check on the Skia backend, with the HarfBuzz shaper.
#[cfg(feature = "skia")]
pub fn run_skia() -> Vec<Outcome> {
    run(Rc::new(ferroui_skia::FontManagerImpl::new()), Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new()))
}

/// The check on the Vello backend, with the HarfBuzz shaper.
#[cfg(feature = "vello")]
pub fn run_vello() -> Vec<Outcome> {
    run(Rc::new(ferroui_vello::FontManagerImpl::new()), Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new()))
}

/// The check on the Direct2D backend, with the DirectWrite shaper.
#[cfg(all(windows, feature = "direct2d"))]
pub fn run_direct2d() -> Vec<Outcome> {
    run(Rc::new(ferroui_direct2d::Direct2DFontManager::default()), Rc::new(ferroui_direct2d::DirectWriteTextShaper))
}

// A test per backend feature: without one, the crate has no test.
#[cfg(all(test, any(feature = "progpu", feature = "skia", feature = "vello", all(windows, feature = "direct2d"))))]
mod tests {
    use super::*;

    fn check(backend: &str, outcomes: Vec<Outcome>) {
        let text = report(backend, &outcomes);
        println!("{text}");
        assert!(outcomes.iter().all(|outcome| outcome.passed), "{text}");
    }

    #[cfg(feature = "progpu")]
    #[test]
    fn progpu_draws_the_declared_web_fonts() {
        check("progpu", run_progpu());
    }

    #[cfg(feature = "skia")]
    #[test]
    fn skia_draws_the_declared_web_fonts() {
        check("skia", run_skia());
    }

    #[cfg(feature = "vello")]
    #[test]
    fn vello_draws_the_declared_web_fonts() {
        check("vello", run_vello());
    }

    #[cfg(all(windows, feature = "direct2d"))]
    #[test]
    fn direct2d_draws_the_declared_web_fonts() {
        check("direct2d", run_direct2d());
    }
}
