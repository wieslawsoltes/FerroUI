//! Port of upstream's run cache tests onto the test harness. The two tests
//! that go through `TextLayout` are in `text_layout_tests.rs`.

use std::rc::Rc;

use crate::media::text_formatting::shaped_buffer::GLYPH_STORAGES;
use crate::media::text_formatting::testing::{
    line_text, paragraph_properties, paragraph_properties_with, run_properties, utf16, SingleBufferTextSource,
    TextTestScope,
};
use crate::media::text_formatting::{
    FormattedTextSource, GenericTextParagraphProperties, GenericTextRunProperties, ITextSource, ShapedTextRun,
    TextFormatter, TextLayout, TextLine, TextLineBreak, TextParagraphProperties, TextRunCache, TextRunProperties,
};
use crate::media::text_formatting::text_formatter_impl::LINES_FORMATTED;
use crate::media::immutable::ImmutableSolidColorBrush;
use crate::media::{BaselineAlignment, FlowDirection, IBrush, TextAlignment, TextTrimming, TextWrapping, Typeface};
use crate::utilities::ValueSpan;

fn default_properties() -> Rc<dyn TextRunProperties> {
    run_properties(12.0)
}

fn format_line(
    text_source: &dyn ITextSource,
    first_text_source_index: i32,
    paragraph_width: f64,
    paragraph_properties: &Rc<dyn TextParagraphProperties>,
    cache: Option<&TextRunCache>,
) -> Rc<dyn TextLine> {
    <dyn TextFormatter>::current()
        .format_line_with_cache(text_source, first_text_source_index, paragraph_width, paragraph_properties, None, cache)
        .expect("a line")
}

fn format_all_lines(
    text_source: &dyn ITextSource,
    text_length: i32,
    paragraph_width: f64,
    paragraph_properties: &Rc<dyn TextParagraphProperties>,
    cache: Option<&TextRunCache>,
) -> Vec<Rc<dyn TextLine>> {
    let formatter = <dyn TextFormatter>::current();

    let mut lines: Vec<Rc<dyn TextLine>> = Vec::new();
    let mut current_position = 0;
    let mut previous_line_break: Option<Rc<TextLineBreak>> = None;

    while current_position < text_length {
        let Some(line) = formatter.format_line_with_cache(
            text_source,
            current_position,
            paragraph_width,
            paragraph_properties,
            previous_line_break.as_ref(),
            cache,
        ) else {
            break;
        };

        current_position += line.length();
        previous_line_break = line.text_line_break();
        lines.push(line);
    }

    lines
}

fn assert_same_glyphs(expected: &dyn TextLine, actual: &dyn TextLine) {
    assert_eq!(actual.length(), expected.length());

    let expected_runs = expected.text_runs();
    let actual_runs = actual.text_runs();

    assert_eq!(actual_runs.len(), expected_runs.len());

    for (expected_run, actual_run) in expected_runs.iter().zip(actual_runs.iter()) {
        let (Some(expected_run), Some(actual_run)) =
            (expected_run.downcast_ref::<ShapedTextRun>(), actual_run.downcast_ref::<ShapedTextRun>())
        else {
            continue;
        };

        assert_eq!(actual_run.bidi_level(), expected_run.bidi_level());

        let expected_clusters: Vec<i32> =
            expected_run.shaped_buffer().glyph_infos().iter().map(|glyph| glyph.glyph_cluster).collect();
        let actual_clusters: Vec<i32> =
            actual_run.shaped_buffer().glyph_infos().iter().map(|glyph| glyph.glyph_cluster).collect();

        assert!(!expected_clusters.is_empty());
        assert_eq!(actual_clusters, expected_clusters);

        if !expected_run.shaped_buffer().is_left_to_right() && expected_clusters.len() > 1 {
            // For right to left runs the shaper produces glyphs in descending cluster order.
            assert!(expected_clusters[0] >= expected_clusters[expected_clusters.len() - 1]);
        }
    }
}

#[test]
fn cache_hit_produces_identical_layout() {
    let scope = TextTestScope::new();

    let default_properties = default_properties();
    let paragraph_properties = paragraph_properties(&default_properties, TextWrapping::NoWrap);
    let text_source = SingleBufferTextSource::new("Hello World", default_properties.clone());

    let cache = TextRunCache::new();

    // First call: cache miss, populates cache.
    let line1 = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));

    assert_eq!(scope.shaper().shape_call_count(), 1);

    // Second call: cache hit, different paragraph width.
    let line2 = format_line(&text_source, 0, 200.0, &paragraph_properties, Some(&cache));

    assert_eq!(line1.length(), line2.length());
    assert_eq!(line1.text_runs().len(), line2.text_runs().len());

    // Addition: the hit did not shape again and reuses the shaped run.
    assert_eq!(scope.shaper().shape_call_count(), 1);
    assert!(std::ptr::addr_eq(Rc::as_ptr(&line1.text_runs()[0]), Rc::as_ptr(&line2.text_runs()[0])));

    cache.dispose();
}

#[test]
fn a_style_change_restyles_at_the_next_use_and_not_after_an_invalidation() {
    let _scope = TextTestScope::new();
    let default_properties = default_properties();
    let paragraph_properties = paragraph_properties(&default_properties, TextWrapping::NoWrap);
    let text_source = SingleBufferTextSource::new("Hello later", default_properties.clone());
    let cache = TextRunCache::new();
    let red: Rc<dyn crate::media::IBrush> = crate::media::Brushes::red();
    let style = || -> (Option<Rc<dyn crate::media::IBrush>>, Option<crate::media::TextDecorationCollection>) {
        (Some(red.clone()), None)
    };

    // Nothing is cached: nothing to restyle.
    cache.restyle_later();
    cache.apply_style_change(|| unreachable!("an empty cache has no style to change"));

    let first = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));
    // A change of the shaping after the style change drops the runs unstyled.
    cache.restyle_later();
    cache.invalidate();
    cache.apply_style_change(|| unreachable!("the invalidated runs are not restyled"));

    let second = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));
    cache.restyle_later();
    let mut asked = 0;
    cache.apply_style_change(|| {
        asked += 1;
        style()
    });
    // Restyled once: the change is applied.
    cache.apply_style_change(|| unreachable!("the change was applied"));
    assert_eq!(1, asked);
    let third = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));
    assert_same_glyphs(&*second, &*third);
    let foreground = third.text_runs()[0]
        .downcast_ref::<ShapedTextRun>()
        .and_then(|run| run.run_properties().foreground_brush().cloned());
    assert!(foreground.is_some_and(|brush| Rc::ptr_eq(&brush, &red)));
    first.dispose();
}

#[test]
fn restyle_keeps_the_shaping_under_a_new_foreground() {
    let _scope = TextTestScope::new();
    let text = "Hello restyle";
    let default_properties = default_properties();
    let paragraph_properties = paragraph_properties(&default_properties, TextWrapping::NoWrap);
    let text_source = SingleBufferTextSource::new(text, default_properties.clone());
    let cache = TextRunCache::new();
    let first = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));

    let foreground: Rc<dyn crate::media::IBrush> = crate::media::Brushes::red();
    assert!(cache.restyle(Some(&foreground), None));

    // The line comes from the cache, with the same glyphs and the new brush.
    let second = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));
    assert_same_glyphs(&*first, &*second);
    let run_foreground = |line: &Rc<dyn TextLine>| {
        line.text_runs()[0].downcast_ref::<ShapedTextRun>().and_then(|run| run.run_properties().foreground_brush().cloned())
    };
    assert!(run_foreground(&second).is_some_and(|brush| Rc::ptr_eq(&brush, &foreground)));

    // The line before keeps its style, and its end leaves the glyphs of the new runs alone.
    assert!(!run_foreground(&first).is_some_and(|brush| Rc::ptr_eq(&brush, &foreground)));
    first.dispose();
    let run = second.text_runs()[0].downcast_ref::<ShapedTextRun>().expect("a shaped run").shaped_buffer().clone();
    assert_eq!(run.length(), text.len());
}

#[test]
fn full_invalidation_clears_cache() {
    let scope = TextTestScope::new();

    let text = "Hello World";

    let default_properties = default_properties();
    let paragraph_properties = paragraph_properties(&default_properties, TextWrapping::NoWrap);
    let text_source = SingleBufferTextSource::new(text, default_properties.clone());

    let cache = TextRunCache::new();

    // Populate cache.
    format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));

    // Invalidate.
    cache.invalidate();

    assert!(cache.try_get_shaped_runs(0).is_none());

    // Verify cache miss: should produce a valid line.
    let line = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));

    assert_eq!(line.length(), text.len() as i32);
    assert_eq!(scope.shaper().shape_call_count(), 2);

    cache.dispose();
}

#[test]
fn partial_invalidation_preserves_earlier_entries() {
    let scope = TextTestScope::new();

    let default_properties = default_properties();
    let paragraph_properties = paragraph_properties(&default_properties, TextWrapping::NoWrap);
    let text_source = SingleBufferTextSource::new("First paragraph\nSecond paragraph", default_properties.clone());

    let cache = TextRunCache::new();

    // Format first paragraph (populates cache at index 0).
    let line1 = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));

    let first_line_length = line1.length();

    assert_eq!(first_line_length, 16);

    // Format second paragraph (populates cache at the first line's length).
    let line2 = format_line(&text_source, first_line_length, f64::INFINITY, &paragraph_properties, Some(&cache));

    assert!(cache.has_entries_map());
    assert_eq!(scope.shaper().shape_call_count(), 2);

    // Invalidate from the second paragraph index.
    cache.invalidate_from(first_line_length);

    assert!(cache.try_get_shaped_runs(0).is_some());
    assert!(cache.try_get_shaped_runs(first_line_length).is_none());

    // First paragraph should still be cached (cache hit).
    let line1_again = format_line(&text_source, 0, 200.0, &paragraph_properties, Some(&cache));

    assert_eq!(line1.length(), line1_again.length());
    assert_eq!(scope.shaper().shape_call_count(), 2);

    // Second paragraph should be re-shaped (cache miss then re-populated).
    let line2_again =
        format_line(&text_source, first_line_length, f64::INFINITY, &paragraph_properties, Some(&cache));

    assert_eq!(line2.length(), line2_again.length());
    assert_eq!(scope.shaper().shape_call_count(), 3);

    cache.dispose();
}

#[test]
fn text_wrapping_with_cache_produces_correct_lines() {
    let _scope = TextTestScope::new();

    let text = "The quick brown fox jumps over the lazy dog";

    let default_properties = default_properties();
    let wrapping_properties = paragraph_properties(&default_properties, TextWrapping::Wrap);
    let text_source = SingleBufferTextSource::new(text, default_properties.clone());

    // Format without cache.
    let lines_without = format_all_lines(&text_source, text.len() as i32, 100.0, &wrapping_properties, None);

    // 100 fits sixteen glyphs of 6.
    assert_eq!(
        lines_without.iter().map(|line| line_text(&**line)).collect::<Vec<_>>(),
        ["The quick brown ", "fox jumps over ", "the lazy dog"]
    );

    // Format with cache (first pass: cache miss).
    let cache = TextRunCache::new();

    let lines_with = format_all_lines(&text_source, text.len() as i32, 100.0, &wrapping_properties, Some(&cache));

    // Format with cache again (second pass: cache hit).
    let lines_cache_hit = format_all_lines(&text_source, text.len() as i32, 100.0, &wrapping_properties, Some(&cache));

    for lines in [&lines_with, &lines_cache_hit] {
        assert_eq!(lines.len(), lines_without.len());

        for (line, expected) in lines.iter().zip(&lines_without) {
            assert_eq!(line.length(), expected.length());
            assert_eq!(line_text(&**line), line_text(&**expected));
            assert_eq!(line.width(), expected.width());
        }
    }

    cache.dispose();
}

#[test]
fn wrapping_with_different_width_from_cache() {
    let _scope = TextTestScope::new();

    let text = "The quick brown fox jumps over the lazy dog";

    let default_properties = default_properties();
    let wrapping_properties = paragraph_properties(&default_properties, TextWrapping::Wrap);
    let text_source = SingleBufferTextSource::new(text, default_properties.clone());

    let cache = TextRunCache::new();

    // First format: wide (cache miss, populates).
    let wide_lines = format_all_lines(&text_source, text.len() as i32, 500.0, &wrapping_properties, Some(&cache));

    // Second format: narrow (cache hit, different wrapping).
    let narrow_lines = format_all_lines(&text_source, text.len() as i32, 80.0, &wrapping_properties, Some(&cache));

    // Narrow should produce more lines.
    assert_eq!(wide_lines.len(), 1);
    assert_eq!(narrow_lines.len(), 4);

    // Total characters should be the same.
    let wide_total: i32 = wide_lines.iter().map(|line| line.length()).sum();
    let narrow_total: i32 = narrow_lines.iter().map(|line| line.length()).sum();

    assert_eq!(wide_total, narrow_total);

    cache.dispose();
}

#[test]
fn bidi_text_with_cache_produces_correct_results() {
    let _scope = TextTestScope::new();

    // Mixed LTR/RTL text.
    let text = "Hello \u{0627}\u{0644}\u{0639}\u{0631}\u{0628}\u{064A}\u{0629} World";

    let default_properties = default_properties();
    let paragraph_properties = paragraph_properties(&default_properties, TextWrapping::NoWrap);
    let text_source = SingleBufferTextSource::new(text, default_properties.clone());

    // Without cache.
    let line_without = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, None);

    // With cache.
    let cache = TextRunCache::new();

    let line_with = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));

    assert_same_glyphs(&*line_without, &*line_with);

    // Cache hit should also produce correct results.
    let line_cache_hit = format_line(&text_source, 0, 200.0, &paragraph_properties, Some(&cache));

    assert_same_glyphs(&*line_without, &*line_cache_hit);

    cache.dispose();
}

#[test]
fn bidi_cache_hit_does_not_double_reorder_rtl_glyph_clusters() {
    let _scope = TextTestScope::new();

    // LTR paragraph containing an Arabic RTL island followed by Latin text.
    let text = "Hello \u{0645}\u{0631}\u{062D}\u{0628}\u{0627} World";

    let default_properties = default_properties();
    let paragraph_properties = paragraph_properties(&default_properties, TextWrapping::NoWrap);
    let text_source = SingleBufferTextSource::new(text, default_properties.clone());

    let cache = TextRunCache::new();

    // Cache miss: shapes and caches.
    let line_miss = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));

    // Cache hit: must not reverse the RTL run's glyph buffer again.
    let line_hit = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));

    assert_eq!(line_miss.text_runs().len(), 3);

    assert_same_glyphs(&*line_miss, &*line_hit);

    cache.dispose();
}

#[test]
fn bidi_cache_hit_matches_no_cache_for_pure_rtl_paragraph() {
    let _scope = TextTestScope::new();

    // All text is Arabic so the resolved flow direction is RTL.
    let text = "\u{0645}\u{0631}\u{062D}\u{0628}\u{0627} \u{0628}\u{0627}\u{0644}\u{0639}\u{0627}\u{0644}\u{0645}";

    let default_properties = default_properties();
    let paragraph_properties = paragraph_properties(&default_properties, TextWrapping::NoWrap);
    let text_source = SingleBufferTextSource::new(text, default_properties.clone());

    // Reference: formatted without any cache.
    let line_no_cache = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, None);

    let cache = TextRunCache::new();

    let line_miss = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));
    let line_hit = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));

    assert_same_glyphs(&*line_no_cache, &*line_miss);
    assert_same_glyphs(&*line_no_cache, &*line_hit);

    cache.dispose();
}

#[test]
fn bidi_cache_hit_with_wrapping_does_not_double_reorder() {
    let _scope = TextTestScope::new();

    // Wrapped bidi text so the wrap path through the cache is exercised.
    let text = "Hello \u{0645}\u{0631}\u{062D}\u{0628}\u{0627} World and more text to force wrapping";

    let default_properties = default_properties();
    let wrapping_properties = paragraph_properties(&default_properties, TextWrapping::Wrap);
    let text_source = SingleBufferTextSource::new(text, default_properties.clone());

    let text_length = text.encode_utf16().count() as i32;

    let cache = TextRunCache::new();

    // Cache miss pass.
    let miss_lines = format_all_lines(&text_source, text_length, 80.0, &wrapping_properties, Some(&cache));

    // Cache hit pass.
    let hit_lines = format_all_lines(&text_source, text_length, 80.0, &wrapping_properties, Some(&cache));

    assert!(miss_lines.len() > 1);
    assert_eq!(miss_lines.len(), hit_lines.len());

    for (miss_line, hit_line) in miss_lines.iter().zip(&hit_lines) {
        assert_same_glyphs(&**miss_line, &**hit_line);
    }

    cache.dispose();
}

#[test]
fn dispose_releases_cache_entries() {
    let _scope = TextTestScope::new();

    let default_properties = default_properties();
    let paragraph_properties = paragraph_properties(&default_properties, TextWrapping::NoWrap);
    let text_source = SingleBufferTextSource::new("Hello World", default_properties.clone());

    let cache = TextRunCache::new();

    // Populate cache.
    let line = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache));

    let run = Rc::downgrade(&line.text_runs()[0]);

    // Dispose should not fail.
    cache.dispose();

    // Addition: the line still holds the shaped run ...
    assert!(run.upgrade().is_some_and(|run| run.downcast_ref::<ShapedTextRun>().unwrap().shaped_buffer().length() == 11));

    // ... and dropping the line releases it.
    drop(line);

    assert!(run.upgrade().is_none());

    // After dispose, another cache still works (re-creates entries).
    let cache2 = TextRunCache::new();

    let line = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, Some(&cache2));

    assert_eq!(line.length(), 11);

    cache2.dispose();
}

#[test]
fn cache_with_multiple_paragraphs() {
    let scope = TextTestScope::new();

    let text = "First line\nSecond line\nThird line";

    let default_properties = default_properties();
    let paragraph_properties = paragraph_properties(&default_properties, TextWrapping::NoWrap);
    let text_source = SingleBufferTextSource::new(text, default_properties.clone());

    let cache = TextRunCache::new();

    // Format all paragraphs.
    let lines = format_all_lines(&text_source, text.len() as i32, f64::INFINITY, &paragraph_properties, Some(&cache));

    assert_eq!(lines.len(), 3);
    assert_eq!(scope.shaper().shape_call_count(), 3);

    // Format again from cache.
    let lines2 = format_all_lines(&text_source, text.len() as i32, f64::INFINITY, &paragraph_properties, Some(&cache));

    assert_eq!(lines.len(), lines2.len());

    for (line, line2) in lines.iter().zip(&lines2) {
        assert_eq!(line.length(), line2.length());
    }

    assert_eq!(scope.shaper().shape_call_count(), 3);

    cache.dispose();
}

/// Addition: adding an entry for a key that is already cached releases the old entry.
#[test]
fn replacing_an_entry_releases_the_old_runs() {
    let _scope = TextTestScope::new();

    let default_properties = default_properties();
    let paragraph_properties = paragraph_properties(&default_properties, TextWrapping::NoWrap);
    let text_source = SingleBufferTextSource::new("Hello", default_properties.clone());

    let line = format_line(&text_source, 0, f64::INFINITY, &paragraph_properties, None);

    let runs: Rc<[Rc<dyn crate::media::text_formatting::TextRun>]> = Rc::from(line.text_runs().to_vec());

    let cache = TextRunCache::new();

    let result = crate::media::text_formatting::CachedShapingResult::new(
        runs.clone(),
        crate::media::FlowDirection::LeftToRight,
        None,
        5,
    );

    let run = Rc::downgrade(&runs[0]);
    drop(runs);

    cache.add(0, result.clone());
    cache.add(0, result);

    // The line and the one entry of the cache hold the run: dropping the line keeps it.
    drop(line);

    assert!(run.upgrade().is_some());

    cache.invalidate();

    assert!(run.upgrade().is_none());
}

/// Additions: a change of a long text (`retire`) and the next layout of it.
mod edits {
    use super::*;

    type Overrides = Option<Rc<[ValueSpan<Rc<dyn TextRunProperties>>]>>;

    fn lay_out(
        text: &str,
        overrides: Overrides,
        properties: &Rc<dyn TextParagraphProperties>,
        width: f64,
        cache: Option<&Rc<TextRunCache>>,
    ) -> TextLayout {
        lay_out_within(text, overrides, properties, None, width, (f64::INFINITY, 0), cache)
    }

    fn lay_out_within(
        text: &str,
        overrides: Overrides,
        properties: &Rc<dyn TextParagraphProperties>,
        trimming: Option<Rc<dyn TextTrimming>>,
        width: f64,
        (height, lines): (f64, i32),
        cache: Option<&Rc<TextRunCache>>,
    ) -> TextLayout {
        let source =
            FormattedTextSource::new(utf16(text), properties.default_text_run_properties().clone(), overrides);
        TextLayout::from_text_source(Rc::new(source), properties.clone(), trimming, width, height, lines, cache.cloned())
    }

    /// Everything a layout is asked for: its lines, their runs and glyphs, and the hit tests.
    fn picture(layout: &TextLayout, length: i32) -> Vec<String> {
        let mut picture = vec![format!("{} {}", layout.width_including_trailing_whitespace(), layout.height())];
        for line in layout.text_lines() {
            picture.push(format!(
                "line {}+{} new line {} trailing {} width {} {} height {} baseline {} start {}",
                line.first_text_source_index(),
                line.length(),
                line.new_line_length(),
                line.trailing_whitespace_length(),
                line.width(),
                line.width_including_trailing_whitespace(),
                line.height(),
                line.baseline(),
                line.start(),
            ));
            picture.push(format!(
                "ink {} {} {} {}",
                line.extent(),
                line.overhang_after(),
                line.overhang_leading(),
                line.overhang_trailing()
            ));
            for run in line.text_runs().iter() {
                let Some(shaped) = run.downcast_ref::<ShapedTextRun>() else {
                    picture.push(format!("run of {}", run.length()));
                    continue;
                };
                let brush = run.properties().and_then(|run| run.foreground_brush().map(|brush| Rc::as_ptr(brush) as *const ()));
                let glyphs = shaped.shaped_buffer().glyph_infos();
                let first = glyphs.iter().map(|glyph| glyph.glyph_cluster).min().unwrap_or_default();
                let glyphs: Vec<_> = glyphs
                    .iter()
                    .map(|glyph| (glyph.glyph_index, glyph.glyph_cluster - first, glyph.glyph_advance))
                    .collect();
                let text = String::from_utf16_lossy(run.text_span());
                picture.push(format!("{text:?} level {} brush {brush:?} {glyphs:?}", shaped.bidi_level()));
            }
            for step in 0..6 {
                let hit = line.get_character_hit_from_distance(f64::from(step) * 23.0);
                picture.push(format!("{} {}", hit.first_character_index(), hit.trailing_length()));
            }
        }
        for position in (0..=length).step_by(7) {
            picture.push(format!("{position}: {:?}", layout.hit_test_text_position(position)));
        }
        picture.push(format!("{:?}", layout.hit_test_text_range(length / 3, length / 4)));
        picture
    }

    fn colored(brush: &Rc<dyn IBrush>, size: f64) -> Rc<dyn TextRunProperties> {
        Rc::new(GenericTextRunProperties::with_all(
            Typeface::default_typeface(),
            size,
            None,
            Some(brush.clone()),
            None,
            BaselineAlignment::Baseline,
            None,
            None,
        ))
    }

    fn paragraphs(count: usize) -> Vec<String> {
        (0..count).map(|paragraph| format!("Paragraph {paragraph} of the text, with a few words")).collect()
    }

    #[test]
    fn a_change_of_one_paragraph_shapes_one() {
        let scope = TextTestScope::new();
        let properties = paragraph_properties(&default_properties(), TextWrapping::Wrap);
        let mut text = paragraphs(40);
        let cache = Rc::new(TextRunCache::new());
        lay_out(&text.join("\n"), None, &properties, 200.0, Some(&cache));
        assert_eq!(scope.shaper().shape_call_count(), 40);

        // A longer paragraph moves those after it.
        text[17].push('s');
        cache.retire();
        lay_out(&text.join("\n"), None, &properties, 200.0, Some(&cache));
        assert_eq!(scope.shaper().shape_call_count(), 41);

        // So does a new one.
        text.insert(3, "One more".to_string());
        cache.retire();
        lay_out(&text.join("\n"), None, &properties, 200.0, Some(&cache));
        assert_eq!(scope.shaper().shape_call_count(), 42);

        // Two texts and one layout: the paragraphs of the last text that was laid out are kept.
        text[5].push('!');
        cache.retire();
        text[30].push('!');
        cache.retire();
        lay_out(&text.join("\n"), None, &properties, 200.0, Some(&cache));
        // The two paragraphs, and those between them.
        assert_eq!(scope.shaper().shape_call_count(), 42 + 26);

        // Nothing changed.
        cache.retire();
        lay_out(&text.join("\n"), None, &properties, 90.0, Some(&cache));
        assert_eq!(scope.shaper().shape_call_count(), 42 + 26);
        cache.dispose();
    }

    #[test]
    fn the_lines_of_the_other_paragraphs_are_the_same_lines() {
        let _scope = TextTestScope::new();
        let properties = paragraph_properties(&default_properties(), TextWrapping::Wrap);
        let mut text = paragraphs(20);
        let cache = Rc::new(TextRunCache::new());
        // A wrapped line has runs of its own, which are split from those of its paragraph.
        let runs = |layout: &TextLayout| -> Vec<Rc<dyn crate::media::text_formatting::TextRun>> {
            layout.text_lines().iter().map(|line| line.text_runs()[0].clone()).collect()
        };
        let kept = |a: &[Rc<dyn crate::media::text_formatting::TextRun>], b: &[Rc<dyn crate::media::text_formatting::TextRun>]| {
            a.iter().filter(|a| b.iter().any(|b| Rc::ptr_eq(a, b))).count()
        };
        let width = 150.0;
        let first = lay_out(&text.join("\n"), None, &properties, width, Some(&cache));
        let first_runs = runs(&first);
        assert_eq!(first_runs.len(), 40, "two lines each");
        first.dispose();
        drop(first);

        // The paragraphs before the change, and those after it, which move.
        text[8].push('s');
        cache.retire();
        let second = lay_out(&text.join("\n"), None, &properties, width, Some(&cache));
        let second_runs = runs(&second);
        assert_eq!(kept(&first_runs, &second_runs), 38);

        // The lines of a layout that is still there do not move.
        let length = text.join("\n").len() as i32;
        let shown = picture(&second, length);
        text[8].push('s');
        cache.retire();
        let third = lay_out(&text.join("\n"), None, &properties, width, Some(&cache));
        assert_eq!(kept(&second_runs, &runs(&third)), 16);
        assert_eq!(picture(&second, length), shown);

        // Another width, and a line height.
        let narrow = lay_out(&text.join("\n"), None, &properties, width - 1.0, Some(&cache));
        assert_eq!(kept(&runs(&third), &runs(&narrow)), 0);
        let again = lay_out(&text.join("\n"), None, &properties, width - 1.0, Some(&cache));
        assert_eq!(kept(&runs(&narrow), &runs(&again)), 40);
        cache.dispose();
    }

    /// Whatever character ends the paragraphs, the kept lines of one are its own: a line does not
    /// count a paragraph separator as a new line.
    #[test]
    fn the_kept_lines_of_a_paragraph_end_with_it() {
        let _scope = TextTestScope::new();
        for wrapping in [TextWrapping::Wrap, TextWrapping::NoWrap, TextWrapping::WrapWithOverflow] {
            for end in ["\n", "\r\n", "\r", "\u{B}", "\u{C}", "\u{85}", "\u{2028}", "\u{2029}"] {
                let properties = paragraph_properties(&default_properties(), wrapping);
                let mut text = paragraphs(20);
                let cache = Rc::new(TextRunCache::new());
                let mut last: Option<TextLayout> = None;
                for changed in [None, Some(8), Some(9), Some(0), Some(19), Some(8)] {
                    if let Some(changed) = changed {
                        text[changed].push('s');
                    }
                    let whole = text.join(end);
                    let length = whole.encode_utf16().count() as i32;
                    cache.retire();
                    let edited = lay_out(&whole, None, &properties, 150.0, Some(&cache));
                    let fresh = lay_out(&whole, None, &properties, 150.0, None);
                    assert_eq!(picture(&edited, length), picture(&fresh, length), "{wrapping:?}, {end:?}, {changed:?}");
                    if let Some(last) = last.take() {
                        // The lines themselves, but for those of the paragraph that changed.
                        let lines = edited.text_lines();
                        let kept = lines.iter().filter(|line| last.text_lines().iter().any(|last| Rc::ptr_eq(line, last)));
                        let before = changed.map_or(0, |changed| lines.len() / 20 * changed);
                        assert!(kept.count() >= before, "{wrapping:?}, {end:?}, {changed:?}");
                    }
                    last = Some(edited);
                }
                cache.dispose();
            }
        }
    }

    #[test]
    fn a_change_of_the_overrides_shapes_the_paragraphs_with_other_ones() {
        let scope = TextTestScope::new();
        let brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::from_uint32(0xFF102030));
        let selected = colored(&brush, 12.0);
        let defaults = default_properties();
        let properties = paragraph_properties(&defaults, TextWrapping::Wrap);
        let text = paragraphs(40).join("\n");
        // As a text presenter gives them: the whole text, with the selection in it.
        let selection = |start: i32, end: i32| -> Overrides {
            let span = |start: i32, end: i32, properties: &Rc<dyn TextRunProperties>| {
                (end > start).then(|| ValueSpan::new(start, end - start, properties.clone()))
            };
            let spans =
                [span(0, start, &defaults), span(start, end, &selected), span(end, text.len() as i32, &defaults)];
            Some(spans.into_iter().flatten().collect())
        };
        let cache = Rc::new(TextRunCache::new());
        let mut shaped = 0;
        let mut calls = |overrides: Overrides| {
            cache.retire();
            let layout = lay_out(&text, overrides.clone(), &properties, 200.0, Some(&cache));
            let calls = scope.shaper().shape_call_count() - shaped;
            let fresh = lay_out(&text, overrides, &properties, 200.0, None);
            assert_eq!(picture(&layout, text.len() as i32), picture(&fresh, text.len() as i32));
            shaped = scope.shaper().shape_call_count();
            calls
        };
        let line = text.find('\n').unwrap() as i32 + 1;

        assert_eq!(calls(None), 40);
        // Within the first paragraph: what differs in the brush alone is shaped in one piece.
        assert_eq!(calls(selection(3, 7)), 1);
        assert_eq!(calls(selection(3, 9)), 1);
        // Up to the second one, which is in it from its start to its end.
        assert_eq!(calls(selection(3, line)), 1);
        assert_eq!(calls(selection(3, 2 * line)), 1);
        assert_eq!(calls(selection(3, 2 * line)), 0);
        // The whole text, and none again.
        assert_eq!(calls(selection(0, text.len() as i32)), 39);
        assert_eq!(calls(None), 40);
        cache.dispose();
    }

    #[test]
    fn a_change_of_the_properties_shapes_the_text() {
        let scope = TextTestScope::new();
        let text = paragraphs(20).join("\n");
        let cache = Rc::new(TextRunCache::new());
        let brush = |color| -> Rc<dyn IBrush> { Rc::new(ImmutableSolidColorBrush::from_uint32(color)) };
        let calls = |properties: &Rc<dyn TextParagraphProperties>| {
            let before = scope.shaper().shape_call_count();
            cache.retire();
            lay_out(&text, None, properties, 200.0, Some(&cache));
            scope.shaper().shape_call_count() - before
        };
        let of = |defaults: Rc<dyn TextRunProperties>, flow_direction| {
            paragraph_properties_with(&defaults, TextWrapping::Wrap, TextAlignment::Left, flow_direction)
        };

        let first = of(colored(&brush(0xFF000000), 12.0), FlowDirection::LeftToRight);
        assert_eq!(calls(&first), 20);
        // Other objects that say the same.
        assert_eq!(calls(&of(colored(&brush(0xFF000000), 12.0), FlowDirection::LeftToRight)), 0);
        assert_eq!(calls(&of(colored(&brush(0xFF0000FF), 12.0), FlowDirection::LeftToRight)), 20);
        assert_eq!(calls(&of(colored(&brush(0xFF0000FF), 13.0), FlowDirection::LeftToRight)), 20);
        // From right to left the end of each line but the last has a level, and a run, of its own.
        assert_eq!(calls(&of(colored(&brush(0xFF0000FF), 13.0), FlowDirection::RightToLeft)), 20 + 19);
        assert_eq!(calls(&of(colored(&brush(0xFF0000FF), 13.0), FlowDirection::RightToLeft)), 0);
        cache.dispose();
    }

    #[test]
    fn the_kept_paragraphs_do_not_hold_the_text_before() {
        let _scope = TextTestScope::new();
        let defaults = default_properties();
        let properties = paragraph_properties(&defaults, TextWrapping::Wrap);
        let mut text = paragraphs(20);
        let cache = Rc::new(TextRunCache::new());
        let units = utf16(&text.join("\n"));
        let weak = Rc::downgrade(units.owner().unwrap());
        let source = Rc::new(FormattedTextSource::new(units, defaults, None));
        TextLayout::from_text_source(source, properties.clone(), None, 200.0, f64::INFINITY, 0, Some(cache.clone()));
        assert!(weak.upgrade().is_some(), "the next text is compared with it");

        text[7].push('s');
        cache.retire();
        lay_out(&text.join("\n"), None, &properties, 200.0, Some(&cache));
        assert!(weak.upgrade().is_none());
        cache.dispose();
    }

    #[test]
    fn edited_texts_have_the_layout_of_a_new_one() {
        let _scope = TextTestScope::new();
        const PIECES: [&str; 26] = [
            "word", "of", "text", " ", " ", " ", "  ", ", ", "-", "12.5", "\t", "\n", "\n", "\r\n", "\r", "\u{2028}",
            "\u{2029}", "\u{85}", "\u{B}", "\u{5E9}\u{5DC}\u{5D5}\u{5DD}", "\u{627}\u{644}\u{639}", "\u{4E2D}\u{6587}",
            "\u{1F600}", "e\u{301}", "\u{200F}", "(",
        ];
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut random = |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below.max(1) as u64) as usize
        };
        let brushes: Vec<Rc<dyn IBrush>> = [0xFF000000, 0xFF0000FF, 0xFFFF0000]
            .into_iter()
            .map(|color| Rc::new(ImmutableSolidColorBrush::from_uint32(color)) as Rc<dyn IBrush>)
            .collect();
        let styles = [colored(&brushes[0], 12.0), colored(&brushes[1], 12.0), colored(&brushes[2], 20.0)];

        for round in 0..6 {
            let flow_direction = [FlowDirection::LeftToRight, FlowDirection::RightToLeft][round % 2];
            let wrapping = [TextWrapping::Wrap, TextWrapping::NoWrap, TextWrapping::WrapWithOverflow][round % 3];
            let properties = |alignment, line_height| -> Rc<dyn TextParagraphProperties> {
                Rc::new(GenericTextParagraphProperties::with_all(
                    flow_direction, alignment, true, true, styles[0].clone(), wrapping, line_height, 0.0, 0.0,
                ))
            };
            let plain = properties(TextAlignment::Left, 0.0);
            let others = [
                plain.clone(),
                plain.clone(),
                plain.clone(),
                properties(TextAlignment::Left, 0.0),
                properties(TextAlignment::Justify, 0.0),
                properties(TextAlignment::Left, 21.0),
            ];
            let cache = Rc::new(TextRunCache::new());
            let mut text: Vec<char> = (0..260).flat_map(|_| PIECES[random(PIECES.len())].chars()).collect();
            let mut overrides: Overrides = None;
            // A layout that is still there when the next one is made, and what it shows.
            let mut held: Option<(TextLayout, i32, Vec<String>)> = None;
            for step in 0..90 {
                // One to three changes, and a layout.
                for _ in 0..1 + random(3) {
                    let at = random(text.len() + 1);
                    let end = (at + [0, 0, 1, 2, 9, 60][random(6)]).min(text.len());
                    let new: Vec<char> = (0..random(4)).flat_map(|_| PIECES[random(PIECES.len())].chars()).collect();
                    match random(5) {
                        0 => overrides = None,
                        1 => {
                            // In order, with gaps, and now and then one that is empty or overlaps.
                            let length: i32 = text.iter().map(|character| character.len_utf16() as i32).sum();
                            let mut spans = Vec::new();
                            let mut start = random(length as usize) as i32 / 2;
                            while start < length && spans.len() < 4 {
                                let covered = random(60) as i32 + i32::from(random(20) != 0);
                                spans.push(ValueSpan::new(start, covered, styles[random(3)].clone()));
                                start += covered + [0, 0, 5, 40][random(4)] - i32::from(random(30) == 0);
                            }
                            overrides = Some(spans.into());
                        }
                        _ => {
                            text.splice(at..end, new);
                        }
                    }
                    cache.retire();
                }
                let width = [200.0, 200.0, 200.0, 200.0, 90.0, f64::INFINITY][random(6)];
                let limit = [(f64::INFINITY, 0), (f64::INFINITY, 0), (300.0, 0), (f64::INFINITY, 9)][random(4)];
                let text: String = text.iter().collect();
                let length = text.encode_utf16().count() as i32;
                let properties = &others[random(others.len())];
                let trimming = (random(6) == 0).then(<dyn TextTrimming>::character_ellipsis);
                let lay_out = |cache| {
                    lay_out_within(&text, overrides.clone(), properties, trimming.clone(), width, limit, cache)
                };
                let edited = lay_out(Some(&cache));
                let fresh = lay_out(None);
                let shown = picture(&fresh, length);
                if random(3) != 0 {
                    assert_eq!(picture(&edited, length), shown, "round {round}, step {step}: {text:?}");
                }
                if let Some((layout, length, shown)) = held.take() {
                    assert_eq!(picture(&layout, length), shown, "round {round}, before step {step}");
                }
                fresh.dispose();
                if random(3) == 0 {
                    held = Some((edited, length, shown));
                } else {
                    edited.dispose();
                }
            }
            cache.dispose();
        }
    }

    fn lines_formatted() -> usize {
        LINES_FORMATTED.with(|count| count.get())
    }

    /// Words of two to nine letters, a paragraph without an end.
    fn words(count: usize) -> Vec<String> {
        let mut state = 7u32;
        (0..count)
            .map(|_| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let length = 2 + (state >> 16) as usize % 8;
                (0..length).map(|letter| char::from(b'a' + ((state >> 8) as usize + 5 * letter) as u8 % 26)).collect()
            })
            .collect()
    }

    /// Additions: the lines of a paragraph an edit changed (desktop-performance.md section 9.151).
    #[test]
    fn a_changed_word_formats_the_lines_around_it() {
        let scope = TextTestScope::new();
        scope.shaper().set_concat_flags(true);
        let properties = paragraph_properties(&default_properties(), TextWrapping::Wrap);
        for height in [f64::INFINITY, 400.0] {
            let mut text = words(2_000);
            let cache = Rc::new(TextRunCache::new());
            let lay_out = |text: &[String], cache| {
                let limit = (height, 0);
                let text = text.join(" ");
                let length = text.len() as i32;
                (lay_out_within(&text, None, &properties, None, 300.0, limit, cache), length)
            };
            let before = lines_formatted();
            let (first, _) = lay_out(&text, Some(&cache));
            let count = first.text_lines().len();
            assert!(count >= if height.is_finite() { 20 } else { 100 }, "{count} lines");
            assert!(lines_formatted() - before >= count);
            first.dispose();
            drop(first);

            // The letters of a word the other way around: the word is as wide, and no line moves.
            for word in [0, 1, 40, 77, 100, 101, 102, 500, 1_000, 1_990, 1_999] {
                text[word] = text[word].chars().rev().collect();
                cache.retire();
                let before = lines_formatted();
                let (edited, length) = lay_out(&text, Some(&cache));
                let formatted = lines_formatted() - before;
                // The first line, which shapes the paragraph; the line before the change, the line it
                // is in and the one after it; and the line a layout of a height ends before.
                assert!(formatted <= 5, "{formatted} of {count} lines for word {word} in {height}");
                let (fresh, _) = lay_out(&text, None);
                assert_eq!(picture(&edited, length), picture(&fresh, length), "word {word} in {height}");
                edited.dispose();
            }
            // Nothing changed: no line is made. A layout that reaches the end of the text asks for a
            // line there, too, and gets none; one that ends at its height does not.
            cache.retire();
            let before = lines_formatted();
            let (again, _) = lay_out(&text, Some(&cache));
            let asked_at_the_end = usize::from(height.is_infinite());
            assert_eq!((again.text_lines().len(), lines_formatted()), (count, before + asked_at_the_end));
            cache.dispose();
        }
    }

    /// The lines an edit leaves are over the glyphs of the new text: a paragraph that is edited
    /// over and over holds one shaping, however many edits there were.
    #[test]
    fn a_paragraph_edited_often_holds_one_shaping() {
        let scope = TextTestScope::new();
        let properties = paragraph_properties(&default_properties(), TextWrapping::Wrap);
        for (height, flags) in [(f64::INFINITY, true), (400.0, true), (400.0, false)] {
            scope.shaper().set_concat_flags(flags);
            let mut text = words(1_000).join(" ");
            let cache = Rc::new(TextRunCache::new());
            let storages = || GLYPH_STORAGES.with(|count| count.get());
            let without = storages();
            let mut layout = lay_out_within(&text, None, &properties, None, 300.0, (height, 0), Some(&cache));
            assert_eq!(storages(), without + 1);
            for edit in 0..100 {
                // A letter typed in the middle, one taken away near the start, a word at the end.
                match edit % 3 {
                    0 => text.insert(1_500 + edit, 'e'),
                    1 => {
                        let _ = text.remove(200 + 7 * edit);
                    }
                    _ => text.push_str(" more"),
                }
                cache.retire();
                let next = lay_out_within(&text, None, &properties, None, 300.0, (height, 0), Some(&cache));
                std::mem::replace(&mut layout, next).dispose();
                assert_eq!(storages(), without + 1, "after edit {edit} in {height}");
            }
            let fresh = lay_out_within(&text, None, &properties, None, 300.0, (height, 0), None);
            let length = text.len() as i32;
            assert_eq!(picture(&layout, length), picture(&fresh, length));
            cache.dispose();
        }
    }

    #[test]
    fn edits_of_a_long_paragraph_have_the_lines_of_a_new_layout() {
        let scope = TextTestScope::new();
        const PIECES: [&str; 32] = [
            "word ", "of ", "text ", "a ", "longer ", "paragraph ", "unbreakablesequenceofletters", "  ", ", ", "-", "12.5 ",
            "\"", "(", ") ", "% ", "\t", "\u{5E9}\u{5DC}\u{5D5}\u{5DD} ", "\u{627}\u{644}\u{639} ", "\u{4E2D}\u{6587}",
            "\u{65E5}\u{3002}", "\u{1F600}", "\u{1F1E6}\u{1F1F9}", "\u{1F1E7}", "e\u{301}", "\u{200F}", "\u{202B}", "\u{202C}",
            "\u{A0}", "word ", "word ", "of ", "text ",
        ];
        const LETTERS: [&str; 12] =
            ["word ", "of ", "text ", "a ", "longer ", "paragraph ", "e", "s", ", ", "- ", "12.5 ", "unbreakablesequence"];
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut random = |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below.max(1) as u64) as usize
        };
        let brush = |color| -> Rc<dyn IBrush> { Rc::new(ImmutableSolidColorBrush::from_uint32(color)) };
        let styles = [colored(&brush(0xFF000000), 12.0), colored(&brush(0xFF0000FF), 12.0)];
        let (mut of_edits, mut of_new) = (0, 0);
        for round in 0..10 {
            let pieces: &[&str] = if round % 2 == 0 { &LETTERS } else { &PIECES };
            let flow_direction = if round % 5 == 3 { FlowDirection::RightToLeft } else { FlowDirection::LeftToRight };
            let wrapping = if round % 5 == 4 { TextWrapping::WrapWithOverflow } else { TextWrapping::Wrap };
            // The first line in further than the others, or hanging out, and letters closer together.
            let (indent, spacing) = [(0.0, 0.0), (25.0, 0.0), (-25.0, 0.0), (0.0, -4.0)][[0, 0, 1, 2, 3][round / 2]];
            let properties: Rc<dyn TextParagraphProperties> = Rc::new(GenericTextParagraphProperties::with_all(
                flow_direction, TextAlignment::Left, true, true, styles[0].clone(), wrapping, 0.0, indent, spacing,
            ));
            let limit = [(f64::INFINITY, 0), (150.0, 0), (f64::INFINITY, 12)][round % 3];
            // Shaped from the glyphs before the edit, or anew.
            scope.shaper().set_concat_flags(round % 4 < 2);
            let cache = Rc::new(TextRunCache::new());
            let mut text: Vec<char> = (0..260).flat_map(|_| pieces[random(pieces.len())].chars()).collect();
            let mut held: Option<TextLayout> = None;
            for step in 0..60 {
                let near = if limit == (f64::INFINITY, 0) { text.len() } else { text.len() / 3 };
                let at = random(near + 1);
                let end = (at + [0, 0, 1, 1, 5, 40][random(6)]).min(text.len());
                let new: Vec<char> = match random(12) {
                    // A line break, and later its removal: the paragraph is cut and joined.
                    0 => vec!['\n'],
                    1 => {
                        text.retain(|character| *character != '\n');
                        Vec::new()
                    }
                    _ => (0..random(3)).flat_map(|_| pieces[random(pieces.len())].chars()).collect(),
                };
                let at = at.min(text.len());
                text.splice(at..end.clamp(at, text.len()), new);
                let whole: String = text.iter().collect();
                let length = whole.encode_utf16().count() as i32;
                // Now and then a part of the text has a colour of its own.
                let overrides: Overrides = (step % 7 == 3).then(|| {
                    let start = random(length as usize) as i32;
                    let covered = (1 + random(200) as i32).min(length - start);
                    vec![ValueSpan::new(start, covered, styles[1].clone())].into()
                });
                cache.retire();
                let lay_out = |cache| lay_out_within(&whole, overrides.clone(), &properties, None, 160.0, limit, cache);
                let before = lines_formatted();
                let edited = lay_out(Some(&cache));
                let between = lines_formatted();
                let fresh = lay_out(None);
                of_edits += between - before;
                of_new += lines_formatted() - between;
                assert_eq!(picture(&edited, length), picture(&fresh, length), "round {round}, step {step}: {whole:?}");
                if let Some(held) = held.take() {
                    held.dispose();
                }
                // The next edit finds the layout there, or gone.
                if random(2) == 0 {
                    held = Some(edited);
                } else {
                    edited.dispose();
                }
            }
            cache.dispose();
        }
        assert!(of_edits * 4 < of_new * 3, "{of_edits} lines formatted for edits, {of_new} without a cache");
    }

    /// The first line of a text is indented. A paragraph before it makes it one that is not.
    #[test]
    fn the_first_paragraph_moved_down_is_not_indented_any_more() {
        let _scope = TextTestScope::new();
        let properties: Rc<dyn TextParagraphProperties> = Rc::new(GenericTextParagraphProperties::with_all(
            FlowDirection::LeftToRight, TextAlignment::Left, true, true, default_properties(), TextWrapping::Wrap, 0.0, 40.0,
            0.0,
        ));
        let text = words(200).join(" ");
        let cache = Rc::new(TextRunCache::new());
        for whole in [text.clone(), format!("Before it\n{text}"), text] {
            cache.retire();
            let length = whole.len() as i32;
            let edited = lay_out(&whole, None, &properties, 300.0, Some(&cache));
            let fresh = lay_out(&whole, None, &properties, 300.0, None);
            assert_eq!(picture(&edited, length), picture(&fresh, length));
        }
        cache.dispose();
    }
}
