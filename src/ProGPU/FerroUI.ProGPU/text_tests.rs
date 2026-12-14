//! The text services of the backend: the font manager over the catalog of the engine, the
//! typeface, the shaper of the engine and the glyph run. The shaper of the engine is checked
//! against the HarfBuzz shaper over the same fonts.

use crate::font::FontCatalog;
use crate::{
    DirectOpenTypeTextShaper, ProGpuFontManager, ProGpuGlyphRun, ProGpuPlatformRenderInterface, ProGpuTextShaper,
    ProGpuTypeface,
};
use ferroui_base::media::text_formatting::{GlyphInfo, TextShaperOptions};
use ferroui_base::media::{FontSimulations, FontStretch, FontStyle, FontWeight, GlyphRun, GlyphTypeface, IPlatformTypeface};
use ferroui_base::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use ferroui_base::utilities::ReadOnlyMemory;
use ferroui_base::{FerroLocator, Point};
use std::rc::Rc;

macro_rules! font {
    ($folder:literal, $file:literal) => {
        include_bytes!(concat!("../../Skia/FerroUI.Skia/test_assets/", $folder, "/", $file)) as &[u8]
    };
}

const INTER: &[u8] = font!("assets", "Inter-Regular.ttf");
const INTER_BOLD: &[u8] = font!("assets", "Inter-Bold.ttf");
const INTER_VARIABLE: &[u8] = font!("assets", "InterVariable.ttf");
const NOTO_SANS_ARABIC: &[u8] = font!("assets", "NotoSansArabic-Regular.ttf");
const NOTO_SANS_HEBREW: &[u8] = font!("assets", "NotoSansHebrew-Regular.ttf");
const NOTO_SANS_JP: &[u8] = font!("fonts", "NotoSansJP-Subset.ttf");

#[derive(Clone, Copy)]
enum Shaper {
    Engine,
    DirectOt,
    HarfBuzz,
}

/// Runs `f` with a text shaper registered: the services are those of `f` only.
fn with_shaper<R>(shaper: Shaper, f: impl FnOnce(&dyn ITextShaperImpl) -> R) -> R {
    let scope = FerroLocator::enter_scope();
    let text_shaper: Rc<dyn ITextShaperImpl> = match shaper {
        Shaper::Engine => Rc::new(ProGpuTextShaper::new()),
        Shaper::DirectOt => Rc::new(DirectOpenTypeTextShaper::new()),
        Shaper::HarfBuzz => Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new()),
    };
    FerroLocator::current_mutable().bind::<dyn ITextShaperImpl>().to_constant(text_shaper.clone());
    let result = f(&*text_shaper);
    scope.dispose();
    result
}

fn typeface_of(font: &[u8]) -> Rc<dyn IPlatformTypeface> {
    ProGpuFontManager::new().try_create_glyph_typeface_from_stream(&mut &font[..], FontSimulations::None).expect("the font is read")
}

fn glyph_typeface_of(font: &[u8]) -> Rc<GlyphTypeface> {
    GlyphTypeface::new(typeface_of(font), FontSimulations::None).expect("the tables of the font are read")
}

/// The glyphs of `text` in `font` at `size`, by a shaper.
fn shape(shaper: Shaper, font: &[u8], text: &str, size: f64, bidi_level: i8) -> Vec<GlyphInfo> {
    with_shaper(shaper, |text_shaper| {
        let glyph_typeface = glyph_typeface_of(font);
        let units: Vec<u16> = text.encode_utf16().collect();
        let options = TextShaperOptions::with_all(glyph_typeface.clone(), size, bidi_level, None, 0.0, 0.0, None);
        let buffer = text_shaper.shape_text(&ReadOnlyMemory::from_vec(units), &options);
        let glyphs = buffer.glyph_infos().to_vec();
        glyph_typeface.dispose();
        glyphs
    })
}

/// The two shapers give the same glyphs, clusters, advances and offsets.
fn assert_shapers_agree(font: &[u8], text: &str, bidi_level: i8) -> Vec<GlyphInfo> {
    let engine = shape(Shaper::Engine, font, text, 20.0, bidi_level);
    let harfbuzz = shape(Shaper::HarfBuzz, font, text, 20.0, bidi_level);
    let describe = |glyphs: &[GlyphInfo]| {
        glyphs
            .iter()
            .map(|glyph| format!("{}@{} +{:.3} ({:.3},{:.3})", glyph.glyph_index, glyph.glyph_cluster, glyph.glyph_advance, glyph.glyph_offset.x, glyph.glyph_offset.y))
            .collect::<Vec<_>>()
            .join(" | ")
    };
    assert_eq!(engine.len(), harfbuzz.len(), "{text:?}\n engine   {}\n harfbuzz {}", describe(&engine), describe(&harfbuzz));
    for (index, (ours, theirs)) in engine.iter().zip(&harfbuzz).enumerate() {
        let same = ours.glyph_index == theirs.glyph_index
            && ours.glyph_cluster == theirs.glyph_cluster
            && (ours.glyph_advance - theirs.glyph_advance).abs() < 0.011
            && (ours.glyph_offset.x - theirs.glyph_offset.x).abs() < 0.011
            && (ours.glyph_offset.y - theirs.glyph_offset.y).abs() < 0.011;
        assert!(same, "{text:?} glyph {index}\n engine   {}\n harfbuzz {}", describe(&engine), describe(&harfbuzz));
    }
    engine
}

#[test]
fn the_font_manager_lists_and_matches_the_fonts_of_the_system() {
    if FontCatalog::system().is_none_or(|catalog| catalog.face_count() == 0) {
        eprintln!("skipped: the system has no fonts the catalog of the engine finds");
        return;
    }
    let manager = ProGpuFontManager::new();
    let default_family = manager.get_default_font_family_name();
    assert!(!default_family.is_empty());
    let families = manager.get_installed_font_family_names(false);
    assert!(families.contains(&default_family), "{default_family} is installed");
    assert!(families.windows(2).all(|pair| pair[0] < pair[1]), "the families are sorted and unique");

    let regular = manager.try_create_glyph_typeface(&default_family, FontStyle::Normal, FontWeight::Normal, FontStretch::Normal).expect("the default family has a face");
    assert_eq!(regular.family_name(), default_family);
    assert_eq!(regular.font_simulations(), FontSimulations::None);
    assert!(GlyphTypeface::new(regular.clone(), FontSimulations::None).is_ok(), "the base library reads the tables of a system face");

    // A bold of the family is a bold face, a bold instance or a simulated bold.
    let bold = manager.try_create_glyph_typeface(&default_family, FontStyle::Normal, FontWeight::Bold, FontStretch::Normal).expect("the default family answers a bold");
    assert!(bold.weight().0 >= 600 || bold.font_simulations().contains(FontSimulations::Bold));

    assert!(manager.try_create_glyph_typeface("No Such Family 3f9a", FontStyle::Normal, FontWeight::Normal, FontStretch::Normal).is_none());
    assert!(manager.try_get_family_typefaces("No Such Family 3f9a").is_none());
    let typefaces = manager.try_get_family_typefaces(&default_family).expect("the default family has typefaces");
    assert!(!typefaces.is_empty());

    // A character of another script comes from a face that has it.
    let fallback = manager
        .try_match_character(0x4E2D, FontStyle::Normal, FontWeight::Normal, FontStretch::Normal, Some(&default_family), None)
        .expect("a system font has a common Han character");
    let glyph_typeface = GlyphTypeface::new(fallback, FontSimulations::None).expect("the tables of the fallback are read");
    assert_ne!(glyph_typeface.character_to_glyph_map().get_glyph(0x4E2D), 0);
}

#[test]
fn a_typeface_of_font_bytes_serves_its_names_style_tables_and_stream() {
    let regular = typeface_of(INTER);
    assert_eq!(regular.family_name(), "Inter");
    assert_eq!(regular.weight(), FontWeight::Normal);
    assert_eq!(regular.style(), FontStyle::Normal);
    assert_eq!(regular.stretch(), FontStretch::Normal);
    let bold = typeface_of(INTER_BOLD);
    assert_eq!(bold.weight(), FontWeight::Bold);

    let head = regular.try_get_table(ferroui_base::media::fonts::OpenTypeTag::parse("head")).expect("the head table");
    assert_eq!(head.len(), 54);
    assert!(regular.try_get_table(ferroui_base::media::fonts::OpenTypeTag::parse("zzzz")).is_none());
    let mut bytes = Vec::new();
    regular.try_get_stream().expect("the stream of the font").read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, INTER);

    let manager = ProGpuFontManager::new();
    assert!(manager.try_create_glyph_typeface_from_stream(&mut &[0u8; 64][..], FontSimulations::None).is_none(), "bytes that are no font");
    let simulated = manager.try_create_glyph_typeface_from_stream(&mut &INTER[..], FontSimulations::Bold | FontSimulations::Oblique).unwrap();
    assert_eq!(simulated.font_simulations(), FontSimulations::Bold | FontSimulations::Oblique);

    let glyph_typeface = glyph_typeface_of(INTER);
    assert_eq!(glyph_typeface.metrics().design_em_height, 2816);
    assert_ne!(glyph_typeface.character_to_glyph_map().get_glyph('A' as i32), 0);
}

#[test]
fn the_shaper_of_the_engine_agrees_with_harfbuzz_on_latin_text() {
    let glyphs = assert_shapers_agree(INTER, "Hello, World! AVATAR To fi 1/2", 0);
    assert!(glyphs.iter().all(|glyph| glyph.glyph_index != 0));
    assert!(glyphs.windows(2).all(|pair| pair[0].glyph_cluster <= pair[1].glyph_cluster));
    assert_shapers_agree(INTER_BOLD, "Bold text, kerned: AVA Ty", 0);
    // Marks that combine and marks that attach.
    assert_shapers_agree(INTER, "re\u{301}sume\u{301} a\u{308}o\u{303}", 0);
    // Characters outside the basic plane keep their clusters in UTF-16 units.
    assert_shapers_agree(INTER, "a\u{1F600}b", 0);
}

#[test]
fn the_shaper_of_the_engine_agrees_with_harfbuzz_on_other_scripts() {
    // Arabic joins and is shaped right to left: the glyphs come in visual order.
    let arabic = assert_shapers_agree(NOTO_SANS_ARABIC, "\u{627}\u{644}\u{633}\u{644}\u{627}\u{645} \u{639}\u{644}\u{64A}\u{643}\u{645}", 1);
    assert!(arabic.first().unwrap().glyph_cluster > arabic.last().unwrap().glyph_cluster, "the first glyph is the last character");
    // With marks above and below.
    assert_shapers_agree(NOTO_SANS_ARABIC, "\u{628}\u{64E}\u{62D}\u{652}\u{631}\u{650}", 1);
    assert_shapers_agree(NOTO_SANS_HEBREW, "\u{5E9}\u{5C1}\u{5B8}\u{5DC}\u{5D5}\u{5B9}\u{5DD} \u{5E2}\u{5D5}\u{5DC}\u{5DD}", 1);
    assert_shapers_agree(NOTO_SANS_JP, "\u{65E5}\u{672C}\u{8A9E}\u{306E}\u{30C6}\u{30AD}\u{30B9}\u{30C8}", 0);
}

#[test]
fn the_shaper_shapes_line_breaks_and_tabs_as_the_layout_expects() {
    // A trailing line break shapes to nothing wide; a pair is one cluster.
    for shaper in [Shaper::Engine, Shaper::HarfBuzz] {
        let glyphs = shape(shaper, INTER, "ab\r\n", 20.0, 0);
        assert_eq!(glyphs[0].glyph_cluster, 0);
        assert_eq!(glyphs[1].glyph_cluster, 1);
        assert!(glyphs[2..].iter().all(|glyph| glyph.glyph_cluster == 2 && glyph.glyph_advance == 0.0), "the break is the cluster of its first character");
        let single = shape(shaper, INTER, "ab\n", 20.0, 0);
        assert_eq!(single.len(), 3);
        assert_eq!(single[2].glyph_advance, 0.0);
    }
    assert_shapers_agree(INTER, "a\tb", 0);
    assert!(shape(Shaper::Engine, INTER, "", 20.0, 0).is_empty());
    // The clusters of the engine are whole graphemes: a joiner in a text belongs to the cluster
    // before it and is drawn as nothing. (The reference shaper keeps it a cluster of its own.)
    let joined = shape(Shaper::Engine, INTER, "a\u{200C}b", 20.0, 0);
    assert_eq!(joined.iter().map(|glyph| glyph.glyph_cluster).collect::<Vec<_>>(), [0, 0, 2]);
    assert_eq!(joined[1].glyph_advance, 0.0);
}

#[test]
fn the_shaper_shapes_a_part_of_a_text_with_its_surroundings() {
    // The middle letters of an Arabic word, shaped alone as a slice of the word, join to the
    // letters around them; shaped as a text of their own they do not.
    let word: Vec<u16> = "\u{633}\u{644}\u{633}\u{644}\u{633}".encode_utf16().collect();
    let shape_slice = |shaper: Shaper| {
        with_shaper(shaper, |text_shaper| {
            let glyph_typeface = glyph_typeface_of(NOTO_SANS_ARABIC);
            let options = TextShaperOptions::with_all(glyph_typeface.clone(), 20.0, 1, None, 0.0, 0.0, None);
            let whole = ReadOnlyMemory::from_vec(word.clone());
            let buffer = text_shaper.shape_text(&whole.slice(1, 3), &options);
            let glyphs = buffer.glyph_infos().to_vec();
            glyph_typeface.dispose();
            glyphs
        })
    };
    let engine = shape_slice(Shaper::Engine);
    let harfbuzz = shape_slice(Shaper::HarfBuzz);
    let ids = |glyphs: &[GlyphInfo]| glyphs.iter().map(|glyph| (glyph.glyph_index, glyph.glyph_cluster)).collect::<Vec<_>>();
    assert_eq!(ids(&engine), ids(&harfbuzz));
    let alone = shape(Shaper::Engine, NOTO_SANS_ARABIC, "\u{644}\u{633}\u{644}", 20.0, 1);
    assert_ne!(ids(&engine), ids(&alone), "the slice joins to its surroundings");
}

#[test]
fn a_variable_face_is_shaped_at_its_instance() {
    let manager = ProGpuFontManager::new();
    let regular = manager.try_create_glyph_typeface_from_stream(&mut &INTER_VARIABLE[..], FontSimulations::None).unwrap();
    let typeface = ProGpuTypeface::try_get(&*regular).unwrap();
    assert!(typeface.face().axis_count() > 0);
    assert!(typeface.coordinates().is_empty(), "a face of bytes is its default instance");
}

#[test]
fn a_glyph_run_places_its_glyphs_and_its_geometry_is_their_outlines() {
    let interface = ProGpuPlatformRenderInterface::new();
    let glyph_typeface = glyph_typeface_of(INTER);
    let glyphs = shape(Shaper::Engine, INTER, "Hog", 32.0, 0);
    let origin = Point::new(10.0, 40.0);
    let run = interface.create_glyph_run(&glyph_typeface, 32.0, &glyphs, origin);
    assert_eq!(run.font_rendering_em_size(), 32.0);
    assert_eq!(run.baseline_origin(), origin);
    let ours = run.as_any().downcast_ref::<ProGpuGlyphRun>().unwrap();
    assert_eq!(ours.glyphs().len(), 3);
    assert_eq!(ours.glyphs()[0].x, 0.0);
    assert!((f64::from(ours.glyphs()[1].x) - glyphs[0].glyph_advance).abs() < 1e-4);

    // The outlines: above the baseline for the capital, below it for the descender, and all
    // inside the box of the run.
    let geometry_run = GlyphRun::new(glyph_typeface.clone(), 32.0, ReadOnlyMemory::from_vec("Hog".encode_utf16().collect()), glyphs.clone().into(), Some(origin), 0);
    let geometry = interface.build_glyph_run_geometry(&geometry_run);
    let ink = geometry.bounds();
    let width: f64 = glyphs.iter().map(|glyph| glyph.glyph_advance).sum();
    assert!(ink.x >= origin.x && ink.x + ink.width <= origin.x + width, "{ink:?} in the advances");
    assert!(ink.y < origin.y - 20.0 && ink.y > origin.y - 32.0, "the capital rises to its height: {ink:?}");
    assert!(ink.y + ink.height > origin.y + 4.0, "the descender goes below the baseline: {ink:?}");
    let bounds = run.bounds();
    assert!(bounds.x <= ink.x && bounds.y <= ink.y && bounds.x + bounds.width >= ink.x + ink.width && bounds.y + bounds.height >= ink.y + ink.height, "{bounds:?} holds {ink:?}");
    // A point in the stem of the capital is in the fill; a point in its counter is not.
    let stem = Point::new(origin.x + 0.12 * 32.0, origin.y - 10.0);
    assert!(geometry.fill_contains(stem), "the stem of the capital is filled at {stem:?}");
    assert!(!geometry.fill_contains(Point::new(origin.x + 0.36 * 32.0, origin.y - 3.0)), "between the stems, under the bar, is empty");
}

#[test]
fn font_manager_caches_character_fallback_and_compact_shaper_handles_zwj_emoji() {
    // Regression for #1675: repeated character fallback reuses the cached typeface and shaping
    // large color emoji fonts uses a compact SFNT without dropping AAT/OpenType ligatures.
    let manager = ProGpuFontManager::new();
    let Some(first) = manager.try_match_character(0x1F600, FontStyle::Normal, FontWeight::Normal, FontStretch::Normal, None, None) else {
        return;
    };
    let second = manager
        .try_match_character(0x1F600, FontStyle::Normal, FontWeight::Normal, FontStretch::Normal, None, None)
        .expect("cached emoji typeface");
    assert!(Rc::ptr_eq(&first, &second), "try_match_character should reuse the cached typeface instance");

    let scope = FerroLocator::enter_scope();
    let shaper: Rc<dyn ITextShaperImpl> = Rc::new(ProGpuTextShaper::new());
    FerroLocator::current_mutable().bind::<dyn ITextShaperImpl>().to_constant(shaper.clone());
    let has_morx_without_gsub = ProGpuTypeface::try_get(&*first)
        .is_some_and(|tf| tf.face().table(u32::from_be_bytes(*b"morx")).is_some() && tf.face().table(u32::from_be_bytes(*b"GSUB")).is_none());
    let glyph_typeface = GlyphTypeface::new(first.clone(), FontSimulations::None).expect("emoji glyph typeface");
    let units: Vec<u16> = "👌🏻 👨‍👩‍👧‍👦".encode_utf16().collect();
    let options = TextShaperOptions::with_all(glyph_typeface.clone(), 16.0, 0, None, 0.0, 0.0, None);
    let shaped = shaper.shape_text(&ReadOnlyMemory::from_vec(units), &options);
    assert!(!shaped.glyph_infos().is_empty(), "compact shaping SFNT must still shape ZWJ and skin-tone emoji sequences");

    if has_morx_without_gsub {
        // Regression for #2297: AAT `morx`-only emoji fonts (such as Apple Color Emoji) must
        // collapse ZWJ, skin-tone, flag, and keycap sequences into single glyphs matching HarfBuzz.
        let sequences = ["👩\u{200D}💻", "👨\u{200D}👩\u{200D}👧\u{200D}👦", "👍🏽", "🇺🇸", "1\u{FE0F}\u{20E3}", "❤\u{FE0F}\u{200D}🔥", "🏳\u{FE0F}\u{200D}🌈"];
        let mut progpu_results = Vec::with_capacity(sequences.len());
        for seq in sequences {
            let seq_units: Vec<u16> = seq.encode_utf16().collect();
            let buf = shaper.shape_text(&ReadOnlyMemory::from_vec(seq_units), &options);
            let infos = buf.glyph_infos();
            assert_eq!(infos.len(), 1, "expected 1 AAT morx glyph for {seq:?}, got {infos:?}");
            assert_eq!(infos[0].glyph_cluster, 0, "expected cluster 0 for {seq:?}");
            progpu_results.push((infos[0].glyph_index, infos[0].glyph_cluster));
        }
        glyph_typeface.dispose();
        scope.dispose();

        let hb_scope = FerroLocator::enter_scope();
        let hb_shaper: Rc<dyn ITextShaperImpl> = Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new());
        FerroLocator::current_mutable().bind::<dyn ITextShaperImpl>().to_constant(hb_shaper.clone());
        let hb_gt = GlyphTypeface::new(first, FontSimulations::None).expect("emoji glyph typeface for HarfBuzz");
        let hb_options = TextShaperOptions::with_all(hb_gt.clone(), 16.0, 0, None, 0.0, 0.0, None);
        for (seq, expected) in sequences.iter().zip(progpu_results.iter()) {
            let seq_units: Vec<u16> = seq.encode_utf16().collect();
            let buf = hb_shaper.shape_text(&ReadOnlyMemory::from_vec(seq_units), &hb_options);
            let infos = buf.glyph_infos();
            assert_eq!(infos.len(), 1, "expected HarfBuzz to produce 1 glyph for {seq:?}");
            assert_eq!(*expected, (infos[0].glyph_index, infos[0].glyph_cluster), "AAT morx glyph mismatch vs HarfBuzz for {seq:?}");
        }
        hb_gt.dispose();
        hb_scope.dispose();
    } else {
        glyph_typeface.dispose();
        scope.dispose();
    }

    // Regression for RTL visual-order `morx` subtables (e.g. macOS Geeza Pro Arabic):
    // verify `العربية` matches HarfBuzz glyph-for-glyph on RTL bidi level 1.
    if let Some(arabic_tf) = manager.try_match_character(0x0639, FontStyle::Normal, FontWeight::Normal, FontStretch::Normal, None, None) {
        let arabic_morx_only = ProGpuTypeface::try_get(&*arabic_tf)
            .is_some_and(|tf| tf.face().table(u32::from_be_bytes(*b"morx")).is_some() && tf.face().table(u32::from_be_bytes(*b"GSUB")).is_none());
        if arabic_morx_only {
            let word = "العربية";
            let word_units: Vec<u16> = word.encode_utf16().collect();
            let progpu_ids = {
                let s = FerroLocator::enter_scope();
                let shaper: Rc<dyn ITextShaperImpl> = Rc::new(ProGpuTextShaper::new());
                FerroLocator::current_mutable().bind::<dyn ITextShaperImpl>().to_constant(shaper.clone());
                let gt = GlyphTypeface::new(arabic_tf.clone(), FontSimulations::None).expect("arabic glyph typeface");
                let opts = TextShaperOptions::with_all(gt.clone(), 20.0, 1, None, 0.0, 0.0, None);
                let ids: Vec<(u16, i32)> = shaper
                    .shape_text(&ReadOnlyMemory::from_vec(word_units.clone()), &opts)
                    .glyph_infos()
                    .iter()
                    .map(|g| (g.glyph_index, g.glyph_cluster))
                    .collect();
                gt.dispose();
                s.dispose();
                ids
            };
            let hb_ids = {
                let s = FerroLocator::enter_scope();
                let shaper: Rc<dyn ITextShaperImpl> = Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new());
                FerroLocator::current_mutable().bind::<dyn ITextShaperImpl>().to_constant(shaper.clone());
                let gt = GlyphTypeface::new(arabic_tf, FontSimulations::None).expect("arabic glyph typeface for HarfBuzz");
                let opts = TextShaperOptions::with_all(gt.clone(), 20.0, 1, None, 0.0, 0.0, None);
                let ids: Vec<(u16, i32)> = shaper
                    .shape_text(&ReadOnlyMemory::from_vec(word_units), &opts)
                    .glyph_infos()
                    .iter()
                    .map(|g| (g.glyph_index, g.glyph_cluster))
                    .collect();
                gt.dispose();
                s.dispose();
                ids
            };
            assert_eq!(progpu_ids, hb_ids, "RTL AAT morx shaping for {word:?} must match HarfBuzz");
        }
    }
}

#[test]
fn direct_open_type_shaper_agrees_with_harfbuzz_and_progpu_across_corpus() {
    DirectOpenTypeTextShaper::reset_stats();
    let samples = [
        ("Hello World!", 0i8),
        ("AVATAR WAVE To Yo LT Va Te AW AV YA", 0),
        ("123,456.78 ms (94.2%)", 0),
        ("by Ada Lovelace · #rust", 0),
        ("office fjord efficient flow affiliate fi fl ff ffi ffl", 0),
        ("Łódź Zürich Café naïve résumé €12.50", 0),
        ("Card #42 — 60.0 fps · +14.2%", 0),
        ("0123456789 ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz", 0),
    ];

    for font_bytes in [INTER, INTER_BOLD] {
        for &(text, bidi) in &samples {
            let direct = shape(Shaper::DirectOt, font_bytes, text, 20.0, bidi);
            let progpu = shape(Shaper::Engine, font_bytes, text, 20.0, bidi);
            let hb = shape(Shaper::HarfBuzz, font_bytes, text, 20.0, bidi);
            assert_eq!(direct.len(), progpu.len(), "direct vs progpu len mismatch on {text:?}");
            assert_eq!(direct.len(), hb.len(), "direct vs hb len mismatch on {text:?}");
            for (i, ((d, p), h)) in direct.iter().zip(&progpu).zip(&hb).enumerate() {
                assert_eq!(d.glyph_index, p.glyph_index, "glyph_id mismatch direct vs progpu at {i} on {text:?}");
                assert_eq!(d.glyph_cluster, p.glyph_cluster, "cluster mismatch direct vs progpu at {i} on {text:?}");
                assert!(
                    (d.glyph_advance - p.glyph_advance).abs() < 0.011,
                    "advance mismatch direct ({}) vs progpu ({}) at {i} on {text:?}",
                    d.glyph_advance,
                    p.glyph_advance
                );
                assert!(
                    (d.glyph_offset.x - p.glyph_offset.x).abs() < 0.011
                        && (d.glyph_offset.y - p.glyph_offset.y).abs() < 0.011,
                    "offset mismatch direct ({:?}) vs progpu ({:?}) at {i} on {text:?}",
                    d.glyph_offset,
                    p.glyph_offset
                );
                assert_eq!(d.glyph_index, h.glyph_index, "glyph_id mismatch direct vs hb at {i} on {text:?}");
                assert_eq!(d.glyph_cluster, h.glyph_cluster, "cluster mismatch direct vs hb at {i} on {text:?}");
                assert!(
                    (d.glyph_advance - h.glyph_advance).abs() < 0.011,
                    "advance mismatch direct ({}) vs hb ({}) at {i} on {text:?}",
                    d.glyph_advance,
                    h.glyph_advance
                );
            }
        }
    }

    // Complex scripts and variable fonts fall back seamlessly and still match HarfBuzz/ProGPU.
    for &(font_bytes, text, bidi) in &[
        (NOTO_SANS_ARABIC, "مرحبا بالعالم", 1i8),
        (NOTO_SANS_HEBREW, "שלום עולם", 1i8),
        (NOTO_SANS_JP, "日本語テキスト", 0i8),
        (INTER_VARIABLE, "AVATAR office 123.45", 0i8),
    ] {
        let direct = shape(Shaper::DirectOt, font_bytes, text, 20.0, bidi);
        let progpu = shape(Shaper::Engine, font_bytes, text, 20.0, bidi);
        assert_eq!(direct.len(), progpu.len(), "fallback len mismatch on {text:?}");
        for (i, (d, p)) in direct.iter().zip(&progpu).enumerate() {
            assert_eq!(d.glyph_index, p.glyph_index, "fallback glyph_id mismatch at {i} on {text:?}");
            assert_eq!(d.glyph_cluster, p.glyph_cluster, "fallback cluster mismatch at {i} on {text:?}");
            assert!((d.glyph_advance - p.glyph_advance).abs() < 0.011);
        }
    }

    let stats = DirectOpenTypeTextShaper::stats();
    if stats.direct_hits == 0 {
        let tf = typeface_of(INTER);
        let ptf = ProGpuTypeface::try_get(&*tf).expect("ProGpuTypeface");
        let ot = crate::direct_ot_shaper::DirectOtFace::build(ptf.face());
        panic!(
            "expected direct pure-Rust hits, got {stats:?}; ot_built={}, eligible={:?}, complex_len={:?}, complex_ascii={:?}, ligs={:?}, gpos={:?}, coords={:?}",
            ot.is_some(),
            ot.as_ref().map(|f| f.is_eligible()),
            ot.as_ref().map(|f| f.complex_count()),
            ot.as_ref().map(|f| f.complex_ascii_chars()),
            ot.as_ref().map(|f| f.ligature_lookup_count()),
            ot.as_ref().map(|f| f.gpos_lookup_count()),
            ptf.coordinates(),
        );
    }
    assert!(stats.kerns_applied > 0, "expected GPOS kerning hits, got {stats:?}");
    assert!(stats.fallback_hits >= 4, "expected complex-script/variable fallbacks, got {stats:?}");
}

#[test]
#[ignore = "microbenchmark: run with --release -- --ignored --nocapture"]
fn bench_text_shapers_head_to_head() {
    use progpu_native_sys::progpu::*;
    use std::time::Instant;

    let dynamic_plain_strings: Vec<String> = (0..4096)
        .map(|i| format!("Node #{i:04} | {:5.2} ms | AVATAR {:4} fps", (i as f64) * 0.03 + 1.25, 60 + (i % 60)))
        .collect();
    let dynamic_plain_refs: Vec<&str> = dynamic_plain_strings.iter().map(String::as_str).collect();
    let dynamic_calt_strings: Vec<String> = (0..4096)
        .map(|i| format!("Node #{i:04}: {:5.2} ms (60 fps)", (i as f64) * 0.03 + 1.25))
        .collect();
    let dynamic_calt_refs: Vec<&str> = dynamic_calt_strings.iter().map(String::as_str).collect();

    let corpora: &[(&str, &[&str])] = &[
        (
            "Plain ASCII UI (Gauntlet)",
            &[
                "94.2%",
                "Card #42 - Live Telemetry",
                "by Ada Lovelace",
                "123,456.78 ms",
                "Active Nodes: 1,024 / 2,048",
                "Status: Healthy (60.0 fps)",
                "Memory: 299.3 MB",
                "Latency p99: 8.42 ms",
            ],
        ),
        (
            "Kerning-Heavy Latin",
            &[
                "AVATAR WAVE To Yo LT Va Te",
                "AWESOME TYPEWRITER LAYOUT",
                "Valid Velocity Vector Value",
                "Typography & Kerning Pairs",
            ],
        ),
        (
            "Ligatures + Extended Latin",
            &[
                "office fjord efficient flow affiliate",
                "by Ada Lovelace · #rust — 60 fps",
                "Łódź Zürich Café naïve résumé €12.50",
                "diff offline buffer traffic waffle",
            ],
        ),
        ("Dynamic Plain (4k uniq)", &dynamic_plain_refs),
        ("Dynamic calt (4k uniq)", &dynamic_calt_refs),
    ];

    let iterations = 25_000usize;
    eprintln!("\n=== Text Shaper Head-to-Head Microbenchmark (Inter-Regular.ttf, {iterations} iterations/corpus) ===");
    eprintln!(
        "{:<28} | {:>12} | {:>12} | {:>12} | {:>12} | {:>12} | {:>12}",
        "Corpus", "C++ Full", "C++ FastCtx", "ProGPU(end)", "DirectOT(unc)", "DirectOT(end)", "HarfBuzz(end)"
    );
    eprintln!("{}", "-".repeat(118));

    // Create persistent native C++ context for raw C ABI comparison.
    let mut raw_ctx: *mut progpu_native_text_context = std::ptr::null_mut();
    let status = unsafe {
        progpu_native_text_context_create(
            PROGPU_NATIVE_ABI_VERSION,
            INTER.as_ptr(),
            INTER.len(),
            0,
            std::ptr::null(),
            0,
            &mut raw_ctx,
        )
    };
    assert_eq!(status, PROGPU_NATIVE_STATUS_SUCCESS);

    let bench_cpp_raw = |use_context: bool, strings: &[&str]| -> (f64, usize) {
        let scalar_runs: Vec<Vec<progpu_native_text_scalar>> = strings
            .iter()
            .map(|s| {
                s.chars()
                    .enumerate()
                    .map(|(i, c)| progpu_native_text_scalar {
                        code_point: c as u32,
                        input_index: i as u32,
                        input_length: 1,
                        canonical_combining_class: 0,
                        reserved: 0,
                        script: 0,
                    })
                    .collect()
            })
            .collect();
        let mut glyphs: Vec<progpu_native_text_shaping_glyph> = vec![unsafe { std::mem::zeroed() }; 256];
        let mut scratch: Vec<u8> = vec![0u8; 65536];
        // Warmup
        for run in &scalar_runs {
            let mut req: progpu_native_text_shape_request = unsafe { std::mem::zeroed() };
            req.struct_size = std::mem::size_of::<progpu_native_text_shape_request>() as u32;
            req.abi_version = PROGPU_NATIVE_ABI_VERSION;
            if !use_context {
                req.font_data = INTER.as_ptr();
                req.font_size = INTER.len();
            }
            req.input = run.as_ptr();
            req.input_count = run.len() as u32;
            req.direction = PROGPU_NATIVE_TEXT_DIRECTION_LEFT_TO_RIGHT;
            let mut reqs: progpu_native_text_shape_requirements = unsafe { std::mem::zeroed() };
            reqs.struct_size = std::mem::size_of::<progpu_native_text_shape_requirements>() as u32;
            let mut res: progpu_native_text_shape_result = unsafe { std::mem::zeroed() };
            res.struct_size = std::mem::size_of::<progpu_native_text_shape_result>() as u32;
            unsafe {
                if use_context {
                    progpu_native_text_context_get_shape_requirements(raw_ctx, &req, &mut reqs);
                    if scratch.len() < reqs.scratch_bytes as usize {
                        scratch.resize(reqs.scratch_bytes as usize, 0);
                    }
                    progpu_native_text_context_shape(
                        raw_ctx,
                        &req,
                        glyphs.as_mut_ptr(),
                        glyphs.len() as u32,
                        scratch.as_mut_ptr().cast(),
                        scratch.len(),
                        &mut res,
                    );
                } else {
                    progpu_native_text_get_shape_requirements(&req, &mut reqs);
                    if scratch.len() < reqs.scratch_bytes as usize {
                        scratch.resize(reqs.scratch_bytes as usize, 0);
                    }
                    progpu_native_text_shape(
                        &req,
                        glyphs.as_mut_ptr(),
                        glyphs.len() as u32,
                        scratch.as_mut_ptr().cast(),
                        scratch.len(),
                        &mut res,
                    );
                }
            }
        }
        let iters = if use_context { iterations } else { iterations / 10 };
        let start = Instant::now();
        let mut total_glyphs = 0usize;
        for iter in 0..iters {
            let run = &scalar_runs[iter % scalar_runs.len()];
            let mut req: progpu_native_text_shape_request = unsafe { std::mem::zeroed() };
            req.struct_size = std::mem::size_of::<progpu_native_text_shape_request>() as u32;
            req.abi_version = PROGPU_NATIVE_ABI_VERSION;
            if !use_context {
                req.font_data = INTER.as_ptr();
                req.font_size = INTER.len();
            }
            req.input = run.as_ptr();
            req.input_count = run.len() as u32;
            req.direction = PROGPU_NATIVE_TEXT_DIRECTION_LEFT_TO_RIGHT;
            let mut reqs: progpu_native_text_shape_requirements = unsafe { std::mem::zeroed() };
            reqs.struct_size = std::mem::size_of::<progpu_native_text_shape_requirements>() as u32;
            let mut res: progpu_native_text_shape_result = unsafe { std::mem::zeroed() };
            res.struct_size = std::mem::size_of::<progpu_native_text_shape_result>() as u32;
            unsafe {
                if use_context {
                    progpu_native_text_context_get_shape_requirements(raw_ctx, &req, &mut reqs);
                    progpu_native_text_context_shape(
                        raw_ctx,
                        &req,
                        glyphs.as_mut_ptr(),
                        glyphs.len() as u32,
                        scratch.as_mut_ptr().cast(),
                        scratch.len(),
                        &mut res,
                    );
                } else {
                    progpu_native_text_get_shape_requirements(&req, &mut reqs);
                    progpu_native_text_shape(
                        &req,
                        glyphs.as_mut_ptr(),
                        glyphs.len() as u32,
                        scratch.as_mut_ptr().cast(),
                        scratch.len(),
                        &mut res,
                    );
                }
            }
            total_glyphs += res.glyph_count as usize;
        }
        let ns_per_run = start.elapsed().as_nanos() as f64 / iters as f64;
        (ns_per_run, total_glyphs)
    };

    for &(label, strings) in corpora {
        let utf16_runs: Vec<ReadOnlyMemory<u16>> =
            strings.iter().map(|s| ReadOnlyMemory::from_vec(s.encode_utf16().collect())).collect();

        let (cpp_full_ns, _) = bench_cpp_raw(false, strings);
        let (cpp_fast_ns, _) = bench_cpp_raw(true, strings);

        let progpu_warm_ns = with_shaper(Shaper::Engine, |shaper| {
            let gt = glyph_typeface_of(INTER);
            let opts = TextShaperOptions::with_all(gt.clone(), 14.0, 0, None, 0.0, 0.0, None);
            for r in &utf16_runs {
                let _ = shaper.shape_text(r, &opts);
            }
            let start = Instant::now();
            let mut sink = 0usize;
            for i in 0..iterations {
                sink += shaper.shape_text(&utf16_runs[i % utf16_runs.len()], &opts).glyph_infos().len();
            }
            let ns = start.elapsed().as_nanos() as f64 / iterations as f64;
            assert!(sink > 0);
            gt.dispose();
            ns
        });

        let (direct_uncached_ns, direct_warm_ns) = with_shaper(Shaper::DirectOt, |_| {
            let direct = DirectOpenTypeTextShaper::new();
            let gt = glyph_typeface_of(INTER);
            let opts = TextShaperOptions::with_all(gt.clone(), 14.0, 0, None, 0.0, 0.0, None);
            for r in &utf16_runs {
                let _ = direct.shape_text_uncached(r, &opts);
            }
            let start = Instant::now();
            let mut sink = 0usize;
            for i in 0..iterations {
                sink += direct.shape_text_uncached(&utf16_runs[i % utf16_runs.len()], &opts).glyph_infos().len();
            }
            let unc_ns = start.elapsed().as_nanos() as f64 / iterations as f64;

            for r in &utf16_runs {
                let _ = direct.shape_text(r, &opts);
            }
            let start2 = Instant::now();
            for i in 0..iterations {
                sink += direct.shape_text(&utf16_runs[i % utf16_runs.len()], &opts).glyph_infos().len();
            }
            let wrm_ns = start2.elapsed().as_nanos() as f64 / iterations as f64;
            assert!(sink > 0);
            gt.dispose();
            (unc_ns, wrm_ns)
        });

        let hb_warm_ns = with_shaper(Shaper::HarfBuzz, |shaper| {
            let gt = glyph_typeface_of(INTER);
            let opts = TextShaperOptions::with_all(gt.clone(), 14.0, 0, None, 0.0, 0.0, None);
            for r in &utf16_runs {
                let _ = shaper.shape_text(r, &opts);
            }
            let start = Instant::now();
            let mut sink = 0usize;
            for i in 0..iterations {
                sink += shaper.shape_text(&utf16_runs[i % utf16_runs.len()], &opts).glyph_infos().len();
            }
            let ns = start.elapsed().as_nanos() as f64 / iterations as f64;
            assert!(sink > 0);
            gt.dispose();
            ns
        });

        eprintln!(
            "{:<28} | {:>9.1} ns | {:>9.1} ns | {:>9.1} ns | {:>9.1} ns | {:>9.1} ns | {:>9.1} ns",
            label, cpp_full_ns, cpp_fast_ns, progpu_warm_ns, direct_uncached_ns, direct_warm_ns, hb_warm_ns
        );
    }

    unsafe { progpu_native_text_context_destroy(raw_ctx) };
}
