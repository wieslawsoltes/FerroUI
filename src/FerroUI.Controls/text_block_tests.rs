//! Sizes are computed from the metrics of the test fonts (see
//! `ferroui_base::media::text_formatting::testing`): every glyph advances
//! half an em and a line is 1.1 em high, so "1980" at the default size of 12
//! measures 24 x 13.2 where the reference tests, which run on a real font,
//! expect 27.95 x 14.52.

use crate::compositor_hit_testing_tests::CompositorTestServices;
use crate::documents::{InlineCollection, InlineUIContainer, Run, Span, TextElement};
use ferroui_base::media::text_formatting::testing::TextTestScope;
use crate::templates::{FuncControlTemplate, FuncTemplateNameScopeExtensions};
use crate::test_support::{boxed_str, test_scope, TestRoot};
use crate::test_support_buttons::focus_scope;
use crate::text_box_tests::templated_text_box;
use crate::{Border, Button, ContentControl, Control, Image, StackPanel, TextBlock, TextBox};
use ferroui_base::input::InputElement;
use ferroui_base::data::{BindingMode, TemplateBinding};
use ferroui_base::layout::{HorizontalAlignment, LayoutHelper, VerticalAlignment};
use ferroui_base::styling::{Selectors, Setter, Style};
use ferroui_base::media::{
    Brushes, DrawingImage, FlowDirection, FontManager, FontStyle, GeometryDrawing, IImage, RectangleGeometry,
    TextAlignment, TextDecorations, TextTrimming, TextWrapping,
};
use ferroui_base::{Rect, Ref, Size, StyledElement, Thickness, Visual};
use std::rc::Rc;

fn text_block(text: &str) -> Ref<TextBlock> {
    let text_block = TextBlock::new();
    text_block.set_text(Some(text));
    text_block
}

fn inlines_of(inlines: impl IntoIterator<Item = Ref<crate::documents::Inline>>) -> InlineCollection {
    let collection = InlineCollection::new();
    for inline in inlines {
        collection.add(inline);
    }
    collection
}

fn infinity() -> Size {
    Size::new(f64::INFINITY, f64::INFINITY)
}

/// Text blocks with the same typeface, size and brush share their run properties, and so the
/// glyph typeface those found once; a change of the fonts lets the shared ones go, so that a
/// block made again (a web font face that loaded, a collection added, removed or replaced)
/// finds its typeface with the new fonts.
#[test]
fn shared_run_properties_are_let_go_when_the_fonts_change() {
    let _scope = test_scope();
    let _text = TextTestScope::new();
    let first = text_block("Shared");
    let kept = first.default_run_properties();
    assert!(Rc::ptr_eq(&kept, &text_block("Shared").default_run_properties()));

    FontManager::current().invalidate_glyph_typefaces();
    let after = text_block("Shared").default_run_properties();
    assert!(!Rc::ptr_eq(&kept, &after));
    assert!(Rc::ptr_eq(&after, &text_block("Shared").default_run_properties()));
}

/// A new foreground is laid out from the kept runs: nothing is shaped again.
#[cfg(feature = "perf-counters")]
#[test]
fn a_new_foreground_does_not_shape_a_plain_text_again() {
    use ferroui_base::diagnostics::perf_counters::{self, PerfCounter};

    let _scope = test_scope();
    let _text = TextTestScope::new();
    let target = text_block("Hello kept shaping");
    target.set_foreground(Some(Brushes::red()));
    target.measure(Size::new(200.0, 200.0));
    let _ = target.text_layout();

    let before = perf_counters::snapshot();
    target.set_foreground(Some(Brushes::blue()));
    target.measure(Size::new(200.0, 200.0));
    let _ = target.text_layout();
    let counted = perf_counters::snapshot().since(&before);
    assert_eq!(0, counted.get(PerfCounter::TextRunCacheMisses));
    assert!(counted.get(PerfCounter::TextRunCacheHits) >= 1);
}

#[test]
fn a_new_foreground_and_new_decorations_reach_the_kept_shaping_of_a_plain_text() {
    use ferroui_base::media::text_formatting::{ShapedTextRun, TextLine};

    let _scope = test_scope();
    let _text = TextTestScope::new();
    let red: Rc<dyn ferroui_base::media::IBrush> = Brushes::red();
    let blue: Rc<dyn ferroui_base::media::IBrush> = Brushes::blue();
    let target = text_block("Hello");
    target.set_foreground(Some(red.clone()));
    target.measure(Size::new(200.0, 200.0));
    let style = |target: &TextBlock| {
        let layout = target.text_layout();
        let lines = layout.text_lines();
        let line: &dyn TextLine = &*lines[0];
        let runs = line.text_runs();
        let run = runs[0].downcast_ref::<ShapedTextRun>().expect("a shaped run");
        (run.run_properties().foreground_brush().cloned(), run.run_properties().text_decorations().cloned())
    };
    assert!(style(&target).0.is_some_and(|brush| Rc::ptr_eq(&brush, &red)));
    // The runs of a text block end with the end of the paragraph, which a restyle keeps.
    assert!(target.text_run_cache().restyle(Some(&red), None));

    target.set_foreground(Some(blue.clone()));
    target.measure(Size::new(200.0, 200.0));
    assert!(style(&target).0.is_some_and(|brush| Rc::ptr_eq(&brush, &blue)));

    target.set_text_decorations(Some(TextDecorations::underline()));
    target.measure(Size::new(200.0, 200.0));
    assert!(style(&target).1.is_some());
    target.set_text_decorations(None);
    target.measure(Size::new(200.0, 200.0));
    assert!(style(&target).1.is_none());
}

#[test]
fn default_binding_mode_should_be_one_way() {
    let _scope = test_scope();
    assert_eq!(
        TextBlock::text_property().get_metadata(TextBlock::TYPE).default_binding_mode(),
        BindingMode::OneWay
    );
}

#[test]
fn default_text_value_should_be_null() {
    let _scope = test_scope();
    let text_block = TextBlock::new();

    assert_eq!(text_block.text(), None);
}

#[test]
fn letter_spacing_property_uses_text_element_definition() {
    let _scope = test_scope();
    assert!(std::ptr::eq(
        TextElement::letter_spacing_property().as_property(),
        TextBlock::letter_spacing_property().as_property()
    ));
}

#[test]
fn calling_measure_should_update_text_layout() {
    let _scope = test_scope();
    let text_block = text_block("Hello World");
    // Wrapped: a layout that neither wraps nor trims is kept for a new width
    // (`a_layout_that_does_not_depend_on_the_width_is_kept`).
    text_block.set_text_wrapping(TextWrapping::Wrap);

    let constraint = text_block.constraint();
    assert!(constraint.width.is_nan());
    assert!(constraint.height.is_nan());

    text_block.measure(Size::new(100.0, 100.0));

    let text_layout = text_block.text_layout();

    text_block.measure(Size::new(50.0, 100.0));

    assert!(!Rc::ptr_eq(&text_layout, &text_block.text_layout()));
}

#[test]
fn should_measure_min_text_with() {
    let _scope = test_scope();
    let text_block = text_block("Hello&#10;שלום&#10;Really really really really long line");
    text_block.set_horizontal_alignment(HorizontalAlignment::Center);
    text_block.set_text_alignment(TextAlignment::DetectFromContent);
    text_block.set_text_wrapping(TextWrapping::Wrap);

    text_block.measure(Size::new(1920.0, 1080.0));

    let text_layout = text_block.text_layout();

    let constraint = LayoutHelper::round_layout_size_up(Size::new(text_layout.width(), text_layout.height()), 1.0);

    assert_eq!(text_block.desired_size(), constraint);
}

/// A text block of "Hello World" in a stack panel of a measured and
/// arranged test root.
fn attached_text_block() -> (Ref<StackPanel>, Ref<TextBlock>, Ref<TestRoot>) {
    let panel = StackPanel::new();
    let target = text_block("Hello World");
    panel.children().add(&target);
    let root = TestRoot::with_child(panel.clone());

    root.measure(infinity());
    root.arrange(Rect::from_size(root.desired_size()));

    (panel, target, root)
}

#[test]
fn detaching_should_release_text_layout() {
    let _scope = test_scope();
    let (panel, target, _root) = attached_text_block();

    assert!(target.has_text_layout());

    panel.children().remove(&target);

    assert!(!target.has_text_layout());
}

#[test]
fn detaching_should_release_text_layout_built_while_measure_is_invalid() {
    let _scope = test_scope();
    let (panel, target, _root) = attached_text_block();

    // Reading the layout back is what a render pass does, and it can happen after
    // the measure has been invalidated but before the next measure pass runs.
    target.set_font_size(target.font_size() + 1.0);
    let _ = target.text_layout();

    assert!(!target.is_measure_valid());
    assert!(target.has_text_layout());

    panel.children().remove(&target);

    assert!(!target.has_text_layout());
}

#[test]
fn reattaching_should_rebuild_text_layout() {
    let _scope = test_scope();
    let (panel, target, root) = attached_text_block();

    let expected = target.desired_size();
    assert!(expected.width > 0.0, "DesiredSize was {expected:?}");

    panel.children().remove(&target);
    panel.children().add(&target);

    root.measure(infinity());
    root.arrange(Rect::from_size(root.desired_size()));

    assert_eq!(expected, target.desired_size());
    let text_layout = target.text_layout();
    let text_runs = text_layout.text_lines()[0].text_runs();
    assert_eq!("Hello World", text_runs[0].text().to_string_lossy());
}

#[test]
fn calling_arrange_with_different_size_should_update_constraint_and_text_layout() {
    let _scope = test_scope();
    let text_block = text_block("Hello World");
    // Wrapped and centered: a left-aligned layout is kept for a new width at which it has the
    // same lines (`a_layout_that_does_not_depend_on_the_width_is_kept`,
    // `a_wrapped_layout_is_kept_at_a_wider_width_it_holds`); a centered one is not.
    text_block.set_text_wrapping(TextWrapping::Wrap);
    text_block.set_text_alignment(TextAlignment::Center);

    text_block.measure(infinity());

    let text_layout = text_block.text_layout();

    let mut constraint = LayoutHelper::round_layout_size_up(
        Size::new(text_layout.width_including_trailing_whitespace(), text_layout.height()),
        1.0,
    );

    text_block.arrange(Rect::from_size(constraint));

    // The text layout is recreated after arrange.
    let text_layout = text_block.text_layout();

    assert_eq!(text_block.constraint(), constraint);

    text_block.measure(constraint);

    assert!(Rc::ptr_eq(&text_layout, &text_block.text_layout()));

    constraint = Size::new(constraint.width + 50.0, constraint.height);

    text_block.arrange(Rect::from_size(constraint));

    assert_eq!(text_block.constraint(), constraint);

    // The text layout is recreated after arrange.
    assert!(!Rc::ptr_eq(&text_layout, &text_block.text_layout()));
}

/// Not in the reference tests (desktop-performance.md section 9.12): a wrapped, left-aligned
/// layout is kept at a width inside its width hold, wider or narrower, and has the lines a new
/// layout at that width has.
#[test]
fn a_wrapped_layout_is_kept_at_a_wider_width_it_holds() {
    let _scope = test_scope();
    let block = text_block("Lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod");
    block.set_text_wrapping(TextWrapping::Wrap);

    block.measure(Size::new(150.0, f64::INFINITY));
    let text_layout = block.text_layout();
    let (low, high) = text_layout.width_hold().expect("a wrapped left-to-right layout has a hold");
    assert!(text_layout.text_lines().len() > 1);
    let lines = |layout: &ferroui_base::media::text_formatting::TextLayout| -> Vec<(i32, i32)> {
        layout.text_lines().iter().map(|line| (line.first_text_source_index(), line.length())).collect()
    };

    for width in [low, (low + high) / 2.0, high.min(1000.0) - 0.05] {
        block.measure(Size::new(width, f64::INFINITY));
        assert!(Rc::ptr_eq(&text_layout, &block.text_layout()), "kept at {width}");
        let fresh = text_block("Lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod");
        fresh.set_text_wrapping(TextWrapping::Wrap);
        fresh.measure(Size::new(width, f64::INFINITY));
        assert_eq!(lines(&fresh.text_layout()), lines(&text_layout), "same lines at {width}");
    }

    // Beyond the hold the lines change: a new layout.
    block.measure(Size::new(high + 1.0, f64::INFINITY));
    assert!(!Rc::ptr_eq(&text_layout, &block.text_layout()));
}

/// Not in the reference tests (desktop-performance.md section 9.12): a grid measures a cell of
/// an auto row at an infinite height and then at the row's height; a layout that left no line out
/// is kept for both, while one that left lines out for height is made again for a taller one.
#[test]
fn a_layout_that_left_no_line_out_is_kept_for_a_taller_height() {
    let _scope = test_scope();
    let block = text_block("Lorem ipsum dolor sit amet consectetur adipiscing elit");
    block.set_text_wrapping(TextWrapping::Wrap);

    block.measure(Size::new(120.0, f64::INFINITY));
    let text_layout = block.text_layout();
    let height = text_layout.height();
    assert!(text_layout.text_lines().len() > 1);

    block.measure(Size::new(120.0, height));
    assert!(Rc::ptr_eq(&text_layout, &block.text_layout()), "kept at its own height");
    block.measure(Size::new(120.0, f64::INFINITY));
    assert!(Rc::ptr_eq(&text_layout, &block.text_layout()), "kept for an infinite height again");

    // A layout that left lines out for height is made again for a taller height.
    block.measure(Size::new(120.0, height / 2.0));
    let truncated = block.text_layout();
    assert!(truncated.is_truncated_by_height());
    assert!(truncated.text_lines().len() < text_layout.text_lines().len());
    block.measure(Size::new(120.0, f64::INFINITY));
    assert!(!Rc::ptr_eq(&truncated, &block.text_layout()));
    assert_eq!(text_layout.text_lines().len(), block.text_layout().text_lines().len());
}

fn line_ranges(layout: &ferroui_base::media::text_formatting::TextLayout) -> Vec<(i32, i32)> {
    layout.text_lines().iter().map(|line| (line.first_text_source_index(), line.length())).collect()
}

/// Not in the reference tests (desktop-performance.md section 9.27): trimming and a line limit
/// that changed nothing do not stop a wrapped layout from being kept inside its width hold. A
/// text measured at an unrounded width and arranged at the rounded one is laid out once.
#[test]
fn a_trimmed_limited_layout_that_left_nothing_out_is_kept_at_a_width_it_holds() {
    let _scope = test_scope();
    let make = || {
        let block = text_block("Lorem ipsum dolor sit amet elit");
        block.set_text_wrapping(TextWrapping::Wrap);
        block.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        block.set_max_lines(8);
        block
    };
    let block = make();

    block.measure(Size::new(119.763, f64::INFINITY));
    let text_layout = block.text_layout();
    assert!(text_layout.text_lines().len() > 1);
    assert!(!text_layout.has_collapsed_lines() && !text_layout.is_truncated_by_max_lines());
    assert!(text_layout.width_hold().is_some());
    let hold = <TextBlock as ferroui_base::layout::LayoutableImpl>::measure_hold_override(&block, Size::new(119.763, f64::INFINITY))
        .expect("a measure hold");
    assert!(hold.contains(Size::new(120.0, f64::INFINITY)));

    for width in [120.0, 119.5, 121.25] {
        block.arrange(Rect::from_size(Size::new(width, block.desired_size().height)));
        assert!(Rc::ptr_eq(&text_layout, &block.text_layout()), "kept when arranged at {width}");
        block.measure(Size::new(width, f64::INFINITY));
        assert!(Rc::ptr_eq(&text_layout, &block.text_layout()), "kept when measured at {width}");
        let fresh = make();
        fresh.measure(Size::new(width, f64::INFINITY));
        assert_eq!(line_ranges(&fresh.text_layout()), line_ranges(&text_layout), "same lines at {width}");
        assert_eq!(fresh.desired_size(), block.desired_size(), "same size at {width}");
    }
}

/// Not in the reference tests (section 9.27): a layout that left text out for the line limit has
/// no width hold, with or without trimming, and is made again for another width.
#[test]
fn a_layout_that_left_text_out_for_the_line_limit_is_created_again() {
    let _scope = test_scope();
    for trimming in [<dyn TextTrimming>::character_ellipsis(), <dyn TextTrimming>::none()] {
        let block = text_block("Lorem ipsum dolor sit amet elit");
        block.set_text_wrapping(TextWrapping::Wrap);
        block.set_text_trimming(trimming);
        block.set_max_lines(1);

        block.measure(Size::new(119.763, f64::INFINITY));
        let text_layout = block.text_layout();
        assert_eq!(1, text_layout.text_lines().len());
        assert!(text_layout.is_truncated_by_max_lines());
        assert_eq!(None, text_layout.width_hold());

        block.measure(Size::new(121.25, f64::INFINITY));
        assert!(!Rc::ptr_eq(&text_layout, &block.text_layout()));
    }

    // A line limit the text reaches without leaving anything out is no truncation.
    let block = text_block("Lorem ipsum dolor sit amet elit");
    block.set_text_wrapping(TextWrapping::Wrap);
    block.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    block.set_max_lines(2);
    block.measure(Size::new(119.763, f64::INFINITY));
    let text_layout = block.text_layout();
    assert_eq!(2, text_layout.text_lines().len());
    assert!(!text_layout.is_truncated_by_max_lines() && !text_layout.has_collapsed_lines());
    block.measure(Size::new(120.0, f64::INFINITY));
    assert!(Rc::ptr_eq(&text_layout, &block.text_layout()));
}

/// Not in the reference tests (section 9.27): text that does not wrap and that trimming left
/// whole has the same line at any width it fits; a trimmed one is made again.
#[test]
fn an_unwrapped_layout_that_was_not_trimmed_is_kept_at_any_width_it_fits() {
    let _scope = test_scope();
    let make = |text: &str| {
        let block = text_block(text);
        block.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        block.set_max_lines(1);
        block
    };

    let block = make("Hello world");
    block.measure(Size::new(99.613, f64::INFINITY));
    let text_layout = block.text_layout();
    assert!(!text_layout.has_collapsed_lines());
    let text_width = text_layout.width_including_trailing_whitespace();
    let hold = <TextBlock as ferroui_base::layout::LayoutableImpl>::measure_hold_override(&block, Size::new(99.613, f64::INFINITY))
        .expect("a measure hold");
    assert!(hold.contains(Size::new(text_width + 0.5, f64::INFINITY)) && hold.contains(Size::new(5000.0, f64::INFINITY)));
    assert!(!hold.contains(Size::new(text_width - 1.0, f64::INFINITY)));
    for width in [99.5, 150.0, text_width + 0.5, f64::INFINITY] {
        block.measure(Size::new(width, f64::INFINITY));
        assert!(Rc::ptr_eq(&text_layout, &block.text_layout()), "kept at {width}");
        let fresh = make("Hello world");
        fresh.measure(Size::new(width, f64::INFINITY));
        assert_eq!(line_ranges(&fresh.text_layout()), line_ranges(&text_layout));
        assert!(!fresh.text_layout().has_collapsed_lines());
        assert_eq!(fresh.desired_size(), block.desired_size());
    }
    // Narrower than the text: it is trimmed, a new layout.
    block.measure(Size::new(text_width - 10.0, f64::INFINITY));
    assert!(!Rc::ptr_eq(&text_layout, &block.text_layout()));
    assert!(block.text_layout().has_collapsed_lines());

    // A trimmed layout is made again for a wider width: more of the text fits.
    let block = make("Lorem ipsum dolor sit amet elit");
    block.measure(Size::new(99.613, f64::INFINITY));
    let trimmed = block.text_layout();
    assert!(trimmed.has_collapsed_lines());
    assert!(<TextBlock as ferroui_base::layout::LayoutableImpl>::measure_hold_override(&block, Size::new(99.613, f64::INFINITY))
        .is_none_or(|hold| !hold.contains(Size::new(120.0, f64::INFINITY))));
    block.measure(Size::new(120.0, f64::INFINITY));
    assert!(!Rc::ptr_eq(&trimmed, &block.text_layout()));
}

/// Not in the reference tests (section 9.27): inlines without a control among them are kept
/// the way a text is; with a control they are laid out again for every constraint.
#[test]
fn inlines_without_a_control_are_kept_the_way_a_text_is() {
    let _scope = test_scope();
    let make = |with_control: bool| {
        let block = TextBlock::new();
        block.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        block.set_max_lines(1);
        let inlines = block.inlines().unwrap();
        inlines.add(Run::with_text(Some("by ")));
        inlines.add(Run::with_text(Some("author")));
        inlines.add(Run::with_text(Some(" - ")));
        inlines.add(Run::with_text(Some("tag")));
        if with_control {
            inlines.add(InlineUIContainer::with_child(Border::new()));
        }
        block
    };

    let block = make(false);
    block.measure(Size::new(119.763, f64::INFINITY));
    let text_layout = block.text_layout();
    assert!(!text_layout.has_collapsed_lines());
    for width in [120.0, 119.5, 200.0] {
        block.measure(Size::new(width, f64::INFINITY));
        assert!(Rc::ptr_eq(&text_layout, &block.text_layout()), "kept at {width}");
        block.arrange(Rect::from_size(Size::new(width, block.desired_size().height)));
        assert!(Rc::ptr_eq(&text_layout, &block.text_layout()), "kept when arranged at {width}");
        let fresh = make(false);
        fresh.measure(Size::new(width, f64::INFINITY));
        assert_eq!(line_ranges(&fresh.text_layout()), line_ranges(&text_layout));
        assert_eq!(fresh.desired_size(), block.desired_size());
    }

    // A changed inline makes new runs and a new layout.
    block.inlines().unwrap().add(Run::with_text(Some("!")));
    block.measure(Size::new(200.0, f64::INFINITY));
    assert!(!Rc::ptr_eq(&text_layout, &block.text_layout()));

    let block = make(true);
    block.measure(Size::new(119.763, f64::INFINITY));
    let text_layout = block.text_layout();
    assert!(<TextBlock as ferroui_base::layout::LayoutableImpl>::measure_hold_override(&block, Size::new(119.763, f64::INFINITY)).is_none());
    block.measure(Size::new(120.0, f64::INFINITY));
    assert!(!Rc::ptr_eq(&text_layout, &block.text_layout()));
}

/// Not in the reference tests: arranging at the measured constraint keeps
/// the layout created by the measure pass.
#[test]
fn arranging_at_the_measured_constraint_should_not_recreate_the_text_layout() {
    let _scope = test_scope();
    let text_block = text_block("Hello World");

    text_block.measure(Size::new(200.0, 100.0));

    let text_layout = text_block.text_layout();

    text_block.arrange(Rect::new(0.0, 0.0, 200.0, 100.0));

    assert!(Rc::ptr_eq(&text_layout, &text_block.text_layout()));

    // A layout created while the measure is invalid is left aligned: the
    // arrange pass replaces it although the constraint is unchanged.
    text_block.set_text_alignment(TextAlignment::Center);

    let text_layout = text_block.text_layout();

    assert_eq!(text_layout.text_lines()[0].start(), 0.0);

    text_block.measure(Size::new(200.0, 100.0));
    text_block.arrange(Rect::new(0.0, 0.0, 200.0, 100.0));

    assert!(!Rc::ptr_eq(&text_layout, &text_block.text_layout()));
    assert_eq!(text_block.text_layout().text_lines()[0].start(), (200.0 - 11.0 * 6.0) / 2.0);
}

/// Not in the reference tests: the lines of a left aligned layout that
/// neither wraps nor trims do not depend on its width, so a new width keeps
/// it (DEVIATIONS.md, Text block).
#[test]
fn a_layout_that_does_not_depend_on_the_width_is_kept() {
    let _scope = test_scope();
    let text_block = text_block("Hello World");

    text_block.measure(infinity());

    let text_layout = text_block.text_layout();
    let width = text_layout.width_including_trailing_whitespace();

    text_block.arrange(Rect::new(0.0, 0.0, width + 40.0, 100.0));
    assert!(Rc::ptr_eq(&text_layout, &text_block.text_layout()));
    assert_eq!(text_block.constraint(), Size::new(width + 40.0, 100.0));

    // Narrower than the text: a line that does not wrap is still the whole
    // paragraph.
    text_block.measure(Size::new(width / 2.0, 100.0));
    assert!(Rc::ptr_eq(&text_layout, &text_block.text_layout()));

    // A height below the one of the layout may drop lines.
    text_block.measure(Size::new(width, text_layout.height() / 2.0));
    assert!(!Rc::ptr_eq(&text_layout, &text_block.text_layout()));
}

/// Not in the reference tests: a layout that depends on its width is created
/// again for a new one.
#[test]
fn a_layout_that_depends_on_the_width_is_created_again() {
    let _scope = test_scope();

    for configure in [
        (|text_block: &TextBlock| text_block.set_text_wrapping(TextWrapping::Wrap)) as fn(&TextBlock),
        |text_block| text_block.set_text_trimming(<dyn TextTrimming>::character_ellipsis()),
        |text_block| text_block.set_text_alignment(TextAlignment::Center),
    ] {
        let text_block = text_block("Hello World");
        configure(&text_block);

        text_block.measure(Size::new(200.0, 100.0));
        text_block.arrange(Rect::new(0.0, 0.0, 200.0, 100.0));

        let text_layout = text_block.text_layout();

        // A width the text does not fit: its lines change (desktop-performance.md, section 9.7).
        text_block.measure(Size::new(20.0, 100.0));
        text_block.arrange(Rect::new(0.0, 0.0, 20.0, 100.0));

        assert!(!Rc::ptr_eq(&text_layout, &text_block.text_layout()));
    }
}

/// Not in the reference tests: a left-aligned layout whose lines all fit a narrower width, or that
/// was created without a width, is kept, and its lines are the ones a new layout has
/// (desktop-performance.md, section 9.7).
#[test]
fn a_layout_whose_lines_fit_the_new_width_is_kept_and_has_the_lines_of_a_new_one() {
    let _scope = test_scope();

    for configure in [
        (|text_block: &TextBlock| text_block.set_text_wrapping(TextWrapping::Wrap)) as fn(&TextBlock),
        |text_block| text_block.set_text_trimming(<dyn TextTrimming>::character_ellipsis()),
    ] {
        for (first, second) in [(200.0, 150.0), (f64::INFINITY, 150.0)] {
            let block = text_block("Hello World");
            configure(&block);

            block.measure(Size::new(first, 100.0));
            block.arrange(Rect::new(0.0, 0.0, first.min(200.0), 100.0));
            let kept = block.text_layout();

            block.measure(Size::new(second, 100.0));
            block.arrange(Rect::new(0.0, 0.0, second, 100.0));
            assert!(Rc::ptr_eq(&kept, &block.text_layout()));

            let fresh = text_block("Hello World");
            configure(&fresh);
            fresh.measure(Size::new(second, 100.0));
            fresh.arrange(Rect::new(0.0, 0.0, second, 100.0));
            let fresh = fresh.text_layout();
            assert_eq!(kept.text_lines().len(), fresh.text_lines().len());
            assert_eq!(kept.width_including_trailing_whitespace(), fresh.width_including_trailing_whitespace());
            assert_eq!(kept.height(), fresh.height());
        }
    }
}

/// Not in the reference tests: a layout created for a height that dropped
/// lines is not kept for a taller one.
#[test]
fn a_layout_with_dropped_lines_is_not_kept_for_a_taller_constraint() {
    let _scope = test_scope();
    let text_block = text_block("One\nTwo\nThree");

    text_block.measure(infinity());
    let line_height = text_block.text_layout().height() / 3.0;

    text_block.measure(Size::new(200.0, line_height * 1.5));
    let text_layout = text_block.text_layout();
    assert_eq!(text_layout.text_lines().len(), 1);

    text_block.measure(Size::new(200.0, line_height * 3.5));
    assert!(!Rc::ptr_eq(&text_layout, &text_block.text_layout()));
    assert_eq!(text_block.text_layout().text_lines().len(), 3);

    // Lower again, down to the height the lines kept need.
    let text_layout = text_block.text_layout();
    text_block.measure(Size::new(200.0, line_height * 3.2));
    assert!(Rc::ptr_eq(&text_layout, &text_block.text_layout()));
}

#[test]
fn calling_measure_with_infinite_space_should_set_desired_size() {
    let _scope = test_scope();
    let text_block = text_block("Hello World");

    text_block.measure(infinity());

    let text_layout = text_block.text_layout();

    let constraint = LayoutHelper::round_layout_size_up(
        Size::new(text_layout.width_including_trailing_whitespace(), text_layout.height()),
        1.0,
    );

    assert_eq!(text_block.desired_size(), constraint);
}

#[test]
fn changing_inlines_collection_should_invalidate_measure() {
    let _scope = test_scope();
    let target = TextBlock::new();

    target.measure(infinity());

    assert!(target.is_measure_valid());

    target.inlines().unwrap().add(Run::with_text(Some("Hello")));

    assert!(!target.is_measure_valid());

    target.measure(infinity());

    assert!(target.is_measure_valid());
}

#[test]
fn changing_inlines_should_attach_embedded_controls_to_parents() {
    let _scope = test_scope();
    let target = TextBlock::new();

    let control = Border::new();

    let inline_ui_container = InlineUIContainer::new();
    inline_ui_container.set_child(control.clone());

    target.set_inlines(Some(inlines_of([inline_ui_container.clone().upcast()])));

    assert_eq!(control.parent(), Some(inline_ui_container.upcast::<StyledElement>()));

    assert_eq!(control.visual_parent(), Some(target.upcast::<Visual>()));
}

#[test]
fn changing_inlines_properties_should_invalidate_measure() {
    let _scope = test_scope();
    let target = TextBlock::new();

    let inline = Run::with_text(Some("Hello"));

    target.inlines().unwrap().add(inline.clone());

    target.measure(infinity());

    assert!(target.is_measure_valid());

    inline.set_foreground(Some(Brushes::green()));

    assert!(!target.is_measure_valid());
}

#[test]
fn changing_inlines_should_invalidate_measure() {
    let _scope = test_scope();
    let target = TextBlock::new();

    let inlines = inlines_of([Run::with_text(Some("Hello")).upcast()]);

    target.measure(infinity());

    assert!(target.is_measure_valid());

    target.set_inlines(Some(inlines));

    assert!(!target.is_measure_valid());
}

#[test]
fn changing_inlines_should_reset_inlines_parent() {
    let _scope = test_scope();
    let target = TextBlock::new();

    let run = Run::with_text(Some("Hello"));

    target.inlines().unwrap().add(run.clone());

    target.measure(infinity());

    assert!(target.is_measure_valid());

    target.set_inlines(None);

    assert_eq!(run.parent(), None);

    target.set_inlines(Some(inlines_of([run.clone().upcast()])));

    assert_eq!(run.parent(), Some(target.upcast::<StyledElement>()));
}

#[test]
fn changing_inline_host_should_propagate_to_nested_inlines() {
    let _scope = test_scope();
    let target = TextBlock::new();

    let span = Span::new();
    span.set_inlines(inlines_of([Run::with_text(Some("World")).upcast()]));

    let inlines = inlines_of([Run::with_text(Some("Hello ")).upcast(), span.clone().upcast()]);

    target.set_inlines(Some(inlines));

    assert_eq!(span.inline_host().and_then(|host| host.as_text_block()), Some(target));
}

#[test]
fn changing_inlines_should_reset_visual_children() {
    let _scope = test_scope();
    let target = TextBlock::new();

    target.inlines().unwrap().add_control(Border::new());

    target.measure(infinity());

    assert!(target.visual_children_count() > 0);

    target.set_inlines(None);

    assert_eq!(target.visual_children_count(), 0);
}

#[test]
fn changing_inlines_should_reset_inline_ui_container_visual_parent_on_measure() {
    let _scope = test_scope();
    let target = TextBlock::new();

    let control = Control::new();

    let run = InlineUIContainer::with_child(control.clone());

    target.inlines().unwrap().add(run.clone());

    target.measure(infinity());

    assert!(target.is_measure_valid());

    assert_eq!(control.visual_parent(), Some(target.clone().upcast::<Visual>()));

    target.set_inlines(None);

    assert_eq!(run.parent(), None);

    target.set_inlines(Some(inlines_of([Run::with_text(Some("Hello World")).upcast()])));

    assert_eq!(run.parent(), None);

    target.measure(infinity());

    assert_eq!(control.visual_parent(), None);
}

#[test]
fn inline_ui_container_child_should_be_arranged() {
    let _scope = test_scope();
    let target = TextBlock::new();

    let button = Button::new();
    button.set_content(boxed_str("12345678"));

    button.set_template(Some(FuncControlTemplate::for_type::<Button>(|_, scope| {
        let text_block = TextBlock::new();
        text_block.set_name(Some("PART_ContentPresenter".to_string()));
        text_block.bind_binding(
            TextBlock::text_property().as_property(),
            &TemplateBinding::new(ContentControl::content_property().as_property()),
        );
        text_block.register_in_name_scope(&**scope).upcast()
    })));

    let inlines = target.inlines().unwrap();
    inlines.add_text("123456");
    inlines.add(InlineUIContainer::with_child(button.clone()));
    inlines.add_text("123456");

    target.measure(infinity());
    target.arrange(Rect::from_size(target.desired_size()));

    assert!(button.is_measure_valid());
    // The reference asserts 58 with a real font. With the test font every
    // glyph advances 0.5 em of the default font size 12: 8 glyphs are 48.
    assert_eq!(button.desired_size().width, 48.0);

    target.arrange(Rect::from_size(Size::new(200.0, 50.0)));

    assert!(button.is_arrange_valid());

    // The reference asserts 43 with a real font: the 6 glyphs before the
    // button are 6 * 0.5 * 12 = 36 wide.
    assert_eq!(button.bounds().x, 36.0);
}

#[test]
fn inline_ui_container_child_should_be_constrained() {
    let _scope = test_scope();
    let target = TextBlock::new();

    let drawing = GeometryDrawing::new();
    drawing.set_geometry(RectangleGeometry::with_rect(Rect::new(0.0, 0.0, 500.0, 500.0)));
    let image = DrawingImage::with_drawing(&drawing);

    let image_control = Image::new();
    let source: Rc<dyn IImage> = image.into();
    image_control.set_source(Some(source));
    let container = InlineUIContainer::with_child(image_control.clone());

    let inlines = target.inlines().unwrap();
    inlines.add(Run::with_text(Some("The child should not be limited by position on line.")));
    inlines.add(container);

    target.measure(Size::new(100.0, 100.0));
    target.arrange(Rect::from_size(target.desired_size()));

    assert!(image_control.is_measure_valid());
    // Independent of the font: the image is uniformly stretched into the
    // constraint of the text block.
    assert_eq!(image_control.bounds().width, 100.0);
}

#[test]
fn setting_text_should_reset_inlines() {
    let _scope = test_scope();
    let target = TextBlock::new();

    target.inlines().unwrap().add(Run::with_text(Some("Hello World")));

    assert_eq!(target.text(), None);

    assert_eq!(target.inlines().unwrap().count(), 1);

    target.set_text(Some("1234"));

    assert_eq!(target.text().as_deref(), Some("1234"));

    assert_eq!(target.inlines().unwrap().count(), 0);
}

#[test]
fn setting_text_decorations_should_update_inlines() {
    let _scope = test_scope();
    let target = TextBlock::new();

    target.inlines().unwrap().add(Run::with_text(Some("Hello World")));

    assert_eq!(target.inlines().unwrap().count(), 1);

    assert!(target.inlines().unwrap().get(0).text_decorations().is_none());

    let underline = TextDecorations::underline();

    target.set_text_decorations(Some(underline.clone()));

    assert!(target.inlines().unwrap().get(0).text_decorations() == Some(underline));
}

#[test]
fn text_block_text_lines_should_be_empty() {
    let _scope = test_scope();
    let textblock = TextBlock::new();
    textblock.inlines().unwrap().add(Run::with_text(Some("123")));
    textblock.measure(Size::new(200.0, 200.0));
    let count = textblock.text_layout().text_lines()[0].text_runs().len();
    textblock.inlines().unwrap().clear();
    textblock.measure(Size::new(200.0, 200.0));
    let count1 = textblock.text_layout().text_lines()[0].text_runs().len();
    assert_ne!(count, count1);
}

#[test]
fn text_block_with_infinite_size_should_be_remeasured_after_text_layout_created() {
    let _scope = test_scope();

    let target = text_block("");
    let layout = target.text_layout();

    assert_eq!(layout.max_width(), 0.0);
    assert_eq!(layout.max_height(), 0.0);

    target.set_text(Some("foo"));
    target.measure(infinity());

    assert!(target.desired_size().width > 0.0);
    assert!(target.desired_size().height > 0.0);
}

#[test]
fn text_block_with_use_layout_rounding_true_should_round_desired_size() {
    let _scope = test_scope();

    let target = text_block("1980");

    target.measure(infinity());

    // 24 x 13.2 rounded up (the reference font gives 28 x 15).
    assert_eq!(target.desired_size(), Size::new(24.0, 14.0));
}

#[test]
fn text_block_with_use_layout_rounding_true_should_round_padding_and_desired_size() {
    let _scope = test_scope();

    let target = text_block("1980");
    target.set_padding(Thickness::uniform(2.25));

    target.measure(infinity());

    // The padding rounds to 2: 28 x 17.2 rounded up (the reference font
    // gives 32 x 19).
    assert_eq!(target.desired_size(), Size::new(28.0, 18.0));
}

#[test]
fn text_block_with_use_layout_rounding_false_should_not_round_desired_size() {
    let _scope = test_scope();

    let target = text_block("1980");
    target.set_use_layout_rounding(false);

    target.measure(infinity());

    assert_eq!(target.desired_size(), Size::new(24.0, 13.2));
}

#[test]
fn text_block_with_use_layout_rounding_false_should_not_round_bounds() {
    let _scope = test_scope();

    let target = text_block("1980");
    target.set_use_layout_rounding(false);

    target.measure(infinity());
    target.arrange(Rect::from_size(target.desired_size()));

    assert_eq!(target.bounds(), Rect::new(0.0, 0.0, 24.0, 13.2));
}

#[test]
fn text_block_with_fractional_line_height_should_not_cull_last_line_at_fractional_scaling() {
    let _scope = test_scope();

    let target = text_block("first second third");
    target.set_font_size(16.0);
    target.set_line_height(20.8);
    target.set_text_wrapping(TextWrapping::Wrap);
    target.set_width(50.0);
    target.set_horizontal_alignment(HorizontalAlignment::Left);
    target.set_vertical_alignment(VerticalAlignment::Top);
    let root = TestRoot::with_child(target.clone());
    root.set_layout_scaling(1.25);

    root.measure(infinity());
    root.arrange(Rect::from_size(root.desired_size()));

    assert_eq!(target.text_layout().text_lines().len(), 3);
}

#[test]
fn text_block_with_use_layout_rounding_false_should_not_round_padding_in_measure_override() {
    let _scope = test_scope();

    let target = text_block("1980");
    target.set_use_layout_rounding(false);
    target.set_padding(Thickness::uniform(2.25));

    target.measure(infinity());

    assert_eq!(target.desired_size(), Size::new(28.5, 17.7));
}

#[test]
fn text_block_with_use_layout_rounding_false_should_not_round_padding_in_arrange_override() {
    let _scope = test_scope();

    let target = text_block("1980");
    target.set_use_layout_rounding(false);
    target.set_padding(Thickness::uniform(2.25));

    target.measure(infinity());
    target.arrange(Rect::from_size(target.desired_size()));

    assert_eq!(target.bounds(), Rect::new(0.0, 0.0, 28.5, 17.7));
}

#[test]
fn measure_and_arrange_should_use_width_including_trailing_whitespace_for_bounds() {
    let _scope = test_scope();

    let target = text_block("fy");
    target.set_font_style(FontStyle::Italic);
    target.set_font_size(48.0);
    target.set_use_layout_rounding(false);
    target.set_padding(Thickness::new(3.0, 2.0, 5.0, 4.0));

    target.measure(infinity());

    let text_layout = target.text_layout();
    let expected_size = Size::new(text_layout.width_including_trailing_whitespace(), text_layout.height())
        .inflate(target.padding());

    assert_eq!(target.desired_size(), expected_size);

    target.arrange(Rect::from_size(target.desired_size()));

    assert_eq!(target.bounds(), Rect::from_size(expected_size));
}

/// A text block of `text` with the given wrapping and width.
fn wrapped_text_block(text: &str, text_wrapping: TextWrapping, width: f64) -> Ref<TextBlock> {
    let target = text_block(text);
    target.set_text_wrapping(text_wrapping);
    target.set_width(width);
    target
}

fn measure_and_arrange(target: &TextBlock, width: f64, height: f64) {
    target.measure(infinity());
    target.arrange(Rect::new(0.0, 0.0, width, height));
}

#[test]
fn text_block_with_wrap_max_lines_character_ellipsis_should_show_ellipsis_on_last_line() {
    let _scope = test_scope();

    const WIDTH: f64 = 106.0;
    let unbounded = wrapped_text_block(LONG_LOREM_TEXT, TextWrapping::Wrap, WIDTH);
    unbounded.set_horizontal_alignment(HorizontalAlignment::Left);
    unbounded.set_vertical_alignment(VerticalAlignment::Top);

    unbounded.measure(infinity());
    unbounded.arrange(Rect::new(0.0, 0.0, WIDTH, unbounded.desired_size().height));

    assert!(unbounded.text_layout().text_lines().len() > 2);

    let truncated = wrapped_text_block(LONG_LOREM_TEXT, TextWrapping::Wrap, WIDTH);
    truncated.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    truncated.set_max_lines(2);
    truncated.set_horizontal_alignment(HorizontalAlignment::Left);
    truncated.set_vertical_alignment(VerticalAlignment::Top);

    truncated.measure(infinity());
    truncated.arrange(Rect::new(0.0, 0.0, WIDTH, truncated.desired_size().height));

    assert_eq!(2, truncated.text_layout().text_lines().len());
    assert!(get_line_text(&truncated, 1).contains('\u{2026}'));
}

#[test]
fn text_block_with_wrap_character_ellipsis_and_height_limit_should_show_ellipsis_on_last_line() {
    let _scope = test_scope();

    const WIDTH: f64 = 180.0;

    let unbounded = wrapped_text_block(LONG_LOREM_TEXT, TextWrapping::Wrap, WIDTH);
    unbounded.set_horizontal_alignment(HorizontalAlignment::Left);
    unbounded.set_vertical_alignment(VerticalAlignment::Top);

    unbounded.measure(infinity());
    unbounded.arrange(Rect::new(0.0, 0.0, WIDTH, unbounded.desired_size().height));

    assert!(unbounded.text_layout().text_lines().len() > 3);

    let line_height = unbounded.text_layout().text_lines()[0].height();
    let constrained_height = line_height * 1.25;
    let target = wrapped_text_block(LONG_LOREM_TEXT, TextWrapping::Wrap, WIDTH);
    target.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    target.set_height(constrained_height);
    target.set_horizontal_alignment(HorizontalAlignment::Left);
    target.set_vertical_alignment(VerticalAlignment::Top);

    measure_and_arrange(&target, WIDTH, constrained_height);

    let line_count = target.text_layout().text_lines().len();
    assert!(line_count < unbounded.text_layout().text_lines().len());
    assert!(get_line_text(&target, line_count - 1).contains('\u{2026}'));
}

#[test]
fn text_block_with_wrap_max_lines_word_ellipsis_should_show_ellipsis_on_last_line() {
    let _scope = test_scope();

    const WIDTH: f64 = 106.0;
    let unbounded = wrapped_text_block(LONG_LOREM_TEXT, TextWrapping::Wrap, WIDTH);

    unbounded.measure(infinity());
    unbounded.arrange(Rect::new(0.0, 0.0, WIDTH, unbounded.desired_size().height));

    assert!(unbounded.text_layout().text_lines().len() > 2);

    let truncated = wrapped_text_block(LONG_LOREM_TEXT, TextWrapping::Wrap, WIDTH);
    truncated.set_text_trimming(<dyn TextTrimming>::word_ellipsis());
    truncated.set_max_lines(2);

    truncated.measure(infinity());
    truncated.arrange(Rect::new(0.0, 0.0, WIDTH, truncated.desired_size().height));

    assert_eq!(2, truncated.text_layout().text_lines().len());
    assert!(get_line_text(&truncated, 1).contains('\u{2026}'));
}

#[test]
fn text_block_with_wrap_word_ellipsis_and_height_limit_should_show_ellipsis_on_last_line() {
    let _scope = test_scope();

    const WIDTH: f64 = 180.0;
    let unbounded = wrapped_text_block(LONG_LOREM_TEXT, TextWrapping::Wrap, WIDTH);

    unbounded.measure(infinity());
    unbounded.arrange(Rect::new(0.0, 0.0, WIDTH, unbounded.desired_size().height));

    assert!(unbounded.text_layout().text_lines().len() > 3);

    let line_height = unbounded.text_layout().text_lines()[0].height();
    let constrained_height = line_height * 1.25;
    let target = wrapped_text_block(LONG_LOREM_TEXT, TextWrapping::Wrap, WIDTH);
    target.set_text_trimming(<dyn TextTrimming>::word_ellipsis());
    target.set_height(constrained_height);

    measure_and_arrange(&target, WIDTH, constrained_height);

    let line_count = target.text_layout().text_lines().len();
    assert!(line_count < unbounded.text_layout().text_lines().len());
    assert!(get_line_text(&target, line_count - 1).contains('\u{2026}'));
}

#[test]
fn text_block_with_max_lines_when_text_fully_fits_should_not_show_ellipsis() {
    let _scope = test_scope();

    let target = wrapped_text_block("first line\r\nsecond line", TextWrapping::Wrap, 200.0);
    target.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    target.set_max_lines(2);

    target.measure(infinity());
    target.arrange(Rect::new(0.0, 0.0, 200.0, target.desired_size().height));

    assert_eq!(2, target.text_layout().text_lines().len());
    assert!(!get_line_text(&target, 1).contains('\u{2026}'));
}

#[test]
fn text_block_with_overflow_and_max_lines_should_not_produce_double_ellipsis() {
    // A single very long word that overflows the width on line 1, which is also MaxLines = 1.
    // The overflow path collapses the line first; the MaxLines path must not re-collapse it.
    let _scope = test_scope();

    const WIDTH: f64 = 80.0;
    let target = wrapped_text_block(
        "AAAAAAAAAAAAAAAAAAAAAAAAA BBBBBBBBBBBBBBBBBBBBBBBBB CCCCCCCCCCCCCCCCCCCCC",
        TextWrapping::NoWrap,
        WIDTH,
    );
    target.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    target.set_max_lines(1);

    target.measure(infinity());
    target.arrange(Rect::new(0.0, 0.0, WIDTH, target.desired_size().height));

    let last_line_text = get_line_text(&target, 0);

    // Must contain exactly one ellipsis, not two.
    assert!(last_line_text.contains('\u{2026}'));
    assert!(!last_line_text.contains("\u{2026}\u{2026}"), "Double ellipsis found in: {last_line_text}");
}

#[test]
fn text_block_with_overflow_and_max_height_should_not_produce_double_ellipsis() {
    // When a line overflows its width and is collapsed by the overflow handler, and then the
    // MaxHeight gate is hit, no second ellipsis must appear. With the is_split guard on the
    // MaxHeight path, collapse_for_truncation is not called here at all (the overflowed line
    // ends at a hard paragraph break, so is_split is false). The single ellipsis comes from the
    // overflow handler only.
    let _scope = test_scope();

    const WIDTH: f64 = 20.0;
    let target =
        wrapped_text_block("AAAAAAAAAAAAAAAAAAAAAAAAA\r\nsecond line\r\nthird line", TextWrapping::NoWrap, WIDTH);
    target.set_text_trimming(<dyn TextTrimming>::character_ellipsis());

    target.measure(infinity());
    target.arrange(Rect::new(0.0, 0.0, WIDTH, target.desired_size().height));

    let line_height = target.text_layout().text_lines()[0].height();

    target.set_height(line_height * 1.25);

    measure_and_arrange(&target, WIDTH, target.height());

    let line_count = target.text_layout().text_lines().len();
    let last_line_text = get_line_text(&target, line_count - 1);

    // Must contain exactly one ellipsis, not two.
    assert!(last_line_text.contains('\u{2026}'));
    assert!(!last_line_text.contains("\u{2026}\u{2026}"), "Double ellipsis found in: {last_line_text}");
}

#[test]
fn text_block_with_max_height_and_hidden_content_after_new_line_should_not_show_ellipsis() {
    // When a Height limit hides content that follows a hard paragraph break, no ellipsis is shown
    // on the last visible line, matching WPF and CSS max-height+overflow:hidden behavior.
    // The last visible line ("second line") was not itself trimmed, so no ellipsis is added.
    // Contrast with MaxLines, where the behavior is intentionally different (see the MaxLines tests).
    let _scope = test_scope();

    let unbounded = text_block("first line\r\nsecond line\r\nthird line");
    unbounded.set_width(200.0);

    unbounded.measure(infinity());
    unbounded.arrange(Rect::new(0.0, 0.0, 200.0, unbounded.desired_size().height));

    assert!(unbounded.text_layout().text_lines().len() >= 3);

    let line_height = unbounded.text_layout().text_lines()[0].height();

    let target = text_block("first line\r\nsecond line\r\nthird line");
    target.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    target.set_width(200.0);
    target.set_height(line_height * 2.0);

    measure_and_arrange(&target, 200.0, target.height());

    assert_eq!(2, target.text_layout().text_lines().len());
    assert!(!get_line_text(&target, 1).contains('\u{2026}'));
}

#[test]
fn text_block_with_rtl_wrap_max_lines_character_ellipsis_should_show_ellipsis_on_last_line() {
    let _scope = test_scope();

    const WIDTH: f64 = 120.0;
    let unbounded = wrapped_text_block(LONG_ARABIC_TEXT, TextWrapping::Wrap, WIDTH);
    unbounded.set_flow_direction(FlowDirection::RightToLeft);

    unbounded.measure(infinity());
    unbounded.arrange(Rect::new(0.0, 0.0, WIDTH, unbounded.desired_size().height));

    assert!(unbounded.text_layout().text_lines().len() > 2);

    let target = wrapped_text_block(LONG_ARABIC_TEXT, TextWrapping::Wrap, WIDTH);
    target.set_flow_direction(FlowDirection::RightToLeft);
    target.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    target.set_max_lines(2);

    target.measure(infinity());
    target.arrange(Rect::new(0.0, 0.0, WIDTH, target.desired_size().height));

    assert_eq!(2, target.text_layout().text_lines().len());
    assert!(get_line_text(&target, 1).contains('\u{2026}'));
}

fn get_line_text(text_block: &TextBlock, line_index: usize) -> String {
    let text_layout = text_block.text_layout();
    let line = &text_layout.text_lines()[line_index];
    let text_runs = line.text_runs();

    text_runs.iter().map(|run| run.text().to_string_lossy()).collect()
}

const LONG_LOREM_TEXT: &str = concat!(
    "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. ",
    "Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. ",
    "Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur."
);

const LONG_ARABIC_TEXT: &str =
    "مرحبا بكم في اختبار التخطيط للنصوص الطويلة التي تلتف عبر عدة أسطر للتحقق من سلوك علامة الحذف عند الاقتصاص.";

/// Not in the reference: the collection of inlines is made by the first read (section 9.21 of
/// desktop-performance.md), and that read invalidates nothing. A tool that lists the properties
/// of a text block from a render read it there, and the invalidation it caused was one in the
/// render pass.
#[test]
fn the_first_read_of_the_inlines_invalidates_nothing() {
    let _scope = test_scope();
    let target = text_block("Hello");
    target.measure(infinity());
    target.arrange(Rect::from_size(target.desired_size()));
    assert!(target.is_measure_valid() && target.is_arrange_valid());

    let inlines = target.inlines().expect("the collection is made by the read");

    assert!(target.is_measure_valid() && target.is_arrange_valid());
    assert_eq!(inlines.count(), 0);
    // The collection is connected all the same: what is added to it is laid out.
    inlines.add(Run::with_text(Some("World")));
    assert!(!target.is_measure_valid());
}

#[test]
fn should_shape_inlines_when_text_layout_is_created_before_measure() {
    let _scope = test_scope();

    let target = TextBlock::new();
    target.set_inlines(Some(inlines_of([Run::with_text(Some("Hello World")).upcast()])));

    // A render pass that runs before the queued measure reads the layout
    // while the runs have not been built yet.
    let _ = target.text_layout();

    target.measure(Size::new(1000.0, 1000.0));

    assert!(target.desired_size().width > 0.0, "DesiredSize was {:?}", target.desired_size());
}

#[test]
fn should_shape_inlines_when_text_layout_is_created_between_content_change_and_measure() {
    let _scope = test_scope();

    let target = TextBlock::new();
    target.set_inlines(Some(InlineCollection::new()));

    target.measure(Size::new(1000.0, 1000.0));
    target.arrange(Rect::new(0.0, 0.0, 1000.0, 1000.0));

    target.set_inlines(Some(inlines_of([Run::with_text(Some("Hello World")).upcast()])));

    let _ = target.text_layout();

    target.measure(Size::new(1000.0, 1000.0));

    assert!(target.desired_size().width > 0.0, "DesiredSize was {:?}", target.desired_size());
}

#[test]
fn should_not_cache_shaped_runs_built_outside_of_measure_from_text() {
    let _scope = test_scope();

    let target = TextBlock::new();
    target.set_inlines(Some(InlineCollection::new()));

    target.measure(Size::new(1000.0, 1000.0));
    target.arrange(Rect::new(0.0, 0.0, 1000.0, 1000.0));

    target.set_inlines(Some(inlines_of([Run::with_text(Some("Hello World")).upcast()])));

    let _ = target.text_layout();

    // Measuring at a different constraint drops the layout, so a wrong
    // result here can only come from shaped runs that were cached outside
    // of the measure pass.
    target.measure(Size::new(900.0, 1000.0));

    assert!(target.desired_size().width > 0.0, "DesiredSize was {:?}", target.desired_size());
}

#[test]
fn should_shape_inlines_added_to_the_collection_before_measure() {
    let _scope = test_scope();

    let target = TextBlock::new();
    target.set_inlines(Some(InlineCollection::new()));

    target.measure(Size::new(1000.0, 1000.0));
    target.arrange(Rect::new(0.0, 0.0, 1000.0, 1000.0));

    target.inlines().unwrap().add(Run::with_text(Some("Hello World")));

    let _ = target.text_layout();

    target.measure(Size::new(1000.0, 1000.0));

    assert!(target.desired_size().width > 0.0, "DesiredSize was {:?}", target.desired_size());
}

#[test]
fn should_remeasure_embedded_controls_when_the_constraint_changes() {
    let _scope = test_scope();

    let child = text_block("Hello World Hello World");
    child.set_text_wrapping(TextWrapping::Wrap);
    let target = TextBlock::new();
    target.set_inlines(Some(inlines_of([InlineUIContainer::with_child(child).upcast()])));

    target.measure(Size::new(1000.0, 1000.0));
    target.arrange(Rect::new(0.0, 0.0, 1000.0, 1000.0));

    let wide = target.desired_size();

    target.measure(Size::new(60.0, 1000.0));
    target.arrange(Rect::new(0.0, 0.0, 60.0, 1000.0));

    let narrow = target.desired_size();

    assert!(narrow.width < wide.width, "wide {wide:?}, narrow {narrow:?}");
    assert!(narrow.height > wide.height, "wide {wide:?}, narrow {narrow:?}");
}

fn sized_border(width: f64, height: f64) -> Ref<Border> {
    let border = Border::new();
    border.set_width(width);
    border.set_height(height);
    border
}

#[test]
fn should_remeasure_embedded_controls_when_the_child_invalidates_its_measure() {
    let _scope = test_scope();

    let child = sized_border(20.0, 20.0);
    let target = TextBlock::new();
    target.set_inlines(Some(inlines_of([InlineUIContainer::with_child(child.clone()).upcast()])));

    target.measure(Size::new(1000.0, 1000.0));
    target.arrange(Rect::new(0.0, 0.0, 1000.0, 1000.0));

    let before = target.desired_size();

    child.set_width(80.0);

    // Stands in for the layout manager propagating the child's invalidation
    // to its parent.
    target.invalidate_measure();

    target.measure(Size::new(1000.0, 1000.0));
    target.arrange(Rect::new(0.0, 0.0, 1000.0, 1000.0));

    assert!(target.desired_size().width > before.width, "before {before:?}, after {:?}", target.desired_size());
}

#[test]
fn changing_line_spacing_should_invalidate_measure() {
    let _scope = test_scope();

    let target = text_block("Hello World\nHello World");

    target.measure(Size::new(1000.0, 1000.0));

    let before = target.desired_size();

    target.set_line_spacing(20.0);

    target.measure(Size::new(1000.0, 1000.0));

    assert!(target.desired_size().height > before.height, "before {before:?}, after {:?}", target.desired_size());
}

#[test]
fn should_shape_the_latest_inlines_when_content_changes_twice_before_measure() {
    let _scope = test_scope();

    let target = TextBlock::new();
    target.set_inlines(Some(inlines_of([Run::with_text(Some("Hello World")).upcast()])));

    target.measure(Size::new(1000.0, 1000.0));
    target.arrange(Rect::new(0.0, 0.0, 1000.0, 1000.0));

    target.set_inlines(Some(inlines_of([Run::with_text(Some("A")).upcast()])));

    // A render pass builds the layout from the first change, before the
    // queued measure.
    let _ = target.text_layout();

    target.set_inlines(Some(inlines_of([Run::with_text(Some("Hello World Hello World")).upcast()])));

    target.measure(Size::new(1000.0, 1000.0));

    let expected = TextBlock::new();
    expected.set_inlines(Some(inlines_of([Run::with_text(Some("Hello World Hello World")).upcast()])));

    expected.measure(Size::new(1000.0, 1000.0));

    assert_eq!(target.desired_size(), expected.desired_size());
}

#[test]
fn should_remeasure_embedded_controls_when_the_child_changes_while_measure_is_invalid() {
    let _scope = test_scope();

    let child = sized_border(20.0, 20.0);
    let target = TextBlock::new();
    target.set_inlines(Some(inlines_of([InlineUIContainer::with_child(child.clone()).upcast()])));

    target.measure(Size::new(1000.0, 1000.0));
    target.arrange(Rect::new(0.0, 0.0, 1000.0, 1000.0));

    target.invalidate_measure();

    // A render pass builds the layout while the child still has its old size.
    let _ = target.text_layout();

    // The block is already measure invalid, so this raises no further
    // invalidation on it.
    child.set_width(80.0);

    target.measure(Size::new(1000.0, 1000.0));

    let expected = TextBlock::new();
    expected.set_inlines(Some(inlines_of([InlineUIContainer::with_child(sized_border(80.0, 20.0)).upcast()])));

    expected.measure(Size::new(1000.0, 1000.0));

    assert_eq!(target.desired_size(), expected.desired_size());
}

fn create_templated_child() -> Ref<Button> {
    let button = Button::new();
    button.set_template(Some(FuncControlTemplate::new(|_, _| sized_border(20.0, 10.0).upcast())));
    button
}

/// `new StackPanel { IsVisible = .., Children = { .. } }`.
fn stack_panel_of(children: &[Ref<Control>], is_visible: bool) -> Ref<StackPanel> {
    let panel = StackPanel::new();
    panel.set_is_visible(is_visible);
    for child in children {
        panel.children().add(child);
    }
    panel
}

fn shown_text_block() -> Ref<Control> {
    text_block("Shown").upcast()
}

#[test]
fn should_render_embedded_control_in_hidden_subtree() {
    let _text = TextTestScope::new();
    let services = CompositorTestServices::new(Size::new(1000.0, 1000.0));

    let child = create_templated_child();
    let target = TextBlock::new();
    target.set_inlines(Some(inlines_of([
        Run::with_text(Some("Text ")).upcast(),
        InlineUIContainer::with_child(child.clone()).upcast(),
    ])));
    let page = stack_panel_of(&[target.clone().upcast()], false);

    services.set_content(&stack_panel_of(&[shown_text_block(), page.clone().upcast()], true));
    services.run_jobs();

    page.set_is_visible(true);
    services.run_jobs();

    assert!(!child.get_visual_children().is_empty());
    assert_eq!(Size::new(20.0, 10.0), child.desired_size());
}

#[test]
fn should_render_embedded_control_shown_later_in_hidden_subtree() {
    let _text = TextTestScope::new();
    let services = CompositorTestServices::new(Size::new(1000.0, 1000.0));

    let child = create_templated_child();
    child.set_is_visible(false);
    let title = Run::with_text(Some("Text "));
    let target = TextBlock::new();
    target.set_inlines(Some(inlines_of([
        title.clone().upcast(),
        InlineUIContainer::with_child(child.clone()).upcast(),
    ])));
    let page = stack_panel_of(&[target.clone().upcast()], false);

    services.set_content(&stack_panel_of(&[shown_text_block(), page.clone().upcast()], true));
    services.run_jobs();

    child.set_is_visible(true);
    title.set_text(Some("Other text "));
    services.run_jobs();

    page.set_is_visible(true);
    services.run_jobs();

    assert!(!child.get_visual_children().is_empty());
}

#[test]
fn should_render_embedded_control_shown_after_its_page_was_hidden() {
    let _text = TextTestScope::new();
    let services = CompositorTestServices::new(Size::new(1000.0, 1000.0));

    let child = create_templated_child();
    child.set_is_visible(false);
    let target = TextBlock::new();
    target.set_inlines(Some(inlines_of([
        Run::with_text(Some("Text ")).upcast(),
        InlineUIContainer::with_child(child.clone()).upcast(),
    ])));
    let page = stack_panel_of(&[target.clone().upcast()], true);

    services.set_content(&page);
    services.run_jobs();

    page.set_is_visible(false);
    child.set_is_visible(true);
    services.run_jobs();

    page.set_is_visible(true);
    services.run_jobs();

    assert!(!child.get_visual_children().is_empty());
}

#[test]
fn can_call_measure_without_invalidate_text_layout() {
    let _scope = test_scope();
    let target = TextBlock::new();

    let text_box = TextBox::new();
    text_box.set_text(Some("Hello"));
    target.inlines().unwrap().add_control(text_box);

    target.measure(infinity());

    target.invalidate_measure();

    target.measure(infinity());
}

#[test]
fn embedded_control_should_keep_focus() {
    let _scope = test_scope();
    let _focus = focus_scope();
    let target = TextBlock::new();

    let root = TestRoot::with_child(target.clone());

    let text_box = templated_text_box(Some("Hello"));

    target.inlines().unwrap().add_control(text_box.clone());

    target.measure(infinity());

    text_box.focus();

    let focus_manager = root.presentation_source().unwrap().input_root().focus_manager().unwrap();
    let text_box_element: Ref<InputElement> = text_box.clone().upcast();

    assert_eq!(Some(text_box_element.clone()), focus_manager.get_focused_element());

    target.invalidate_measure();

    assert_eq!(Some(text_box_element.clone()), focus_manager.get_focused_element());

    target.measure(infinity());

    assert_eq!(Some(text_box_element), focus_manager.get_focused_element());
}

/// The family of the font the first run of the first line of a text block is drawn with.
fn first_run_family(text_block: &TextBlock) -> String {
    let text_layout = text_block.text_layout();
    let runs = text_layout.text_lines()[0].text_runs();

    runs[0]
        .downcast_ref::<ferroui_base::media::text_formatting::ShapedTextRun>()
        .expect("a shaped run")
        .glyph_run()
        .glyph_typeface()
        .family_name()
        .to_owned()
}

#[test]
fn text_of_a_family_the_font_manager_does_not_have_is_laid_out_with_the_default_family() {
    use ferroui_base::media::text_formatting::testing::DEFAULT_FAMILY;
    use ferroui_base::media::{FontFamily, FontManager};

    let _scope = test_scope();

    let reference = text_block("Hello World");

    reference.measure(infinity());

    assert_eq!(first_run_family(&reference), DEFAULT_FAMILY);

    // Named alone, and as the first of a list none of which the font manager has.
    for family in ["Cascadia Mono", "Cascadia Mono,Consolas,Menlo,DejaVu Sans Mono"] {
        // A text block of the family.
        let target = text_block("Hello World");

        target.set_font_family(FontFamily::new(family));
        target.measure(infinity());

        assert_eq!(target.desired_size(), reference.desired_size(), "{family}");
        assert_eq!(first_run_family(&target), DEFAULT_FAMILY, "{family}");

        // A run of the family in a text block of the default one.
        let target = TextBlock::new();
        let run = Run::with_text(Some("Hello World"));

        run.set_font_family(FontFamily::new(family));
        target.inlines().unwrap().add(run);
        target.measure(infinity());

        assert_eq!(target.desired_size(), reference.desired_size(), "{family}");
        assert_eq!(first_run_family(&target), DEFAULT_FAMILY, "{family}");
    }

    // Asking did not make them families of the system fonts.
    let system_fonts = FontManager::current().system_fonts();

    assert!(system_fonts.font_families().iter().all(|font_family| font_family.name() != "Cascadia Mono"));
}

/// Not in the reference tests: the run properties a text block keeps between layouts follow the
/// properties they are made of (desktop-performance.md, section 9.8).
#[test]
fn a_kept_layouts_run_properties_follow_the_font_size() {
    let _scope = test_scope();
    let block = text_block("Hello World");
    block.measure(Size::new(200.0, 100.0));
    let small = block.text_layout().height();

    block.set_font_size(block.font_size() * 2.0);
    block.measure(Size::new(200.0, 100.0));
    let large = block.text_layout().height();
    assert!(large > small, "{large} > {small}");

    // A new constraint alone keeps the properties: the layout has the doubled size still.
    block.measure(Size::new(180.0, 100.0));
    assert_eq!(large, block.text_layout().height());
}

#[test]
fn inherited_values_reach_through_every_owner_and_leave_with_their_holder() {
    // The inheriting font size is held by a panel through `TextElement`'s property and read by a
    // text block through its own owner of the same property; once the panel is gone, nothing
    // holds a value and the default is read again.
    let _app = crate::testing::UnitTestApplication::start(crate::testing::TestServices::styled_window());
    let default_size = TextBlock::new().font_size();
    let reader = TextBlock::new();
    {
        let panel = crate::StackPanel::new();
        crate::documents::TextElement::set_font_size_on(&panel, default_size + 7.0);
        panel.children().add(&reader);
        assert_eq!(default_size + 7.0, reader.font_size());
        panel.children().clear();
    }
    assert_eq!(default_size, reader.font_size());
    let other = TextBlock::new();
    assert_eq!(default_size, other.font_size());
}

/// Not in the reference tests: text blocks that show the same plain text the same way have one
/// layout (desktop-performance.md, section 9.29).
#[test]
fn text_blocks_that_show_the_same_text_the_same_way_share_a_layout() {
    let _scope = test_scope();
    let first = text_block("12.34");
    let second = text_block("12.34");

    first.measure(Size::new(200.0, 100.0));
    second.measure(Size::new(200.0, 100.0));

    let layout = first.text_layout();
    assert!(layout.is_shared());
    assert!(Rc::ptr_eq(&layout, &second.text_layout()));

    // Another text, size, brush object or constraint is another layout.
    let other_text = text_block("12.35");
    other_text.measure(Size::new(200.0, 100.0));
    assert!(!Rc::ptr_eq(&layout, &other_text.text_layout()));

    let other_size = text_block("12.34");
    other_size.set_font_size(other_size.font_size() + 1.0);
    other_size.measure(Size::new(200.0, 100.0));
    assert!(!Rc::ptr_eq(&layout, &other_size.text_layout()));

    let other_brush = text_block("12.34");
    other_brush.set_foreground(Some(Brushes::red()));
    other_brush.measure(Size::new(200.0, 100.0));
    assert!(!Rc::ptr_eq(&layout, &other_brush.text_layout()));

    let other_constraint = text_block("12.34");
    other_constraint.measure(Size::new(201.0, 100.0));
    assert!(!Rc::ptr_eq(&layout, &other_constraint.text_layout()));

    // And the brush a block gets later is the one its text is drawn with.
    second.set_foreground(Some(Brushes::red()));
    second.measure(Size::new(200.0, 100.0));
    assert!(Rc::ptr_eq(&other_brush.text_layout(), &second.text_layout()));
    assert!(Rc::ptr_eq(&layout, &first.text_layout()));
}

/// Not in the reference tests: a text that comes back finds the layout it had
/// (desktop-performance.md, section 9.29).
#[test]
fn a_text_that_comes_back_has_the_layout_it_had() {
    let _scope = test_scope();
    let block = text_block("12.34");
    block.measure(Size::new(200.0, 100.0));
    let layout = block.text_layout();
    let width = layout.width();

    block.set_text(Some("9.5"));
    block.measure(Size::new(200.0, 100.0));
    let other = block.text_layout();
    assert!(!Rc::ptr_eq(&layout, &other));
    assert_eq!(3.0 * 6.0, other.width());
    assert_eq!("9.5", other.text_lines()[0].text_runs()[0].text().to_string_lossy());

    block.set_text(Some("12.34"));
    block.measure(Size::new(200.0, 100.0));
    assert!(Rc::ptr_eq(&layout, &block.text_layout()));
    assert_eq!(width, block.text_layout().width());
    assert_eq!(5.0 * 6.0, block.desired_size().width);
}

/// Not in the reference tests: the layout of a changed text is written where the last one was,
/// unless somebody holds that (desktop-performance.md, section 9.143).
#[test]
fn a_changed_text_is_laid_out_in_the_place_of_the_last_one() {
    let _scope = test_scope();
    let _text = TextTestScope::new();

    // Until the layouts of new texts are their block's alone.
    let other = TextBlock::new();
    for index in 0..10_000 {
        other.set_text(Some(&format!("once {index}")));
        let _ = other.text_layout();
    }
    assert!(!other.text_layout().is_shared());

    let panel = StackPanel::new();
    let target = text_block("12.34");
    panel.children().add(&target);
    let root = TestRoot::with_child(panel.clone());
    root.execute_initial_layout_pass();
    // The measure of the root stays valid when a text changes: the layout manager measures the block.
    let lay_out = || root.layout_manager().execute_layout_pass();
    let place = Rc::as_ptr(&target.text_layout());

    target.set_text(Some("123.45"));
    // The block has no layout until it is laid out again.
    assert!(!target.has_text_layout());
    assert_eq!(None, target.cached_text_baseline());
    lay_out();
    assert_eq!(place, Rc::as_ptr(&target.text_layout()));
    assert_eq!(6.0 * 6.0, target.text_layout().width());
    assert_eq!(6.0 * 6.0, target.desired_size().width);

    // A layout somebody holds stays what it was.
    let held = target.text_layout();
    target.set_text(Some("1"));
    lay_out();
    assert!(!Rc::ptr_eq(&held, &target.text_layout()));
    assert_eq!(6.0 * 6.0, held.width());
    assert_eq!(6.0, target.text_layout().width());

    // Inlines have a layout of another kind.
    target.set_text(Some("12"));
    target.set_inlines(Some(inlines_of([Run::with_text(Some("123")).upcast()])));
    lay_out();
    assert_eq!(3.0 * 6.0, target.text_layout().width());

    // A block that leaves the tree keeps nothing.
    let target = text_block("staying");
    panel.children().add(&target);
    lay_out();
    target.set_text(Some("gone"));
    assert!(target.keeps_retired_text_layout());
    panel.children().remove(&target);
    assert!(!target.keeps_retired_text_layout());
    assert!(!target.has_text_layout());
}

/// Not in the reference tests: a block that lets a shared layout go leaves it whole for the
/// blocks that still show it (desktop-performance.md, section 9.29).
#[test]
fn a_shared_layout_outlives_a_block_that_lets_it_go() {
    let _scope = test_scope();
    let panel = StackPanel::new();
    let first = text_block("Hello World");
    let second = text_block("Hello World");
    panel.children().add(&first);
    panel.children().add(&second);
    let root = TestRoot::with_child(panel.clone());

    root.measure(infinity());
    root.arrange(Rect::from_size(root.desired_size()));

    let layout = second.text_layout();
    assert!(Rc::ptr_eq(&first.text_layout(), &layout));

    panel.children().remove(&first);
    assert!(!first.has_text_layout());
    assert!(second.has_text_layout());

    first.set_text(Some("Other"));

    assert!(Rc::ptr_eq(&layout, &second.text_layout()));
    assert_eq!("Hello World", layout.text_lines()[0].text_runs()[0].text().to_string_lossy());
    // The position of a character is read from the shaped runs.
    assert_eq!(5.0 * 6.0, layout.hit_test_text_position(5).x);
}

/// Not in the reference tests: a text with inlines, a decorated text and the text blocks that
/// make their own layout keep a layout of their own (desktop-performance.md, section 9.29).
#[test]
fn a_layout_made_of_more_than_a_plain_text_is_not_shared() {
    let _scope = test_scope();

    let decorated = text_block("Hello World");
    decorated.set_text_decorations(Some(TextDecorations::underline()));
    decorated.measure(Size::new(200.0, 100.0));
    assert!(!decorated.text_layout().is_shared());

    let with_inlines = TextBlock::new();
    with_inlines.set_inlines(Some(inlines_of([Run::with_text(Some("Hello World")).upcast()])));
    with_inlines.measure(Size::new(200.0, 100.0));
    assert!(!with_inlines.text_layout().is_shared());

    let selectable = crate::SelectableTextBlock::new();
    selectable.set_text(Some("Hello World"));
    selectable.measure(Size::new(200.0, 100.0));
    assert!(!selectable.text_layout().is_shared());
}

/// Section 9.87: a text block that is given another size and keeps its layout is not drawn
/// again; one that has a background, that is lower than its text, or that gets a new layout is.
#[test]
fn a_text_block_that_is_resized_and_keeps_its_layout_is_not_drawn_again() {
    let _scope = test_scope();
    let block = text_block("Hello World");
    let filled = text_block("Hello World");
    filled.set_background(Some(Brushes::white()));
    let wrapped = text_block("Hello World, and some more words to wrap");
    wrapped.set_text_wrapping(TextWrapping::Wrap);
    let stack = StackPanel::new();
    for child in [&block, &filled, &wrapped] {
        stack.children().add(child);
    }
    let host = Border::new();
    host.set_child(&stack);
    let root = TestRoot::with_child(&host);
    let renderer = Rc::new(crate::test_support::MarkingRenderer::default());
    root.set_renderer(renderer.clone());
    host.set_width(400.0);
    root.execute_initial_layout_pass();
    let layout = |width: f64| {
        host.set_width(width);
        root.layout_manager().execute_layout_pass();
    };
    assert_eq!(block.bounds().width, 400.0);
    for child in [&block, &filled, &wrapped] {
        renderer.take(child);
    }
    let layout_of = |child: &Ref<TextBlock>| child.text_layout();
    let (block_layout, wrapped_layout) = (layout_of(&block), layout_of(&wrapped));

    // Narrower, and every text still fits its line: the blocks are as wide as the stack.
    layout(360.0);
    assert_eq!(block.bounds().width, 360.0);
    assert!(Rc::ptr_eq(&block_layout, &layout_of(&block)));
    assert_eq!(renderer.take(&block), (0, 1), "a new size alone: its properties, not its drawing");
    assert_eq!(renderer.take(&filled).0, 1, "a background is as large as the block");
    assert!(Rc::ptr_eq(&wrapped_layout, &layout_of(&wrapped)));
    assert_eq!(renderer.take(&wrapped), (0, 1));

    // Narrow enough for the wrapped text to break another way: a new layout is a new drawing.
    layout(120.0);
    assert!(!Rc::ptr_eq(&wrapped_layout, &layout_of(&wrapped)));
    assert!(renderer.take(&wrapped).0 >= 1);
    assert_eq!(renderer.take(&block), (0, 1));

    // Lower than its text, the vertical alignment moves the text: drawn again.
    block.set_vertical_alignment(VerticalAlignment::Center);
    renderer.take(&block);
    block.set_height(6.0);
    root.layout_manager().execute_layout_pass();
    assert!(block.bounds().height < block.text_layout().height());
    assert!(renderer.take(&block).0 >= 1);
}


/// Not in the reference tests: text blocks of the same typeface, size and foreground brush share
/// their default run properties; another size, another brush (even of the same colour) or
/// decorations make properties of their own (desktop-performance.md, the run properties of #811).
#[test]
fn text_blocks_of_the_same_font_and_brush_share_their_run_properties() {
    let _scope = test_scope();
    let same = |a: &Rc<dyn ferroui_base::media::text_formatting::TextRunProperties>,
                b: &Rc<dyn ferroui_base::media::text_formatting::TextRunProperties>| Rc::ptr_eq(a, b);
    let (first, second) = (text_block("first"), text_block("second"));
    let brush = Brushes::red();
    first.set_foreground(Some(brush.clone()));
    second.set_foreground(Some(brush.clone()));
    assert!(same(&first.default_run_properties(), &second.default_run_properties()));

    let larger = text_block("larger");
    larger.set_foreground(Some(brush.clone()));
    larger.set_font_size(first.font_size() * 2.0);
    assert!(!same(&first.default_run_properties(), &larger.default_run_properties()));

    // An equal brush that is another object: the text of each block follows its own brush.
    let other_brush = text_block("other brush");
    let red = ferroui_base::media::immutable::ImmutableSolidColorBrush::new(ferroui_base::media::Colors::RED);
    other_brush.set_foreground(Some(Rc::new(red)));
    assert!(!same(&first.default_run_properties(), &other_brush.default_run_properties()));

    let decorated = text_block("decorated");
    decorated.set_foreground(Some(brush.clone()));
    decorated.set_text_decorations(Some(TextDecorations::underline()));
    let decorated_again = text_block("decorated again");
    decorated_again.set_foreground(Some(brush));
    decorated_again.set_text_decorations(Some(TextDecorations::underline()));
    assert!(!same(&decorated.default_run_properties(), &decorated_again.default_run_properties()));

    // A property they are made of changes: the block makes or finds others, the other keeps its own.
    let before = second.default_run_properties();
    second.set_font_size(first.font_size() * 2.0);
    assert!(same(&second.default_run_properties(), &larger.default_run_properties()));
    assert!(same(&first.default_run_properties(), &before));
}

/// `FontVariations` (upstream dfee7f224b) is inherited like the other font properties and folded
/// into the typeface of the text; a change makes other run properties, and empty settings are the
/// design defaults.
#[test]
fn font_variations_are_inherited_into_the_typeface_of_the_text() {
    let _scope = test_scope();
    let border = Border::new();
    let block = text_block("variable");
    border.set_child(&block);
    assert!(block.default_run_properties().typeface().font_variations().is_none());

    let bold: ferroui_base::media::FontVariationSettings = "wght=700, wdth=85".parse().unwrap();
    TextElement::set_font_variations_on(&border, Some(bold.clone()));
    assert_eq!(block.font_variations(), Some(bold.clone()));
    let properties = block.default_run_properties();
    assert_eq!(properties.typeface().font_variations(), Some(&bold));

    block.set_font_variations(Some("wght=300".parse().unwrap()));
    let light = block.default_run_properties();
    assert!(!Rc::ptr_eq(&properties, &light));
    assert_eq!(light.typeface().font_variations().map(ToString::to_string).as_deref(), Some("wght=300"));

    block.set_font_variations(Some(ferroui_base::media::FontVariationSettings::empty()));
    assert!(block.default_run_properties().typeface().font_variations().is_none());
}

/// WinUI's `IsTextTrimmed` (#1258): set from the layout of the last measure or arrange, with one
/// `IsTextTrimmedChanged` for each change, and false for text that is clipped without trimming.
#[test]
fn is_text_trimmed_follows_the_layout_and_is_raised_on_each_change() {
    let _scope = test_scope();
    let block = text_block("Lorem ipsum dolor sit amet elit");
    block.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    let changes = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = changes.clone();
    block.add_handler(TextBlock::is_text_trimmed_changed_event(), move |_, _| {
        counter.set(counter.get() + 1);
    });

    block.measure(Size::new(30.0, f64::INFINITY));
    assert!(block.is_text_trimmed());
    assert_eq!(changes.get(), 1);
    // Another measure that trims as well changes nothing.
    block.measure(Size::new(31.0, f64::INFINITY));
    assert_eq!(changes.get(), 1);
    block.measure(Size::INFINITY);
    assert!(!block.is_text_trimmed());
    assert_eq!(changes.get(), 2);

    let clipped = text_block("Lorem ipsum dolor sit amet elit");
    clipped.measure(Size::new(30.0, f64::INFINITY));
    assert!(!clipped.is_text_trimmed(), "without trimming the text is clipped, not trimmed");
}

#[test]
fn foreground_change_on_plain_text_block_skips_layout_and_updates_layout_on_demand() {
    use ferroui_base::media::IBrush;
    let _scope = test_scope();
    let light_brush: Rc<dyn IBrush> = Rc::new(
        ferroui_base::media::immutable::ImmutableSolidColorBrush::new(ferroui_base::media::Colors::BLACK),
    );
    let dark_brush: Rc<dyn IBrush> = Rc::new(
        ferroui_base::media::immutable::ImmutableSolidColorBrush::new(ferroui_base::media::Colors::WHITE),
    );

    let block = text_block("Theme Switch Text");
    block.set_foreground(Some(light_brush));
    block.measure(Size::new(200.0, 100.0));
    block.arrange(Rect::new(0.0, 0.0, 200.0, 100.0));
    assert!(block.is_measure_valid());
    assert!(block.is_arrange_valid());

    // Changing only Foreground on a plain TextBlock must NOT invalidate measure or arrange.
    block.set_foreground(Some(dark_brush.clone()));
    assert!(block.is_measure_valid(), "color-only Foreground change should not invalidate measure");
    assert!(block.is_arrange_valid(), "color-only Foreground change should not invalidate arrange");

    // Inspecting `text_layout()` lazily rebuilds with the updated foreground brush.
    let layout = block.text_layout();
    assert!(!layout.text_lines().is_empty());
    let runs = layout.text_lines()[0].text_runs();
    let run_fg = runs
        .iter()
        .find_map(|r| r.properties().and_then(|p| p.foreground_brush()));
    assert!(run_fg.is_some());
    assert!(Rc::ptr_eq(run_fg.as_ref().unwrap(), &dark_brush));
}

#[test]
fn shape_stroke_color_change_skips_measure_but_presence_change_invalidates_measure() {
    use ferroui_base::media::IBrush;
    let _scope = test_scope();
    let rect = crate::shapes::Rectangle::new();
    rect.set_width(80.0);
    rect.set_height(40.0);
    rect.set_stroke_thickness(2.0);
    let red: Rc<dyn IBrush> = Rc::new(
        ferroui_base::media::immutable::ImmutableSolidColorBrush::new(ferroui_base::media::Colors::RED),
    );
    let blue: Rc<dyn IBrush> = Rc::new(
        ferroui_base::media::immutable::ImmutableSolidColorBrush::new(ferroui_base::media::Colors::BLUE),
    );

    rect.set_stroke(Some(red));
    rect.measure(Size::new(200.0, 100.0));
    rect.arrange(Rect::new(0.0, 0.0, 80.0, 40.0));
    // First arrange changes Bounds (0x0 -> 80x40), which triggers Rectangle::affects_geometry;
    // settle layout once at steady bounds before testing color-only Stroke swaps.
    rect.measure(Size::new(200.0, 100.0));
    rect.arrange(Rect::new(0.0, 0.0, 80.0, 40.0));
    assert!(rect.is_measure_valid());

    // Swapping one non-null stroke brush for another keeps measure valid (color-only repaint).
    rect.set_stroke(Some(blue));
    assert!(rect.is_measure_valid(), "Some -> Some stroke swap must not invalidate measure");

    // Removing the stroke changes stroke presence and must invalidate measure.
    rect.set_stroke(None);
    assert!(!rect.is_measure_valid(), "Some -> None stroke change must invalidate measure");
}

#[test]
fn the_runs_of_inlines_do_not_depend_on_the_order_they_are_asked_in() {
    use crate::text_block::InlinesTextSource;
    use ferroui_base::media::text_formatting::{
        GenericTextRunProperties, ITextSource, TextCharacters, TextRun, TextRunProperties,
    };
    use ferroui_base::media::Typeface;
    use ferroui_base::utilities::{ReadOnlyMemory, ValueSpan};

    let _scope = test_scope();
    let style = |size: f64| -> Rc<dyn TextRunProperties> {
        Rc::new(GenericTextRunProperties::with_font_size(Typeface::default(), size))
    };
    let characters = |text: &str, size: f64| -> Rc<dyn TextRun> {
        Rc::new(TextCharacters::new(ReadOnlyMemory::<u16>::from_str(text), style(size)))
    };
    let runs = Rc::new(vec![characters("one two", 12.0), characters("", 12.0), characters("three\nfour", 14.0)]);
    let overrides: Rc<[ValueSpan<Rc<dyn TextRunProperties>>]> =
        Rc::from([ValueSpan::new(2, 3, style(20.0)), ValueSpan::new(9, 4, style(30.0))]);
    let length = 17;
    let of = |source: &InlinesTextSource, at: i32| {
        source.get_text_run(at).map(|run| {
            (run.length(), run.text().to_string_lossy(), run.properties().map(|run| run.font_rendering_em_size()))
        })
    };
    let source = || InlinesTextSource::new(runs.clone(), Some(overrides.clone()));
    let forward = source();
    let backward = source();
    let last = (0..=length).rev().map(|at| of(&backward, at)).collect::<Vec<_>>();
    for at in 0..=length {
        let alone = of(&source(), at);
        assert_eq!(of(&forward, at), alone, "{at}");
        assert_eq!(last[(length - at) as usize], alone, "{at}");
    }
}

/// A text block that wraps its text whatever its `TextWrapping` says.
#[repr(C)]
struct WrappingTextBlock {
    base: TextBlock,
}

ferroui_base::ferro_class!(WrappingTextBlock: TextBlock);
ferroui_base::ferro_impl_classes!(
    WrappingTextBlock: ferroui_base::FerroObjectImpl,
    ferroui_base::StyledElementImpl,
    ferroui_base::VisualImpl,
    ferroui_base::layout::LayoutableImpl,
    ferroui_base::interactivity::InteractiveImpl,
    ferroui_base::input::InputElementImpl,
    crate::ControlImpl
);

#[ferroui_base::ferro_override]
impl crate::TextBlockImpl for WrappingTextBlock {
    fn create_text_layout(this: &Self, text: Option<&str>) -> Rc<ferroui_base::media::text_formatting::TextLayout> {
        use ferroui_base::media::text_formatting::{
            FormattedTextSource, GenericTextParagraphProperties, TextLayout, TextParagraphProperties,
        };
        let defaults = this.default_run_properties();
        let properties: Rc<dyn TextParagraphProperties> = Rc::new(GenericTextParagraphProperties::with_all(
            FlowDirection::LeftToRight,
            TextAlignment::Left,
            true,
            false,
            defaults.clone(),
            TextWrapping::Wrap,
            f64::NAN,
            0.0,
            0.0,
        ));
        let text = ferroui_base::utilities::ReadOnlyMemory::<u16>::from_str(text.unwrap_or_default());
        let source = Rc::new(FormattedTextSource::new(text, defaults, None));
        let size = this.get_max_size_from_constraint();
        Rc::new(TextLayout::from_text_source(source, properties, None, size.width, size.height, 0, None))
    }
}

/// Whether a layout holds at another width is asked of the layout, which has the wrapping and the
/// trimming it was made with, not of the properties of the text block.
#[test]
fn a_layout_is_kept_by_what_it_was_made_with() {
    let _scope = test_scope();
    let block = ferroui_base::instantiate(WrappingTextBlock { base: TextBlock::construct() });
    block.set_text(Some("aaaa bbbb cccc dddd"));
    assert_eq!(block.text_wrapping(), TextWrapping::NoWrap);

    // Six units a character: four words, two and one a line.
    for (width, lines) in [(200.0, 1), (60.0, 2), (30.0, 4), (60.0, 2)] {
        block.measure(Size::new(width, f64::INFINITY));
        assert_eq!(block.text_layout().text_lines().len(), lines, "{width}");
        block.arrange(Rect::new(0.0, 0.0, width, 100.0));
        assert_eq!(block.text_layout().text_lines().len(), lines, "{width}");
    }

    // The lines of a text block that neither wraps nor trims are the same at any width, whoever
    // gives it the properties, and a change of them lays the text out again.
    let parent = StackPanel::new();
    let block = text_block("aaaa bbbb cccc dddd");
    parent.children().add(&block);
    let lines_at = |width: f64| {
        block.measure(Size::new(width, f64::INFINITY));
        block.text_layout().text_lines().len()
    };
    let layout = |width: f64| {
        block.measure(Size::new(width, f64::INFINITY));
        block.text_layout()
    };
    let whole = layout(200.0);
    assert!(whole.has_whole_lines());
    assert!(Rc::ptr_eq(&whole, &layout(30.0)));
    TextBlock::set_text_trimming_on(&parent, <dyn TextTrimming>::character_ellipsis());
    let trimmed = layout(60.0);
    assert!(!trimmed.has_whole_lines() && trimmed.is_unwrapped() && trimmed.has_collapsed_lines());
    assert!(!Rc::ptr_eq(&trimmed, &layout(30.0)));
    TextBlock::set_text_wrapping_on(&parent, TextWrapping::Wrap);
    assert_eq!((lines_at(200.0), lines_at(60.0), lines_at(30.0)), (1, 2, 4));
    TextBlock::set_text_trimming_on(&parent, <dyn TextTrimming>::none());
    TextBlock::set_text_wrapping_on(&parent, TextWrapping::NoWrap);
    assert_eq!((lines_at(200.0), lines_at(30.0)), (1, 1));
}

/// The brush of the first run of the layout that has one.
fn laid_out_background(target: &TextBlock) -> Option<Rc<dyn ferroui_base::media::IBrush>> {
    let layout = target.text_layout();
    let mut all = layout.text_lines().iter().flat_map(|line| line.text_runs().to_vec());
    all.find_map(|run| run.properties().and_then(|look| look.background_brush().cloned()))
}

#[test]
fn a_style_that_comes_at_run_time_reaches_the_inlines() {
    let _scope = test_scope();
    let of_code = || {
        Style::with_setters(
            Selectors::of_type::<Run>().class("code"),
            [Setter::new(TextElement::background_property(), Some(Brushes::red()))],
        )
    };
    let of_others = || {
        Style::with_setters(Selectors::of_type::<Border>(), [Setter::new(Visual::opacity_property(), 0.5)])
    };
    // In a span or not, and where the style comes: 0 the root has one and gets another, 1 the root,
    // 2 the run, 3 the span around it.
    for (in_a_span, place) in [(false, 0), (true, 0), (false, 1), (true, 1), (false, 2), (true, 2), (true, 3)] {
        let root = TestRoot::new();
        let run = Run::with_text(Some("code"));
        run.classes().add("code");
        let span = Span::new();
        let target = TextBlock::new();
        if in_a_span {
            span.inlines().add(run.clone());
            target.set_inlines(Some(inlines_of([span.clone().upcast()])));
        } else {
            target.set_inlines(Some(inlines_of([run.clone().upcast()])));
        }
        if place == 0 {
            root.styles().add(of_code());
        }
        root.set_child(&target);
        root.execute_initial_layout_pass();
        assert_eq!(laid_out_background(&target).is_some(), place == 0, "at first ({in_a_span}, {place})");

        match place {
            0 => root.styles().add(of_others()),
            1 => root.styles().add(of_code()),
            2 => run.styles().add(of_code()),
            _ => span.styles().add(of_code()),
        }
        root.layout_manager().execute_layout_pass();

        assert!(run.background().is_some(), "the run ({in_a_span}, {place})");
        assert!(laid_out_background(&target).is_some(), "the layout ({in_a_span}, {place})");
    }
}

#[test]
fn a_style_for_something_else_keeps_the_runs_of_inlines() {
    let _scope = test_scope();
    let root = TestRoot::new();
    let target = TextBlock::new();
    target.set_inlines(Some(inlines_of([Run::with_text(Some("Hello")).upcast()])));
    root.set_child(&target);
    root.execute_initial_layout_pass();
    let runs = target.text_runs().unwrap();

    root.styles().add(Style::with_setters(Selectors::of_type::<Border>(), [Setter::new(Visual::opacity_property(), 0.5)]));
    root.layout_manager().execute_layout_pass();

    assert!(Rc::ptr_eq(&runs, &target.text_runs().unwrap()));
}
