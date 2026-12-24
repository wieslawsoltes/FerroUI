//! The layout that holds its line in one piece (a FerroUI addition,
//! docs/porting/desktop-performance.md, section 9.140) answers every question as the layout the
//! formatter makes does: random texts, fonts, sizes, spacings, decorations, trimmings and
//! constraints, each asked before and after the line was made.

use std::rc::Rc;
use std::sync::Arc;

use crate::media::immutable::ImmutableSolidColorBrush;
use crate::media::text_formatting::testing::{
    paragraph_properties, run_properties, SingleBufferTextSource, TextTestScope, CJK_FAMILY,
};
use crate::media::text_formatting::text_layout_cache::IDLE_CAPACITY;
use crate::media::text_formatting::{
    GenericTextParagraphProperties, GenericTextRunProperties, ITextDrawingSink, ITextSource, ShapedTextRun, TextLayout,
    TextParagraphProperties,
};
use crate::media::{
    BaselineAlignment, Colors, FlowDirection, GlyphRun, IBrush, IPen, TextAlignment, TextDecorations, TextLineBounds,
    TextTrimming, TextWrapping, Typeface,
};
use crate::platform::IGlyphRunImpl;
use crate::{Matrix, Point, Rect};

/// A sink that takes platform glyph runs, as a recording does, and writes down what is drawn.
#[derive(Default)]
struct Drawing {
    calls: Vec<String>,
    glyph_runs: Vec<Arc<dyn IGlyphRunImpl>>,
    transforms: Vec<Matrix>,
}

impl Drawing {
    fn origin(&self) -> Point {
        self.transforms.iter().fold(Point::default(), |origin, matrix| origin.transform(*matrix))
    }

    fn glyph_run(&mut self, foreground: &Rc<dyn IBrush>, origin: Point, glyph_run: Arc<dyn IGlyphRunImpl>) {
        let brush = Rc::as_ptr(foreground) as *const ();
        self.calls.push(format!(
            "{brush:?} at {origin}: {} size {} baseline {}",
            glyph_run.bounds(),
            glyph_run.font_rendering_em_size(),
            glyph_run.baseline_origin()
        ));
        self.glyph_runs.push(glyph_run);
    }
}

impl ITextDrawingSink for Drawing {
    fn draw_glyph_run(&mut self, foreground: Option<&Rc<dyn IBrush>>, glyph_run: &Rc<GlyphRun>) {
        let origin = self.origin();
        self.glyph_run(foreground.expect("a text without a foreground is not drawn"), origin, glyph_run.platform_impl());
    }

    fn draw_glyph_run_at(
        &mut self,
        foreground: &Rc<dyn IBrush>,
        origin: Point,
        glyph_run: &dyn Fn() -> Arc<dyn IGlyphRunImpl>,
    ) -> bool {
        self.push_transform(Matrix::create_translation(origin.x, origin.y));
        let origin = self.origin();
        self.glyph_run(foreground, origin, glyph_run());
        self.pop_transform();
        true
    }

    fn draw_rectangle(&mut self, _brush: Option<&Rc<dyn IBrush>>, _pen: Option<&Rc<dyn IPen>>, rect: Rect) {
        self.calls.push(format!("rectangle {rect} at {}", self.origin()));
    }

    fn draw_rounded_rectangle(
        &mut self,
        _brush: Option<&Rc<dyn IBrush>>,
        _pen: Option<&Rc<dyn IPen>>,
        rect: Rect,
        radius: f64,
    ) {
        self.calls.push(format!("rectangle {rect} of {radius} at {}", self.origin()));
    }

    fn draw_line(&mut self, _pen: &Rc<dyn IPen>, p1: Point, p2: Point) {
        self.calls.push(format!("line {p1} {p2} at {}", self.origin()));
    }

    fn push_transform(&mut self, matrix: Matrix) {
        self.transforms.push(matrix);
    }

    fn pop_transform(&mut self) {
        self.transforms.pop();
    }
}

/// What a control asks a layout for: its size and its drawing.
fn shown(layout: &TextLayout, brush: &Rc<dyn IBrush>) -> Vec<String> {
    let mut answers = vec![
        format!("size {} {} {}", layout.width(), layout.width_including_trailing_whitespace(), layout.height()),
        format!("baseline {} line height {}", layout.baseline(), layout.line_height()),
        format!("spacing {} lines {}", layout.letter_spacing(), layout.max_lines()),
        format!("limits {} {}", layout.max_width(), layout.max_height()),
        format!("truncated {} {}", layout.is_truncated_by_height(), layout.is_truncated_by_max_lines()),
        format!("collapsed {} hold {:?}", layout.has_collapsed_lines(), layout.width_hold()),
        format!("line at {} {:?}", layout.line_origin(0), layout.line_flow_direction(0)),
    ];
    let mut drawing = Drawing::default();
    layout.draw(&mut drawing, Point::new(3.25, 7.5));
    layout.draw(&mut drawing, Point::default());
    layout.draw_with_foreground(&mut drawing, Point::new(1.0, 2.0), Some(brush));
    layout.draw_with_foreground(&mut drawing, Point::new(1.0, 2.0), None);
    assert!(drawing.transforms.is_empty());
    answers.append(&mut drawing.calls);
    answers
}

/// What an editor, a selection and an effect ask it for: ink, lines, runs, glyphs and hit tests.
fn questioned(layout: &TextLayout, length: i32) -> Vec<String> {
    let mut answers = vec![format!(
        "ink {} {} {} {}",
        layout.extent(),
        layout.overhang_after(),
        layout.overhang_leading(),
        layout.overhang_trailing()
    )];
    for line in layout.text_lines() {
        answers.push(format!(
            "line {}+{} new line {} trailing {} width {} {} height {} baseline {} start {} overflowed {} collapsed {}",
            line.first_text_source_index(),
            line.length(),
            line.new_line_length(),
            line.trailing_whitespace_length(),
            line.width(),
            line.width_including_trailing_whitespace(),
            line.height(),
            line.baseline(),
            line.start(),
            line.has_overflowed(),
            line.has_collapsed(),
        ));
        answers.push(format!(
            "ink {} {} {} {}",
            line.extent(),
            line.overhang_after(),
            line.overhang_leading(),
            line.overhang_trailing()
        ));
        for run in line.text_runs().iter() {
            let Some(shaped) = run.downcast_ref::<ShapedTextRun>() else {
                answers.push(format!("run of {}", run.length()));
                continue;
            };
            let glyphs = shaped.shaped_buffer().glyph_infos().to_vec();
            let text = String::from_utf16_lossy(run.text_span());
            answers.push(format!("{text:?} level {} {glyphs:?}", shaped.bidi_level()));
        }
        for step in -1..9 {
            let hit = line.get_character_hit_from_distance(f64::from(step) * 11.5);
            answers.push(format!("hit {} {}", hit.first_character_index(), hit.trailing_length()));
        }
    }
    for position in -1..=length + 1 {
        answers.push(format!("{position}: {:?}", layout.hit_test_text_position(position)));
        answers.push(format!("{}", layout.get_line_index_from_character_index(position, position % 2 == 0)));
    }
    for start in 0..length {
        answers.push(format!("from {start}: {:?}", layout.hit_test_text_range(start, (length - start) / 2 + 1)));
    }
    for step in -1..9 {
        let point = Point::new(f64::from(step) * 13.0, f64::from(step) * 4.0);
        let hit = layout.hit_test_point(point);
        answers.push(format!(
            "{point}: {} {} {} {:?}",
            hit.is_inside(),
            hit.is_trailing(),
            hit.text_position(),
            layout.line_index_at_y(point.y)
        ));
    }
    answers
}

/// A small deterministic generator (the tests need no randomness from the system).
struct Random(u64);

impl Random {
    fn below(&mut self, count: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % count as u64) as usize
    }

    fn one_of<T: Clone>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())].clone()
    }

    /// Whether something rare is there.
    fn rarely(&mut self) -> bool {
        self.below(10) == 0
    }

    fn text(&mut self) -> String {
        const CHARACTERS: &[u8] = b"abc defg AVAWa.,-+ 0123456789 %~!";
        let length = 1 + self.below(24);
        let mut text: String = (0..length).map(|_| char::from(self.one_of(CHARACTERS))).collect();
        if self.rarely() {
            text.insert_str(0, "  ");
        }
        if self.below(5) == 0 {
            text.push_str("   ");
        }
        if self.rarely() {
            // A character of another font, a mark, a word from right to left, a line break, a tab.
            let other = self.one_of(&["\u{6F22}", "e\u{301}", "\u{5E9}\u{5DC}", "\n", "\t"]);
            text.insert_str(self.below(text.len() + 1), other);
        }
        text
    }

    fn properties(&mut self, brush: &Rc<dyn IBrush>) -> Rc<dyn TextParagraphProperties> {
        let typeface =
            if self.rarely() { Typeface::from_name(CJK_FAMILY) } else { Typeface::default_typeface() };
        let baseline_alignment = if self.rarely() {
            self.one_of(&[BaselineAlignment::Top, BaselineAlignment::Center, BaselineAlignment::Superscript])
        } else {
            BaselineAlignment::Baseline
        };
        let run_properties = GenericTextRunProperties::with_all(
            typeface,
            self.one_of(&[9.0, 12.0, 13.3, 20.0]),
            self.rarely().then(TextDecorations::underline),
            (!self.rarely()).then(|| brush.clone()),
            self.rarely().then(|| brush.clone()),
            baseline_alignment,
            None,
            None,
        );
        let flow_direction = if self.rarely() { FlowDirection::RightToLeft } else { FlowDirection::LeftToRight };
        let text_alignment = self.one_of(&[
            TextAlignment::Left,
            TextAlignment::Left,
            TextAlignment::Center,
            TextAlignment::Right,
            TextAlignment::Justify,
            TextAlignment::Start,
            TextAlignment::End,
            TextAlignment::DetectFromContent,
        ]);
        let properties = GenericTextParagraphProperties::with_all(
            flow_direction,
            text_alignment,
            true,
            true,
            Rc::new(run_properties),
            self.one_of(&[TextWrapping::NoWrap, TextWrapping::NoWrap, TextWrapping::Wrap, TextWrapping::WrapWithOverflow]),
            self.one_of(&[0.0, f64::NAN, 8.0, 31.0]),
            0.0,
            self.one_of(&[0.0, 0.0, 1.25, -0.5]),
        )
        .with_minimum_line_height(self.one_of(&[0.0, 0.0, 26.0]));
        properties.set_line_spacing(self.one_of(&[0.0, 0.0, 3.0]));
        properties.set_text_line_bounds(self.one_of(&[
            TextLineBounds::Full,
            TextLineBounds::Full,
            TextLineBounds::TrimToCapHeight,
            TextLineBounds::TrimToBaseline,
            TextLineBounds::Tight,
        ]));
        Rc::new(properties)
    }
}

/// Says which case it was when the text itself panics, which knows nothing of it.
struct Asked<'a>(&'a str);

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("asked of {}", self.0);
        }
    }
}

#[test]
fn a_line_in_one_piece_answers_as_the_line_of_the_formatter() {
    let _scope = TextTestScope::new();
    let brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::RED));
    let other: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::BLUE));
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let (mut in_one_piece, mut trimmed, mut in_place) = (0, 0, 0);
    fill_the_cache();
    let mut retired: Option<Rc<TextLayout>> = None;

    for case in 0..3000 {
        let text = random.text();
        let properties = random.properties(&brush);
        let trimming = if random.below(4) == 0 {
            random.one_of(&[<dyn TextTrimming>::character_ellipsis(), <dyn TextTrimming>::word_ellipsis()])
        } else {
            <dyn TextTrimming>::none()
        };
        let max_width = random.one_of(&[f64::INFINITY, f64::INFINITY, 1000.0, 121.0, 60.0, 33.5]);
        let max_height = random.one_of(&[f64::INFINITY, f64::INFINITY, 10.0]);
        let max_lines = random.one_of(&[0, 0, 1]);

        // The end of the text is the end of a paragraph, as in the source of a text block.
        let source = || -> Rc<dyn ITextSource> {
            let run_properties = properties.default_text_run_properties().clone();
            Rc::new(SingleBufferTextSource::with_end_of_paragraph(&text, run_properties, true))
        };
        // Each layout is written where the last one was, whatever text that had.
        let place = retired.as_ref().map(Rc::as_ptr);
        let layout = TextLayout::shared_plain_in_place(
            retired.take(), &text, source, &properties, &trimming, max_width, max_height, max_lines, None,
        );
        in_place += usize::from(place == Some(Rc::as_ptr(&layout)));
        let expected = TextLayout::from_text_source(
            source(), properties.clone(), Some(trimming), max_width, max_height, max_lines, None,
        );
        let what = format!(
            "case {case}: {text:?} within {max_width} x {max_height}, {max_lines} lines, {:?}",
            properties.flow_direction()
        );
        let _asked = Asked(&what);

        let was_in_one_piece = layout.is_in_one_piece();
        in_one_piece += usize::from(was_in_one_piece);
        trimmed += usize::from(expected.has_collapsed_lines());

        assert_eq!(shown(&layout, &other), shown(&expected, &other), "{what}");
        assert_eq!(layout.is_in_one_piece(), was_in_one_piece, "{what}: its size and its drawing need no line");

        let length = text.encode_utf16().count() as i32;
        assert_eq!(questioned(&layout, length), questioned(&expected, length), "{what}");
        assert!(!layout.is_in_one_piece());

        // The line that was made draws, and answers for the layout.
        assert_eq!(shown(&layout, &other), shown(&expected, &other), "{what}, with its line");
        layout.dispose();
        expected.dispose();
        retired = TextLayout::is_replaceable(&layout).then_some(layout);
    }

    assert!(in_one_piece > 1000, "{in_one_piece} of 3000 texts were lines in one piece");
    assert!(trimmed > 50, "{trimmed} of 3000 texts were trimmed");
    assert!(in_place > 500, "{in_place} of 3000 layouts were written in the place of the last one");
}

/// Texts that are asked for once, until the cache keeps a layout only from its second request.
fn fill_the_cache() {
    let properties = paragraph_properties(&run_properties(12.0), TextWrapping::NoWrap);
    for index in 0..2 * IDLE_CAPACITY {
        drop(plain(&format!("once {index}"), &properties));
    }
    assert!(!plain("full", &properties).is_shared());
}

fn plain(text: &str, properties: &Rc<dyn TextParagraphProperties>) -> Rc<TextLayout> {
    TextLayout::shared_plain(
        text,
        || -> Rc<dyn ITextSource> { unreachable!("a line in one piece needs no source") },
        properties,
        &<dyn TextTrimming>::none(),
        f64::INFINITY,
        f64::INFINITY,
        0,
        None,
    )
}

/// The layout of `text` in the place of `retired`.
fn plain_in(retired: Rc<TextLayout>, text: &str, properties: &Rc<dyn TextParagraphProperties>) -> Rc<TextLayout> {
    TextLayout::shared_plain_in_place(
        Some(retired),
        text,
        || -> Rc<dyn ITextSource> { unreachable!("a line in one piece needs no source") },
        properties,
        &<dyn TextTrimming>::none(),
        f64::INFINITY,
        f64::INFINITY,
        0,
        None,
    )
}

#[test]
fn a_layout_is_written_over_only_when_nothing_else_holds_it() {
    let _scope = TextTestScope::new();
    fill_the_cache();
    let brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::RED));
    let properties = paragraph_properties(&run_properties(12.0), TextWrapping::NoWrap);
    let drawn = |layout: &Rc<TextLayout>| {
        let mut drawing = Drawing::default();
        layout.draw_with_foreground(&mut drawing, Point::default(), Some(&brush));
        drawing.glyph_runs.pop().expect("the text was drawn")
    };

    // Nothing holds the layout: the next one is where it was. What was drawn of the old text
    // (a recording, the render thread) keeps its own glyph run.
    let first = plain("12.34", &properties);
    let (place, old_run) = (Rc::as_ptr(&first), drawn(&first));
    let (old_bounds, old_shown) = (old_run.bounds(), shown(&first, &brush));
    first.dispose();
    assert!(TextLayout::is_replaceable(&first));
    let second = plain_in(first, "5,678.90", &properties);
    assert_eq!(Rc::as_ptr(&second), place);
    let new_run = drawn(&second);
    assert!(!Arc::ptr_eq(&old_run, &new_run));
    assert_eq!(old_run.bounds(), old_bounds);
    assert_eq!(shown(&second, &brush), shown(&plain("5,678.90", &properties), &brush));
    assert_ne!(shown(&second, &brush), old_shown);

    // Something holds it: it stays as it is.
    let held = second.clone();
    let held_shown = shown(&held, &brush);
    second.dispose();
    assert!(!TextLayout::is_replaceable(&second));
    let third = plain_in(second, "9", &properties);
    assert!(!Rc::ptr_eq(&third, &held));
    assert_eq!(shown(&held, &brush), held_shown);
    assert_eq!(shown(&third, &brush), shown(&plain("9", &properties), &brush));

    // So does a line that was asked for: the layout goes, the line does not.
    let line = third.text_lines()[0].clone();
    let width = line.width();
    let fourth = plain_in(third, "a longer text than that", &properties);
    assert_eq!(line.width(), width);
    assert_ne!(fourth.width(), width);

    // A layout that others share is never written over.
    let shared = plain("a longer text than that", &properties);
    assert!(shared.is_shared() && !TextLayout::is_replaceable(&shared));
}

#[test]
fn the_room_of_a_long_text_does_not_stay_with_a_short_one() {
    let _scope = TextTestScope::new();
    fill_the_cache();
    let properties = paragraph_properties(&run_properties(12.0), TextWrapping::NoWrap);
    let long = plain(&"8".repeat(120), &properties);
    let short = plain_in(long, "8", &properties);
    assert!(short.is_in_one_piece());
    assert!(short.room_for_glyphs() <= 18, "room for {} glyphs", short.room_for_glyphs());
}

#[test]
fn what_was_drawn_stays_the_same_glyph_run() {
    let _scope = TextTestScope::new();
    let brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::RED));
    let properties = paragraph_properties(&run_properties(12.0), TextWrapping::NoWrap);
    let layout = plain("12.34", &properties);
    let mut drawing = Drawing::default();

    layout.draw_with_foreground(&mut drawing, Point::default(), Some(&brush));
    layout.draw_with_foreground(&mut drawing, Point::new(4.0, 0.0), Some(&brush));
    assert!(layout.is_in_one_piece());
    // The line takes the glyph run over.
    let runs = layout.text_lines()[0].text_runs().to_vec();
    layout.draw_with_foreground(&mut drawing, Point::default(), Some(&brush));

    assert_eq!(drawing.glyph_runs.len(), 3);
    assert!(drawing.glyph_runs.iter().all(|glyph_run| Arc::ptr_eq(glyph_run, &drawing.glyph_runs[0])));
    let run = runs[0].downcast_ref::<ShapedTextRun>().expect("the text is shaped");
    assert!(Arc::ptr_eq(&run.glyph_run().platform_impl(), &drawing.glyph_runs[0]));
}

#[test]
fn a_layout_in_one_piece_lets_its_glyph_run_go() {
    let _scope = TextTestScope::new();
    let brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::RED));
    let properties = paragraph_properties(&run_properties(12.0), TextWrapping::NoWrap);
    let mut drawing = Drawing::default();
    let layout = plain("12.34", &properties);
    layout.draw_with_foreground(&mut drawing, Point::default(), Some(&brush));
    let glyph_run = drawing.glyph_runs.pop().expect("the text was drawn");
    assert_eq!(Arc::strong_count(&glyph_run), 2);

    layout.release_shared();
    assert_eq!(Arc::strong_count(&glyph_run), 1);
    // A layout that is asked again still answers.
    assert_eq!(layout.text_lines().len(), 1);
}
