use crate::*;
use ferroui_platform_core::FerroLocator;
use ferroui_render::Renderer;
use ferroui_rendering_contracts::platform::{
    IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl,
};
use smallvec::{smallvec, SmallVec};
use std::rc::Rc;

/// Runs a test with the fonts of the system. Nothing in the tests depends on which fonts it has.
fn with_context(test: impl FnOnce(&TextContext)) {
    let _scope = FerroLocator::enter_scope();
    let renderer = Renderer::new().unwrap();
    let locator = FerroLocator::current_mutable();
    locator
        .bind::<dyn IFontManagerImpl>()
        .to_constant(renderer.font_manager().clone());
    locator
        .bind::<dyn ITextShaperImpl>()
        .to_constant(renderer.text_shaper().unwrap().clone());
    locator
        .bind::<dyn IPlatformRenderInterface>()
        .to_constant(renderer.render_interface().clone());
    test(&TextContext::new());
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn run(context: &TextContext, length: usize, style: &RunStyle) -> Run {
    Run {
        length,
        style: context.style(style),
        content: RunContent::Text,
    }
}

fn shape_with(
    context: &TextContext,
    text: &str,
    style: &RunStyle,
    change: impl FnOnce(&mut ParagraphSource),
) -> ShapedParagraph {
    let text = units(text);
    let runs = [run(context, text.len(), style)];
    let mut source = ParagraphSource::new(&text, &runs, context.style(style));
    change(&mut source);
    context.shape(&source)
}

fn shape(context: &TextContext, text: &str) -> ShapedParagraph {
    shape_with(context, text, &RunStyle::new("", 20.0), |_| {})
}

fn lines_of(paragraph: &ShapedParagraph, lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|line| String::from_utf16_lossy(&paragraph.text()[line.range()]))
        .collect()
}

#[test]
fn a_paragraph_wraps_between_words_and_its_lines_cover_the_text() {
    with_context(|context| {
        let paragraph = shape(context, "one two three four five six seven");
        let width = paragraph.advance(0, 13) + 1.0;
        let lines = paragraph.break_lines(context, &LineOptions::new(width));
        assert_eq!(lines_of(&paragraph, &lines)[0], "one two three ");
        assert!(lines.len() >= 3);
        assert_eq!(lines.first().unwrap().start, 0);
        assert_eq!(lines.last().unwrap().end as usize, paragraph.len());
        assert!(lines.windows(2).all(|pair| pair[0].end == pair[1].start));
        assert!(lines
            .iter()
            .all(|line| line.width <= width && line.ascent > 0.0));
        assert_eq!(lines.last().unwrap().ends, LineEnd::Paragraph);
        // The space at the end of a line hangs outside of its width.
        assert!((lines[0].width - paragraph.advance(0, 13)).abs() < 1e-6);
    });
}

#[test]
fn an_empty_paragraph_and_the_text_behind_a_last_break_have_a_line() {
    with_context(|context| {
        let empty = shape(context, "");
        let lines = empty.break_lines(context, &LineOptions::new(100.0));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].ascent > 0.0);
        let broken = shape(context, "a\u{B}");
        let lines = broken.break_lines(context, &LineOptions::new(100.0));
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].ends, LineEnd::Break(BreakKind::Line));
        assert_eq!((lines[1].start, lines[1].end), (2, 2));
        assert_eq!(broken.hit(&lines[0], 90.0).offset, 1);
    });
}

#[test]
fn a_word_wider_than_the_line_is_divided_only_when_it_has_to() {
    with_context(|context| {
        let paragraph = shape(context, "incomprehensibilities");
        let mut options = LineOptions::new(paragraph.advance(0, 5));
        options.force = false;
        assert!(paragraph.break_line(context, 0, &options).is_none());
        options.force = true;
        let lines = paragraph.break_lines(context, &options);
        assert_eq!(lines[0].end, 5);
        let lines = paragraph.break_lines(context, &LineOptions::new(0.0));
        assert_eq!(
            lines_of(&paragraph, &lines).join("|"),
            "i|n|c|o|m|p|r|e|h|e|n|s|i|b|i|l|i|t|i|e|s"
        );
    });
}

#[test]
fn tabs_stop_at_their_positions() {
    with_context(|context| {
        let paragraph = shape(context, "a\tb\tcc\t1,234.5\td");
        let tab = |position, align| TabStop {
            position,
            align,
            leader: 3,
        };
        let tabs = [
            tab(100.0, TabAlign::Left),
            tab(300.0, TabAlign::Right),
            tab(400.0, TabAlign::Decimal),
            tab(600.0, TabAlign::Center),
        ];
        let options = LineOptions {
            tabs: &tabs,
            origin: 10.0,
            ..LineOptions::new(1000.0)
        };
        let line = paragraph.break_line(context, 0, &options).unwrap();
        let at = |offset| paragraph.position(&line, offset, false) + 10.0;
        assert!((at(2) - 100.0).abs() < 0.01);
        assert!((at(6) - 300.0).abs() < 0.01, "{}", at(6));
        assert!((at(12) - 400.0).abs() < 0.01, "{}", at(12));
        let middle = (at(15) + paragraph.position(&line, 16, true) + 10.0) / 2.0;
        assert!((middle - 600.0).abs() < 0.01, "{middle}");
        assert_eq!(line.tabs.len(), 4);
        assert!(paragraph
            .visual_runs(&line)
            .filter(|run| *run.kind == ItemKind::Tab)
            .all(|run| run.leader() == 3));
        // Behind the last stop the default ones follow.
        let paragraph = shape(context, "a\tb\tc");
        let options = LineOptions {
            tabs: &tabs[..1],
            default_tab: 70.0,
            ..LineOptions::new(1000.0)
        };
        let line = paragraph.break_line(context, 0, &options).unwrap();
        assert!((paragraph.position(&line, 4, false) - 140.0).abs() < 0.01);
    });
}

#[test]
fn a_tab_to_an_edge_needs_no_stop() {
    with_context(|context| {
        let text = units("a\tmid\tend");
        let style = RunStyle::new("", 20.0);
        let to = |align, indents| Run {
            content: RunContent::TabTo(TabTo {
                align,
                indents,
                leader: 1,
            }),
            ..run(context, 1, &style)
        };
        let runs = [
            run(context, 1, &style),
            to(TabAlign::Center, false),
            run(context, 3, &style),
            to(TabAlign::Right, true),
            run(context, 3, &style),
        ];
        let source = ParagraphSource::new(&text, &runs, context.style(&style));
        let paragraph = context.shape(&source);
        let mut options = LineOptions::new(300.0);
        options.origin = 20.0;
        options.column = 400.0;
        let [line] = &paragraph.break_lines(context, &options)[..] else {
            panic!("one line expected");
        };
        // The middle of the column, seen from the start of the line, and the end of the line.
        let middle = (paragraph.position(line, 2, false) + paragraph.position(line, 5, true)) / 2.0;
        assert!((middle - 180.0).abs() < 0.01, "{middle}");
        let end = paragraph.position(line, 9, true);
        assert!((end - 300.0).abs() < 0.01, "{end}");
        assert_eq!(line.tabs[0].leader, 1);
    });
}

#[test]
fn text_behind_a_tab_wraps_to_the_next_line() {
    with_context(|context| {
        let paragraph = shape(context, "a\tlonger words");
        let options = LineOptions {
            default_tab: 100.0,
            ..LineOptions::new(110.0)
        };
        let lines = paragraph.break_lines(context, &options);
        assert_eq!(lines_of(&paragraph, &lines)[0], "a\t");
    });
}

#[test]
fn lines_are_aligned_and_justified() {
    with_context(|context| {
        let text = "aaa bbb ccc ddd";
        let paragraph = shape(context, text);
        let width = paragraph.advance(0, 11) + 10.0;
        let line = |alignment| {
            let options = LineOptions {
                alignment,
                ..LineOptions::new(width)
            };
            paragraph.break_lines(context, &options)
        };
        let centered = &line(Alignment::Center)[0];
        assert!((centered.offset - 5.0).abs() < 1e-3);
        let end = &line(Alignment::End)[0];
        assert!((end.offset - 10.0).abs() < 1e-3);
        let justified = line(Alignment::Justify);
        assert!((paragraph.position(&justified[0], 11, true) - width).abs() < 1e-3);
        // Two spaces share the room.
        let moved = paragraph.position(&justified[0], 4, false) - paragraph.advance(0, 4);
        assert!((moved - 5.0).abs() < 1e-3);
        // The last line stays as it is.
        assert_eq!(justified[1].offset, 0.0);
        assert!((justified[1].width - paragraph.advance(12, 15)).abs() < 1e-6);
        let glyphs: f64 = paragraph
            .visual_runs(&justified[0])
            .filter_map(|run| run.glyph_run(0.0))
            .flat_map(|run| run.glyph_list())
            .map(|glyph| glyph.glyph_advance)
            .sum();
        assert!((glyphs - width - paragraph.advance(11, 12)).abs() < 1e-3);
    });
}

#[test]
fn positions_hits_and_selections_agree() {
    with_context(|context| {
        for (text, right_to_left) in [
            ("fine office words", false),
            ("abc \u{5D0}\u{5D1}\u{5D2} def", false),
            ("\u{5D0}\u{5D1} abc \u{5D2}", true),
        ] {
            let paragraph = shape_with(context, text, &RunStyle::new("", 20.0), |source| {
                source.right_to_left = right_to_left
            });
            let lines = paragraph.break_lines(context, &LineOptions::new(1000.0));
            let line = &lines[0];
            for offset in 0..paragraph.len() {
                let spans = paragraph.selection(line, offset, offset + 1);
                assert_eq!(spans.len(), 1, "{text} {offset}");
                let (x, width) = spans[0];
                assert!(width > 0.0);
                let front = paragraph.position(line, offset, false);
                let back = paragraph.position(line, offset + 1, true);
                assert!(
                    (front.min(back) - x).abs() < 0.01
                        && (front.max(back) - x - width).abs() < 0.01,
                    "{text} {offset}"
                );
                let hit = paragraph.hit(line, front + (back - front) * 0.2);
                assert_eq!(hit.offset, offset, "{text}");
                assert!(hit.inside);
            }
            let all = paragraph.selection(line, 0, paragraph.len());
            assert_eq!(all.len(), 1);
            if right_to_left {
                assert!((all[0].0 + all[0].1 - 1000.0).abs() < 0.01);
            }
        }
    });
}

#[test]
fn a_selection_in_mixed_text_has_two_parts() {
    with_context(|context| {
        let paragraph = shape(context, "ab \u{5D0}\u{5D1}\u{5D2}");
        let line = &paragraph.break_lines(context, &LineOptions::new(1000.0))[0];
        assert_eq!(paragraph.selection(line, 1, 4).len(), 2);
        // The direction of the run wins for the characters without one.
        let style = RunStyle {
            right_to_left: true,
            ..RunStyle::new("", 20.0)
        };
        let paragraph = shape_with(context, "...", &style, |_| {});
        assert!(paragraph.items().iter().all(|item| item.level == 1));
    });
}

#[test]
fn hidden_text_takes_no_room_and_does_not_keep_words_apart() {
    with_context(|context| {
        let text = units("one TC field two three");
        let style = RunStyle::new("", 20.0);
        let mut runs = [
            run(context, 4, &style),
            run(context, 8, &style),
            run(context, 10, &style),
        ];
        runs[1].content = RunContent::Hidden;
        let paragraph = context.shape(&ParagraphSource::new(&text, &runs, context.style(&style)));
        assert_eq!(paragraph.advance(4, 12), 0.0);
        let plain = shape(context, "one  two three");
        assert!((paragraph.advance(0, text.len()) - plain.advance(0, 14)).abs() < 1e-6);
        let line = paragraph
            .break_line(context, 0, &LineOptions::new(paragraph.advance(0, 14)))
            .unwrap();
        assert_eq!(line.end, 13);
        assert_eq!(line.content_end, 3);
        assert_eq!(paragraph.visual_runs(&line).count(), 2);
    });
}

#[test]
fn an_object_takes_its_room_and_raises_the_line() {
    with_context(|context| {
        let text = units("a \u{FFFC} b");
        let style = RunStyle::new("", 20.0);
        let mut runs = [
            run(context, 2, &style),
            run(context, 1, &style),
            run(context, 2, &style),
        ];
        runs[1].content = RunContent::Object(InlineObject {
            width: 50.0,
            ascent: 80.0,
            descent: 7.0,
        });
        let paragraph = context.shape(&ParagraphSource::new(&text, &runs, context.style(&style)));
        let line = &paragraph.break_lines(context, &LineOptions::new(1000.0))[0];
        assert_eq!(line.ascent, 80.0);
        assert!(line.descent >= 7.0);
        let object = paragraph
            .visual_runs(line)
            .find(|run| run.object().is_some())
            .unwrap();
        assert_eq!(object.width, 50.0);
        assert_eq!(object.run, 1);
        assert_eq!(paragraph.hit(line, object.x + 10.0).offset, 2);
        assert_eq!(paragraph.hit(line, object.x + 40.0).offset, 3);
    });
}

#[test]
fn a_word_is_divided_with_a_hyphen() {
    struct Everywhere;
    impl Hyphenator for Everywhere {
        fn divide(&self, word: &[u16], _: Option<&str>) -> SmallVec<[usize; 8]> {
            (2..word.len() - 1).collect()
        }
    }
    with_context(|context| {
        let paragraph = shape(context, "a hyphenation");
        let mut options = LineOptions::new(paragraph.advance(0, 8));
        options.hyphenator = Some(&Everywhere);
        let line = paragraph.break_line(context, 0, &options).unwrap();
        assert_eq!(line.ends, LineEnd::Hyphen);
        assert!(line.end > 3 && line.end < 8 && line.width <= options.width);
        assert!(paragraph.hyphen_run(context, &line, 0.0).is_some());
        // A soft hyphen is seen where a line ends at it only.
        let paragraph = shape(context, "a hyphen\u{AD}ation");
        assert_eq!(paragraph.advance(8, 9), 0.0);
        let options = LineOptions::new(paragraph.advance(0, 11));
        let line = paragraph.break_line(context, 0, &options).unwrap();
        assert_eq!((line.end, line.ends), (9, LineEnd::Hyphen));
    });
}

#[test]
fn capitals_spacing_and_scale_change_the_text() {
    with_context(|context| {
        let style = RunStyle::new("", 20.0);
        let plain = shape(context, "AbC");
        let upper = shape_with(
            context,
            "AbC",
            &RunStyle {
                caps: Caps::All,
                ..style.clone()
            },
            |_| {},
        );
        assert_eq!(String::from_utf16_lossy(upper.text()), "ABC");
        let small = shape_with(
            context,
            "AbC",
            &RunStyle {
                caps: Caps::Small,
                ..style.clone()
            },
            |_| {},
        );
        assert_eq!(
            small
                .items()
                .iter()
                .map(|item| item.size)
                .collect::<Vec<_>>(),
            [20.0, 16.0, 20.0]
        );
        let spaced = shape_with(
            context,
            "AbC",
            &RunStyle {
                spacing: 2.0,
                scale: 0.5,
                ..style.clone()
            },
            |_| {},
        );
        assert!((spaced.advance(0, 3) - plain.advance(0, 3) * 0.5 - 6.0).abs() < 1e-3);
        let raised = shape_with(context, "AbC", &RunStyle { rise: 5.0, ..style }, |_| {});
        let options = LineOptions::new(1000.0);
        let (plain, raised) = (
            &plain.break_lines(context, &options)[0],
            &raised.break_lines(context, &options)[0],
        );
        assert!((raised.ascent - plain.ascent - 5.0).abs() < 1e-3);
    });
}

#[test]
fn text_without_features_has_the_widths_of_its_characters() {
    with_context(|context| {
        let style = RunStyle {
            kerning: false,
            ligatures: false,
            contextual: false,
            ..RunStyle::new("", 20.0)
        };
        let whole = shape_with(context, "AVfiż office", &style, |_| {});
        let sum: f64 = "AVfiż office"
            .chars()
            .map(|char| shape_with(context, &char.to_string(), &style, |_| {}).advance(0, 1))
            .sum();
        assert!((whole.advance(0, whole.len()) - sum).abs() < 1e-3);
    });
}

#[test]
fn east_asian_text_breaks_between_characters_and_keeps_its_distance() {
    with_context(|context| {
        let text = "漢字かな交じり文ABC漢字";
        let paragraph = shape(context, text);
        let options = LineOptions {
            alignment: Alignment::Justify,
            ..LineOptions::new(paragraph.advance(0, 5) + 3.0)
        };
        let lines = paragraph.break_lines(context, &options);
        assert!(lines.len() > 2);
        assert!(
            (paragraph.position(&lines[0], lines[0].content_end as usize, true) - options.width)
                .abs()
                < 0.01
        );
        let spaced = shape_with(context, text, &RunStyle::new("", 20.0), |source| {
            source.auto_space_letters = true
        });
        assert!((spaced.advance(0, 13) - paragraph.advance(0, 13) - 10.0).abs() < 1e-3);
        let glyphs: f64 = spaced
            .visual_runs(&spaced.break_lines(context, &LineOptions::new(5000.0))[0])
            .filter_map(|run| run.glyph_run(0.0))
            .flat_map(|run| run.glyph_list())
            .map(|glyph| glyph.glyph_advance)
            .sum();
        assert!((glyphs - spaced.advance(0, 13)).abs() < 1e-3);
        let kinsoku = shape_with(context, "漢字漢字", &RunStyle::new("", 20.0), |source| {
            source.kinsoku = Kinsoku {
                not_at_start: &[0x5B57],
                not_at_end: &[],
            };
        });
        let line = kinsoku
            .break_line(context, 0, &LineOptions::new(kinsoku.advance(0, 3)))
            .unwrap();
        assert_eq!(line.end, 2);
    });
}

#[test]
fn a_breakpoint_for_every_width_gives_lines_that_fit() {
    with_context(|context| {
        let text = "The quick (brown) fox\tjumps over the lazy dog - again, and again; 漢字かな「交じり」文。 \u{627}\u{644}\u{633}\u{644}\u{627}\u{645} \u{639}\u{644}\u{64A}\u{643}\u{645} end.";
        let paragraph = shape(context, text);
        for alignment in [Alignment::Start, Alignment::Justify, Alignment::Distribute] {
            for width in 1..120 {
                let options = LineOptions {
                    alignment,
                    ..LineOptions::new(f64::from(width) * 5.0)
                };
                let lines = paragraph.break_lines(context, &options);
                assert_eq!(lines.last().unwrap().end as usize, paragraph.len());
                for line in &lines {
                    assert!(line.end > line.start);
                    let single = line.end - line.start <= 2;
                    assert!(
                        single || line.width <= options.width + 0.02,
                        "{} {}",
                        line.width,
                        options.width
                    );
                    let width: f64 = paragraph.visual_runs(line).map(|run| run.width).sum();
                    assert!(width.is_finite());
                }
            }
        }
        assert!(
            paragraph.min_width() > 0.0
                && paragraph.min_width() < paragraph.advance(0, paragraph.len())
        );
    });
}

#[test]
fn styles_are_resolved_once_and_symbols_have_unicode_forms() {
    with_context(|context| {
        let style = RunStyle::new("", 20.0);
        assert!(Rc::ptr_eq(
            &context.style(&style),
            &context.style(&style.clone())
        ));
        assert_eq!(symbol_to_unicode("Symbol", 0xF0B7), Some(0x2022));
        assert_eq!(symbol_to_unicode("wingdings", 0xA7), Some(0x25AA));
        assert_eq!(symbol_to_unicode("Monotype Sorts", 0x6C), Some(0x25CF));
        assert_eq!(symbol_to_unicode("ZapfDingbats", 0xF0E2), Some(0x27A2));
        assert_eq!(symbol_to_unicode("Arial", 0x41), None);
        let places: SmallVec<[usize; 8]> = smallvec![1];
        assert_eq!(places.len(), 1);
    });
}
