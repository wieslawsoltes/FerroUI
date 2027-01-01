//! Positions, typing, templates and deletion.

mod common;

use common::show;
use ferroui_openxml_math::{
    Alphabet, Argument, FractionKind, LetterStyle, Math, Position, Run, Selection, Side, Step,
    Template, MAX_DEPTH,
};

fn math(text: &str) -> Math {
    Math::from_linear(text, true)
}

fn shown(math: &Math) -> String {
    math.equations
        .iter()
        .map(show)
        .collect::<Vec<_>>()
        .join(" / ")
}

fn at(offset: usize) -> Position {
    Position::new(0, offset)
}

fn select(from: usize, to: usize) -> Selection {
    Selection {
        anchor: at(from),
        focus: at(to),
    }
}

/// Types a text from an empty equation on.
fn typed(text: &str) -> (String, Position) {
    let mut math = Math::new(Argument::default(), true);
    let mut caret = math.start();
    for character in text.chars() {
        caret = math.type_character(&caret.into(), character);
        assert_eq!(math.nearest(&caret), caret, "{text}");
    }
    (shown(&math), caret)
}

#[test]
fn the_caret_goes_through_every_place() {
    let math = math("a+b/(c^2)");
    let mut places = vec![math.start()];
    while let Some(next) = math.next(places.last().unwrap()) {
        places.push(next);
    }
    let paths: Vec<(usize, usize)> = places
        .iter()
        .map(|place| (place.path.len(), place.offset))
        .collect();
    assert_eq!(
        paths,
        [
            (0, 0),
            (0, 1),
            (0, 2),
            (1, 0),
            (1, 1),
            (1, 0),
            (2, 0),
            (2, 1),
            (2, 0),
            (2, 1),
            (1, 1),
            (0, 3)
        ]
    );
    assert_eq!(places.last(), Some(&math.end()));
    // The way back is the same one, and the order is that of the document.
    let mut back = vec![math.end()];
    while let Some(before) = math.previous(back.last().unwrap()) {
        back.push(before);
    }
    back.reverse();
    assert_eq!(back, places);
    assert!(places.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn hidden_arguments_are_passed_over() {
    let math = math("√x");
    let first = math.next(&math.start()).unwrap();
    assert_eq!(
        first.path,
        [Step {
            offset: 0,
            argument: 1
        }]
    );
    assert_eq!(math.previous(&first), Some(math.start()));
}

#[test]
fn a_selection_covers_whole_objects() {
    let math = math("a/b+c");
    let inside = at(0).inside(1, 1);
    let selection = Selection {
        anchor: inside.clone(),
        focus: at(2),
    };
    assert_eq!((selection.range().start, selection.range().end), (at(0), 2));
    let backwards = Selection {
        anchor: at(2),
        focus: inside,
    };
    assert_eq!(backwards.range(), selection.range());
    assert_eq!(show(&math.copy(&selection)), "f[a; b]+");
    let between = Selection {
        anchor: at(0).inside(0, 1),
        focus: at(0).inside(1, 0),
    };
    assert_eq!((between.range().start, between.range().end), (at(0), 1));
}

#[test]
fn a_space_builds_up_what_was_typed() {
    assert_eq!(typed("a/b "), ("f[a; b]".into(), at(1)));
    assert_eq!(typed("x^2 +1"), ("sup[x; 2]+1".into(), at(3)));
    assert_eq!(typed(r"\alpha  "), ("α ".into(), at(2)));
    assert_eq!(typed(r"\Gamma x"), (".Γx".into(), at(2)));
    assert_eq!(typed("(a+b)/2 "), ("f[a+b; 2]".into(), at(1)));
    assert_eq!(typed("a b "), ("a b ".into(), at(4)));
    assert_eq!(typed(r"\sqrt (x+1) "), ("rad[; x+1]".into(), at(1)));
    assert_eq!(typed(r"e^(x^2 +1) "), ("sup[e; sup[x; 2]+1]".into(), at(1)));
    assert_eq!(typed("■(a&b@c&d) "), ("m [2, 2][a; b; c; d]".into(), at(1)));
    assert_eq!(typed(r"x\hat  "), ("acc 302[x]".into(), at(1)));
}

#[test]
fn an_operator_builds_up_what_is_before_it() {
    assert_eq!(typed("a/b+"), ("f[a; b]+".into(), at(2)));
    assert_eq!(typed(r"\alpha="), ("α=".into(), at(2)));
    assert_eq!(typed("x_1,"), ("sub[x; 1],".into(), at(2)));
    // What is not complete stays as it is.
    assert_eq!(typed("x^(a+"), ("x^(a+".into(), at(5)));
    assert_eq!(typed("a<=b->c"), ("a≤b→c".into(), at(5)));
    // A backslash makes a slash of a slash, so that there is nothing to build.
    assert_eq!(typed(r"a\/b "), ("a!/b ".into(), at(4)));
}

#[test]
fn operators_wait_for_their_operand() {
    let (text, caret) = typed(r"\sum _(i=1)^n ");
    assert_eq!(
        (text.as_str(), &caret),
        ("nary ∑[i=1; n; ]", &at(0).inside(2, 0))
    );
    let (text, _) = typed(r"\sum _(i=1)^n x_i ");
    assert_eq!(text, "nary ∑[i=1; n; sub[x; i]]");
    let (text, caret) = typed("sin x");
    assert_eq!(
        (text.as_str(), &caret),
        ("func[.sin; x]", &at(0).inside(1, 1))
    );
    assert_eq!(typed("sin=").0, "sin=");
}

#[test]
fn text_gets_the_look_of_what_is_around_it() {
    let mut math = math("\"ab\"+x");
    math.insert_text(&at(1).into(), "c d");
    assert_eq!(shown(&math), "\"ac db\"+x");
    // In text a space is a space.
    let caret = math.type_character(&at(2).into(), ' ');
    assert_eq!((shown(&math).as_str(), caret), ("\"ac  db\"+x", at(3)));
    math.set_style(
        &select(7, 8),
        Some(Alphabet::DoubleStruck),
        Some(LetterStyle::Plain),
    );
    assert_eq!(shown(&math), "\"ac  db\"+D.x");
    math.set_normal_text(&select(0, 6), false);
    assert_eq!(shown(&math), "ac  db+D.x");
}

#[test]
fn templates_take_the_selection_as_their_base() {
    let insert = |text: &str, selection: Selection, template: Template| {
        let mut math = math(text);
        let caret = math.insert_template(&selection, &template);
        (shown(&math), caret)
    };
    let fraction = Template::Fraction(FractionKind::Bar);
    assert_eq!(
        insert("a+b", select(0, 3), fraction.clone()),
        ("f[a+b; ]".into(), at(0).inside(1, 0))
    );
    assert_eq!(
        insert("", at(0).into(), fraction),
        ("f[; ]".into(), at(0).inside(0, 0))
    );
    assert_eq!(
        insert("ab", select(1, 2), Template::Superscript),
        ("asup[b; ]".into(), at(1).inside(1, 0))
    );
    assert_eq!(
        insert("x", select(0, 1), Template::Radical { has_degree: false }),
        ("rad[; x]".into(), at(1))
    );
    let sum = Template::Nary {
        sign: '∑',
        has_lower: true,
        has_upper: false,
        limits: None,
    };
    assert_eq!(
        insert("x", at(1).into(), sum),
        ("xnary ∑[; ; ]".into(), at(1).inside(0, 0))
    );
    let matrix = Template::Matrix {
        rows: 2,
        columns: 2,
        open: Some('('),
        close: Some(')'),
    };
    let inner = at(0).inside(0, 0);
    assert_eq!(
        insert("x", select(0, 1), matrix),
        ("d ()[m [2, 2][x; ; ; ]]".into(), inner.inside(1, 0))
    );
    let limit = Template::FunctionWithLimit("lim".into());
    assert_eq!(
        insert("", at(0).into(), limit),
        (
            "func[low[.lim; ]; ]".into(),
            at(0).inside(0, 0).inside(1, 0)
        )
    );
    let brace = Template::GroupWithLimit {
        sign: '⏟',
        side: Side::Bottom,
    };
    assert_eq!(
        insert("x", select(0, 1), brace),
        ("low[group ⏟[x]; ]".into(), at(0).inside(1, 0))
    );
}

#[test]
fn backspace_selects_an_object_before_it_goes() {
    let mut math = math("x+a/b");
    let caret = math.delete_before(&at(3).into());
    assert_eq!(caret, select(2, 3));
    let caret = math.delete_before(&caret);
    assert_eq!((shown(&math).as_str(), caret), ("x+", at(2).into()));
    math.delete_before(&at(2).into());
    assert_eq!(shown(&math), "x");
    assert_eq!(math.delete_before(&at(0).into()), at(0).into());
}

#[test]
fn an_empty_part_goes_and_leaves_the_rest() {
    let without = |text: &str, place: Position| {
        let mut math = math(text);
        let caret = math.delete_before(&place.into());
        (shown(&math), caret.focus)
    };
    assert_eq!(without("x^()", at(0).inside(1, 0)), ("x".into(), at(1)));
    assert_eq!(
        without("x_()^2", at(0).inside(1, 0)),
        ("sup[x; 2]".into(), at(1))
    );
    assert_eq!(
        without("√(&x)", at(0).inside(0, 0)),
        ("rad[; x]".into(), at(1))
    );
    assert_eq!(without("()/()", at(0).inside(1, 0)), ("".into(), at(0)));
    assert_eq!(
        without("a/()", at(0).inside(1, 0)),
        ("f[a; ]".into(), at(0).inside(0, 1))
    );
}

#[test]
fn the_key_delete_takes_what_is_behind() {
    let mut math = math("ab/c");
    math.equations.push("d".into());
    let caret = math.delete_behind(&at(0).into());
    assert_eq!(caret, select(0, 1));
    assert_eq!(math.delete_behind(&caret), at(0).into());
    assert_eq!(shown(&math), " / d");
    assert_eq!(math.delete_behind(&at(0).into()), at(0).into());
    assert_eq!(shown(&math), "d");
    math.delete_behind(&at(0).into());
    assert_eq!(shown(&math), "");
    assert_eq!(math.delete_behind(&at(0).into()), at(0).into());
}

#[test]
fn equations_are_divided_and_joined() {
    let mut math = math("a=b=c");
    assert_eq!(math.split_equation(&at(3)), Some(Position::new(1, 0)));
    assert_eq!(shown(&math), "a=b / =c");
    assert_eq!(math.next(&at(3)), Some(Position::new(1, 0)));
    assert_eq!(
        math.delete_before(&Position::new(1, 0).into()),
        at(3).into()
    );
    assert_eq!(shown(&math), "a=b=c");
    assert!(math.set_line_break(&at(3), Some(Default::default())));
    assert_eq!(math.equations[0].items.len(), 2);
    assert!(math.set_line_break(&at(3), None));
    assert_eq!(math.equations[0].items.len(), 1);
}

#[test]
fn matrices_grow_and_shrink() {
    let mut math = math("■(a&b@c&d)");
    let cell = at(0).inside(1, 0);
    assert_eq!(math.insert_row(&cell, true), Some(at(0).inside(2, 0)));
    assert_eq!(shown(&math), "m [2, 2, 2][a; b; ; ; c; d]");
    assert_eq!(math.insert_column(&cell, false), Some(at(0).inside(1, 0)));
    assert_eq!(shown(&math), "m [3, 3, 3][a; ; b; ; ; ; c; ; d]");
    assert_eq!(
        math.delete_column(&at(0).inside(1, 0)),
        Some(at(0).inside(1, 0))
    );
    assert_eq!(
        math.delete_row(&at(0).inside(3, 0)),
        Some(at(0).inside(2, 0))
    );
    assert_eq!(shown(&math), "m [2, 2][a; b; c; d]");
    math.delete_row(&cell);
    assert_eq!(math.delete_row(&cell), Some(at(0)));
    assert_eq!(shown(&math), "");
    assert_eq!(math.insert_row(&at(0), true), None);
}

#[test]
fn an_equation_is_built_up_and_down_as_a_whole() {
    let mut math = Math::new("a/b+√x".into(), true);
    assert!(math.build_up(0));
    assert_eq!(shown(&math), "f[a; b]+rad[; x]");
    assert!(!math.build_up(0));
    math.build_down(0);
    assert_eq!(shown(&math), "a/b+√x");
    // A slash that is no fraction stays one.
    let mut math = Math::from_linear(r"a\/b+c/d", true);
    math.build_down(0);
    assert_eq!(shown(&math), r"a\/b+c/d");
    assert!(math.build_up(0));
    assert_eq!(shown(&math), "a!/b+f[c; d]");
}

#[test]
fn changes_that_go_too_deep_do_nothing() {
    let mut math = Math::new(Argument::default(), true);
    let mut caret = math.start();
    for _ in 0..MAX_DEPTH * 2 {
        caret = math.insert_template(&caret.into(), &Template::Superscript);
    }
    assert_eq!(math.equations[0].depth(), MAX_DEPTH);
    for character in "a/b +x^y ".chars() {
        caret = math.type_character(&caret.into(), character);
    }
    assert!(math.equations[0].depth() <= MAX_DEPTH);
}

#[test]
fn formats_are_changed_for_all_runs() {
    use ferroui_openxml::{Element, Ns};
    let mut math = math("a+b/c");
    math.change_formats(&select(1, 3), &mut |_| Some(Element::new(Ns::W, "rPr")));
    let element = math.to_element().to_xml();
    assert_eq!(element.matches("<w:rPr").count(), 4, "{element}");
    // What is typed behind it goes on with that.
    let caret = math.type_character(&at(3).into(), 'd');
    assert_eq!(caret, at(4));
    assert_eq!(math.to_element().to_xml().matches("<w:rPr").count(), 5);
    let run = Run::new("x");
    assert_eq!(run.length(), 1);
}

/// Many changes at any places, in the same order on each run.
#[test]
fn any_changes_leave_valid_places() {
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut random = |count: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % count as u64).unwrap()
    };
    let typed: Vec<char> = r#"ab12 +-=/^_()[]{}|\&@#"√∑∫■█▒〖〗,.'! "#.chars().collect();
    let names = ["\\alpha", "\\sqrt", "\\sum", "\\hat", "sin", "lim"];
    let templates = [
        Template::Fraction(FractionKind::Skewed),
        Template::SubSuperscript,
        Template::PreScript,
        Template::Radical { has_degree: true },
        Template::Nary {
            sign: '∫',
            has_lower: true,
            has_upper: true,
            limits: None,
        },
        Template::Delimiter {
            open: Some('['),
            close: None,
            parts: 3,
        },
        Template::Matrix {
            rows: 2,
            columns: 3,
            open: None,
            close: None,
        },
        Template::Cases { rows: 2 },
        Template::Accent('\u{303}'),
        Template::GroupWithLimit {
            sign: '⏞',
            side: Side::Top,
        },
        Template::FunctionWithLimit("max".into()),
    ];
    let mut deepest = 0;
    for _ in 0..40 {
        let mut math = Math::new(Argument::default(), true);
        let mut selection = Selection::from(math.start());
        for _ in 0..150 {
            // A place that may not be there any more.
            let mut at = selection.focus.at(random(6));
            if random(4) == 0 {
                at = at.inside(random(3), random(3));
            }
            if random(3) == 0 {
                selection = Selection {
                    anchor: math.nearest(&at),
                    focus: selection.focus,
                };
            }
            selection = match random(12) {
                0..=5 => math
                    .type_character(&selection, typed[random(typed.len())])
                    .into(),
                6 => {
                    let mut caret = selection;
                    for character in names[random(names.len())].chars() {
                        caret = math.type_character(&caret, character).into();
                    }
                    caret
                }
                7 => math
                    .insert_template(&selection, &templates[random(templates.len())])
                    .into(),
                8 => math.delete_before(&selection),
                9 => math.delete_behind(&selection),
                10 => match random(5) {
                    0 => math
                        .insert_row(&selection.focus, true)
                        .unwrap_or_default()
                        .into(),
                    1 => math
                        .insert_column(&selection.focus, false)
                        .unwrap_or_default()
                        .into(),
                    2 => math.delete_row(&selection.focus).unwrap_or_default().into(),
                    3 => math
                        .delete_column(&selection.focus)
                        .unwrap_or_default()
                        .into(),
                    _ => math
                        .split_equation(&selection.focus)
                        .unwrap_or_default()
                        .into(),
                },
                _ => {
                    math.build_up(random(2));
                    math.nearest(&at).into()
                }
            };
            for place in [&selection.anchor, &selection.focus] {
                assert_eq!(&math.nearest(place), place);
            }
            assert!(math
                .equations
                .iter()
                .all(|equation| equation.depth() <= MAX_DEPTH));
        }
        let depths = math.equations.iter().map(Argument::depth);
        deepest = depths.fold(deepest, usize::max);
        let element = math.to_element();
        assert_eq!(Math::read(&element).to_element().to_xml(), element.to_xml());
        math.to_latex();
    }
    assert!(deepest > 5, "{deepest}");
}
