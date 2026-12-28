//! Port of `Media/GlyphRunTests.cs` (base unit tests): glyph runs built from glyph advances and clusters.
//!
//! The services of upstream's tests (a mocked render interface, or a styled window with the headless one) are the
//! text test scope here: its font manager supplies the default typeface the runs are created with.

use crate::media::text_formatting::testing::{utf16, TextTestScope};
use crate::media::glyph_run::WALKED;
use crate::media::text_formatting::{GlyphInfo, ShapedBuffer};
use crate::media::{CharacterHit, GlyphInfoList, GlyphRun, Typeface};
use crate::Rect;
use std::rc::Rc;

fn create_glyph_run(glyph_advances: &[f64], glyph_clusters: &[i32], bidi_level: i32) -> Rc<GlyphRun> {
    let count = glyph_advances.len();

    let glyph_infos: Vec<GlyphInfo> =
        (0..count).map(|i| GlyphInfo::new(0, glyph_clusters[i], glyph_advances[i])).collect();

    GlyphRun::new(
        Typeface::default_typeface().glyph_typeface(),
        10.0,
        utf16(&"a".repeat(count)),
        GlyphInfoList::from(glyph_infos),
        None,
        bidi_level,
    )
}

fn start() -> TextTestScope {
    TextTestScope::new()
}

#[test]
fn should_get_distance_from_character_hit() {
    let rows: [(&[f64], &[i32], i32, i32, f64); 5] = [
        (&[30.0, 0.0, 0.0], &[0, 0, 0], 0, 0, 0.0),
        (&[30.0, 0.0, 0.0], &[0, 0, 0], 0, 3, 30.0),
        (&[10.0, 10.0, 10.0], &[0, 1, 2], 1, 0, 10.0),
        (&[10.0, 10.0, 10.0], &[0, 1, 2], 2, 0, 20.0),
        (&[10.0, 10.0, 10.0], &[0, 1, 2], 2, 1, 30.0),
    ];
    for (advances, clusters, start_index, trailing_length, expected_distance) in rows {
        let _scope = start();
        let glyph_run = create_glyph_run(advances, clusters, 0);

        let character_hit = CharacterHit::with_trailing_length(start_index, trailing_length);

        let distance = glyph_run.get_distance_from_character_hit(character_hit);

        assert_eq!(expected_distance, distance);

        glyph_run.dispose();
    }
}

#[test]
fn should_get_character_hit_from_distance() {
    let rows: [(&[f64], &[i32], f64, i32, i32, bool); 4] = [
        (&[30.0, 0.0, 0.0], &[0, 0, 0], 26.0, 0, 3, true),
        (&[10.0, 10.0, 10.0], &[0, 1, 2], 20.0, 2, 0, true),
        (&[10.0, 10.0, 10.0], &[0, 1, 2], 26.0, 2, 1, true),
        (&[10.0, 10.0, 10.0], &[0, 1, 2], 35.0, 2, 1, false),
    ];
    for (advances, clusters, distance, start_index, trailing_length_expected, is_inside_expected) in rows {
        let _scope = start();
        let glyph_run = create_glyph_run(advances, clusters, 0);

        let (text_bounds, is_inside) = glyph_run.get_character_hit_from_distance(distance);

        assert_eq!(start_index, text_bounds.first_character_index());

        assert_eq!(trailing_length_expected, text_bounds.trailing_length());

        assert_eq!(is_inside_expected, is_inside);

        glyph_run.dispose();
    }
}

#[test]
fn should_find_nearest_character_hit() {
    let rows: [(&[f64], &[i32], i32, i32, i32, i32, f64); 7] = [
        (&[10.0, 10.0, 10.0], &[10, 11, 12], 0, -1, 10, 1, 10.0),
        (&[10.0, 10.0, 10.0], &[10, 11, 12], 0, 15, 12, 1, 10.0),
        (&[30.0, 0.0, 0.0], &[0, 0, 0], 0, 0, 0, 3, 30.0),
        (&[10.0, 10.0, 10.0], &[0, 1, 2], 0, 1, 1, 1, 10.0),
        (&[10.0, 20.0, 0.0, 10.0], &[0, 1, 1, 3], 0, 2, 1, 2, 20.0),
        (&[10.0, 20.0, 0.0, 10.0], &[0, 1, 1, 3], 0, 1, 1, 2, 20.0),
        (&[10.0, 0.0, 20.0, 10.0], &[3, 1, 1, 0], 1, 1, 1, 2, 20.0),
    ];
    for (advances, clusters, bidi_level, index, expected_index, expected_length, expected_width) in rows {
        let _scope = start();
        let glyph_run = create_glyph_run(advances, clusters, bidi_level);

        let (text_bounds, width) = glyph_run.find_nearest_character_hit(index);

        assert_eq!(expected_index, text_bounds.first_character_index());

        assert_eq!(expected_length, text_bounds.trailing_length());

        assert_eq!(format!("{expected_width:.2}"), format!("{width:.2}"));

        glyph_run.dispose();
    }
}

#[test]
fn should_get_next_character_hit() {
    let rows: [(&[f64], &[i32], i32, i32, i32, i32, i32); 6] = [
        (&[30.0, 0.0, 0.0], &[0, 0, 0], 0, 0, 0, 3, 0),
        (&[0.0, 0.0, 30.0], &[0, 0, 0], 0, 0, 0, 3, 1),
        (&[30.0, 0.0, 0.0, 10.0], &[0, 0, 0, 3], 3, 0, 3, 1, 0),
        (&[10.0, 0.0, 0.0, 30.0], &[3, 0, 0, 0], 3, 0, 3, 1, 1),
        (&[10.0, 30.0, 0.0, 0.0, 10.0], &[0, 1, 1, 1, 4], 1, 0, 4, 0, 0),
        (&[10.0, 0.0, 0.0, 30.0, 10.0], &[4, 1, 1, 1, 0], 1, 0, 4, 0, 1),
    ];
    for (advances, clusters, first_character_index, trailing_length, next_index, next_length, bidi_level) in rows {
        let _scope = start();
        let glyph_run = create_glyph_run(advances, clusters, bidi_level);

        let character_hit = glyph_run
            .get_next_caret_character_hit(CharacterHit::with_trailing_length(first_character_index, trailing_length));

        assert_eq!(next_index, character_hit.first_character_index());

        assert_eq!(next_length, character_hit.trailing_length());

        glyph_run.dispose();
    }
}

#[test]
fn should_get_previous_character_hit() {
    let rows: [(&[f64], &[i32], i32, i32, i32, i32, i32); 6] = [
        (&[30.0, 0.0, 0.0], &[0, 0, 0], 0, 0, 0, 0, 0),
        (&[0.0, 0.0, 30.0], &[0, 0, 0], 0, 0, 0, 0, 1),
        (&[30.0, 0.0, 0.0, 10.0], &[0, 0, 0, 3], 3, 1, 3, 0, 0),
        (&[0.0, 0.0, 30.0, 10.0], &[3, 0, 0, 0], 3, 1, 3, 0, 1),
        (&[10.0, 30.0, 0.0, 0.0, 10.0], &[0, 1, 1, 1, 4], 4, 1, 4, 0, 0),
        (&[10.0, 0.0, 0.0, 30.0, 10.0], &[4, 1, 1, 1, 0], 4, 1, 4, 0, 1),
    ];
    for (advances, clusters, current_index, current_length, previous_index, previous_length, bidi_level) in rows {
        let _scope = start();
        let glyph_run = create_glyph_run(advances, clusters, bidi_level);

        let character_hit =
            glyph_run.get_previous_caret_character_hit(CharacterHit::new(current_index + current_length));

        assert_eq!(previous_index, character_hit.first_character_index());

        assert_eq!(previous_length, character_hit.trailing_length());

        glyph_run.dispose();
    }
}

#[test]
fn should_find_glyph_index() {
    let rows: [(&[f64], &[i32], i32); 6] = [
        (&[30.0, 0.0, 0.0], &[0, 0, 0], 0),
        (&[0.0, 0.0, 30.0], &[0, 0, 0], 1),
        (&[10.0, 10.0, 10.0, 10.0], &[0, 0, 0, 3], 0),
        (&[10.0, 10.0, 10.0, 10.0], &[3, 0, 0, 0], 1),
        (&[10.0, 10.0, 10.0, 10.0, 10.0], &[0, 1, 1, 1, 4], 0),
        (&[10.0, 10.0, 10.0, 10.0, 10.0], &[4, 1, 1, 1, 0], 1),
    ];
    for (advances, clusters, bidi_level) in rows {
        let _scope = start();
        let glyph_run = create_glyph_run(advances, clusters, bidi_level);

        if glyph_run.is_left_to_right() {
            for i in 0..clusters.len() {
                let cluster = clusters[i];

                let found = glyph_run.find_glyph_index(cluster);

                let mut expected = i;

                while expected >= 1 && clusters[expected - 1] == cluster {
                    expected -= 1;
                }

                assert_eq!(expected, found);
            }
        } else {
            for i in (1..clusters.len()).rev() {
                let cluster = clusters[i];

                let found = glyph_run.find_glyph_index(cluster);

                let mut expected = i;

                while expected + 1 < clusters.len() && clusters[expected + 1] == cluster {
                    expected += 1;
                }

                assert_eq!(expected, found);
            }
        }

        glyph_run.dispose();
    }
}

#[test]
fn should_hit_test_run_without_glyphs() {
    let _scope = start();
    let glyph_run = GlyphRun::new(
        Typeface::default_typeface().glyph_typeface(),
        10.0,
        utf16("\r\n"),
        GlyphInfoList::empty(),
        None,
        0,
    );

    assert_eq!(0.0, glyph_run.bounds().width);

    // Answered without building a platform glyph run for something that marks nothing.
    assert_eq!(Rect::default(), glyph_run.ink_bounds());

    assert_eq!(0.0, glyph_run.get_distance_from_character_hit(CharacterHit::new(0)));
    assert_eq!(0.0, glyph_run.get_distance_from_character_hit(CharacterHit::with_trailing_length(0, 2)));

    assert_eq!(0, glyph_run.find_glyph_index(0));

    let (nearest_hit, width) = glyph_run.find_nearest_character_hit(0);

    assert_eq!(0, nearest_hit.first_character_index());
    assert_eq!(2, nearest_hit.trailing_length());
    assert_eq!(0.0, width);

    let (hit_from_distance, is_inside) = glyph_run.get_character_hit_from_distance(0.0);

    assert!(!is_inside);
    assert_eq!(0, hit_from_distance.first_character_index());

    glyph_run.dispose();
}

/// The binding measures the glyphs it describes, and gets the object only when something needs it: both say the same.
#[cfg(feature = "language-binding")]
#[test]
fn glyphs_that_are_only_described_have_the_metrics_of_their_run() {
    use crate::Point;

    let _scope = start();
    let typeface = Typeface::default_typeface().glyph_typeface();
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let (mut empty, mut trailing, mut reversed) = (0, 0, 0);
    for round in 0..600 {
        let bidi_level = (round % 3) as i32;
        // Words, spaces between and behind them, and the ends of lines.
        let mut text: String = (0..random(12)).map(|_| ['a', 'W', ' ', '.', '\u{5E9}'][random(5)]).collect();
        text.push_str(["", " ", "  ", "\n", " \r\n", "\t"][random(6)]);
        let characters = utf16(&text);
        let size = [0.0, 8.0, 12.5, 40.0][random(4)];
        let origin = (random(2) == 0).then(|| Point::new(random(50) as f64, 3.0));

        let count = characters.span().len();
        let indices: Vec<u16> = (0..count).map(|_| random(80) as u16).collect();
        let by_index = GlyphRun::from_glyph_indices(typeface.clone(), size, characters.clone(), &indices, origin, bidi_level);

        // Several glyphs may be one cluster, and those of a text from right to left count down.
        let mut cluster = 0;
        let mut glyphs: Vec<GlyphInfo> = (0..count)
            .map(|at| {
                cluster = if random(3) == 0 { cluster } else { at as i32 };
                GlyphInfo::new(random(80) as u16, cluster, random(90) as f64 / 7.0)
            })
            .collect();
        if bidi_level == 1 {
            glyphs.reverse();
        }
        let by_glyph = GlyphRun::from_glyphs(typeface.clone(), size, characters.clone(), &glyphs, origin, bidi_level);

        for (run, indices, glyphs) in [(by_index, &indices[..], &[][..]), (by_glyph, &[][..], &glyphs[..])] {
            let metrics = GlyphRun::metrics_of(&typeface, size, characters.span(), indices, glyphs, bidi_level);
            assert_eq!(run.metrics(), metrics, "{text:?} of size {size}, level {bidi_level}");
            let bounds = run.bounds();
            assert_eq!((bounds.width, bounds.height), (metrics.width_including_trailing_whitespace, metrics.height));
            assert_eq!(run.baseline_origin(), origin.unwrap_or(Point::new(0.0, metrics.baseline)));
            assert_eq!(bounds.x, run.baseline_origin().x);
            empty += usize::from(count == 0);
            trailing += usize::from(metrics.trailing_whitespace_length > 0);
            reversed += usize::from(metrics.first_cluster > metrics.last_cluster || bidi_level == 1 && count > 1);
        }
    }
    assert!(empty > 10 && trailing > 100 && reversed > 100, "{empty}, {trailing}, {reversed}");
}

/// The hit of a distance within a run as it is defined: the advances are added up one after the other from the leading edge.
fn hit_by_walk(run: &GlyphRun, glyphs: &[GlyphInfo], distance: f64, is_left_to_right: bool) -> CharacterHit {
    let width = run.bounds().width;
    let mut place = if is_left_to_right { 0.0 } else { width };
    let mut under = 0;
    let in_order: Vec<usize> = if is_left_to_right { (0..glyphs.len()).collect() } else { (0..glyphs.len()).rev().collect() };
    for index in in_order {
        under = index;
        let advance = glyphs[index].glyph_advance;
        let next = if is_left_to_right { place + advance } else { place - advance };
        let is_under_distance = if is_left_to_right { next > distance } else { next < distance };
        if is_under_distance {
            break;
        }
        place = next;
    }
    let (hit, width) = run.find_nearest_character_hit(glyphs[under].glyph_cluster);
    let offset = if is_left_to_right { distance - place } else { place - distance };
    let rounded = (offset * 1000.0).round_ties_even() / 1000.0;
    if rounded > width / 2.0 { hit } else { CharacterHit::new(hit.first_character_index()) }
}

/// The advances of long runs are added up in fours: what is hit is what one addition after the other finds, at the edges and at the
/// middles too, and hardly any distance is looked for in that way.
#[test]
fn a_distance_finds_the_character_that_one_addition_after_the_other_finds() {
    let _scope = start();
    let typeface = Typeface::default_typeface().glyph_typeface();
    let mut number = 11_u32;
    let mut below = |count: u32| {
        number = number.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (number >> 16) % count
    };
    let (mut hits, mut trailing, mut walked_apart, mut apart) = (0, 0, 0, 0);
    for case in crate::tree_tests::seeds(400) {
        let count = 1 + below(70) as usize;
        let is_left_to_right = below(2) == 0;
        // Advances that add up exactly, ones that do not, and in some runs one that is negative.
        let (unit, is_narrower) = ([1.0, 0.5, 12.0 / 2816.0, 0.1][below(4) as usize], below(8) == 0);
        let mut cluster = 0;
        let mut glyphs: Vec<GlyphInfo> = (0..count)
            .map(|index| {
                let steps = if unit < 0.4 { 1 + below(2400) } else { below(16) };
                let sign = if is_narrower && below(9) == 0 { -1.0 } else { 1.0 };
                if index > 0 && below(5) > 0 {
                    cluster += 1 + below(2) as i32;
                }
                GlyphInfo::new(1, cluster, sign * f64::from(steps) * unit)
            })
            .collect();
        if !is_left_to_right {
            glyphs.reverse();
        }
        let text = utf16(&"a".repeat(cluster as usize + 1));
        let bidi_level = i8::from(!is_left_to_right);
        let buffer = ShapedBuffer::from_glyphs(text.clone(), glyphs.clone(), typeface.clone(), 10.0, bidi_level);
        let run = GlyphRun::new(typeface.clone(), 10.0, text, GlyphInfoList::from(buffer), None, bidi_level.into());

        let width = run.bounds().width;
        let mut distances: Vec<f64> = (0..40).map(|_| width * f64::from(below(10_000)) / 10_000.0).collect();
        let random = distances.len();
        let mut edge = 0.0;
        for glyph in &glyphs {
            let next = edge + glyph.glyph_advance;
            distances.extend([edge, edge.next_up(), edge.next_down(), (edge + next) / 2.0, edge + glyph.glyph_advance / 2.0 + 0.0005]);
            edge = next;
        }
        for (index, distance) in distances.into_iter().enumerate().filter(|&(_, distance)| distance > 0.0 && distance < width) {
            let before = WALKED.get();
            let (hit, is_inside) = run.get_character_hit_from_distance(distance);
            let expected = hit_by_walk(&run, &glyphs, distance, is_left_to_right);
            assert!(is_inside);
            assert_eq!(hit, expected, "case {case}: {distance} of {width}, {is_left_to_right}: {glyphs:?}");
            hits += 1;
            trailing += usize::from(hit.trailing_length() > 0);
            if index < random && unit < 0.4 && !is_narrower && count > 40 {
                apart += 1;
                walked_apart += WALKED.get() - before;
            }
        }
    }
    assert!(hits > 50_000 && trailing > 10_000 && apart > 1_000, "{hits} hits, {trailing} trailing, {apart} in long runs");
    // Those in the last glyphs, which make no four, and a few that are close to an edge.
    assert!(walked_apart * 20 < apart, "{walked_apart} of {apart} by one addition after the other");
}
