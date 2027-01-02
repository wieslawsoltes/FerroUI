//! Laid out equations and the caret in them. The tests run with the fonts of the system, and
//! nothing in them depends on which ones these are.

use ferroui_drawingml::color::Rgba;
use ferroui_drawingml::drawing::ImmediateTarget;
use ferroui_geometry::{Point, Rect};
use ferroui_openxml::Element;
use ferroui_openxml_math::*;
use ferroui_platform_core::FerroLocator;
use ferroui_render::{Color, Renderer};
use ferroui_rendering_contracts::platform::{
    IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl,
};
use std::cell::OnceCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

const SIZE: f64 = 30.0;

struct Page {
    renderer: Renderer,
    context: MathContext,
}

/// The fonts are looked up once for each thread.
fn page<T>(test: impl FnOnce(&Page) -> T) -> T {
    ferroui_system::ferro_thread_local! {
        static PAGE: OnceCell<Page> = const { OnceCell::new() };
    }
    PAGE.with(|page| {
        test(page.get_or_init(|| {
            let renderer = Renderer::new().unwrap();
            FerroLocator::current_mutable()
                .bind::<dyn IFontManagerImpl>()
                .to_constant(renderer.font_manager().clone())
                .bind::<dyn ITextShaperImpl>()
                .to_constant(renderer.text_shaper().unwrap().clone())
                .bind::<dyn IPlatformRenderInterface>()
                .to_constant(renderer.render_interface().clone());
            Page {
                renderer,
                context: MathContext::current(),
            }
        }))
    })
}

fn options() -> LayoutOptions<'static> {
    LayoutOptions::new(RunFormat::new(SIZE, Rgba::BLACK, "Times New Roman"))
}

fn lay_out(math: &Math, options: &LayoutOptions<'_>) -> MathLayout {
    page(|page| page.context.lay_out(math, options))
}

/// An equation with its layout.
struct Laid {
    math: Math,
    layout: MathLayout,
}

fn laid(text: &str) -> Laid {
    let math = Math::from_linear(text, true);
    Laid {
        layout: lay_out(&math, &options()),
        math,
    }
}

fn in_text(text: &str) -> Laid {
    let math = Math::from_linear(text, false);
    Laid {
        layout: lay_out(&math, &options()),
        math,
    }
}

fn width(text: &str) -> f64 {
    laid(text).layout.width
}

impl Laid {
    /// The box of an argument, which is given by the offset of its object and its number, and so
    /// on for what is in that.
    fn area(&self, path: &[(usize, usize)]) -> Rect {
        let start = path
            .iter()
            .fold(self.math.start(), |at, (offset, argument)| {
                at.at(*offset).inside(*argument, 0)
            });
        let length = self.math.argument(&start).unwrap().length();
        let areas = self.layout.range(&Range { end: length, start });
        areas
            .into_iter()
            .reduce(|one, other| one.union(other))
            .unwrap()
    }

    /// The baseline of an argument.
    fn baseline(&self, path: &[(usize, usize)]) -> f64 {
        let start = path
            .iter()
            .fold(self.math.start(), |at, (offset, argument)| {
                at.at(*offset).inside(*argument, 0)
            });
        self.layout.caret(&start).unwrap().baseline
    }
}

fn middle(area: Rect) -> f64 {
    area.x + area.width / 2.0
}

fn bottom(area: Rect) -> f64 {
    area.y + area.height
}

fn right(area: Rect) -> f64 {
    area.x + area.width
}

#[track_caller]
fn close(one: f64, other: f64) {
    assert!((one - other).abs() < 0.01 * SIZE, "{one} is not {other}");
}

#[test]
fn a_fraction_is_centred_around_its_line() {
    let own = laid("(a+b+c)/d");
    let (above, under) = (own.area(&[(0, 0)]), own.area(&[(0, 1)]));
    assert!(own.baseline(&[(0, 0)]) < -0.3 * SIZE && own.baseline(&[(0, 1)]) > 0.3 * SIZE);
    assert!(bottom(above) < under.y);
    assert!((middle(above) - middle(under)).abs() < 0.1 * SIZE);
    // In the text it is smaller, and a linear one is on one line.
    assert!(in_text("a/b").layout.height() < laid("a/b").layout.height() * 0.95);
    let linear = laid("a∕b");
    close(linear.baseline(&[(0, 0)]), linear.baseline(&[(0, 1)]));
    assert!(linear.area(&[(0, 0)]).x < linear.area(&[(0, 1)]).x);
}

#[test]
fn scripts_are_small_and_do_not_touch() {
    let own = laid("x_i^2");
    let (base, sub, sup) = (
        own.area(&[(0, 0)]),
        own.area(&[(0, 1)]),
        own.area(&[(0, 2)]),
    );
    assert!(own.baseline(&[(0, 2)]) < -0.2 * SIZE && own.baseline(&[(0, 1)]) > 0.05 * SIZE);
    // Some fonts have wider digits for scripts.
    assert!(sup.width < width("2") * 0.95);
    assert!(own.baseline(&[(0, 1)]) - own.baseline(&[(0, 2)]) > 0.5 * SIZE);
    assert!(sub.x >= right(base) - 0.3 * SIZE && sup.x >= sub.x);
    // A script of a script is smaller again, but not for ever.
    let all = [laid("2"), laid("a^2"), laid("a^(a^2)"), laid("a^(a^(a^2))")];
    let widths: Vec<f64> = (0..4)
        .map(|depth| all[depth].area(&vec![(0, 1); depth]).width)
        .collect();
    assert!(widths[0] > widths[1] && widths[1] > widths[2]);
    close(widths[2], widths[3]);
    // Scripts in front of a base.
    let own = laid("(_2^4)H");
    assert!(
        own.area(&[(0, 0)]).x < own.area(&[(0, 2)]).x
            && own.area(&[(0, 1)]).x < own.area(&[(0, 2)]).x
    );
    close(right(own.area(&[(0, 0)])), right(own.area(&[(0, 1)])));
}

#[test]
fn a_root_grows_with_its_content() {
    let own = laid("√(3&x)");
    assert!(own.area(&[(0, 1)]).x > own.area(&[(0, 0)]).x);
    assert!(own.baseline(&[(0, 0)]) < -0.2 * SIZE);
    let (low, high) = (laid("√x"), laid("√(x/y)"));
    assert!(low.layout.ascent < high.layout.ascent && low.layout.descent < high.layout.descent);
    close(low.baseline(&[(0, 1)]), 0.0);
    for own in [&low, &high] {
        // The bar is over the content, and covers it.
        let content = own.area(&[(0, 1)]);
        assert!(own.layout.ascent > -content.y && own.layout.width >= right(content));
    }
}

#[test]
fn limits_are_where_the_style_says() {
    let own = laid("∑_(i=1)^n▒x");
    assert!(own.area(&[(0, 1)]).y < own.area(&[(0, 2)]).y);
    assert!(bottom(own.area(&[(0, 2)])) < bottom(own.area(&[(0, 0)])));
    assert!((middle(own.area(&[(0, 0)])) - middle(own.area(&[(0, 1)]))).abs() < 0.2 * SIZE);
    assert!(own.area(&[(0, 2)]).x >= right(own.area(&[(0, 1)])));
    let text = in_text("∑_(i=1)^n▒x");
    assert!(text.layout.height() < own.layout.height());
    let integral = laid("∫_0^1▒x");
    assert!(integral.area(&[(0, 1)]).x >= integral.area(&[(0, 0)]).x);
    assert!(
        integral.baseline(&[(0, 1)]) < -0.5 * SIZE && integral.baseline(&[(0, 0)]) > 0.3 * SIZE
    );
    // A document can say otherwise for what does not say it itself.
    let mut math = Math::from_linear("∑_a^b▒x", true);
    if let Some(Kind::Nary(own)) = math
        .object_mut(&math.start())
        .map(|object| &mut object.kind)
    {
        own.limits = None;
    }
    let defaults = MathDefaults {
        nary_limits: Some(LimitPlace::SubSuperscript),
        ..MathDefaults::default()
    };
    let usual = lay_out(&math, &options());
    let beside = lay_out(
        &math,
        &LayoutOptions {
            defaults: &defaults,
            ..options()
        },
    );
    assert!(beside.width > usual.width && beside.height() < usual.height());
    // The limit of a function is under it.
    let limit = laid("lim_(n→∞)⁡x");
    assert!(limit.baseline(&[(0, 0), (0, 1)]) > 0.4 * SIZE);
}

#[test]
fn brackets_grow_when_they_may() {
    let low = laid("(x)");
    let high = laid("(x/y)");
    let content = high.area(&[(0, 0)]);
    assert!(high.layout.height() >= content.height * 0.95);
    assert!(low.layout.height() < SIZE * 1.3);
    let mut math = high.math.clone();
    if let Some(Kind::Delimiter(own)) = math
        .object_mut(&math.start())
        .map(|object| &mut object.kind)
    {
        own.grow = Some(false);
    }
    let fixed = lay_out(&math, &options());
    assert!(fixed.width <= high.layout.width + 0.01);
    // A bracket that is absent takes no room.
    let widths = [width("├|x/y┤|"), width("├|x/y┤")];
    assert!(widths[0] > widths[1]);
    // Parts are beside each other with a line between.
    let parts = laid("{x│y}");
    assert!(parts.area(&[(0, 1)]).x > right(parts.area(&[(0, 0)])));
}

#[test]
fn cells_are_in_rows_and_columns() {
    let own = laid("■(1&2@100&200)");
    let cell = |number: usize| own.area(&[(0, number)]);
    close(own.baseline(&[(0, 0)]), own.baseline(&[(0, 1)]));
    assert!(own.baseline(&[(0, 2)]) - own.baseline(&[(0, 0)]) >= SIZE);
    close(middle(cell(0)), middle(cell(2)));
    close(middle(cell(1)), middle(cell(3)));
    assert!(cell(3).x - right(cell(2)) >= 0.5 * SIZE);
    // The middle of the matrix is a little over the baseline.
    let center = (own.layout.descent - own.layout.ascent) / 2.0;
    assert!(center < 0.0 && center > -0.5 * SIZE);

    let change = |change: &dyn Fn(&mut Matrix)| {
        let mut math = own.math.clone();
        if let Some(Kind::Matrix(matrix)) = math
            .object_mut(&math.start())
            .map(|object| &mut object.kind)
        {
            change(matrix);
        }
        Laid {
            layout: lay_out(&math, &options()),
            math,
        }
    };
    let left = change(&|matrix| {
        matrix.columns = vec![ColumnGroup {
            count: 2,
            alignment: Some(ColumnAlignment::Left),
        }];
    });
    close(left.area(&[(0, 0)]).x, left.area(&[(0, 2)]).x);
    let wide = change(&|matrix| {
        // Three ems: with this rule the number is in half ems.
        matrix.spacing.column_rule = Some(4);
        matrix.spacing.column_gap = Some(6);
    });
    assert!(wide.layout.width > own.layout.width + SIZE);
}

#[test]
fn equations_are_aligned_at_their_signs() {
    let own = laid("█(a+b+c&=d@e&=f+g)");
    let sign = |row: usize, offset: usize| {
        let at = own.math.start().inside(row, offset);
        own.layout.caret(&at).unwrap().x
    };
    close(sign(0, 6), sign(1, 2));
    assert!(own.area(&[(0, 1)]).x > own.area(&[(0, 0)]).x);
    // The number of an equation is at the edge of the page.
    let math = Math::from_linear("E=m#(1)", true);
    let wide = LayoutOptions {
        width: 600.0,
        ..options()
    };
    let own = Laid {
        layout: lay_out(&math, &wide),
        math,
    };
    let content = own.area(&[(0, 0)]);
    assert!(right(content) > 590.0 && right(content) <= 600.5);
}

#[test]
fn marks_make_room_over_and_under() {
    let plain = laid("X").layout;
    for text in ["X\u{302}", "X\u{20D7}", "¯X", "⏞X"] {
        let own = laid(text);
        assert!(own.layout.ascent > plain.ascent, "{text}");
        close(own.baseline(&[(0, 0)]), 0.0);
    }
    assert!(laid("▁(y)").layout.descent > laid("y").layout.descent);
    let brace = laid("⏟(x+y)_n");
    assert!(brace.baseline(&[(0, 1)]) > 0.5 * SIZE);
    // An accent is as wide as its base at most, when that is more than a letter.
    let wide = laid("(a+b+c+d)\u{302}");
    assert!(wide.layout.width < width("a+b+c+d") + 0.3 * SIZE);
    let framed = laid("▭(X)");
    assert!(framed.layout.width > plain.width && framed.layout.ascent > plain.ascent);
}

#[test]
fn phantoms_take_the_room_they_should() {
    let phantom = |change: &dyn Fn(&mut PhantomProperties)| {
        let mut properties = PhantomProperties::default();
        change(&mut properties);
        let object = MathObject::new(
            Kind::Phantom(properties),
            vec![Argument::from_linear("x/y")],
        );
        let math = Math::new(Item::from(object).into(), true);
        lay_out(
            &math,
            &LayoutOptions {
                placeholders: false,
                ..options()
            },
        )
    };
    let full = phantom(&|_| {});
    let hidden = phantom(&|own| own.show = Some(false));
    assert_eq!(
        (hidden.width, hidden.ascent, hidden.descent),
        (full.width, full.ascent, full.descent)
    );
    assert!(hidden.scene().is_empty() && !full.scene().is_empty());
    assert_eq!(phantom(&|own| own.zero_width = Some(true)).width, 0.0);
    let flat = phantom(&|own| (own.zero_ascent, own.zero_descent) = (Some(true), Some(true)));
    assert!(flat.height() < full.height() * 0.6);
}

#[test]
fn operators_have_room_around_them() {
    let parts = width("a") + width("+") + width("b");
    assert!(width("a+b") > parts + 0.3 * SIZE);
    assert!(width("a=b") > width("a") + width("=") + width("b") + 0.4 * SIZE);
    // A sign in front of a number is no operator between two things.
    close(width("-b") - width("b"), width("-"));
    close(
        width("a=-b") - width("a="),
        width("-b") + width("a=b") - width("a=") - width("b"),
    );
    // There is none in scripts.
    let own = laid("x^(a+b)");
    let small = own.area(&[(0, 1)]).width;
    assert!(small < parts);
    // A function has a little room behind its name.
    assert!(width("sin⁡x") > width("\"sin\"") + width("x"));
}

#[test]
fn long_equations_are_broken_at_operators() {
    let text = "y=a+b+c+d+e+f+g+h+k+l+m";
    let math = Math::from_linear(text, true);
    let one = lay_out(&math, &options());
    let lines = |width: f64, defaults: MathDefaults| {
        let layout = lay_out(
            &math,
            &LayoutOptions {
                width,
                defaults: &defaults,
                ..options()
            },
        );
        let starts: Vec<char> = starts(&layout, text);
        (layout, starts)
    };
    /// The first characters of the lines.
    fn starts(layout: &MathLayout, text: &str) -> Vec<char> {
        let at = |line: &MathLine| layout.hit(Point::new(line.x - 1.0, line.baseline)).offset;
        layout
            .lines
            .iter()
            .map(|line| text.chars().nth(at(line)).unwrap())
            .collect()
    }
    assert_eq!(one.lines.len(), 1);
    let room = one.width / 2.0;
    let (layout, first) = lines(room, MathDefaults::default());
    assert!(layout.lines.len() >= 2);
    assert!(layout
        .lines
        .iter()
        .all(|line| line.x >= -0.01 && line.x + line.width <= room + 0.01));
    assert!(first[0] == 'y' && first[1..].iter().all(|first| *first == '+'));
    assert!(layout.lines[1].x > layout.lines[0].x);
    assert!(layout
        .lines
        .windows(2)
        .all(|pair| pair[1].baseline - pair[0].baseline > SIZE));
    close(layout.width, room);

    let after = MathDefaults {
        operator_break: Some(OperatorBreak::After),
        ..MathDefaults::default()
    };
    assert!(lines(room, after).1[1..].iter().all(|first| *first != '+'));
    let repeat = MathDefaults {
        operator_break: Some(OperatorBreak::Repeat),
        ..MathDefaults::default()
    };
    assert!(lines(room, repeat).1[1..].iter().all(|first| *first == '+'));
    // What can not be broken is as wide as it is.
    let narrow = lay_out(
        &Math::from_linear("(a+b+c+d+e)", true),
        &LayoutOptions {
            width: 50.0,
            ..options()
        },
    );
    assert_eq!(narrow.lines.len(), 1);
}

#[test]
fn breaks_made_by_hand_are_aligned() {
    let mut math = Math::from_linear("x=a+b=c", true);
    assert!(math.set_line_break(&Position::new(0, 5), Some(Break { align_at: Some(1) })));
    let layout = lay_out(&math, &options());
    assert_eq!(layout.lines.len(), 2);
    let x = |offset: usize| layout.caret(&Position::new(0, offset)).unwrap().x;
    // The places behind the signs, as the one before the first sign is in the room before it.
    close(x(2), x(6));
}

#[test]
fn equations_of_a_paragraph_are_justified() {
    let mut math = Math::from_linear("a=b", true);
    math.equations.push(Argument::from_linear("aaaa=b"));
    let room = 500.0;
    let mut places = |justification: Justification| {
        math.justification = Some(justification);
        let layout = lay_out(
            &math,
            &LayoutOptions {
                width: room,
                ..options()
            },
        );
        assert_eq!(
            layout
                .lines
                .iter()
                .map(|line| line.equation)
                .collect::<Vec<_>>(),
            [0, 1]
        );
        close(layout.width, room);
        [layout.lines[0], layout.lines[1]].map(|line| (line.x, line.x + line.width))
    };
    let [first, second] = places(Justification::Left);
    assert_eq!((first.0, second.0), (0.0, 0.0));
    let [first, second] = places(Justification::Right);
    close(second.1, room);
    close(first.0, second.0);
    let [first, second] = places(Justification::Center);
    close((first.0 + first.1) / 2.0, room / 2.0);
    close((second.0 + second.1) / 2.0, room / 2.0);
    let [first, second] = places(Justification::CenterGroup);
    close(first.0, second.0);
    close((second.0 + second.1) / 2.0, room / 2.0);
}

#[test]
fn pieces_are_as_wide_as_the_whole() {
    let math = Math::from_linear("a+b/c=d^2-e", false);
    let whole = lay_out(&math, &options());
    let pieces = page(|page| page.context.lay_out_pieces(&math, &options()));
    assert!(pieces.len() > 2);
    close(pieces.iter().map(|piece| piece.width).sum(), whole.width);
    // Each place is in one of them.
    for offset in 0..=math.equations[0].length() {
        let found = pieces
            .iter()
            .filter(|piece| piece.caret(&Position::new(0, offset)).is_some())
            .count();
        assert!(found >= 1, "{offset}");
    }
}

#[test]
fn runs_have_their_own_size_and_look() {
    let run = |markup: &str| {
        let names = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
        let format = Element::parse(&markup.replacen("/>", &format!(" {names}/>"), 1).replacen(
            "rPr>",
            &format!("rPr {names}>"),
            1,
        ))
        .unwrap();
        let mut run = Run::new("x");
        run.format = Some(Arc::new(format));
        let math = Math::new(Item::from(run).into(), true);
        lay_out(&math, &options())
    };
    let plain = laid("x").layout;
    // 45 points are 60 pixels, twice the usual size.
    close(
        run(r#"<w:rPr><w:sz w:val="90"/></w:rPr>"#).width,
        plain.width * 2.0,
    );
    close(run(r#"<a:rPr sz="4500"/>"#).width, plain.width * 2.0);
    assert_eq!(run("<w:rPr><w:vanish/></w:rPr>").width, 0.0);
    let marked = run(r#"<w:rPr><w:highlight w:val="yellow"/></w:rPr>"#);
    assert!(marked.scene().count() > plain.scene().count());
    close(marked.width, plain.width);
}

#[test]
fn every_position_has_a_caret_that_is_hit_again() {
    let text = "a+b/c^2=√(3&x)-∑_(i=1)^n▒x_i+(■(a&b@c&d))+█(x&=1@y&=2)+x\u{302}+lim_n⁡f+\"text\"";
    for own in [laid(text), in_text(text)] {
        let mut position = Some(own.math.start());
        let mut before: Option<(Position, Caret)> = None;
        while let Some(at) = position {
            let caret = own.layout.caret(&at).unwrap_or_else(|| panic!("{at:?}"));
            assert!(
                caret.top < caret.baseline + 0.01 && caret.bottom >= caret.baseline - 0.01,
                "{at:?}"
            );
            if let Some((last, last_caret)) = before.filter(|(last, _)| last.path == at.path) {
                assert!(caret.x >= last_caret.x, "{last:?} {at:?}");
            }
            let found = own.layout.hit(Point::new(caret.x, caret.baseline - 1.0));
            let other = own.layout.caret(&found).unwrap();
            // Another argument can begin at the same place.
            assert!((other.x - caret.x).abs() < 0.35 * SIZE, "{at:?} {found:?}");
            before = Some((at.clone(), caret));
            position = own.math.next(&at);
        }
    }
}

#[test]
fn the_caret_goes_up_and_down() {
    let own = laid("x+(a+b)/(c+d)+y");
    let above = Position::new(0, 2).inside(0, 2);
    let x = own.layout.caret(&above).unwrap().x;
    let under = own.layout.below(&above, x).unwrap();
    assert_eq!(
        under.path,
        above
            .at(0)
            .path
            .iter()
            .map(|step| Step {
                argument: 1,
                ..*step
            })
            .collect::<Vec<_>>()
    );
    assert!((own.layout.caret(&under).unwrap().x - x).abs() < 0.5 * SIZE);
    assert_eq!(own.layout.above(&under, x), Some(above.clone()));
    assert_eq!(own.layout.above(&above, x), None);
    assert_eq!(own.layout.below(&Position::new(0, 1), 0.0), None);

    let own = laid("■(a&b@c&d)");
    let cell = |number: usize| Position::new(0, 0).inside(number, 0);
    assert_eq!(
        own.layout
            .below(&cell(1), own.layout.caret(&cell(1)).unwrap().x),
        Some(cell(3))
    );
    assert_eq!(
        own.layout
            .above(&cell(2), own.layout.caret(&cell(2)).unwrap().x),
        Some(cell(0))
    );

    // From one line to the next one.
    let math = Math::from_linear("y=a+b+c+d+e+f+g+h+k+l+m", true);
    let layout = lay_out(
        &math,
        &LayoutOptions {
            width: 200.0,
            ..options()
        },
    );
    let down = layout.below(&math.start(), layout.lines[1].x).unwrap();
    close(
        layout.caret(&down).unwrap().baseline,
        layout.lines[1].baseline,
    );
    assert_eq!(layout.above(&down, 0.0), Some(math.start()));
    // A selection over more than one line has a part on each.
    let whole = Selection {
        anchor: math.start(),
        focus: math.end(),
    };
    assert_eq!(layout.selection(&whole).len(), layout.lines.len());
}

#[test]
fn empty_places_are_shown_to_an_editor() {
    let math = Math::from_linear("()/()", true);
    let shown = lay_out(&math, &options());
    let printed = lay_out(
        &math,
        &LayoutOptions {
            placeholders: false,
            ..options()
        },
    );
    assert!(shown.scene().count() > printed.scene().count());
    let inner = math.start().inside(1, 0);
    let caret = shown.caret(&inner).unwrap();
    assert!(caret.bottom - caret.top > 0.3 * SIZE);
    assert_eq!(
        shown.hit(Point::new(shown.width / 2.0, caret.baseline - 1.0)),
        inner
    );
    // An equation with nothing in it has a place as well.
    let empty = lay_out(&Math::new(Argument::default(), true), &options());
    assert!(empty.width > 0.2 * SIZE && empty.height() > 0.8 * SIZE);
    assert!(empty.caret(&Position::default()).is_some());
}

#[test]
fn equations_are_drawn_inside_their_box() {
    let own = laid("x=(-b±√(b^2-4ac))/2a+∫_0^1▒(■(a&b@c&d))");
    page(|page| {
        let margin = 20.0;
        let size = |length: f64| (length + margin * 2.0).ceil() as u32;
        let (width, height) = (size(own.layout.width), size(own.layout.height()));
        let target = page.renderer.create_offscreen(width, height);
        target.draw(|canvas| {
            canvas.clear(Color::from_rgb(255, 255, 255));
            let mut target = ImmediateTarget::new(canvas.raw_context());
            own.layout
                .draw(&mut target, Point::new(margin, margin + own.layout.ascent));
        });
        let buffer = target.read_pixels();
        let (mut inside, mut outside) = (0, 0);
        for (index, pixel) in buffer.pixels.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (
                (index % width as usize) as f64,
                (index / width as usize) as f64,
            );
            // Letters that lean reach out of their box a little.
            let near = margin * 0.75;
            let is_inside =
                x > near && y > near && x < f64::from(width) - near && y < f64::from(height) - near;
            if pixel[0] < 128 {
                *(if is_inside { &mut inside } else { &mut outside }) += 1;
            }
        }
        assert!(inside > 500, "{inside}");
        assert_eq!(outside, 0);
    });
}

#[test]
fn hostile_equations_end_soon() {
    let start = Instant::now();
    // Each kind in itself, as work that is done twice on each level would never end.
    let kinds = [
        ("<m:f><m:num>", "</m:num><m:den/></m:f>"),
        ("<m:rad><m:deg/><m:e>", "</m:e></m:rad>"),
        ("<m:d><m:e>", "</m:e><m:e/></m:d>"),
        ("<m:sSup><m:e>", "</m:e><m:sup/></m:sSup>"),
        ("<m:sSubSup><m:e/><m:sub/><m:sup>", "</m:sup></m:sSubSup>"),
        ("<m:nary><m:sub/><m:sup/><m:e>", "</m:e></m:nary>"),
        ("<m:func><m:fName>", "</m:fName><m:e/></m:func>"),
        ("<m:limLow><m:e>", "</m:e><m:lim/></m:limLow>"),
        ("<m:acc><m:e>", "</m:e></m:acc>"),
        ("<m:groupChr><m:e>", "</m:e></m:groupChr>"),
        ("<m:borderBox><m:e>", "</m:e></m:borderBox>"),
        ("<m:box><m:e>", "</m:e></m:box>"),
        ("<m:phant><m:e>", "</m:e></m:phant>"),
        ("<m:m><m:mr><m:e>", "</m:e><m:e/></m:mr></m:m>"),
        ("<m:eqArr><m:e>", "</m:e><m:e/></m:eqArr>"),
        ("<m:sPre><m:sub/><m:sup/><m:e>", "</m:e></m:sPre>"),
    ];
    let read = |content: &str| {
        let text = format!(
            r#"<m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math">{content}</m:oMath>"#
        );
        Math::read(&Element::parse(&text).unwrap())
    };
    for (open, close) in kinds {
        let math = read(&format!(
            "{}<m:r><m:t>x</m:t></m:r>{}",
            open.repeat(100),
            close.repeat(100)
        ));
        let layout = lay_out(&math, &options());
        assert!(
            layout.width.is_finite() && layout.height().is_finite(),
            "{open}"
        );
        layout.scene();
    }
    // Numbers that are far too large.
    let row = format!("<m:mr>{}</m:mr>", "<m:e/>".repeat(50));
    let math = read(&format!(
        r#"<m:m><m:mPr><m:rSpRule m:val="4"/><m:cGpRule m:val="3"/><m:rSp m:val="2147483647"/><m:cSp m:val="2147483647"/><m:cGp m:val="2147483647"/></m:mPr>{}</m:m>"#,
        row.repeat(50)
    ));
    assert!(lay_out(&math, &options()).width.is_finite());
    let long = Math::from_linear(&"a+".repeat(5_000), true);
    let layout = lay_out(
        &long,
        &LayoutOptions {
            width: 300.0,
            ..options()
        },
    );
    assert!(layout.lines.len() > 100);
    for width in [0.0, -5.0, f64::NAN] {
        lay_out(&laid("a+b/c").math, &LayoutOptions { width, ..options() });
    }
    for size in [0.0, 1e9, f64::NAN] {
        let format = RunFormat {
            size,
            ..options().format
        };
        lay_out(
            &laid("a+b/c+(x/y)").math,
            &LayoutOptions {
                format,
                ..options()
            },
        )
        .scene();
    }
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
}

/// Any signs in any order, in the same order on each run.
#[test]
fn any_equation_has_a_caret_in_all_its_places() {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = |count: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % count as u64).unwrap()
    };
    let signs: Vec<&str> = concat!(
        "a b 1 2 + - = / ^ _ ( ) [ ] { } | & @ # √ ∑_ ∫ ■( █( ▒ 〖 〗 , ! ¯ ⏞ ┴ ┬ ▭( ¦ ⁄ ",
        "x^2 a/b (c) sin⁡ lim_ \" \u{302} \u{20D7} → ′ ² ≤ \\alpha \u{1F600} \u{0} é \u{5D0}"
    )
    .split(' ')
    .collect();
    for round in 0..150 {
        let text: String = (0..30).map(|_| signs[random(signs.len())]).collect();
        let math = Math::from_linear(&text, round % 2 == 0);
        let width = [f64::INFINITY, 150.0][random(2)];
        let layout = lay_out(&math, &LayoutOptions { width, ..options() });
        assert!(
            layout.width.is_finite() && layout.height().is_finite(),
            "{text}"
        );
        layout.scene();
        let mut position = Some(math.start());
        while let Some(at) = position {
            let caret = layout
                .caret(&at)
                .unwrap_or_else(|| panic!("{text}: {at:?}"));
            let hit = layout.hit(Point::new(caret.x, caret.baseline));
            let above = layout.above(&at, caret.x);
            let below = layout.below(&at, caret.x);
            for found in [Some(hit), above, below].into_iter().flatten() {
                assert_eq!(math.nearest(&found), found, "{text}");
            }
            position = math.next(&at);
        }
        page(|page| page.context.lay_out_pieces(&math, &options()));
    }
}
