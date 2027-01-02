use super::tests::{check, editor};
use super::*;
use crate::model::Shape;
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::text::{RunContent, TextPosition};
use ferroui_drawingml::transform::EmuRect;
use ferroui_geometry::Point;
use ferroui_openxml::{Element, Ns};
use ferroui_openxml_math::{FractionKind, Math, Template};

/// The element of the only shape as it is saved.
fn saved(editor: &Editor) -> Element {
    let document = check(editor);
    let element = document.package().part("/ppt/slides/slide1.xml").unwrap().element().unwrap();
    element.descendant(Ns::P, "spTree").unwrap().elements().last().unwrap().clone()
}

fn linear(editor: &Editor) -> String {
    editor.equation().unwrap().0.to_linear()
}

fn text(editor: &Editor) -> String {
    editor.sheet().shapes[0].text.as_ref().unwrap().text()
}

#[test]
fn an_equation_is_typed_and_built_up() {
    let mut editor = editor();
    assert!(editor.insert_equation(None));
    assert!(editor.is_in_equation());
    assert!(editor.equation().unwrap().0.is_display);
    assert!(editor.insert_text("x=a/b+c"));
    let (math, part) = editor.equation().unwrap();
    assert_eq!(math.to_linear(), "x=a/b+c");
    assert!(part.is_empty() && part.focus == math.end());
    assert_eq!(text(&editor), "\u{FFFC}");

    // The operator built the fraction up, which one undo takes back.
    let count = |editor: &Editor| editor.equation().unwrap().0.to_element().to_xml().matches("<m:f>").count();
    assert_eq!(count(&editor), 1);
    editor.undo();
    editor.undo();
    assert_eq!((editor.equation().unwrap().0.text().as_str(), count(&editor)), ("x=a/b", 0));
    editor.redo();
    editor.redo();
    assert_eq!(count(&editor), 1);

    // The caret is in the lines of the equation.
    let (top, bottom) = editor.caret_line().unwrap();
    let marks = editor.equation_marks().unwrap();
    let frame = marks.frame.transform_to_aabb(marks.transform);
    assert!(frame.inflate(1.0).contains(top) && frame.inflate(1.0).contains(bottom), "{top:?} {bottom:?} {frame:?}");
    assert!((top.x - frame.right()).abs() < 1.0);
}

#[test]
fn the_caret_goes_through_an_equation() {
    let mut editor = editor();
    editor.insert_equation(Some(Math::from_linear("a/b", false)));
    editor.leave_equation(true);
    assert!(!editor.is_in_equation());
    editor.insert_text("z");
    assert_eq!(text(&editor), "\u{FFFC}z");
    let caret = |editor: &Editor| editor.selection().text.unwrap().focus.offset;
    editor.move_caret(Motion::Text, false, false);
    assert_eq!((caret(&editor), editor.is_in_equation()), (0, false));
    // In front of it, before the fraction, in the numerator and the denominator, and out again.
    let mut steps = 0;
    while caret(&editor) < 1 {
        assert!(editor.move_caret(Motion::Character, true, false));
        steps += 1;
        assert!(steps < 12);
    }
    assert_eq!(steps, 7);
    editor.move_caret(Motion::Character, false, false);
    assert!(editor.is_in_equation());
    editor.move_caret(Motion::Character, false, false);
    let denominator = editor.equation().unwrap().1.focus;
    assert_eq!(denominator.path[0].argument, 1);
    editor.move_caret(Motion::Line, false, false);
    assert_eq!(editor.equation().unwrap().1.focus.path[0].argument, 0);

    // With Shift, the selection goes from the equation on into the text.
    editor.move_caret(Motion::LineEdge, false, false);
    editor.move_caret(Motion::LineEdge, false, false);
    assert!(editor.equation().unwrap().1.focus.path.is_empty());
    editor.move_caret(Motion::Character, false, true);
    assert!(!editor.is_in_equation());
    assert_eq!(editor.selection().text.unwrap().to_range().end.offset, 1);
}

#[test]
fn an_equation_goes_into_text() {
    let mut editor = editor();
    let shape = Shape::drawn(Geometry::rectangle(), EmuRect::new(914_400, 914_400, 3_657_600, 914_400));
    editor.insert_shape("Insert Shape", shape, "Rectangle");
    editor.insert_text("so  holds");
    editor.set_text_selection(TextSelection::caret(TextPosition::new(0, 3)));
    editor.set_font_size(32.0);
    editor.insert_equation_template(&Template::Superscript);
    assert_eq!(text(&editor), "so \u{FFFC} holds");
    let (math, _) = editor.equation().unwrap();
    assert!(!math.is_display);
    editor.insert_text("a");
    editor.tab(false);
    editor.insert_text("2");
    assert_eq!(linear(&editor), "a^2");
    assert_eq!(editor.text_format().characters.size, Some(3_200));

    // All of it can be made bold and larger.
    editor.select_all();
    assert!(editor.toggle_bold());
    assert_eq!(editor.text_format().characters.bold, Some(true));
    editor.leave_equation(true);
    editor.select_all();
    editor.set_font_size(20.0);
    let element = saved(&editor);
    let choice = element.child(Ns::MC, "Choice").unwrap();
    assert_eq!(choice.attr("Requires"), Some("a14"));
    let runs: Vec<String> = {
        let mut runs = Vec::new();
        choice.visit(&mut |one| {
            if one.is(Ns::M, "r") {
                let style = one.path(Ns::M, &["rPr", "sty"]).and_then(|style| style.attr_ns(Ns::M, "val"));
                let size = one.child(Ns::A, "rPr").and_then(|look| look.attr("sz"));
                runs.push(format!("{} {} {}", one.child(Ns::M, "t").unwrap().text(), style.unwrap(), size.unwrap()));
            }
        });
        runs
    };
    assert_eq!(runs, ["a bi 2000", "2 bi 2000"]);
    // What does not know equations sees them in one line.
    let fallback = element.child(Ns::MC, "Fallback").unwrap();
    let mut letters = String::new();
    fallback.visit(&mut |one| {
        if one.is(Ns::A, "t") {
            letters.push_str(&one.text());
        }
    });
    assert_eq!(letters, "so 𝒂^𝟐 holds");

    // Cut out and pasted, in an equation and in text.
    editor.select_all();
    let clip = editor.copy().unwrap();
    editor.set_text_selection(TextSelection::caret(TextPosition::new(0, 9)));
    editor.paste(&clip, Default::default());
    assert_eq!(text(&editor).matches('\u{FFFC}').count(), 2);
}

#[test]
fn a_file_with_equations_keeps_its_pictures_until_a_change() {
    let equation = Math::from_linear("E=mc^2", true).to_element().to_xml();
    let xml = format!(
        r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"
  xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
  xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><mc:Choice
  xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" Requires="a14"><p:sp><p:nvSpPr>
  <p:cNvPr id="4" name="Equation"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="914400"
  y="914400"/><a:ext cx="3000000" cy="400000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>
  <p:txBody><a:bodyPr wrap="square"><a:spAutoFit/></a:bodyPr><a:lstStyle/><a:p><a14:m>{equation}</a14:m></a:p>
  </p:txBody></p:sp></mc:Choice><mc:Fallback><p:sp><p:nvSpPr><p:cNvPr id="4" name="Equation"/>
  <p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="914400" y="914400"/><a:ext cx="3000000"
  cy="400000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF0000"/>
  </a:solidFill></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t> </a:t></a:r></a:p>
  </p:txBody></p:sp></mc:Fallback></mc:AlternateContent>"#
    );
    let shape = Shape::read(&Element::parse(&xml).unwrap()).unwrap();
    assert!(shape.has_equation());
    let mut editor = editor();
    let id = editor.insert_shape("Insert Shape", shape, "Equation").unwrap();
    editor.nudge_shapes(914_400, 0);
    let element = saved(&editor);
    let fallback = element.child(Ns::MC, "Fallback").unwrap();
    assert!(fallback.descendant(Ns::A, "solidFill").is_some(), "the form of the file stays");
    assert_eq!(fallback.descendant(Ns::A, "off").unwrap().attr("x"), Some("1828800"));

    let place = TextPlace { shape: id, cell: None };
    let laid = editor.laid();
    let center = laid.shape(id).unwrap().bounds().center();
    let (at, inner) = editor.equation_hit(place, center).unwrap();
    assert_eq!(at, TextPosition::new(0, 0));
    editor.enter_equation(place, at, inner.into());
    assert!(editor.equation_position(Point::new(0.0, center.y)).unwrap() == editor.equation().unwrap().0.start());
    editor.move_caret(Motion::LineEdge, true, false);
    editor.insert_text("+1");
    let element = saved(&editor);
    let fallback = element.child(Ns::MC, "Fallback").unwrap();
    assert!(fallback.descendant(Ns::A, "solidFill").is_none());
    assert_eq!(fallback.descendant(Ns::A, "t").unwrap().text(), "E=mc^2+1");
    // Without its equation the shape is saved once.
    editor.leave_equation(true);
    editor.delete_text(false, false);
    assert!(!editor.selection().text.unwrap().is_caret(), "it is selected first");
    editor.delete_text(false, false);
    assert_eq!(text(&editor), "");
    assert!(saved(&editor).is(Ns::P, "sp"));
}

#[test]
fn forms_and_structures_of_equations() {
    let mut editor = editor();
    editor.insert_equation(Some(Math::from_linear("√(a^2+b^2)", false)));
    editor.set_equation_form(EquationForm::Latex);
    let plain = |editor: &Editor| editor.equation().unwrap().0.text();
    assert!(plain(&editor).contains("\\sqrt"), "{}", plain(&editor));
    editor.set_equation_form(EquationForm::Professional);
    assert_eq!(linear(&editor), "√(a^2+b^2)");
    editor.set_equation_form(EquationForm::Linear);
    assert_eq!(plain(&editor), "√(a^2+b^2)");
    editor.set_equation_form(EquationForm::Professional);
    editor.select_all();
    editor.insert_equation_template(&Template::Fraction(FractionKind::Bar));
    assert!(linear(&editor).starts_with("(√(a^2+b^2))/"), "{}", linear(&editor));
    editor.insert_equation_sign("π");
    assert!(linear(&editor).ends_with("/π"), "{}", linear(&editor));
    editor.set_equation_display(false);
    assert_eq!(editor.is_equation_display(), Some(false));
    let body = editor.sheet().shapes[0].text.clone().unwrap();
    assert!(matches!(body.paragraphs[0].runs[0].content, RunContent::Other(_)));
    check(&editor);

    // Emptied, it goes with the next key.
    editor.select_all();
    editor.delete_text(true, false);
    assert!(editor.is_in_equation());
    editor.delete_text(false, false);
    assert!(!editor.is_in_equation());
    assert_eq!(text(&editor), "");
}

#[test]
fn the_lines_of_a_long_equation_begin_below_each_other() {
    let mut editor = editor();
    let shape = Shape::drawn(Geometry::rectangle(), EmuRect::new(0, 0, 6_096_000, 3_048_000));
    let id = editor.insert_shape("Insert Shape", shape, "Rectangle").unwrap();
    editor.select(Selection { text: Some(TextSelection::caret(TextPosition::default())), ..Selection::shape(id) });
    let long = format!("x={}", ["abc"; 60].join("+"));
    assert!(editor.insert_equation(Some(Math::from_linear(&long, true))));
    let lines = editor.with_laid(|equation, _| equation.layout.lines.clone()).unwrap();
    assert!(lines.len() > 1, "{lines:?}");
    assert!(lines.iter().all(|line| (line.x - lines[0].x).abs() < 1e-6), "{lines:?}");
}
