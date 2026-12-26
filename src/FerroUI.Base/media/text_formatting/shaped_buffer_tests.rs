//! Tests of `ShapedBuffer`: the glyph index view, and the shared storage and
//! per-write generation counter that `split` and `with_bidi_level` rely on.
//!
//! Upstream runs these against a real font and shaper; they only depend on
//! the buffer mechanics, so they run unchanged on the test harness.

use std::rc::Rc;

use crate::media::text_formatting::testing::{utf16, TextTestScope};
use crate::media::text_formatting::{
    GlyphInfo, ShapedBuffer, TextLayout, TextLayoutOptions, TextShaper, TextShaperOptions,
};
use crate::media::{GlyphTypeface, TextWrapping, Typeface};
use crate::utilities::{current_locale, ReadOnlyMemory};

fn load_typeface() -> Rc<GlyphTypeface> {
    Typeface::default_typeface().glyph_typeface()
}

#[test]
fn glyph_indices_length_matches_buffer_length() {
    let _scope = TextTestScope::new();
    let buffer = ShapedBuffer::new(utf16("hello"), 5, load_typeface(), 16.0, 0);

    assert_eq!(buffer.glyph_indices().len(), 5);
    assert_eq!(buffer.length(), 5);
}

#[test]
fn indexer_set_syncs_glyph_indices() {
    let _scope = TextTestScope::new();
    let buffer = ShapedBuffer::new(utf16("ABC"), 3, load_typeface(), 16.0, 0);

    buffer.set(0, GlyphInfo::new(42, 0, 10.0));
    buffer.set(1, GlyphInfo::new(99, 1, 11.0));
    buffer.set(2, GlyphInfo::new(7, 2, 12.0));

    assert_eq!(*buffer.glyph_indices(), [42, 99, 7]);

    // And the glyph accessor still works.
    assert_eq!(buffer.get(0).glyph_index, 42);
    assert_eq!(buffer.get(1).glyph_index, 99);
    assert_eq!(buffer.get(2).glyph_index, 7);
}

#[test]
fn indexer_set_overwrite_updates_glyph_indices() {
    let _scope = TextTestScope::new();
    let buffer = ShapedBuffer::new(utf16("X"), 1, load_typeface(), 16.0, 0);

    buffer.set(0, GlyphInfo::new(10, 0, 1.0));
    assert_eq!(buffer.glyph_indices()[0], 10);

    // Mutating the entry (as the inter word justification does) keeps the parallel array in sync.
    buffer.set(0, GlyphInfo::new(10, 0, 2.0));
    assert_eq!(buffer.glyph_indices()[0], 10);

    buffer.set(0, GlyphInfo::new(33, 0, 1.0));
    assert_eq!(buffer.glyph_indices()[0], 33);
}

#[test]
fn split_ascending_preserves_glyph_indices_alignment() {
    let _scope = TextTestScope::new();

    // LTR (bidi 0): clusters ascending. Five 1-char clusters.
    let buffer = ShapedBuffer::new(utf16("ABCDE"), 5, load_typeface(), 16.0, 0);

    for (i, glyph) in [10u16, 20, 30, 40, 50].into_iter().enumerate() {
        buffer.set(i, GlyphInfo::new(glyph, i as i32, 5.0));
    }

    let split = buffer.split(2);

    let first = split.first.unwrap();
    let second = split.second.unwrap();

    assert_eq!(*first.glyph_indices(), [10, 20]);
    assert_eq!(*second.glyph_indices(), [30, 40, 50]);

    // Both halves stay in lockstep with the glyph accessor.
    assert_eq!(first.get(0).glyph_index, first.glyph_indices()[0]);
    assert_eq!(second.get(1).glyph_index, second.glyph_indices()[1]);
}

/// Addition: the same for a right to left buffer (descending clusters), which
/// upstream only covers through shaped text.
#[test]
fn split_descending_keeps_the_logical_first_half_at_the_end() {
    let _scope = TextTestScope::new();

    let buffer = ShapedBuffer::new(utf16("ABCDE"), 5, load_typeface(), 16.0, 1);

    for (i, glyph) in [50u16, 40, 30, 20, 10].into_iter().enumerate() {
        buffer.set(i, GlyphInfo::new(glyph, 4 - i as i32, 5.0));
    }

    let split = buffer.split(2);

    let first = split.first.unwrap();
    let second = split.second.unwrap();

    assert_eq!(first.text().to_string_lossy(), "AB");
    assert_eq!(second.text().to_string_lossy(), "CDE");
    assert_eq!(*first.glyph_indices(), [20, 10]);
    assert_eq!(*second.glyph_indices(), [50, 40, 30]);
    assert_eq!(first.total_glyph_advance(), 10.0);
    assert_eq!(second.total_glyph_advance(), 15.0);
}

#[test]
fn split_at_zero_yields_empty_leading_with_empty_indices() {
    let _scope = TextTestScope::new();
    let buffer = ShapedBuffer::new(utf16("ABC"), 3, load_typeface(), 16.0, 0);

    buffer.set(0, GlyphInfo::new(10, 0, 5.0));
    buffer.set(1, GlyphInfo::new(20, 1, 5.0));
    buffer.set(2, GlyphInfo::new(30, 2, 5.0));

    let split = buffer.split(0);

    let first = split.first.unwrap();

    assert_eq!(first.glyph_indices().len(), 0);
    assert_eq!(first.length(), 0);

    assert_eq!(split.second.unwrap().glyph_indices().len(), 3);
}

/// Addition: a write through one of the buffers over one storage shows in the glyph ids of all of
/// them, asked for before or after it, and in those of no copy.
#[test]
fn a_write_shows_in_the_glyph_indices_of_every_part() {
    let _scope = TextTestScope::new();
    let buffer = ShapedBuffer::new(utf16("ABCDE"), 5, load_typeface(), 16.0, 0);
    for (i, glyph) in [10u16, 20, 30, 40, 50].into_iter().enumerate() {
        buffer.set(i, GlyphInfo::new(glyph, i as i32, 5.0));
    }
    let split = buffer.split(2);
    let (first, second) = (split.first.unwrap(), split.second.unwrap());
    assert_eq!(*first.glyph_indices(), [10, 20]);

    let copy = buffer.clone_writable();
    second.set(1, GlyphInfo::new(41, 3, 5.0));

    assert_eq!(*first.glyph_indices(), [10, 20]);
    assert_eq!(*second.glyph_indices(), [30, 41, 50]);
    assert_eq!(*buffer.glyph_indices(), [10, 20, 30, 41, 50]);
    assert_eq!(*copy.glyph_indices(), [10, 20, 30, 40, 50]);
    copy.set(0, GlyphInfo::new(11, 0, 5.0));
    assert_eq!(copy.glyph_indices()[0], 11);
    assert_eq!(buffer.glyph_indices()[0], 10);
}

// ── shared storage ──

const ASCII_TEXT: &str = "The quick brown fox";

fn shape_ascii(text: &str) -> Rc<ShapedBuffer> {
    let options = TextShaperOptions::with_all(
        Typeface::default_typeface().glyph_typeface(),
        12.0,
        0,
        Some(current_locale()),
        0.0,
        0.0,
        None,
    );

    TextShaper::current().shape_str(text, &options)
}

fn assert_close(expected: f64, actual: f64) {
    assert!((expected - actual).abs() < 0.0005, "expected {expected}, got {actual}");
}

fn with_advance_delta(glyph: GlyphInfo, delta: f64) -> GlyphInfo {
    GlyphInfo::with_offset(glyph.glyph_index, glyph.glyph_cluster, glyph.glyph_advance + delta, glyph.glyph_offset)
}

#[test]
fn split_children_survive_the_parent() {
    let _scope = TextTestScope::new();
    let parent = shape_ascii(ASCII_TEXT);

    let total_before = parent.total_glyph_advance();
    let split = parent.split(parent.text().len() as i32 / 2);

    let first = split.first.unwrap();
    let second = split.second.unwrap();

    // Prime sibling caches via the parent's cluster-cache reference
    // (children inherit the parent's prefix sums by reference).
    let _ = first.total_glyph_advance();
    let _ = second.total_glyph_advance();

    // Drop the parent first; the shared storage must stay alive for the surviving children.
    let parent_length = parent.text().len();
    drop(parent);

    assert_close(total_before, first.total_glyph_advance() + second.total_glyph_advance());
    assert_eq!(first.text().len(), parent_length / 2);
    assert!(first.length() > 0);
    assert!(second.length() > 0);
}

#[test]
fn split_parent_survives_the_children() {
    let _scope = TextTestScope::new();
    let parent = shape_ascii(ASCII_TEXT);

    let total_before = parent.total_glyph_advance();
    let split = parent.split(parent.text().len() as i32 / 2);

    drop(split);

    // The parent's own view must still be alive.
    assert_close(total_before, parent.total_glyph_advance());
    assert_eq!(parent.length(), ASCII_TEXT.len());
}

#[test]
fn with_bidi_level_alias_survives_the_original() {
    let _scope = TextTestScope::new();
    let original = shape_ascii(ASCII_TEXT);
    let total_before = original.total_glyph_advance();

    assert_eq!(original.bidi_level(), 0);

    let alias = original.with_bidi_level(2);
    let original_length = original.text().len();

    drop(original);

    assert_close(total_before, alias.total_glyph_advance());
    assert_eq!(alias.bidi_level(), 2);
    assert_eq!(alias.text().len(), original_length);
}

#[test]
fn with_bidi_level_returns_same_instance_when_level_matches() {
    let _scope = TextTestScope::new();
    let original = shape_ascii(ASCII_TEXT);

    let alias = original.with_bidi_level(original.bidi_level());

    assert!(Rc::ptr_eq(&original, &alias));
}

#[test]
fn indexer_mutation_invalidates_own_cluster_cache() {
    let _scope = TextTestScope::new();
    let buffer = shape_ascii(ASCII_TEXT);

    let advance_before = buffer.total_glyph_advance();

    // Mutate the leading glyph's advance via the setter.
    buffer.set(0, with_advance_delta(buffer.get(0), 50.0));

    // The cache must be rebuilt against the new glyph data.
    assert_close(advance_before + 50.0, buffer.total_glyph_advance());
}

#[test]
fn indexer_mutation_on_parent_invalidates_sibling_caches_after_split() {
    let _scope = TextTestScope::new();
    let parent = shape_ascii(ASCII_TEXT);
    let split = parent.split(parent.text().len() as i32 / 2);

    let first = split.first.unwrap();
    let second = split.second.unwrap();

    // Prime both children's views of the inherited cluster cache.
    let first_before = first.total_glyph_advance();
    let second_before = second.total_glyph_advance();

    // Mutate the parent's first glyph: this lives in the first child's slice but
    // bumps the generation counter of the shared storage so
    // the second child also sees the change (and rebuilds if needed).
    parent.set(0, with_advance_delta(parent.get(0), 25.0));

    assert_close(first_before + 25.0, first.total_glyph_advance());

    // The second child's range doesn't include glyph 0 so its advance is unchanged,
    // but its cache must still have been invalidated/rebuilt without error.
    assert_close(second_before, second.total_glyph_advance());
}

#[test]
fn indexer_mutation_on_child_invalidates_parent_and_sibling() {
    let _scope = TextTestScope::new();
    let parent = shape_ascii(ASCII_TEXT);
    let split = parent.split(parent.text().len() as i32 / 2);

    let first = split.first.unwrap();
    let second = split.second.unwrap();

    let parent_before = parent.total_glyph_advance();
    let _ = first.total_glyph_advance();
    let _ = second.total_glyph_advance();

    first.set(0, with_advance_delta(first.get(0), 17.0));

    assert_close(parent_before + 17.0, parent.total_glyph_advance());
}

#[test]
fn indexer_mutation_invalidates_with_bidi_level_alias_cache() {
    let _scope = TextTestScope::new();
    let original = shape_ascii(ASCII_TEXT);
    let alias = original.with_bidi_level(2);

    let alias_before = alias.total_glyph_advance();

    original.set(0, with_advance_delta(original.get(0), 33.0));

    assert_close(alias_before + 33.0, alias.total_glyph_advance());
}

// Regression: when a buffer is mutated *before* it is split / aliased,
// the shared generation is already > 0 by the time the alias
// inherits the cluster cache. The alias must copy that
// generation; otherwise its stamp stays at 0, the cache sees a mismatch on
// first access and rebuilds instead of reusing the parent's arrays — silently
// defeating the cached-split fast path.
#[test]
fn split_children_share_parent_cluster_cache_when_parent_was_mutated_before_split() {
    let _scope = TextTestScope::new();
    let parent = shape_ascii(ASCII_TEXT);

    // Mutate first so the shared generation is non-zero before the cluster cache is built.
    parent.set(0, with_advance_delta(parent.get(0), 10.0));

    // Prime the parent's cluster cache against the bumped generation.
    let _ = parent.total_glyph_advance();

    let parent_prefix = parent.cluster_prefix().unwrap();

    let split = parent.split(parent.text().len() as i32 / 2);

    let first = split.first.unwrap();
    let second = split.second.unwrap();

    // Touching the child's metrics must reuse the parent's prefix array, not rebuild a fresh one.
    let _ = first.total_glyph_advance();
    let _ = second.total_glyph_advance();

    assert!(Rc::ptr_eq(&parent_prefix, &first.cluster_prefix().unwrap()));
    assert!(Rc::ptr_eq(&parent_prefix, &second.cluster_prefix().unwrap()));
}

#[test]
fn with_bidi_level_alias_shares_cluster_cache_when_original_was_mutated_before_alias() {
    let _scope = TextTestScope::new();
    let original = shape_ascii(ASCII_TEXT);

    original.set(0, with_advance_delta(original.get(0), 7.0));

    let _ = original.total_glyph_advance();

    let original_prefix = original.cluster_prefix().unwrap();

    let alias = original.with_bidi_level(2);

    let _ = alias.total_glyph_advance();

    assert!(Rc::ptr_eq(&original_prefix, &alias.cluster_prefix().unwrap()));
}

// Addition: a line is measured from its own start, as far as it reaches (desktop-performance.md section
// 9.149). What fits is what the sums over the whole text say, for clusters of several glyphs, glyphs
// without an advance and with a negative one, both directions, and any part of a text.
#[test]
fn what_fits_in_a_width_is_what_the_sums_over_the_text_say() {
    use crate::utilities::MathUtilities;

    let _scope = TextTestScope::new();
    let typeface = shape_ascii(ASCII_TEXT).glyph_typeface().clone();
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let (mut whole, mut parts, mut narrower) = (0, 0, 0);
    for case in 0..4_000 {
        let (bidi_level, with_negative) = (next(2) as i8, case % 4 == 0);
        // One to three characters and one to three glyphs a cluster. The advances are quarters,
        // whose sums are exact in any order.
        let mut glyphs = Vec::new();
        let mut length = 0;
        for _ in 0..1 + next(40) {
            for _ in 0..[1, 1, 1, 2, 3][next(5)] {
                let quarters = next(40) as f64 - if with_negative { 8.0 } else { 0.0 };
                let advance = if next(8) == 0 { 0.0 } else { quarters / 4.0 };
                glyphs.push(GlyphInfo::new(1 + next(9) as u16, length, advance));
            }
            length += [1, 1, 1, 2, 3][next(5)];
        }
        if bidi_level == 1 {
            glyphs.reverse();
        }
        let text = ReadOnlyMemory::from_vec(vec![u16::from(b'a'); length as usize]);
        let buffer = ShapedBuffer::from_glyphs(text, glyphs, typeface.clone(), 12.0, bidi_level);
        // A part of it, as the second line of a text is.
        let part = match buffer.split(next(length as usize) as i32).second {
            Some(second) if case % 3 != 0 => second,
            _ => buffer,
        };
        // The sums are those of another buffer over the same glyphs, which builds them for itself.
        let sums = part.sharing();
        let total = sums.total_glyph_advance();
        assert_eq!(part.advance(), total, "case {case}");
        let mut clusters: Vec<i32> = part.glyph_infos().iter().map(|glyph| glyph.glyph_cluster).collect();
        clusters.sort_unstable();
        clusters.dedup();
        let first_length = clusters.get(1).map_or(part.text().len() as i32, |second| second - clusters[0]);
        assert_eq!(part.first_cluster_char_length(), first_length, "case {case}");

        for length in 0..=part.text().len() as i32 + 1 {
            assert_eq!(part.leading_advance(length), sums.get_char_range_width(0, length), "case {case} to {length}");
        }

        for width in [0.0, -1.0, total, total - 0.25, next(200) as f64 / 4.0, next(800) as f64 / 4.0] {
            let expected = if MathUtilities::greater_than(total, width) {
                Err(sums.find_leading_char_count_within_width(width))
            } else {
                Ok(total)
            };
            let fitting = part.fit(width);
            assert_eq!(fitting, expected, "case {case} in {width}");
            whole += usize::from(fitting.is_ok());
            parts += usize::from(matches!(fitting, Err(length) if length > 0));
            narrower += usize::from(fitting.is_ok() && with_negative);
        }
        assert_eq!(part.fit(f64::INFINITY), Ok(0.0));
    }
    assert!(whole > 4_000 && parts > 4_000 && narrower > 500, "{whole} whole, {parts} in part, {narrower}");
}

/// Three lines of a long paragraph cost three lines, however much text follows them.
#[test]
fn the_lines_of_a_text_read_their_own_glyphs() {
    use crate::media::text_formatting::shaped_buffer::GLYPHS_MEASURED;

    let _scope = TextTestScope::new();
    let measured = |words: usize| {
        let before = GLYPHS_MEASURED.with(|count| count.get());
        let layout = TextLayout::new(
            &"word ".repeat(words),
            Typeface::default_typeface(),
            TextLayoutOptions {
                font_size: 12.0,
                text_wrapping: TextWrapping::Wrap,
                max_width: 200.0,
                max_lines: 3,
                ..TextLayoutOptions::default()
            },
        );
        assert_eq!(layout.text_lines().len(), 3);
        let characters: i32 = layout.text_lines().iter().map(|line| line.length()).sum();
        (GLYPHS_MEASURED.with(|count| count.get()) - before, characters as usize)
    };
    let (of_short, characters) = measured(200);
    // Three lines, and the one that tells that there is more: each is read when it is measured, up
    // to the word that does not fit, and once more for its width.
    assert!(of_short <= 4 * characters, "{of_short} glyphs read for {characters} characters");
    assert_eq!(measured(4_000), (of_short, characters));

    // The widths a layout holds at are found from the first word of each line.
    let layout = TextLayout::new(
        &"word ".repeat(200),
        Typeface::default_typeface(),
        TextLayoutOptions {
            font_size: 12.0,
            text_wrapping: TextWrapping::Wrap,
            max_width: 200.0,
            ..TextLayoutOptions::default()
        },
    );
    let before = GLYPHS_MEASURED.with(|count| count.get());
    assert!(layout.width_hold().is_some());
    assert_eq!(GLYPHS_MEASURED.with(|count| count.get()) - before, "word".len() * (layout.text_lines().len() - 1));
}

/// A part of a buffer is what splitting it twice gives, and there is none that cuts a cluster.
#[test]
fn a_part_of_a_buffer_is_what_two_splits_give() {
    let _scope = TextTestScope::new();
    let typeface = shape_ascii(ASCII_TEXT).glyph_typeface().clone();
    // Clusters of one to three characters, of one or two glyphs.
    let clusters = [(0, 1), (1, 1), (2, 2), (5, 1), (6, 2), (8, 1), (9, 1)];
    let length = 11;
    for bidi_level in [0, 1, 2, 3] {
        let mut glyphs: Vec<GlyphInfo> = clusters
            .iter()
            .flat_map(|&(cluster, count)| (0..count).map(move |glyph| (cluster, glyph)))
            .map(|(cluster, glyph)| GlyphInfo::new(10 * cluster as u16 + glyph, cluster + 100, 3.0))
            .collect();
        if bidi_level & 1 != 0 {
            glyphs.reverse();
        }
        let text = ReadOnlyMemory::from_vec((0..length as u16).collect());
        let buffer = ShapedBuffer::from_glyphs(text, glyphs, typeface.clone(), 12.0, bidi_level);
        let starts_cluster = |at: i32| at == length || clusters.iter().any(|&(cluster, _)| cluster == at);
        for start in 0..length {
            for end in start + 1..=length {
                let part = buffer.part(start, end - start);
                if !starts_cluster(start) || !starts_cluster(end) {
                    assert!(part.is_none(), "{start}..{end}");
                    continue;
                }
                let rest = if start == 0 { buffer.clone() } else { buffer.split(start).second.unwrap() };
                let expected = rest.split(end - start).first.unwrap();
                let part = part.unwrap();
                assert_eq!(part.text().span(), expected.text().span(), "{start}..{end}");
                assert_eq!(*part.glyph_infos(), *expected.glyph_infos(), "{start}..{end}");
                assert_eq!(part.bidi_level(), bidi_level);
            }
        }
        assert!(buffer.part(3, length).is_none());
    }
}
