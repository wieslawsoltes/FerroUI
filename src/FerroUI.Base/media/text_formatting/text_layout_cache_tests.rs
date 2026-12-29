//! The plain text layouts a font manager keeps (a FerroUI addition,
//! docs/porting/desktop-performance.md, section 9.29).

use crate::media::FontManagerCacheExt;
use std::rc::Rc;

use crate::media::immutable::{ImmutableLinearGradientBrush, ImmutableSolidColorBrush};
use crate::media::text_formatting::testing::{
    line_text, paragraph_properties, paragraph_properties_with, run_properties, SingleBufferTextSource,
    TextTestScope,
};
use crate::media::text_formatting::text_layout_cache::{
    hash_brush, COMPARISONS, IDLE_CAPACITY, IDLE_TEXT_CAPACITY, LEFT_INTERVAL, MAX_TEXT_LENGTH,
};
use crate::media::text_formatting::{
    GenericTextRunProperties, ITextSource, TextLayout, TextParagraphProperties, TextRunProperties,
};
use crate::media::{
    BaselineAlignment, Brushes, Color, Colors, FlowDirection, FontFeatureCollection, FontManager, IBrush, SolidColorBrush,
    TextAlignment, TextDecorationCollection, TextTrimming, TextWrapping, Typeface,
};

fn layout_with(
    text: &str,
    properties: &Rc<dyn TextParagraphProperties>,
    text_trimming: &Rc<dyn TextTrimming>,
    max_width: f64,
    max_height: f64,
    max_lines: i32,
) -> Rc<TextLayout> {
    let run_properties = properties.default_text_run_properties().clone();

    TextLayout::shared_plain(
        text,
        || -> Rc<dyn ITextSource> { Rc::new(SingleBufferTextSource::new(text, run_properties)) },
        properties,
        text_trimming,
        max_width,
        max_height,
        max_lines,
        None,
    )
}

fn layout(text: &str, properties: &Rc<dyn TextParagraphProperties>, max_width: f64) -> Rc<TextLayout> {
    layout_with(text, properties, &<dyn TextTrimming>::none(), max_width, f64::INFINITY, 0)
}

fn plain(font_rendering_em_size: f64) -> Rc<dyn TextParagraphProperties> {
    paragraph_properties(&run_properties(font_rendering_em_size), TextWrapping::NoWrap)
}

fn with_brush(brush: Option<Rc<dyn IBrush>>) -> Rc<dyn TextParagraphProperties> {
    let run_properties: Rc<dyn TextRunProperties> = Rc::new(GenericTextRunProperties::with_all(
        Typeface::default_typeface(),
        12.0,
        None,
        brush,
        None,
        BaselineAlignment::Baseline,
        None,
        None,
    ));

    paragraph_properties(&run_properties, TextWrapping::NoWrap)
}

fn kept() -> usize {
    FontManager::current().text_layouts().len()
}

#[test]
fn the_same_text_with_the_same_properties_is_one_layout() {
    let _scope = TextTestScope::new();

    let first = layout("12.34", &plain(12.0), f64::INFINITY);
    // Other property objects with the same values.
    let second = layout("12.34", &plain(12.0), f64::INFINITY);

    assert!(Rc::ptr_eq(&first, &second));
    assert!(first.is_shared());
    assert_eq!(1, kept());
    assert_eq!("12.34", line_text(&*first.text_lines()[0]));
}

#[test]
fn what_a_layout_is_made_of_tells_layouts_apart() {
    let _scope = TextTestScope::new();

    let properties = plain(12.0);
    let none = <dyn TextTrimming>::none();
    let reference = layout("12.34", &properties, 200.0);

    let others = [
        layout("12.35", &properties, 200.0),
        layout("12.34", &plain(13.0), 200.0),
        layout("12.34", &properties, 201.0),
        layout("12.34", &paragraph_properties(&run_properties(12.0), TextWrapping::Wrap), 200.0),
        layout(
            "12.34",
            &paragraph_properties_with(
                &run_properties(12.0),
                TextWrapping::NoWrap,
                TextAlignment::Right,
                FlowDirection::LeftToRight,
            ),
            200.0,
        ),
        layout(
            "12.34",
            &paragraph_properties_with(
                &run_properties(12.0),
                TextWrapping::NoWrap,
                TextAlignment::Left,
                FlowDirection::RightToLeft,
            ),
            200.0,
        ),
        layout_with("12.34", &properties, &<dyn TextTrimming>::character_ellipsis(), 200.0, f64::INFINITY, 0),
        layout_with("12.34", &properties, &none, 200.0, 100.0, 0),
        layout_with("12.34", &properties, &none, 200.0, f64::INFINITY, 1),
    ];

    for (index, other) in others.iter().enumerate() {
        assert!(!Rc::ptr_eq(&reference, other), "layout {index} is the reference");
        assert!(other.is_shared());
    }
    assert_eq!(1 + others.len(), kept());

    // And each is found again.
    assert!(Rc::ptr_eq(&reference, &layout("12.34", &properties, 200.0)));
    assert!(Rc::ptr_eq(&others[2], &layout("12.34", &plain(12.0), 201.0)));
}

#[test]
fn a_layout_is_shared_for_the_same_brush_and_for_equal_brushes_that_cannot_change() {
    let _scope = TextTestScope::new();

    let brush: Rc<dyn IBrush> = Brushes::black();
    let first = layout("abc", &with_brush(Some(brush.clone())), f64::INFINITY);
    let second = layout("abc", &with_brush(Some(brush)), f64::INFINITY);
    assert!(Rc::ptr_eq(&first, &second));

    // Two brushes that cannot change and are equal draw the same now and later: the elements of
    // a list whose colour is written where each is made share the layout of a text.
    let red: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::RED));
    let other_red: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::RED));
    let with_red = layout("abc", &with_brush(Some(red.clone())), f64::INFINITY);
    let with_other_red = layout("abc", &with_brush(Some(other_red)), f64::INFINITY);
    assert!(Rc::ptr_eq(&with_red, &with_other_red));
    assert!(!Rc::ptr_eq(&first, &with_red));

    // Not when what they are differs: the colour, the opacity.
    let blue: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::BLUE));
    assert!(!Rc::ptr_eq(&with_red, &layout("abc", &with_brush(Some(blue)), f64::INFINITY)));
    let faint_red: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::with_opacity(Colors::RED, 0.5));
    assert!(!Rc::ptr_eq(&with_red, &layout("abc", &with_brush(Some(faint_red)), f64::INFINITY)));

    // A brush that can change is told apart as an object: one of the same colour that is
    // another object can get another colour later, and the layout draws with the brush it was
    // made with.
    let changing: Rc<dyn IBrush> = SolidColorBrush::with_color(Colors::RED).into();
    let other_changing: Rc<dyn IBrush> = SolidColorBrush::with_color(Colors::RED).into();
    let with_changing = layout("abc", &with_brush(Some(changing.clone())), f64::INFINITY);
    assert!(!Rc::ptr_eq(&with_changing, &layout("abc", &with_brush(Some(other_changing)), f64::INFINITY)));
    assert!(!Rc::ptr_eq(&with_changing, &with_red));
    assert!(Rc::ptr_eq(&with_changing, &layout("abc", &with_brush(Some(changing)), f64::INFINITY)));

    let without = layout("abc", &with_brush(None), f64::INFINITY);
    assert!(!Rc::ptr_eq(&first, &without));
}

/// A page in many colours: a text is looked for among those of its own colour, not among all.
#[test]
fn a_text_is_not_compared_with_the_same_text_of_another_brush() {
    let _scope = TextTestScope::new();

    let colors: Vec<Color> = (0..40).map(|index| Color::from_rgb(index, 100, 200 - index)).collect();
    // Equal brushes that cannot change are other objects each time, as in elements that make their own.
    let of_values = || colors.iter().map(|color| Rc::new(ImmutableSolidColorBrush::new(*color)) as Rc<dyn IBrush>);
    // Brushes that can change are told apart as objects, whatever their colour is.
    let of_objects: Vec<Rc<dyn IBrush>> = (0..40)
        .map(|index| match index % 2 {
            0 => Rc::new(ImmutableLinearGradientBrush::from_stops(&[])) as Rc<dyn IBrush>,
            _ => SolidColorBrush::with_color(Colors::RED).into(),
        })
        .collect();
    let page = || -> Vec<Rc<TextLayout>> {
        let brushes = of_values().chain(of_objects.iter().cloned()).map(Some).chain([None]);
        brushes.map(|brush| layout("abc", &with_brush(brush), f64::INFINITY)).collect()
    };

    let before = COMPARISONS.get();
    let first = page();
    assert_eq!((81, 0), (kept(), COMPARISONS.get() - before), "nothing is like another");
    let second = page();
    assert!(first.iter().zip(&second).all(|(first, second)| Rc::ptr_eq(first, second)));
    assert_eq!((81, 81), (kept(), COMPARISONS.get() - before), "each is compared with its own");
}

/// What the cache takes for the same brush has one hash, in either form of a brush that cannot change.
#[test]
fn the_same_brushes_have_the_same_hash() {
    let hash = |brush: Option<&Rc<dyn IBrush>>| {
        let mut hasher = rustc_hash::FxHasher::default();
        hash_brush(brush, &mut hasher);
        std::hash::Hasher::finish(&hasher)
    };
    let solid = |color| Rc::new(ImmutableSolidColorBrush::new(color)) as Rc<dyn IBrush>;
    let shared = |brush: &Rc<dyn IBrush>| Rc::new(brush.to_shared().expect("a shared form")) as Rc<dyn IBrush>;

    let red = solid(Colors::RED);
    assert!(*shared(&red) == *red);
    for other in [red.clone(), solid(Colors::RED), shared(&red), shared(&shared(&red))] {
        assert_eq!(hash(Some(&red)), hash(Some(&other)));
    }
    let gradient: Rc<dyn IBrush> = Rc::new(ImmutableLinearGradientBrush::from_stops(&[]));
    let (one, other) = (shared(&gradient), shared(&gradient));
    assert!(*one == *other && hash(Some(&one)) == hash(Some(&other)));

    // A brush that changes its colour stays the brush it is.
    let changing = SolidColorBrush::with_color(Colors::RED);
    let brush: Rc<dyn IBrush> = changing.clone().into();
    let before = hash(Some(&brush));
    changing.set_color(Colors::BLUE);
    assert_eq!(before, hash(Some(&brush)));
    assert!(![hash(None), hash(Some(&red)), hash(Some(&solid(Colors::BLUE)))].contains(&before));
}

#[test]
fn a_layout_made_of_what_can_change_is_not_shared() {
    let _scope = TextTestScope::new();

    let decorated: Rc<dyn TextRunProperties> = Rc::new(GenericTextRunProperties::with_all(
        Typeface::default_typeface(),
        12.0,
        Some(TextDecorationCollection::new()),
        None,
        None,
        BaselineAlignment::Baseline,
        None,
        None,
    ));
    let featured: Rc<dyn TextRunProperties> = Rc::new(GenericTextRunProperties::with_all(
        Typeface::default_typeface(),
        12.0,
        None,
        None,
        None,
        BaselineAlignment::Baseline,
        None,
        Some(FontFeatureCollection::parse("kern=0").unwrap()),
    ));

    for run_properties in [decorated, featured] {
        let properties = paragraph_properties(&run_properties, TextWrapping::NoWrap);
        let first = layout("abc", &properties, f64::INFINITY);
        let second = layout("abc", &properties, f64::INFINITY);

        assert!(!first.is_shared());
        assert!(!Rc::ptr_eq(&first, &second));
    }

    let long = "a".repeat(MAX_TEXT_LENGTH + 1);
    let properties = plain(12.0);
    assert!(!layout(&long, &properties, f64::INFINITY).is_shared());
    assert!(layout(&long[..MAX_TEXT_LENGTH], &properties, f64::INFINITY).is_shared());

    assert_eq!(1, kept());
}

#[test]
fn disposing_a_shared_layout_leaves_it_to_its_other_holders() {
    let _scope = TextTestScope::new();

    let properties = plain(12.0);
    let first = layout("abc def", &properties, f64::INFINITY);
    let width = first.width();

    // What a text block does with the layout it lets go.
    first.dispose();
    drop(first);

    let second = layout("abc def", &properties, f64::INFINITY);
    assert_eq!(1, kept());
    assert_eq!("abc def", line_text(&*second.text_lines()[0]));
    assert_eq!(width, second.width());

    // A hit test reads the shaped runs, which a released layout no longer has.
    let hit = second.hit_test_text_position(4);
    assert_eq!(crate::media::text_formatting::testing::advance(12.0) * 4.0, hit.x);
}

#[test]
fn the_layouts_nothing_holds_are_let_go_from_the_oldest() {
    let _scope = TextTestScope::new();

    let properties = plain(12.0);
    let held = layout("held", &properties, f64::INFINITY);

    // Every text is asked for twice, as a text that is shown again is: once the cache is
    // full it keeps a text from its second request.
    let count = IDLE_CAPACITY + IDLE_CAPACITY / 2;
    for index in 0..count {
        let text = index.to_string();
        drop(layout(&text, &properties, f64::INFINITY));
        drop(layout(&text, &properties, f64::INFINITY));
    }

    let cache_len = kept();
    assert!(cache_len < count, "{cache_len} of {count} layouts are kept");
    assert!(
        FontManager::current().text_layouts().idle_len() <= IDLE_CAPACITY + IDLE_CAPACITY / 4,
        "{} idle layouts are kept",
        FontManager::current().text_layouts().idle_len()
    );

    // The one that is held and the ones used last are still there.
    assert!(Rc::ptr_eq(&held, &layout("held", &properties, f64::INFINITY)));
    let before = kept();
    drop(layout(&(count - 1).to_string(), &properties, f64::INFINITY));
    assert_eq!(before, kept());
    // The first one is not: it is made again, and kept again when it is asked for once more.
    let first = layout("0", &properties, f64::INFINITY);
    assert!(!first.is_shared());
    assert_eq!(before, kept());
    drop(first);
    let first = layout("0", &properties, f64::INFINITY);
    assert!(first.is_shared());
    assert_eq!(before + 1, kept());
}

/// A screen that is closed: every holder lets its layout go and no layout is added. The layouts
/// are let go all the same, down to the idle ones the cache keeps and what one more look would
/// find (section 9.98).
#[test]
fn the_layouts_of_holders_that_leave_are_let_go_without_an_addition() {
    let _scope = TextTestScope::new();

    let properties = plain(12.0);
    let count = 3 * IDLE_CAPACITY;
    let held: Vec<Rc<TextLayout>> =
        (0..count).map(|index| layout(&index.to_string(), &properties, f64::INFINITY)).collect();
    assert_eq!((count, 0), (kept(), FontManager::current().text_layouts().idle_len()));

    // What a text block does with the layout it lets go.
    for layout in held {
        layout.dispose();
    }

    let most = IDLE_CAPACITY + LEFT_INTERVAL as usize;
    let idle = FontManager::current().text_layouts().idle_len();
    assert!(kept() <= most && idle == kept(), "{} layouts are kept, {idle} of them idle", kept());
    // The ones that were let go last are the ones that are kept.
    let before = kept();
    assert!(layout(&(count - 1).to_string(), &properties, f64::INFINITY).is_shared());
    assert_eq!(before, kept());
}

#[test]
fn a_full_cache_keeps_a_text_from_its_second_request() {
    let _scope = TextTestScope::new();

    let properties = plain(12.0);

    // While there is room, a text is kept when it is first asked for.
    let early = layout("early", &properties, f64::INFINITY);
    assert!(early.is_shared());
    assert_eq!(1, kept());
    drop(early);

    // Texts that are asked for once fill the cache, and then leave it alone: nothing is kept
    // of them, and nothing is let go for them.
    for index in 0..2 * IDLE_CAPACITY {
        drop(layout(&format!("once {index}"), &properties, f64::INFINITY));
    }
    let full = kept();
    assert!(full >= IDLE_CAPACITY && full <= IDLE_CAPACITY + IDLE_CAPACITY / 4, "{full} layouts are kept");
    // (But for the few that look like a text that was seen before: the cache remembers
    // sixteen bits of a request.)
    let mut taken_for_seen = 0;
    for index in 0..2 * IDLE_CAPACITY {
        let once = layout(&format!("never again {index}"), &properties, f64::INFINITY);
        taken_for_seen += usize::from(once.is_shared());
    }
    assert!(taken_for_seen <= 4, "{taken_for_seen} texts were kept at their first request");
    assert_eq!(full + taken_for_seen, kept());
    let full = kept();

    // A text that comes back is kept from then on, and shared.
    let first = layout("twice", &properties, f64::INFINITY);
    assert!(!first.is_shared());
    assert_eq!(full, kept());
    let second = layout("twice", &properties, f64::INFINITY);
    assert!(second.is_shared());
    assert!(!Rc::ptr_eq(&first, &second));
    assert_eq!(full + 1, kept());
    let third = layout("twice", &properties, f64::INFINITY);
    assert!(Rc::ptr_eq(&second, &third));
    assert_eq!("twice", line_text(&*first.text_lines()[0]));
    assert_eq!(first.width(), third.width());

    // A change of the fonts empties the cache, which has room again.
    FontManager::current().invalidate_glyph_typefaces();
    let after = layout("after", &properties, f64::INFINITY);
    assert!(after.is_shared());
    assert_eq!(1, kept());
}

/// Prices that swing: each comes back, but only after more others than the cache keeps layouts.
/// Its layout would be let go before it was found, so it is not kept (section 9.29).
#[test]
fn a_text_that_comes_back_after_more_others_than_the_cache_keeps_is_not_kept() {
    let _scope = TextTestScope::new();

    let properties = plain(12.0);
    for index in 0..IDLE_CAPACITY + IDLE_CAPACITY / 2 {
        drop(layout(&format!("fills {index}"), &properties, f64::INFINITY));
    }

    // Three rounds of the same texts, twice as many as the cache keeps.
    let mut kept_layouts = 0;
    for _ in 0..3 {
        for index in 0..2 * IDLE_CAPACITY {
            kept_layouts += usize::from(layout(&format!("price {index}"), &properties, f64::INFINITY).is_shared());
        }
    }
    let asked = 6 * IDLE_CAPACITY;
    assert!(kept_layouts < asked / 10, "{kept_layouts} of {asked} layouts were kept");

    // One that comes back while it is remembered is.
    drop(layout("soon", &properties, f64::INFINITY));
    for index in 0..IDLE_CAPACITY / 8 {
        drop(layout(&format!("between {index}"), &properties, f64::INFINITY));
    }
    assert!(layout("soon", &properties, f64::INFINITY).is_shared());
}

#[test]
fn long_texts_nothing_holds_are_let_go_by_their_length() {
    let _scope = TextTestScope::new();

    let properties = plain(12.0);
    let held = layout("held", &properties, f64::INFINITY);

    // Far fewer layouts than the cache keeps by number, and four times the text it keeps.
    let count = 4 * IDLE_TEXT_CAPACITY / MAX_TEXT_LENGTH;
    assert!(count < IDLE_CAPACITY);
    for index in 0..count {
        // Twice: a full cache keeps a text from its second request.
        let text = format!("{index:0width$}", width = MAX_TEXT_LENGTH);
        drop(layout(&text, &properties, f64::INFINITY));
        drop(layout(&text, &properties, f64::INFINITY));
    }

    let idle = FontManager::current().text_layouts().idle_len();
    let limit = (IDLE_TEXT_CAPACITY + IDLE_TEXT_CAPACITY / 4) / MAX_TEXT_LENGTH;
    assert!(idle <= limit, "{idle} idle layouts of {MAX_TEXT_LENGTH} bytes are kept, at most {limit} fit");
    assert!(idle > 0);

    // The one that is held and the one used last are still there.
    assert!(Rc::ptr_eq(&held, &layout("held", &properties, f64::INFINITY)));
    let before = kept();
    drop(layout(&format!("{:0width$}", count - 1, width = MAX_TEXT_LENGTH), &properties, f64::INFINITY));
    assert_eq!(before, kept());
}

#[test]
fn a_change_of_the_fonts_lets_every_layout_go() {
    let _scope = TextTestScope::new();

    let properties = plain(12.0);
    let before = layout("abc", &properties, f64::INFINITY);
    drop(layout("def", &properties, f64::INFINITY));
    assert_eq!(2, kept());

    FontManager::current().invalidate_glyph_typefaces();

    let after = layout("abc", &properties, f64::INFINITY);
    assert!(!Rc::ptr_eq(&before, &after));
    assert_eq!(1, kept());

    // The one that is still held is whole.
    assert_eq!("abc", line_text(&*before.text_lines()[0]));
    assert_eq!(before.width(), after.width());
}

#[test]
fn single_line_ascii_fast_path_matches_general_text_layout_exactly() {
    let _scope = TextTestScope::new();
    let run_props = run_properties(14.0);
    let cases = [
        ("Hello 42.5% +$1,234", TextAlignment::Left, TextWrapping::NoWrap, <dyn TextTrimming>::none(), f64::INFINITY, 0.0),
        ("Label   ", TextAlignment::Left, TextWrapping::NoWrap, <dyn TextTrimming>::none(), f64::INFINITY, 0.0),
        ("Centered 99%", TextAlignment::Center, TextWrapping::NoWrap, <dyn TextTrimming>::none(), 240.0, 0.0),
        ("Right 12.3ms", TextAlignment::Right, TextWrapping::Wrap, <dyn TextTrimming>::character_ellipsis(), 240.0, 0.0),
        ("Spaced text", TextAlignment::Left, TextWrapping::WrapWithOverflow, <dyn TextTrimming>::none(), 240.0, 1.5),
        // Overflow cases must fall back to the general path cleanly and produce identical output.
        ("This string overflows a tiny width", TextAlignment::Left, TextWrapping::Wrap, <dyn TextTrimming>::none(), 40.0, 0.0),
        ("This string trims to ellipsis", TextAlignment::Left, TextWrapping::NoWrap, <dyn TextTrimming>::character_ellipsis(), 40.0, 0.0),
    ];

    for (text, alignment, wrapping, trimming, max_width, letter_spacing) in cases {
        let props: Rc<dyn TextParagraphProperties> = Rc::new(
            crate::media::text_formatting::GenericTextParagraphProperties::with_all(
                FlowDirection::LeftToRight,
                alignment,
                true,
                false,
                run_props.clone(),
                wrapping,
                f64::NAN,
                0.0,
                letter_spacing,
            ),
        );
        let fast_run_props = run_props.clone();
        let fast = TextLayout::shared_plain(
            text,
            || -> Rc<dyn ITextSource> {
                Rc::new(SingleBufferTextSource::with_end_of_paragraph(text, fast_run_props, true))
            },
            &props,
            &trimming,
            max_width,
            f64::INFINITY,
            0,
            None,
        );
        let reference = TextLayout::from_text_source(
            Rc::new(SingleBufferTextSource::with_end_of_paragraph(text, run_props.clone(), true)),
            props.clone(),
            Some(trimming.clone()),
            max_width,
            f64::INFINITY,
            0,
            None,
        );

        assert_eq!(fast.text_lines().len(), reference.text_lines().len(), "line count for {text:?}");
        assert_eq!(fast.width(), reference.width(), "width for {text:?}");
        assert_eq!(
            fast.width_including_trailing_whitespace(),
            reference.width_including_trailing_whitespace(),
            "width_including_trailing_whitespace for {text:?}"
        );
        assert_eq!(fast.height(), reference.height(), "height for {text:?}");
        assert_eq!(fast.baseline(), reference.baseline(), "baseline for {text:?}");
        assert_eq!(fast.overhang_leading(), reference.overhang_leading(), "overhang_leading for {text:?}");
        assert_eq!(fast.overhang_trailing(), reference.overhang_trailing(), "overhang_trailing for {text:?}");
        assert_eq!(fast.overhang_after(), reference.overhang_after(), "overhang_after for {text:?}");
        assert_eq!(fast.extent(), reference.extent(), "extent for {text:?}");
        for (a, b) in fast.text_lines().iter().zip(reference.text_lines().iter()) {
            assert_eq!(line_text(&**a), line_text(&**b), "line text for {text:?}");
            assert_eq!(a.start(), b.start(), "line start for {text:?}");
            assert_eq!(a.length(), b.length(), "line length for {text:?}");
            assert_eq!(a.has_overflowed(), b.has_overflowed(), "has_overflowed for {text:?}");
        }
        assert_eq!(fast.hit_test_text_position(3), reference.hit_test_text_position(3), "hit_test for {text:?}");
    }
}
