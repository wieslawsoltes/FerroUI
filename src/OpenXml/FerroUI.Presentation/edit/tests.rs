use super::*;
use crate::model::{Connection, Design, MediaCut, PasteLook, PlaceholderKind, Shape, ShapeContent};
use crate::timing::{AfterAnimation, Effect, MediaCommand, Preset, Target, Timing, Trigger};
use crate::transition::{Transition, TransitionSound};
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::geometry::TextWarp;
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::table::{BuiltInStyle, CellRange};
use ferroui_drawingml::text::{Autofit, Bullet, TextBody, TextPosition, TextRange};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::Point;
use ferroui_openxml::schema;
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_platform_core::FerroLocator;
use ferroui_render::Renderer;
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};

pub(super) fn editor() -> Editor {
    let backend = Renderer::new().unwrap();
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(backend.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(backend.text_shaper().unwrap().clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(backend.render_interface().clone());
    let text = ferroui_document_text::TextContext::new();
    let renderer = SlideRenderer::new(backend.render_interface().clone(), text);
    let mut document = Presentation::new();
    document.set_layout(0, 0, 6);
    document.change_slide(0, |sheet| sheet.shapes.clear());
    Editor::new(Rc::new(renderer), document)
}

/// A rectangle in hundredths of an inch.
fn place(x: i64, y: i64, width: i64, height: i64) -> EmuRect {
    let unit = EMU_PER_INCH / 100;
    EmuRect::new(x * unit, y * unit, width * unit, height * unit)
}

fn add(editor: &mut Editor, bounds: EmuRect) -> u32 {
    let shape = Shape::drawn(Geometry::rectangle(), bounds);
    editor.insert_shape("Insert Shape", shape, "Rectangle").unwrap()
}

fn bounds(editor: &Editor, id: u32) -> EmuRect {
    editor.laid().shape(id).unwrap().transform.bounds
}

/// The place of a shape on the sheet, in hundredths of an inch.
fn on_sheet(editor: &Editor, id: u32) -> [i32; 4] {
    let bounds = editor.laid().shape(id).unwrap().bounds();
    [bounds.x, bounds.y, bounds.width, bounds.height].map(|pixels| (pixels / 0.96).round() as i32)
}

fn text_of(editor: &Editor, id: u32) -> String {
    editor.sheet().shape(id).unwrap().text.as_ref().unwrap().text()
}

/// Checks that what was made can be saved, that every part is valid, and that nothing leads to a
/// part that is not there.
#[track_caller]
pub(super) fn check(editor: &Editor) -> Presentation {
    let bytes = editor.document().save().unwrap();
    let back = Presentation::open(bytes).unwrap();
    let package = back.package();
    for part in package.parts() {
        for relationship in package.rels(part.uri()).iter().filter(|relationship| !relationship.external) {
            let target = ferroui_openxml::resolve_target(part.uri(), &relationship.target);
            assert!(package.part(&target).is_some(), "{} leads to {target}", part.uri());
        }
        if part.content_type().ends_with("+xml") && !part.uri().starts_with("/docProps/") {
            let element = part.element().unwrap();
            let mut issues = schema::validate(&element, 10);
            // Office writes this one with an attribute, and not with the text of the schema.
            issues.retain(|issue| !issue.path.ends_with("cx:axisId[1]"));
            assert!(issues.is_empty(), "{}: {issues:?}\n{}", part.uri(), element.to_xml());
            let rels = package.rels(part.uri());
            element.visit(&mut |element| {
                for attribute in element.attributes.iter().filter(|attribute| attribute.ns == ferroui_openxml::Ns::R) {
                    let is_known = attribute.value.is_empty() || rels.get(&attribute.value).is_some();
                    assert!(is_known, "{}: {} has no target\n{}", part.uri(), attribute.value, element.to_xml());
                }
            });
        }
    }
    back
}

#[test]
fn typing_is_one_step_until_something_else_happens() {
    let mut editor = editor();
    let id = add(&mut editor, place(100, 100, 300, 100));
    for character in ["H", "i", " ", "y", "o", "u"] {
        assert!(editor.insert_text(character));
    }
    assert_eq!(text_of(&editor, id), "Hi you");
    editor.move_caret(Motion::Word, false, true);
    editor.insert_text("all");
    assert_eq!(text_of(&editor, id), "Hi all");
    editor.undo();
    assert_eq!(text_of(&editor, id), "Hi you");
    editor.undo();
    assert_eq!(text_of(&editor, id), "");
    assert_eq!(editor.undo_name(), Some("Insert Shape"));
    editor.redo();
    editor.redo();
    assert_eq!(text_of(&editor, id), "Hi all");
    assert!(!editor.redo());
    check(&editor);
}

#[test]
fn a_document_is_saved_or_not() {
    let mut editor = editor();
    assert!(!editor.is_modified());
    add(&mut editor, place(0, 0, 100, 100));
    assert!(editor.is_modified());
    editor.mark_saved();
    add(&mut editor, place(0, 0, 100, 100));
    assert!(editor.is_modified());
    editor.undo();
    assert!(!editor.is_modified());
    // A command that changes nothing is none.
    editor.select(Selection::default());
    assert!(!editor.move_shapes(1, 1));
    assert!(!editor.is_modified() && editor.redo());
}

#[test]
fn a_gesture_is_one_step_and_can_be_taken_back() {
    let mut editor = editor();
    let id = add(&mut editor, place(100, 100, 100, 100));
    editor.begin_gesture();
    for step in 1..=5 {
        editor.update_gesture(|editor| {
            editor.move_shapes(step * EMU_PER_INCH / 100, 0);
        });
    }
    assert_eq!(on_sheet(&editor, id), [105, 100, 100, 100]);
    editor.end_gesture("Move");
    editor.undo();
    assert_eq!(on_sheet(&editor, id), [100, 100, 100, 100]);
    editor.begin_gesture();
    editor.update_gesture(|editor| {
        editor.rotate_shapes(90.0);
    });
    editor.cancel_gesture();
    assert_eq!(editor.laid().shape(id).unwrap().transform.rotation, 0);
    assert_eq!(editor.redo_name(), Some("Move"));
}

#[test]
fn words_at_the_caret_are_formatted() {
    let mut editor = editor();
    let id = add(&mut editor, place(100, 100, 300, 100));
    editor.insert_text("one two three");
    editor.set_text_selection(TextSelection::caret(TextPosition::new(0, 5)));
    editor.toggle_bold();
    let runs = |editor: &Editor| {
        let shape = editor.sheet().shape(id).unwrap().clone();
        let paragraph = shape.text.as_ref().unwrap().paragraphs[0].clone();
        paragraph.runs.iter().map(|run| (run.text.to_string(), run.properties.bold)).collect::<Vec<_>>()
    };
    let bold = |text: &str, bold| (text.to_owned(), bold);
    assert_eq!(runs(&editor), [bold("one ", None), bold("two", Some(true)), bold(" three", None)]);
    assert_eq!(editor.text_format().characters.bold, Some(true));
    // At the end of the text the next letters are bold.
    editor.set_text_selection(TextSelection::caret(TextPosition::new(0, 13)));
    editor.insert_text(" ");
    editor.toggle_bold();
    assert_eq!(editor.text_format().characters.bold, Some(true));
    editor.insert_text("four");
    assert_eq!(runs(&editor).last().unwrap(), &bold("four", Some(true)));
    // All of it together is neither.
    editor.select_all();
    assert_eq!(editor.text_format().characters.bold, None);
    editor.toggle_bold();
    assert_eq!(editor.text_format().characters.bold, Some(true));
    editor.clear_format();
    assert_eq!(runs(&editor), [bold("one two three four", None)]);
    // The size that is stepped from is the inherited one.
    editor.step_size(true);
    assert_eq!(editor.text_format().characters.size, Some(2_000));
    editor.set_font_size(10.5);
    assert_eq!(editor.text_format().characters.size, Some(1_050));
    let [heading, body] = editor.theme_fonts();
    assert_eq!(editor.font().as_ref(), Some(&body));
    editor.set_font("Georgia");
    assert_eq!(editor.font().as_deref(), Some("Georgia"));
    editor.set_font(&heading);
    assert_eq!(editor.font(), Some(heading));
    editor.change_case(LetterCase::EachWord);
    assert_eq!(text_of(&editor, id), "One Two Three Four");
    editor.change_case(LetterCase::Sentence);
    assert_eq!(text_of(&editor, id), "One two three four");
    check(&editor);
}

#[test]
fn lists_have_bullets_and_levels() {
    let mut editor = editor();
    let id = add(&mut editor, place(100, 100, 500, 300));
    editor.insert_text("a");
    editor.insert_break(false);
    editor.insert_text("b");
    editor.select_all();
    editor.toggle_bullets();
    let own = |editor: &Editor, index: usize| {
        let sheet = editor.sheet();
        let text = sheet.shape(id).unwrap().text.clone().unwrap();
        (*text.paragraphs[index].properties).clone()
    };
    assert_eq!(own(&editor, 0).bullet, Some(Bullet::Character("•".into())));
    assert_eq!((own(&editor, 1).margin_start, own(&editor, 1).indent), (Some(285_750), Some(-285_750)));
    editor.set_text_selection(TextSelection::caret(TextPosition::new(1, 0)));
    editor.tab(false);
    assert_eq!((own(&editor, 1).level, own(&editor, 1).margin_start), (Some(1), Some(742_950)));
    editor.tab(true);
    assert_eq!((own(&editor, 1).level, own(&editor, 1).margin_start), (None, Some(285_750)));
    // Back takes the bullet first, and only then the paragraph.
    editor.delete_text(false, false);
    assert_eq!(own(&editor, 1).bullet, Some(Bullet::None));
    assert_eq!(text_of(&editor, id), "a\nb");
    editor.delete_text(false, false);
    assert_eq!(text_of(&editor, id), "ab");
    editor.toggle_numbers();
    assert!(matches!(own(&editor, 0).bullet, Some(Bullet::Auto { .. })));
    editor.toggle_numbers();
    assert_eq!(own(&editor, 0).bullet, Some(Bullet::None));
    check(&editor);
}

#[test]
fn text_boxes_follow_their_text() {
    let mut editor = editor();
    let shape = Shape::drawn_text_box(place(100, 100, 200, 40), true);
    let id = editor.insert_shape("Text Box", shape, "TextBox").unwrap();
    editor.insert_text("one line");
    let one = bounds(&editor, id);
    editor.insert_break(false);
    editor.insert_text("another one");
    let two = bounds(&editor, id);
    assert!(two.height > one.height * 3 / 2, "{one:?} {two:?}");
    assert_eq!((two.x, two.y, two.width), (one.x, one.y, one.width));
    // One that does not wrap is as wide as its longest line.
    let free = Shape::drawn_text_box(place(100, 300, 20, 40), false);
    let free = editor.insert_shape("Text Box", free, "TextBox").unwrap();
    editor.insert_text("a");
    let narrow = bounds(&editor, free);
    editor.insert_text(" much longer line");
    assert!(bounds(&editor, free).width > narrow.width * 4);
    // Leaving an empty one removes it.
    editor.select_all();
    editor.delete();
    editor.leave_text();
    assert!(editor.sheet().shape(free).is_none());
    check(&editor);
}

#[test]
fn a_text_is_bent_into_a_form() {
    let mut editor = editor();
    let id = editor
        .insert_shape("Insert", Shape::text_box(TextBody::new("Bent"), place(100, 100, 400, 100)), "Text")
        .unwrap();
    let drawn = |editor: &Editor| {
        let laid = editor.laid();
        editor.renderer().scene(laid.shape(id).unwrap()).bounds()
    };
    let straight = drawn(&editor);
    let wave = TextWarp::from_name("textWave1");
    assert!(editor.bend_text(wave));
    let bent = drawn(&editor);
    assert!(bent.width > straight.width * 1.5 && bent.height > straight.height, "{straight:?} {bent:?}");
    check(&editor);
    assert!(editor.bend_text(None));
    assert_eq!(drawn(&editor), straight);
    let body = editor.sheet().shape(id).unwrap().text.as_ref().unwrap().properties.write().to_xml();
    assert!(body.contains("textNoShape"), "{body}");
}

#[test]
fn text_shrinks_into_its_placeholder() {
    let mut editor = editor();
    editor.state.document.set_layout(0, 0, 1);
    let sheet = editor.sheet();
    let id = sheet.shapes[1].id;
    editor.edit_shape(TextPlace { shape: id, cell: None }, false);
    editor.insert_text(&["A line of text"; 7].join("\n"));
    let autofit = |editor: &Editor| editor.sheet().shape(id).unwrap().text.as_ref().unwrap().properties.autofit;
    assert_eq!(autofit(&editor), None);
    editor.insert_text(&"\nAnother line".repeat(8));
    let Some(Autofit::Shrink { font_scale, .. }) = autofit(&editor) else { panic!("{:?}", autofit(&editor)) };
    assert!(font_scale < 90_000, "{font_scale}");
    editor.select_all();
    editor.insert_text("Short");
    assert_eq!(autofit(&editor), Some(Autofit::SHRINK));
    check(&editor);
}

#[test]
fn handles_resize_turned_shapes_from_the_other_side() {
    let mut editor = editor();
    let id = add(&mut editor, place(100, 100, 200, 100));
    let handle = ResizeHandle { x: 1, y: 1 };
    editor.resize_shapes(id, handle, (96.0, 48.0), ResizeOptions::default());
    assert_eq!(on_sheet(&editor, id), [100, 100, 300, 150]);
    editor.undo();
    let keeps = ResizeOptions { keeps_ratio: true, ..Default::default() };
    editor.resize_shapes(id, handle, (96.0, 0.0), keeps);
    assert_eq!(on_sheet(&editor, id), [100, 100, 300, 150]);
    editor.undo();
    let centered = ResizeOptions { from_center: true, ..Default::default() };
    editor.resize_shapes(id, ResizeHandle { x: 1, y: 0 }, (48.0, 0.0), centered);
    assert_eq!(on_sheet(&editor, id), [50, 100, 300, 100]);
    editor.undo();
    // A quarter turn: what was the right side is the bottom now.
    editor.rotate_shapes(90.0);
    assert_eq!(on_sheet(&editor, id), [150, 50, 100, 200]);
    editor.resize_shapes(id, ResizeHandle { x: 1, y: 0 }, (0.0, 96.0), ResizeOptions::default());
    assert_eq!(on_sheet(&editor, id), [150, 50, 100, 300]);
    editor.undo();
    editor.undo();
    // Over the other side the shape is mirrored.
    editor.resize_shapes(id, ResizeHandle { x: 1, y: 0 }, (-288.0, 0.0), ResizeOptions::default());
    assert_eq!(on_sheet(&editor, id), [0, 100, 100, 100]);
    assert!(editor.laid().shape(id).unwrap().transform.flips_horizontally);
    // And from there the handle at the same side of the shape brings it back.
    editor.resize_shapes(id, ResizeHandle { x: -1, y: 0 }, (288.0, 0.0), ResizeOptions::default());
    assert_eq!(on_sheet(&editor, id), [100, 100, 200, 100]);
    check(&editor);
}

#[test]
fn groups_keep_their_shapes_in_place() {
    let mut editor = editor();
    let one = add(&mut editor, place(100, 100, 100, 100));
    let two = add(&mut editor, place(300, 200, 100, 100));
    let other = add(&mut editor, place(500, 500, 100, 100));
    editor.select(Selection::shapes(vec![one, two]));
    assert!(editor.group());
    let group = editor.selection().single().unwrap();
    assert_eq!(on_sheet(&editor, group), [100, 100, 300, 200]);
    assert_eq!(editor.sheet().shapes.iter().map(|shape| shape.id).collect::<Vec<_>>(), [group, other]);
    // Turned and twice as large, a shape in it is still moved where the pointer goes.
    editor.rotate_shapes(90.0);
    editor.resize_shapes(group, ResizeHandle { x: 1, y: 1 }, (-192.0, 288.0), ResizeOptions::default());
    let before = on_sheet(&editor, one);
    let still = on_sheet(&editor, two);
    editor.select(Selection::shape(one));
    editor.move_shapes(EMU_PER_INCH, EMU_PER_INCH / 2);
    assert_eq!(on_sheet(&editor, one), [before[0] + 100, before[1] + 50, before[2], before[3]]);
    assert_eq!(on_sheet(&editor, two), still, "the group grows around the other shape");
    let places = [on_sheet(&editor, one), still];
    editor.select(Selection::shape(group));
    assert!(editor.ungroup());
    assert_eq!(editor.selection().shapes, [one, two]);
    assert_eq!([on_sheet(&editor, one), on_sheet(&editor, two)], places);
    check(&editor);
    // One of them is enough to find the others again.
    let other = add(&mut editor, place(10, 10, 20, 20));
    assert!(!editor.can_regroup() && !editor.regroup());
    editor.select(Selection::shape(two));
    assert!(editor.can_regroup() && editor.regroup());
    let sheet = editor.sheet();
    let members: Vec<u32> =
        sheet.shape(editor.selection().shapes[0]).unwrap().children().iter().map(|shape| shape.id).collect();
    assert_eq!((members, sheet.path(other).len()), (vec![one, two], 1));
}

#[test]
fn a_group_without_shapes_goes() {
    let mut editor = editor();
    let one = add(&mut editor, place(100, 100, 100, 100));
    let two = add(&mut editor, place(300, 200, 100, 100));
    editor.select(Selection::shapes(vec![one, two]));
    editor.group();
    editor.select(Selection::shape(one));
    editor.delete();
    let sheet = editor.sheet();
    assert_eq!(sheet.shapes.len(), 1);
    assert_eq!(sheet.shapes[0].id, two, "a group of one is none");
    assert_eq!(on_sheet(&editor, two), [300, 200, 100, 100]);
}

#[test]
fn shapes_are_ordered_aligned_and_distributed() {
    let mut editor = editor();
    let ids = [0, 130, 500].map(|x| add(&mut editor, place(x, 50 + x, 100, 100)));
    let order = |editor: &Editor| {
        editor.sheet().shapes.iter().map(|shape| ids.iter().position(|id| *id == shape.id).unwrap()).collect::<Vec<_>>()
    };
    editor.select(Selection::shape(ids[0]));
    editor.order_shapes(Order::Forward);
    assert_eq!(order(&editor), [1, 0, 2]);
    editor.order_shapes(Order::ToFront);
    assert_eq!(order(&editor), [1, 2, 0]);
    assert!(!editor.order_shapes(Order::Forward));
    editor.order_shapes(Order::ToBack);
    assert_eq!(order(&editor), [0, 1, 2]);
    editor.move_in_order(ids[0], Some(ids[1]));
    assert_eq!(order(&editor), [1, 0, 2]);
    editor.select(Selection::shapes(ids.to_vec()));
    editor.align_shapes(Alignment::Top, false);
    editor.distribute_shapes(false, false);
    assert_eq!(ids.map(|id| on_sheet(&editor, id)[..2].to_vec()), [[0, 50], [250, 50], [500, 50]]);
    editor.select(Selection::shape(ids[1]));
    editor.align_shapes(Alignment::Center, false);
    assert_eq!(on_sheet(&editor, ids[1])[0], (1333 - 100) / 2 + 1);
    check(&editor);
}

#[test]
fn connectors_follow_the_shapes_they_hold_on_to() {
    let mut editor = editor();
    let one = add(&mut editor, place(100, 100, 100, 100));
    let two = add(&mut editor, place(400, 300, 100, 100));
    // The sites of a rectangle go counterclockwise from the top.
    let end = |shape, site| ConnectorEnd { point: Point::default(), connection: Some(Connection { shape, site }) };
    let line = editor.insert_connector(ConnectorKind::Elbow, end(one, 3), end(two, 1), |_| {}).unwrap();
    assert_eq!(on_sheet(&editor, line), [200, 150, 200, 200]);
    editor.select(Selection::shape(two));
    editor.move_shapes(0, -3 * EMU_PER_INCH);
    assert_eq!(on_sheet(&editor, line), [200, 50, 200, 100]);
    // Only one end is on a shape that goes.
    editor.delete();
    let sheet = editor.sheet();
    let [start, end] = sheet.shape(line).unwrap().connections();
    assert_eq!((start.map(|start| start.shape), end), (Some(one), None));
    editor.select(Selection::shape(line));
    editor.set_connector_kind(ConnectorKind::Straight);
    assert_eq!(on_sheet(&editor, line), [200, 50, 200, 100]);
    let near = editor.connection_near(Point::new(97.0, 145.0), 10.0, None).unwrap();
    assert_eq!(near.connection, Some(Connection { shape: one, site: 1 }));
    check(&editor);
}

#[test]
fn connectors_take_the_shortest_way() {
    let mut editor = editor();
    let one = add(&mut editor, place(100, 100, 100, 100));
    let two = add(&mut editor, place(400, 100, 100, 100));
    assert!(!editor.can_reroute_connectors());
    let end = |shape, site| ConnectorEnd { point: Point::default(), connection: Some(Connection { shape, site }) };
    let line = editor.insert_connector(ConnectorKind::Straight, end(one, 0), end(two, 3), |_| {}).unwrap();
    editor.select(Selection::shape(one));
    assert!(editor.can_reroute_connectors() && editor.reroute_connectors());
    let sites = editor.sheet().shape(line).unwrap().connections().map(|end| end.unwrap().site);
    assert_eq!((sites, on_sheet(&editor, line)), ([3, 1], [200, 150, 200, 0]));
    assert!(!editor.reroute_connectors(), "it is the shortest already");
}

#[test]
fn tables_grow_and_shrink() {
    let mut editor = editor();
    let id = editor.insert_table(2, 2, None, BuiltInStyle::DEFAULT).unwrap();
    let table = |editor: &Editor| {
        let sheet = editor.sheet();
        let ShapeContent::Table(table) = &sheet.shape(id).unwrap().content else { panic!() };
        table.clone()
    };
    for text in ["a", "b", "c", "d"] {
        editor.insert_text(text);
        editor.tab(false);
    }
    assert_eq!(table(&editor).text(), "a\tb\nc\td\n\t");
    assert_eq!(editor.selection().text_place().unwrap().cell, Some((2, 0)));
    editor.undo();
    assert_eq!(table(&editor).rows.len(), 2);
    let before = bounds(&editor, id);
    editor.insert_columns(false);
    assert_eq!(table(&editor).columns.len(), 3);
    assert!(bounds(&editor, id).width > before.width);
    editor.select_cells(id, CellRange { row: 0, column: 0, rows: 1, columns: 3 });
    editor.merge_cells();
    assert_eq!(table(&editor).cell(0, 0).unwrap().column_span, 3);
    editor.split_cells(1, 3);
    assert_eq!(table(&editor).cell(0, 0).unwrap().column_span, 1);
    // A long text makes its row higher, and the frame with it.
    let before = bounds(&editor, id);
    editor.edit_shape(TextPlace { shape: id, cell: Some((1, 0)) }, true);
    editor.insert_text(&"words and more words ".repeat(20));
    assert!(bounds(&editor, id).height > before.height);
    editor.select_cells(id, CellRange { row: 0, column: 0, rows: 2, columns: 1 });
    editor.toggle_bold();
    assert_eq!(editor.text_format().characters.bold, Some(true));
    editor.delete_columns();
    assert_eq!(table(&editor).columns.len(), 2);
    editor.select(Selection::shape(id));
    editor.delete_rows();
    assert!(editor.sheet().shape(id).is_none());
    check(&editor);
}

#[test]
fn a_placeholder_is_emptied_before_it_goes() {
    let mut editor = editor();
    editor.state.document.set_layout(0, 0, 5);
    let id = editor.sheet().title_shape().unwrap().id;
    editor.edit_shape(TextPlace { shape: id, cell: None }, false);
    editor.insert_text("Title");
    editor.leave_text();
    assert_eq!(editor.selection(), &Selection::shape(id));
    editor.delete();
    assert_eq!(text_of(&editor, id), "");
    editor.select(Selection::shape(id));
    editor.delete();
    assert!(editor.sheet().shape(id).is_none());
}

#[test]
fn the_caret_goes_up_and_down_through_lines() {
    let mut editor = editor();
    add(&mut editor, place(100, 100, 400, 200));
    editor.insert_text("first line\nx\nthe third line");
    editor.move_caret(Motion::Line, false, false);
    assert_eq!(editor.selection().text.unwrap().focus, TextPosition::new(1, 1));
    // The column is kept over the short line.
    editor.move_caret(Motion::Line, false, false);
    let focus = editor.selection().text.unwrap().focus;
    assert_eq!(focus.paragraph, 0);
    assert!(focus.offset > 6, "{focus:?}");
    editor.move_caret(Motion::LineEdge, false, true);
    assert_eq!(editor.selection().text.unwrap().to_range().start, TextPosition::new(0, 0));
    editor.move_caret(Motion::Text, true, true);
    let (_, selection, body) = editor.edited_text().unwrap();
    assert_eq!(body.text_in(TextRange::new(selection.anchor, selection.focus)).lines().count(), 3);
}

#[test]
fn fields_are_put_into_text() {
    let mut editor = editor();
    let id = add(&mut editor, place(100, 100, 300, 100));
    editor.insert_text("Page ");
    editor.insert_field("slidenum", "#");
    editor.insert_text("!");
    assert_eq!(text_of(&editor, id), "Page #!");
    let laid = editor.laid();
    let text = laid.shape(id).unwrap().text.as_ref().unwrap();
    assert_eq!(String::from_utf16_lossy(text.layout.paragraphs[0].shaped.text()), "Page 1!");
    check(&editor);
}

#[test]
fn a_transform_survives_the_way_into_a_group_and_back() {
    let group = Transform2D {
        bounds: place(0, 0, 400, 100),
        children: Some(place(50, 20, 200, 200)),
        ..Transform2D::default()
    };
    for rotation in [0, 2_000_000, 5_400_000, 12_000_000] {
        let own = Transform2D { rotation, ..Transform2D::new(place(60, 30, 80, 40)) };
        let outside = own.out_of_group(&group);
        let back = super::shapes::into_group(&outside, &group);
        let close = |one: i64, two: i64| (one - two).abs() < 10;
        assert!(close(back.bounds.x, own.bounds.x) && close(back.bounds.width, own.bounds.width), "{back:?} {own:?}");
        assert!(close(back.bounds.y, own.bounds.y) && close(back.bounds.height, own.bounds.height));
    }
    assert!(TextBody::new("").is_empty());
}

/// A picture of two by one pixels.
pub(crate) fn picture() -> Arc<[u8]> {
    let data: &[u8] = b"\
        \x89PNG\x0d\x0a\x1a\x0a\x00\x00\x00\x0dIHDR\x00\x00\x00\x02\x00\x00\x00\x01\x08\x06\x00\x00\x00\xf4\x22\
        \x7f\x8a\x00\x00\x00\x0eIDATx\xdac\xf8\xcf\xc0\xf0\x1f\x04\x01\x10\xf8\x03\xfdS\xfd\x8f\x19\x00\x00\x00\
        \x00IEND\xaeB`\x82";
    data.into()
}

fn titles(editor: &Editor) -> Vec<String> {
    editor.document().slides().map(|slide| slide.title().unwrap_or_default()).collect()
}

/// A presentation with slides that have a title.
fn deck(names: &[&str]) -> Editor {
    let mut editor = editor();
    for (index, name) in names.iter().enumerate() {
        match index {
            0 => assert!(editor.set_layout(0, 5)),
            _ => assert!(editor.new_slide(None)),
        }
        let title = editor.sheet().title_shape().unwrap().id;
        editor.edit_shape(TextPlace { shape: title, cell: None }, true);
        editor.insert_text(name);
    }
    editor.select(Selection::default());
    editor
}

#[test]
fn slides_are_added_moved_and_deleted() {
    let mut editor = deck(&["a", "b", "c", "d"]);
    assert_eq!(titles(&editor), ["a", "b", "c", "d"]);
    assert_eq!(editor.view(), SheetRef::Slide(3));
    editor.select_slides(&[1, 3], 3);
    editor.move_slides(0);
    assert_eq!(titles(&editor), ["b", "d", "a", "c"]);
    assert_eq!((editor.view(), editor.selected_slides()), (SheetRef::Slide(1), &[0, 1][..]));
    assert!(!editor.move_slides(1), "they are there already");
    editor.duplicate_slides();
    assert_eq!(titles(&editor), ["b", "d", "b", "d", "a", "c"]);
    assert_eq!(editor.selected_slides(), [2, 3]);
    editor.delete_slides();
    editor.undo();
    editor.delete_slides();
    assert_eq!(titles(&editor), ["b", "d", "a", "c"]);
    editor.select_slides(&[2], 2);
    editor.toggle_slides_hidden();
    assert!(editor.document().slide(2).is_hidden());
    editor.toggle_slides_hidden();
    assert!(!editor.document().slide(2).is_hidden());
    editor.select_slides(&[0, 1, 2, 3], 0);
    editor.delete_slides();
    assert_eq!(editor.document().slide_count(), 0);
    assert!(editor.new_slide(None));
    check(&editor);
}

#[test]
fn sections_follow_their_slides() {
    let mut editor = deck(&["a", "b", "c", "d"]);
    editor.add_section(2, "Second");
    let sections = |editor: &Editor| {
        let document = editor.document();
        let title = |id: &u32| document.slide(document.index_of(*id).unwrap()).title().unwrap();
        let sections = document.sections();
        sections
            .iter()
            .map(|one| (one.name.clone(), one.slides.iter().map(title).collect::<String>()))
            .collect::<Vec<_>>()
    };
    let expected = |list: &[(&str, &str)]| list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
    assert_eq!(sections(&editor), expected(&[("Default Section", "ab"), ("Second", "cd")]));
    editor.select_slides(&[3], 3);
    editor.new_slide(None);
    editor.edit_selected(false);
    editor.move_section(1, false);
    assert_eq!(titles(&editor), ["c", "d", "", "a", "b"]);
    editor.rename_section(0, "First");
    assert_eq!(editor.document().sections()[0].name, "First");
    editor.remove_section(0, true);
    assert_eq!(sections(&editor), expected(&[("Default Section", "ab")]));
    editor.remove_section(0, false);
    assert!(editor.document().sections().is_empty());
    assert_eq!(titles(&editor), ["a", "b"]);
    check(&editor);
}

#[test]
fn shapes_are_copied_with_all_they_need() {
    let mut one = deck(&["here", "there"]);
    one.select_slides(&[0], 0);
    let picture = one.insert_picture(&picture(), "red and green", None).unwrap();
    let square = add(&mut one, place(100, 100, 100, 100));
    one.set_link(Some(&crate::show::LinkAction::Slide(1)), None, false);
    let end = |shape, site| ConnectorEnd { point: Point::default(), connection: Some(Connection { shape, site }) };
    let line = one.insert_connector(ConnectorKind::Straight, end(square, 3), end(picture, 1), |_| {}).unwrap();
    one.select(Selection::shapes(vec![line, picture, square]));
    let clip = one.copy().unwrap();
    // In the same presentation, on another slide: in the same place, and the link still works.
    one.select_slides(&[1], 1);
    one.paste(&clip, PasteLook::Destination);
    let sheet = one.sheet();
    let pasted: Vec<Arc<Shape>> = one.selection().shapes.iter().map(|id| sheet.shape(*id).unwrap().clone()).collect();
    assert_eq!(pasted.len(), 3);
    assert!(pasted[0].picture_fill().is_some(), "the order is the one on the slide");
    assert_eq!(on_sheet(&one, pasted[1].id), [100, 100, 100, 100]);
    let links = pasted[2].connections().map(|end| end.unwrap().shape);
    assert_eq!(links, [pasted[1].id, pasted[0].id]);
    let link = crate::show::LinkAction::of(pasted[1].click.as_ref().unwrap(), &sheet, one.document());
    assert_eq!(link, crate::show::LinkAction::Slide(1));
    let media = |editor: &Editor| {
        let parts = editor.document().package().parts().iter();
        parts.filter(|part| part.uri().starts_with("/ppt/media/")).count()
    };
    assert_eq!(media(&one), 1);
    // Once more on the same slide they are beside the others.
    one.paste(&clip, PasteLook::Destination);
    let first = one.selection().shapes[1];
    assert_eq!(on_sheet(&one, first), [117, 117, 100, 100]);
    check(&one);
    // Through a file into another presentation. Its slide is not there, so the link does nothing.
    let clip = Clip::open(clip.kind(), clip.save().unwrap()).unwrap();
    let mut two = editor();
    two.paste(&clip, PasteLook::Source);
    assert_eq!(media(&two), 1);
    let sheet = two.sheet();
    let square = sheet.shape(two.selection().shapes[1]).unwrap();
    let Some(ferroui_drawingml::fill::Fill::Solid(color)) = &square.properties.fill else { panic!("{square:?}") };
    assert!(!color.is_scheme_color());
    assert!(square.style.is_none());
    check(&two);
}

#[test]
fn slides_of_another_file_are_inserted() {
    let source = deck(&["one", "two", "three"]);
    let mut target = deck(&["own", "last"]);
    target.select_slides(&[0], 0);
    assert!(target.insert_slides(source.document(), &[0, 2], PasteLook::Destination));
    assert_eq!(titles(&target), ["own", "one", "three", "last"]);
    assert_eq!((target.selected_slides(), target.slide()), (&[1, 2][..], Some(2)));
    assert!(!target.insert_slides(source.document(), &[], PasteLook::Destination));
    assert!(target.insert_slides(source.document(), &[1], PasteLook::Source));
    assert_eq!(titles(&target), ["own", "one", "three", "two", "last"]);
    check(&target);
    target.undo();
    target.undo();
    assert_eq!(titles(&target), ["own", "last"]);
}

#[test]
fn a_theme_of_a_file_changes_colors_and_fonts() {
    let mut editor = deck(&["one"]);
    let theme = crate::model::Design::all()[3].build().theme(0);
    let masters = editor.document().layout_count(0);
    assert!(editor.apply_theme_file(&crate::model::ThemeFile::Theme(theme.clone()), false));
    let back = check(&editor);
    assert_eq!((&back.theme(0).colors, &back.theme(0).fonts), (&theme.colors, &theme.fonts));
    assert_eq!(back.layout_count(0), masters);
}

#[test]
fn slides_bring_their_design_along() {
    let mut source = deck(&["one", "two"]);
    source.set_background(
        Some(&crate::model::Background::solid(ferroui_drawingml::color::DrawingColor::rgb(0x112233))),
        true,
    );
    let mut colors = source.document().theme(0).colors.clone();
    colors.set_color(ferroui_drawingml::color::SchemeSlot::Accent1, ferroui_drawingml::color::Rgba::from_rgb(0xFF0000));
    source.set_theme_colors(&colors);
    source.select_slides(&[0, 1], 0);
    let clip = source.copy_slides().unwrap();
    assert_eq!(clip.text(), "one\ntwo");
    let clip = Clip::open(clip.kind(), clip.save().unwrap()).unwrap();
    let mut target = deck(&["own"]);
    target.paste(&clip, PasteLook::Destination);
    assert_eq!(titles(&target), ["own", "one", "two"]);
    assert_eq!(target.document().master_count(), 1);
    target.paste(&clip, PasteLook::Source);
    target.paste(&clip, PasteLook::Source);
    assert_eq!(target.document().slide_count(), 7);
    assert_eq!(target.document().master_count(), 2, "the same design comes only once");
    let slide = Arc::new(target.document().slide(3).as_ref().clone());
    let context = target.document().context(&slide);
    assert_eq!(context.theme.colors, colors);
    check(&target);
    // The whole presentation gets the other design, and the old one goes.
    target.apply_design(clip_document(&clip), false);
    assert_eq!(target.document().master_count(), 1);
    let back = check(&target);
    assert_eq!(back.theme(0).colors, colors);
    assert_eq!(back.layout_count(0), source.document().layout_count(0));
}

fn clip_document(clip: &Clip) -> &Presentation {
    clip.document()
}

#[test]
fn copies_go_on_as_the_last_one_was_moved() {
    let mut editor = editor();
    let id = add(&mut editor, place(100, 100, 50, 50));
    editor.duplicate();
    let copy = editor.selection().single().unwrap();
    assert_ne!(copy, id);
    assert_eq!(on_sheet(&editor, copy)[..2], [117, 117]);
    editor.move_shapes(EMU_PER_INCH / 2, -EMU_PER_INCH / 6);
    let moved = on_sheet(&editor, copy);
    editor.duplicate();
    let next = editor.selection().single().unwrap();
    let step = on_sheet(&editor, next)[0] - moved[0];
    assert!((step - (moved[0] - 100)).abs() <= 1, "{step}");
}

#[test]
fn text_keeps_its_look_when_it_is_pasted() {
    let mut editor = editor();
    let id = add(&mut editor, place(100, 100, 300, 100));
    editor.insert_text("one two");
    editor.set_text_selection(TextSelection::range(TextRange::new(TextPosition::new(0, 0), TextPosition::new(0, 3))));
    editor.toggle_bold();
    let clip = editor.copy().unwrap();
    assert_eq!((clip.kind(), clip.text()), (ClipKind::Text, "one".to_owned()));
    editor.set_text_selection(TextSelection::caret(TextPosition::new(0, 7)));
    editor.paste(&clip, PasteLook::Destination);
    let sheet = editor.sheet();
    let text = sheet.shape(id).unwrap().text.clone().unwrap();
    assert_eq!(text.text(), "one twoone");
    assert_eq!(text.paragraphs[0].runs.last().unwrap().properties.bold, Some(true));
    // Without a shape to put it into, it gets a box.
    editor.select(Selection::default());
    editor.paste_text("plain\r\ntext");
    let id = editor.selection().single().unwrap();
    assert_eq!(text_of(&editor, id), "plain\ntext");
    let table = editor.insert_table(3, 3, None, BuiltInStyle::DEFAULT).unwrap();
    editor.select_cells(table, CellRange::cell(1, 1));
    editor.paste_text("a\tb\nc\td\n");
    let sheet = editor.sheet();
    let ShapeContent::Table(table) = &sheet.shape(table).unwrap().content else { panic!() };
    assert_eq!(table.text(), "\t\t\n\ta\tb\n\tc\td");
    let cells = editor.copy().unwrap();
    assert_eq!((cells.kind(), cells.text()), (ClipKind::Cells, "a\tb\nc\td".to_owned()));
    check(&editor);
}

#[test]
fn text_is_found_and_replaced_everywhere() {
    let mut editor = deck(&["Cats and dogs", "A cat", "Concatenate"]);
    editor.select_slides(&[0], 0);
    let options = FindOptions { text: "cat".into(), ..Default::default() };
    assert_eq!(editor.find_all(&options).len(), 3);
    assert!(editor.find_next(&options, false));
    let at = |editor: &Editor| (editor.view(), editor.selection().text.unwrap().to_range().start.offset);
    assert_eq!(at(&editor), (SheetRef::Slide(0), 0));
    editor.find_next(&options, false);
    assert_eq!(at(&editor), (SheetRef::Slide(1), 2));
    editor.find_next(&options, false);
    editor.find_next(&options, false);
    assert_eq!(at(&editor), (SheetRef::Slide(0), 0));
    editor.find_next(&options, true);
    assert_eq!(at(&editor), (SheetRef::Slide(2), 3));
    editor.replace_next(&options, "dog");
    assert_eq!(titles(&editor)[2], "Condogenate");
    assert_eq!(at(&editor), (SheetRef::Slide(0), 0));
    assert_eq!(editor.replace_all(&options, "cow"), 2);
    assert_eq!(titles(&editor), ["cows and dogs", "A cow", "Condogenate"]);
    editor.undo();
    assert_eq!(titles(&editor)[1], "A cat");
    let old = editor.used_fonts()[0].clone();
    assert!(editor.replace_font(&old, "Inter"));
    assert!(editor.used_fonts().contains(&"Inter".to_owned()) && !editor.used_fonts().contains(&old));
    check(&editor);
}

#[test]
fn comments_are_in_both_forms() {
    let mut editor = deck(&["a", "b"]);
    editor.set_now(Some(crate::render::SlideTime { year: 2027, month: 1, day: 2, hour: 3, minute: 4, second: 5 }));
    let id = add(&mut editor, place(100, 100, 100, 100));
    editor.add_comment("Ann Lee", "AL", "What is this?");
    editor.select_slides(&[0], 0);
    editor.add_comment("Ann Lee", "AL", "Slide");
    let comment = editor.next_comment(Some(&editor.comments()[0].id.clone()), true).unwrap();
    assert_eq!(editor.view(), SheetRef::Slide(1));
    editor.reply_to_comment(&comment.id, "Bo", "B", "A square");
    let verify = |document: &Presentation, shape: Option<u32>| {
        let comments = document.comments(1);
        assert_eq!((comments.len(), comments[0].replies.len()), (1, 1));
        assert_eq!(comments[0].text.text(), "What is this?");
        assert_eq!(comments[0].replies[0].text.text(), "A square");
        assert_eq!(comments[0].position, Some((2 * EMU_PER_INCH, EMU_PER_INCH)));
        assert_eq!(comments[0].shape, shape);
        let authors = document.comment_authors();
        let name = |id: &str| authors.iter().find(|author| &*author.id == id).unwrap().name.clone();
        assert_eq!((name(&comments[0].author), name(&comments[0].replies[0].author)), ("Ann Lee".into(), "Bo".into()));
        assert!(comments[0].created.starts_with("2027-01-02T03:04:05"));
    };
    // The standard form does not say which shape it is about.
    verify(&check(&editor), None);
    assert!(!editor.document().has_threaded_comments());
    editor.resolve_comment(&comment.id, true);
    let back = check(&editor);
    assert!(back.has_threaded_comments());
    assert_eq!(back.comments(1)[0].status, crate::model::CommentStatus::Resolved);
    assert_eq!(back.comments(0).len(), 1);
    editor.select(Selection::shape(id));
    editor.add_comment("Bo", "B", "About the square");
    let back = check(&editor);
    assert_eq!(back.comments(1)[1].shape, Some(id));
    assert_eq!(back.comment_authors().len(), 2);
    let first = editor.comments()[0].clone();
    editor.edit_comment(&first.replies[0].id, "A cube");
    assert_eq!(editor.comments()[0].replies[0].text.text(), "A cube");
    editor.delete_comment(&first.replies[0].id);
    editor.delete_comment(&first.id);
    assert_eq!(editor.comments().len(), 1);
}

#[test]
fn slides_get_another_size() {
    let mut editor = deck(&["a"]);
    let id = add(&mut editor, place(200, 100, 400, 200));
    editor.insert_text("text");
    editor.set_text_selection(TextSelection::range(TextRange::new(TextPosition::default(), TextPosition::new(0, 4))));
    editor.step_size(true);
    let title = editor.sheet().title_shape().unwrap().id;
    let before = on_sheet(&editor, title);
    // From 13.33 to 10 inches wide, as high as before.
    editor.set_slide_size(Presentation::STANDARD.0, Presentation::STANDARD.1, crate::model::SizeMode::Fit);
    assert_eq!(on_sheet(&editor, id), [150, 169, 300, 150]);
    let size = editor.sheet().shape(id).unwrap().text.as_ref().unwrap().paragraphs[0].runs[0].properties.size;
    assert_eq!(size, Some(1_500));
    let after = on_sheet(&editor, title);
    let is_narrow = |index: usize| (after[index] - before[index] * 3 / 4).abs() <= 1;
    assert!(is_narrow(0) && is_narrow(2), "{before:?} {after:?}");
    editor.undo();
    editor.set_slide_size(Presentation::STANDARD.0, Presentation::STANDARD.1, crate::model::SizeMode::Fill);
    assert_eq!(on_sheet(&editor, id), [33, 100, 400, 200]);
    check(&editor);
}

#[test]
fn footers_are_on_every_slide_but_titles() {
    let mut editor = deck(&["a", "b"]);
    editor.select_slides(&[0], 0);
    editor.set_layout(0, 0);
    let footers = Footers {
        date: Some(FooterDate::Fixed("May".into())),
        has_number: true,
        footer: Some("Secret".into()),
        not_on_titles: true,
    };
    editor.set_footers(&footers, true);
    assert_eq!(editor.footers(), Footers::default());
    editor.select_slides(&[1], 1);
    assert_eq!(editor.footers(), Footers { not_on_titles: false, ..footers });
    let laid = editor.laid();
    let texts: Vec<String> = laid
        .shapes
        .iter()
        .filter_map(|shape| shape.text.as_ref())
        .map(|text| text.layout.paragraphs.iter().map(|one| String::from_utf16_lossy(one.shaped.text())).collect())
        .collect();
    assert_eq!(texts, ["b", "May", "Secret", "2"]);
    check(&editor);
}

#[test]
fn pictures_go_into_placeholders() {
    let mut editor = editor();
    editor.set_layout(0, 1);
    let content = editor.sheet().shapes[1].id;
    let place = bounds(&editor, content);
    let id = editor.insert_picture(&picture(), "", None).unwrap();
    assert_eq!(id, content);
    let own = bounds(&editor, id);
    assert_eq!(own.width, own.height * 2);
    assert!(own.width <= place.width && own.height <= place.height);
    assert!(editor.sheet().shape(id).unwrap().placeholder.is_some());
    editor.correct_pictures(20_000, 0);
    assert_eq!(editor.sheet().shape(id).unwrap().picture_fill().unwrap().blip.effects.len(), 1);
    // Deleting it brings the empty placeholder back.
    editor.delete();
    assert!(matches!(editor.sheet().shape(id).unwrap().content, ShapeContent::Shape));
    let media = MediaFile {
        data: vec![0, 1, 2, 3].into(),
        extension: "mp4".into(),
        content_type: "video/mp4".into(),
        is_video: true,
        size: ferroui_geometry::Size::new(320.0, 180.0),
        poster: picture(),
    };
    let id = editor.insert_media(&media, "clip", None).unwrap();
    assert!(editor.sheet().shape(id).unwrap().media().unwrap().is_video);
    assert_eq!(editor.timing().media.len(), 1);
    editor.duplicate();
    assert_eq!(editor.timing().media.len(), 2, "the animations come along");
    check(&editor);
}

fn sound(is_video: bool) -> MediaFile {
    MediaFile {
        data: vec![0, 1, 2, 3].into(),
        extension: if is_video { "mp4" } else { "mp3" }.into(),
        content_type: if is_video { "video/mp4" } else { "audio/mpeg" }.into(),
        is_video,
        size: ferroui_geometry::Size::new(320.0, 180.0),
        poster: picture(),
    }
}

#[test]
fn sounds_and_videos_play_as_they_are_told() {
    let mut editor = deck(&["a"]);
    assert!(editor.media_playback().is_none() && !editor.play_in_background(true));
    let video = editor.insert_media(&sound(true), "clip", None).unwrap();
    let playback = editor.media_playback().unwrap();
    assert_eq!((playback.start, playback.slides, playback.cut), (MediaStart::WhenClicked, 1, MediaCut::default()));
    assert!(!editor.change_media_playback("Nothing", |_| {}), "it plays like that already");
    let cut = MediaCut { start: 1_500.0, end: 250.5, fade_in: 500.0, fade_out: 0.0 };
    assert!(editor.change_media_playback("Everything", |playback| {
        *playback = MediaPlayback {
            start: MediaStart::Automatically,
            volume: 0.3,
            is_mute: true,
            is_looped: true,
            rewinds: true,
            is_full_screen: true,
            is_hidden: true,
            slides: 3,
            cut,
        };
    }));
    let changed = editor.media_playback().unwrap();
    assert_eq!((changed.start, changed.slides, changed.cut), (MediaStart::Automatically, 3, cut));
    assert!(changed.is_mute && changed.is_looped && changed.rewinds && changed.is_full_screen && changed.is_hidden);
    assert_eq!(editor.timing().effects.len(), 1);

    // It is the same in the file, and one step to undo.
    let back = check(&editor);
    let slide = back.slide(0);
    assert_eq!(slide.shape(video).unwrap().media().unwrap().cut, cut);
    let timing = Timing::read(slide.timing.as_deref().unwrap());
    assert_eq!(timing, editor.timing());
    editor.undo();
    assert_eq!(editor.media_playback().unwrap(), playback);
    editor.redo();

    // What starts it can change, and a click on it does in any case.
    editor.change_media_playback("Start", |playback| playback.start = MediaStart::InClickSequence);
    assert_eq!(editor.timing().effects[0].trigger, Trigger::Click);
    editor.change_media_playback("Start", |playback| playback.start = MediaStart::WhenClicked);
    assert!(editor.timing().effects.is_empty() && editor.timing().interactions.len() == 1);
    editor.change_media_playback("Trim", |playback| playback.cut = MediaCut::default());
    assert!(!editor.sheet().shape(video).unwrap().application_properties().to_xml().contains("trim"));

    // An effect of the gallery does not stop it from playing, and commands are effects too.
    editor.change_media_playback("Start", |playback| playback.start = MediaStart::Automatically);
    let fade = Preset::all().iter().find(|preset| preset.name == "Fade").unwrap();
    assert!(editor.animate(Some(fade), None, false));
    assert_eq!(editor.media_playback().unwrap().start, MediaStart::Automatically);
    assert!(editor.animate_media(MediaCommand::Stop, true));
    assert_eq!(editor.timing().effects.iter().map(Effect::name).collect::<Vec<_>>(), ["Play", "Fade", "Stop"]);
    assert!(editor.animate_media(MediaCommand::Play, false));
    assert_eq!(editor.media_playback().unwrap().start, MediaStart::InClickSequence);

    // Two at once, of which each keeps what is not changed.
    let audio = editor.insert_media(&sound(false), "music", None).unwrap();
    assert!(editor.play_in_background(true) && editor.plays_in_background());
    assert_eq!(editor.media_playback().unwrap().slides, MediaPlayback::ALL_SLIDES);
    editor.select(Selection::shapes(vec![video, audio]));
    assert_eq!(editor.selected_media(), [(video, true), (audio, false)]);
    assert!(editor.change_media_playback("Loop", |playback| playback.is_looped = false));
    let timing = editor.timing();
    assert_eq!([&timing.media[0], &timing.media[1]].map(|media| media.volume), [0.3, 0.8]);
    check(&editor);
    editor.select(Selection::shape(audio));
    assert!(!editor.change_media_playback("Full Screen", |playback| playback.is_full_screen = true), "a sound");
    assert!(editor.play_in_background(true) && editor.play_in_background(false) && !editor.plays_in_background());
}

#[test]
fn masters_are_edited_as_slides_are() {
    let mut editor = deck(&["a"]);
    editor.show_masters(true);
    assert_eq!(editor.view(), SheetRef::Layout(0, 5));
    let title = editor.sheet().title_shape().unwrap().id;
    editor.select(Selection::shape(title));
    editor.toggle_italic();
    editor.move_shapes(0, EMU_PER_INCH);
    let moved = on_sheet(&editor, title);
    editor.show_masters(false);
    let own = editor.sheet().title_shape().unwrap().id;
    assert_eq!(on_sheet(&editor, own), moved);
    editor.select(Selection::shape(own));
    editor.show_masters(true);
    assert!(!editor.delete_layout(), "a slide has it");
    editor.duplicate_layout();
    assert_eq!(editor.view(), SheetRef::Layout(0, 6));
    editor.rename_layout("Mine");
    assert_eq!(editor.sheet().name, "Mine");
    assert!(editor.delete_layout());
    check(&editor);
}

#[test]
fn new_layouts_get_placeholders_that_slides_have() {
    const FOOTERS: [PlaceholderKind; 3] =
        [PlaceholderKind::Date, PlaceholderKind::Footer, PlaceholderKind::SlideNumber];
    let mut editor = deck(&["a"]);
    assert!(!editor.insert_layout() && !editor.insert_master(), "slides are edited");
    editor.show_masters(true);
    let SheetRef::Layout(0, at) = editor.view() else { panic!() };
    assert!(editor.insert_layout());
    assert_eq!(editor.view(), SheetRef::Layout(0, at + 1));
    assert_eq!(editor.sheet().name, "Custom Layout");
    assert!(editor.has_placeholders(&[PlaceholderKind::Title]) && editor.has_placeholders(&FOOTERS));
    assert!(editor.set_placeholders(&FOOTERS, false) && !editor.set_placeholders(&FOOTERS, false));
    let place = EmuRect::new(EMU_PER_INCH, 2 * EMU_PER_INCH, 4 * EMU_PER_INCH, 3 * EMU_PER_INCH);
    let placeholder = editor.insert_placeholder(PlaceholderKind::Picture, false, place).unwrap();
    const PLACE: [i32; 4] = [100, 200, 400, 300];
    assert_eq!(on_sheet(&editor, placeholder), PLACE);
    let text = editor.insert_placeholder(PlaceholderKind::Body, true, place).unwrap();
    assert_eq!(editor.sheet().shape(text).unwrap().placeholder.as_ref().unwrap().index, 14);
    let back = check(&editor);
    assert_eq!(back.layout(0, at + 1).unwrap().shapes.len(), 3);

    // The slide with it has the title and the two others, where the layout has them.
    editor.show_masters(false);
    editor.new_slide(Some((0, at + 1)));
    let kinds: Vec<_> = editor.sheet().shapes.iter().map(|shape| shape.placeholder.as_ref().unwrap().kind).collect();
    assert_eq!(kinds, [PlaceholderKind::Title, PlaceholderKind::Picture, PlaceholderKind::Body]);
    let own = editor.sheet().shapes[1].id;
    assert_eq!(on_sheet(&editor, own), PLACE);
    let picture = editor.insert_picture(&picture(), "p.png", None).unwrap();
    assert_eq!(on_sheet(&editor, picture), PLACE, "the picture is in its placeholder");
    check(&editor);

    // A second one has another name, and the used one cannot go.
    editor.show_masters(true);
    assert!(!editor.can_delete_layout() && !editor.delete_layout());
    editor.insert_layout();
    assert_eq!(editor.layout_name().as_deref(), Some("1_Custom Layout"));
    editor.duplicate_layout();
    assert_eq!(editor.layout_name().as_deref(), Some("2_Custom Layout"));
    assert!(editor.can_delete_layout() && editor.delete_layout());
}

#[test]
fn a_new_master_stays_until_it_is_deleted() {
    let mut editor = deck(&["a"]);
    editor.show_masters(true);
    editor.set_view(SheetRef::Master(0));
    assert!(!editor.can_delete_layout(), "it is the only one");
    assert!(editor.insert_master());
    assert_eq!(editor.view(), SheetRef::Master(1));
    assert_eq!(editor.layout_name().as_deref(), Some("Custom Design"));
    assert!(editor.preserves_master() && editor.document().layout_count(1) == 11);
    assert!(editor.set_placeholders(&[PlaceholderKind::Body], false));
    assert!(!editor.has_placeholders(&[PlaceholderKind::Body]));
    assert!(editor.set_placeholders(&[PlaceholderKind::Body], true));
    editor.rename_layout("Mine");
    let back = check(&editor);
    assert_eq!((back.master_count(), back.theme(1).name()), (2, "Mine"));
    assert!(editor.set_preserves_master(false) && !editor.preserves_master());
    assert!(editor.can_delete_layout() && editor.delete_layout());
    assert_eq!((editor.view(), editor.document().master_count()), (SheetRef::Master(0), 1));
    assert_eq!(check(&editor).master_count(), 1);
    editor.undo();
    assert_eq!(editor.document().master_count(), 2);
}

#[test]
fn a_reset_slide_is_as_its_layout() {
    let mut editor = deck(&["a"]);
    let title = editor.sheet().title_shape().unwrap().id;
    let before = on_sheet(&editor, title);
    editor.select(Selection::shape(title));
    editor.move_shapes(EMU_PER_INCH, EMU_PER_INCH);
    editor.toggle_bold();
    assert_ne!(on_sheet(&editor, title), before);
    editor.reset_slides();
    assert_eq!(on_sheet(&editor, title), before);
    editor.select(Selection::shape(title));
    assert_ne!(editor.text_format().characters.bold, Some(true));
    assert_eq!(titles(&editor), ["a"]);
}

#[test]
fn notes_are_edited_as_slides_are() {
    let mut editor = deck(&["a"]);
    editor.set_view(SheetRef::Notes(0));
    assert!(!editor.is_modified() || editor.undo_name().is_some());
    let body =
        editor.sheet().shapes.iter().find(|shape| shape.placeholder.as_ref().unwrap().kind.is_body()).unwrap().id;
    editor.edit_shape(TextPlace { shape: body, cell: None }, false);
    editor.insert_text("Say hello");
    assert_eq!(editor.document().notes(0).unwrap().text(), "Say hello");
    editor.undo();
    assert!(editor.document().notes(0).is_none_or(|notes| notes.is_empty()));
    editor.redo();
    let back = check(&editor);
    assert_eq!(back.notes(0).unwrap().text(), "Say hello");
}

#[test]
fn guides_and_links_are_saved() {
    let mut editor = deck(&["a", "b"]);
    let guide = crate::model::Guide { is_horizontal: true, position: 3 * EMU_PER_INCH, color: None };
    editor.set_guides(&[guide]);
    let id = add(&mut editor, place(100, 100, 300, 100));
    editor.insert_text("see the site");
    editor.set_text_selection(TextSelection::caret(TextPosition::new(0, 10)));
    let web = crate::show::LinkAction::Open("https://example.com/".into());
    editor.set_link(Some(&web), Some("Example"), false);
    assert_eq!(editor.link(), Some((web, Some("Example".into()))));
    let back = check(&editor);
    assert_eq!(back.guides()[0].position, 3 * EMU_PER_INCH);
    let text = back.slide(1).shape(id).unwrap().text.clone().unwrap();
    assert_eq!(text.paragraphs[0].runs.iter().filter(|run| run.properties.click.is_some()).count(), 1);
    editor.set_link(None, None, false);
    assert_eq!(editor.link(), None);
}

#[test]
fn links_to_a_deleted_slide_do_nothing() {
    use crate::show::LinkAction;
    let mut editor = deck(&["a", "b", "c"]);
    editor.show_masters(true);
    let master = editor.view();
    let on_master = add(&mut editor, place(10, 10, 50, 50));
    assert!(editor.set_link(Some(&LinkAction::Slide(2)), None, false));
    editor.show_masters(false);
    editor.select_slides(&[0], 0);
    let text = add(&mut editor, place(100, 100, 300, 100));
    editor.insert_text("more");
    editor.select_all();
    assert!(editor.set_link(Some(&LinkAction::Slide(2)), None, false));
    let [gone, stays] = [2, 1].map(|slide| {
        let id = add(&mut editor, place(100, 300, 50, 50));
        assert!(editor.set_link(Some(&LinkAction::Slide(slide)), None, false));
        id
    });
    editor.select_slides(&[2], 2);
    assert!(editor.delete_slides());
    let back = check(&editor);
    let slide = back.slide(0);
    let action = |sheet: &crate::model::Sheet, id: u32| {
        sheet.shape(id).unwrap().click.as_ref().unwrap().action().map(str::to_owned)
    };
    let nothing = Some("ppaction://noaction".to_owned());
    assert!(action(&slide, gone) == nothing && action(&slide, stays) != nothing);
    let text = slide.shape(text).unwrap().text.clone().unwrap();
    assert!(text.paragraphs[0]
        .runs
        .iter()
        .all(|run| run.properties.click.as_ref().unwrap().action() == nothing.as_deref()));
    let links = |sheet: &crate::model::Sheet| {
        sheet.relationships.iter().filter(|known| &*known.rel_type == ferroui_openxml::rel::SLIDE).count()
    };
    assert_eq!(links(&slide), 1);
    let master = back.sheet(master).unwrap();
    assert!(action(&master, on_master) == nothing && links(&master) == 0);
    editor.undo();
    assert!(action(&editor.document().slide(0), gone) != nothing);
}

#[test]
fn typing_is_corrected() {
    let mut editor = editor();
    let id = add(&mut editor, place(100, 100, 600, 300));
    let options = CorrectOptions::default();
    let typed = |editor: &mut Editor, text: &str| {
        for character in text.chars() {
            match character {
                '\n' => editor.type_paragraph(&options),
                character => editor.type_text(&character.to_string(), &options),
            };
        }
    };
    typed(&mut editor, "he said \"it's 1/2 - not 3/4\" (c) ");
    assert_eq!(text_of(&editor, id), "He said “it’s ½ – not 3/4” © ");
    editor.select_all();
    typed(&mut editor, "on the 1st of may. see www.example.com now");
    assert_eq!(text_of(&editor, id), "On the 1st of may. See www.example.com now");
    let sheet = editor.sheet();
    let text = sheet.shape(id).unwrap().text.clone().unwrap();
    let raised: Vec<_> = text.paragraphs[0].runs.iter().filter(|run| run.properties.baseline.is_some()).collect();
    assert_eq!((raised.len(), &*raised[0].text), (1, "st"));
    assert!(text.paragraphs[0].runs.iter().any(|run| run.properties.click.is_some()));
    // Undo takes back only the correction.
    editor.select_all();
    typed(&mut editor, "a (c)");
    assert_eq!(text_of(&editor, id), "A ©");
    editor.undo();
    assert_eq!(text_of(&editor, id), "A (c)");
    // Lists begin and end by typing.
    editor.select_all();
    typed(&mut editor, "1. one\ntwo\n\nthree ");
    assert_eq!(text_of(&editor, id), "One\nTwo\nThree ");
    let sheet = editor.sheet();
    let text = sheet.shape(id).unwrap().text.clone().unwrap();
    assert!(matches!(text.paragraphs[1].properties.bullet, Some(Bullet::Auto { .. })));
    assert_eq!(text.paragraphs[2].properties.bullet, Some(Bullet::None));
    check(&editor);
}

#[test]
fn a_freeform_is_saved_with_its_outline() {
    use ferroui_drawingml::geometry::PathCommand;
    let mut editor = editor();
    let points = [(100.0, 100.0), (300.0, 140.0), (180.0, 260.0)].map(|(x, y)| Point::new(x, y));
    let [first, second, third] = points;
    let path = [
        PathCommand::MoveTo(first),
        PathCommand::LineTo(second),
        PathCommand::CubicTo(second, third, third),
        PathCommand::Close,
    ];
    let shape = Shape::drawn_path(&path).unwrap();
    let id = editor.insert_shape("Freeform", shape, "Freeform").unwrap();
    assert_eq!(on_sheet(&editor, id), [104, 104, 208, 167]);
    let back = check(&editor);
    let outline = |document: &Presentation| {
        let sheet = document.slide(0);
        let shape = sheet.shape(id).unwrap();
        let size = shape.transform().unwrap().bounds.to_pixels().size();
        shape.properties.geometry.as_ref().unwrap().evaluate(size).paths
    };
    assert_eq!(outline(&back)[0].commands.len(), 4);
    assert_eq!(outline(&back), outline(editor.document()));
}

#[test]
fn a_yellow_handle_follows_the_pointer() {
    let mut editor = editor();
    let shape = Shape::drawn(Geometry::of_name("roundRect"), place(100, 100, 200, 100));
    let id = editor.insert_shape("Insert Shape", shape, "Rectangle").unwrap();
    let laid = editor.laid();
    let corner = laid.shape(id).unwrap().bounds().position();
    drop(laid);
    assert!(editor.drag_adjust(id, 0, Point::new(corner.x + 30.0, corner.y)));
    let handle = editor.laid().shape(id).unwrap().geometry.handles[0].position;
    assert!((handle.x - 30.0).abs() < 0.1, "{handle:?}");
}

#[test]
fn what_is_in_a_presentation_is_counted() {
    let mut editor = editor();
    let before = editor.document().statistics();
    assert!(editor.new_slide(Some((0, 1))));
    let slide = editor.slide().unwrap();
    let texts = editor.outline(slide);
    assert!(editor.set_outline_text(slide, texts[1].shape, "One two\n\nThree"));
    assert!(editor.set_notes_text(slide, "Four five six"));
    assert!(editor.toggle_slides_hidden());
    let after = editor.document().statistics();
    assert_eq!((after.slides, after.hidden_slides, after.notes), (before.slides + 1, 1, before.notes + 1));
    assert_eq!((after.words, after.paragraphs), (before.words + 6, before.paragraphs + 3));
}

#[test]
fn notes_and_the_outline_are_written_as_plain_text() {
    let mut editor = editor();
    assert!(editor.set_notes_text(0, "Say hello"));
    assert!(editor.set_notes_text(0, "Say hello\nand smile"));
    assert_eq!(editor.notes_text(0), "Say hello\nand smile");
    assert!(!editor.set_notes_text(0, "Say hello\nand smile"));
    check(&editor);
    assert!(editor.undo());
    assert_eq!(editor.notes_text(0), "");

    assert!(editor.new_slide(Some((0, 1))));
    let slide = editor.slide().unwrap();
    let texts = editor.outline(slide);
    assert!(texts.len() == 2 && texts[0].is_title && !texts[1].is_title);
    assert!(editor.set_outline_text(slide, texts[0].shape, "Plan"));
    assert!(editor.set_outline_text(slide, texts[1].shape, "First\n\tDetail\nSecond"));
    assert_eq!(editor.outline(slide)[1].text, "First\n\tDetail\nSecond");
    let body = editor.sheet().shape(texts[1].shape).unwrap().text.clone().unwrap();
    assert_eq!(body.paragraphs[1].properties.level, Some(1));
    assert!(editor.set_outline_text(slide, texts[1].shape, "First\nDetail\nSecond"));
    assert_eq!(editor.sheet().title().as_deref(), Some("Plan"));
    check(&editor);
}

#[test]
fn every_design_can_be_applied_saved_and_read_again() {
    let size = (12_192_000, 6_858_000);
    for design in Design::all() {
        let source = design.build_with_size(size);
        assert!(source.layout_count(0) >= 11, "{}", design.name);
        let mut editor = editor();
        let id = add(&mut editor, place(100, 100, 200, 100));
        assert!(editor.apply_design(&source, false), "{}", design.name);
        assert_eq!(editor.document().master_count(), 1, "{}", design.name);
        assert!(editor.sheet().shape(id).is_some());
        let theme = editor.document().theme(0);
        assert_eq!(theme.name(), design.name);
        let again = check(&editor);
        assert_eq!(again.theme(0).colors, theme.colors);
        for layout in 0..again.layout_count(0) {
            let sheet = again.layout(0, layout).unwrap();
            for shape in &sheet.shapes {
                assert!(shape.placeholder.is_some() || shape.transform().is_some(), "{}: {}", design.name, sheet.name);
            }
        }
        assert!(editor.undo());
        assert_ne!(editor.document().theme(0).name(), design.name);
    }
}

#[test]
fn effects_of_the_gallery_replace_and_add() {
    use crate::timing::{EffectClass, EffectOption, Preset, Target, Trigger};
    let preset = |class, name| Preset::all().iter().find(|it| it.class == class && it.name == name).unwrap();
    let (fly, spin) = (preset(EffectClass::Entrance, "Fly In"), preset(EffectClass::Emphasis, "Spin"));
    let mut editor = editor();
    let one = add(&mut editor, place(100, 100, 200, 100));
    let two = add(&mut editor, place(400, 100, 200, 100));
    assert!(editor.animate(Some(fly), None, false));
    editor.select(Selection::shapes(vec![one, two]));
    assert!(editor.animate(Some(spin), None, true));
    let targets: Vec<_> = editor.timing().effects.iter().map(|it| (it.target.shape().unwrap(), it.trigger)).collect();
    assert_eq!(targets, [(two, Trigger::Click), (one, Trigger::Click), (two, Trigger::With)]);
    // Another effect in the place of all of them.
    assert!(editor.animate(Some(fly), Some(fly.options[1]), false));
    let effects = editor.timing().effects;
    assert_eq!(effects.iter().map(|it| it.subtype).collect::<Vec<_>>(), [fly.options[1].subtype(); 2]);
    assert!(editor.change_effects_of_selected("Duration", |effect| effect.set_duration(1_250.0)));
    assert!(editor.set_effect_option(fly.options[2]));
    let effects = editor.selected_effects();
    assert!(effects.iter().all(|it| it.subtype == fly.options[2].subtype() && it.duration() == 1_250.0));
    assert!(!editor.set_effect_option(EffectOption::Spokes(3)), "an effect without this variant stays");
    // The text comes in parts.
    editor.select(Selection::shape(one));
    let text = TextBody::new("One\nTwo\nThree");
    editor.change_shapes("Text", |shape, _| shape.text = Some(Arc::new(text.clone())));
    assert!(editor.set_effect_build(EffectBuild::Paragraphs));
    let parts: Vec<_> = editor.selected_effects().into_iter().map(|it| (it.target, it.trigger)).collect();
    let part = |index| Target::Paragraphs(one, index, index);
    let expected = [
        (Target::Body(one), Trigger::Click),
        (part(0), Trigger::With),
        (part(1), Trigger::Click),
        (part(2), Trigger::Click),
    ];
    assert_eq!(parts, expected);
    check(&editor);
    assert!(editor.set_effect_build(EffectBuild::AsOne));
    assert_eq!(editor.effect_build(), Some(EffectBuild::AsOne));
    assert_eq!(editor.selected_effects().len(), 1);
    // A click on the other shape starts it.
    let click = EffectTrigger { shape: two, bookmark: None };
    assert!(editor.set_effect_trigger(Some(click.clone())));
    assert_eq!((editor.effect_trigger(), editor.timing().effects.len()), (Some(click), 1));
    let back = check(&editor);
    assert_eq!(crate::timing::Timing::read(back.slide(0).timing.as_ref().unwrap()).interactions.len(), 1);
    assert!(editor.set_effect_trigger(None));
    assert_eq!((editor.effect_trigger(), editor.timing().effects.len()), (None, 2));
    assert!(editor.animate(None, None, false));
    assert_eq!(editor.timing().effects.len(), 1);
}

#[test]
fn effects_are_given_to_other_shapes() {
    use crate::timing::{EffectClass, Preset, Target, Trigger};
    let preset = |class, name| Preset::all().iter().find(|it| it.class == class && it.name == name).unwrap();
    let (fly, spin) = (preset(EffectClass::Entrance, "Fly In"), preset(EffectClass::Emphasis, "Spin"));
    let mut editor = editor();
    let with_text = |editor: &mut Editor, x, text: &str| {
        let id = add(editor, place(x, 100, 200, 100));
        let text = TextBody::new(text);
        editor.change_shapes("Text", |shape, _| shape.text = Some(Arc::new(text.clone())));
        id
    };
    let one = with_text(&mut editor, 0, "One\nTwo");
    assert!(editor.copy_effects().is_none());
    editor.animate(Some(fly), Some(fly.options[1]), false);
    editor.set_effect_build(EffectBuild::Paragraphs);
    editor.animate(Some(spin), None, true);
    editor.change_effects_of_selected("Delay", |effect| effect.delay = 250.0);
    let copied = editor.copy_effects().unwrap();
    let two = with_text(&mut editor, 300, "One\nTwo\nThree");
    editor.animate(Some(spin), None, false);
    assert!(editor.paste_effects(&copied));
    let targets = |editor: &Editor| {
        editor.selected_effects().into_iter().map(|it| (it.target, it.preset, it.trigger)).collect::<Vec<_>>()
    };
    let part = |index| Target::Paragraphs(two, index, index);
    let expected = [
        (Target::Body(two), fly.id, Trigger::Click),
        (part(0), fly.id, Trigger::With),
        (part(1), fly.id, Trigger::Click),
        (part(2), fly.id, Trigger::Click),
        (Target::Shape(two), spin.id, Trigger::Click),
    ];
    assert_eq!(targets(&editor), expected);
    let effects = editor.selected_effects();
    assert!(effects.iter().all(|effect| effect.delay == 250.0) && effects[0].subtype == fly.options[1].subtype());
    // A shape without a text comes as one, also on another slide.
    editor.new_slide(None);
    let three = add(&mut editor, place(100, 100, 100, 100));
    assert!(editor.paste_effects(&copied));
    let whole = Target::Shape(three);
    assert_eq!(targets(&editor), [(whole.clone(), fly.id, Trigger::Click), (whole, spin.id, Trigger::Click)]);
    assert_eq!(editor.document().slide(0).shapes.iter().filter(|shape| shape.id == one).count(), 1);
    check(&editor);
}

#[test]
fn background_styles_change_the_color_of_the_text() {
    let mut editor = editor();
    let id = add(&mut editor, place(100, 100, 200, 100));
    let text = TextBody::new("Text");
    editor.change_shapes("Style", |shape, _| (shape.style, shape.text) = (None, Some(Arc::new(text.clone()))));
    editor.edit_shape(TextPlace { shape: id, cell: None }, true);
    let dark = editor.text_color();
    assert!(editor.set_background_style(BackgroundTone::Dark, 0, false));
    editor.edit_shape(TextPlace { shape: id, cell: None }, true);
    let light = editor.text_color();
    assert_ne!(dark, light);
    assert!(editor.sheet().colors.is_some());
    check(&editor);
    assert!(editor.undo(), "it is one step");
    assert!(editor.sheet().colors.is_none() && editor.sheet().background.is_none());
    assert!(editor.set_background_style(BackgroundTone::Dark, 2, true));
    assert!(editor.sheet().colors.is_none() && editor.sheet().background.is_none());
    editor.edit_shape(TextPlace { shape: id, cell: None }, true);
    assert_eq!(editor.text_color(), light);
    check(&editor);
}

#[test]
fn every_variant_of_a_transition_has_its_name() {
    for variants in crate::transition::TransitionKind::all() {
        let names: std::collections::HashSet<_> = variants.iter().map(|kind| kind.option_name()).collect();
        assert_eq!(names.len(), variants.len(), "{}", variants[0].name());
        assert!(variants.len() == 1 || !names.contains(""), "{}", variants[0].name());
    }
}

#[test]
fn headers_and_footers_of_paper_are_on_its_masters_and_pages() {
    let mut editor = deck(&["One", "Two"]);
    assert_eq!(editor.paper_footers(), PaperFooters { has_number: true, ..PaperFooters::default() });
    editor.change_document("Notes", |document| {
        document.set_notes(0, &TextBody::new("Say hello"));
        true
    });
    let footers = PaperFooters {
        header: Some("Course".into()),
        date: Some(FooterDate::Fixed("May".into())),
        footer: None,
        has_number: true,
    };
    assert!(editor.set_paper_footers(&footers));
    assert_eq!(editor.paper_footers(), footers);
    let back = check(&editor);
    let texts = |sheet: &Sheet| {
        let corner = |shape: &&Arc<Shape>| shape.placeholder.as_ref().is_some_and(|place| place.kind.is_footer());
        sheet.shapes.iter().filter(corner).map(|shape| shape.text.as_ref().unwrap().text()).collect::<Vec<_>>()
    };
    let shown = ["Course", "May", "‹#›"];
    // The page that was there, and one that is made later.
    for slide in 0..2 {
        assert_eq!(texts(&back.sheet(SheetRef::Notes(slide)).unwrap()), shown);
    }
    let master = back.handout_master().unwrap();
    assert_eq!(texts(&master), ["Course", "May", "", "‹#›"]);
    assert_eq!(master.shows_in_corner(PlaceholderKind::Footer), Some(false));
    let page = editor.handout_page(7, crate::render::SheetColors::Own).unwrap();
    assert_eq!(page.shapes.len(), 3);
    assert!(page.shapes.iter().all(|shape| !shape.is_left_out));
    assert!(editor.set_paper_footers(&PaperFooters { footer: Some("End".into()), ..PaperFooters::default() }));
    assert_eq!(texts(&editor.document().sheet(SheetRef::Notes(0)).unwrap()), ["End"]);
    editor.set_view(SheetRef::HandoutMaster);
    assert_eq!(editor.view(), SheetRef::HandoutMaster);
    check(&editor);
}

#[test]
fn what_shapes_look_like_without_colors_is_saved() {
    use ferroui_drawingml::properties::BlackWhiteMode as M;
    let mut editor = editor();
    let rectangle = Shape::new(Geometry::rectangle(), EmuRect::new(0, 0, 914_400, 914_400));
    let line = Shape::new(Geometry::of_name("line"), EmuRect::new(0, 914_400, 914_400, 0));
    let shape = editor.insert_shape("Insert Shape", rectangle, "Rectangle").unwrap();
    let other = editor.insert_shape("Insert Shape", line, "Line").unwrap();
    let table = editor.insert_table(2, 2, None, "").unwrap();
    editor.select(Selection::shapes(vec![shape, other, table]));
    assert_eq!(editor.selected_tones(), Some(M::Automatic));
    assert!(editor.set_tones(M::InverseGray));
    assert_eq!(editor.selected_tones(), Some(M::InverseGray));
    // The frame of a table has no place for it.
    check(&editor);
    let back = Presentation::open(editor.document().save().unwrap()).unwrap();
    let modes: Vec<_> = back.slide(0).shapes.iter().map(|shape| shape.properties.black_white).collect();
    assert_eq!(modes, [Some(M::InverseGray), Some(M::InverseGray), None]);
    editor.select(Selection::shape(other));
    assert!(editor.set_tones(M::Automatic));
    assert_eq!(editor.sheet().shape(other).unwrap().properties.black_white, None);
    editor.select(Selection::shapes(vec![shape, other]));
    assert_eq!(editor.selected_tones(), None);
    assert!(editor.undo() && editor.undo());
    editor.select(Selection::shapes(vec![shape, other]));
    assert_eq!(editor.selected_tones(), Some(M::Automatic));
    editor.select(Selection::shape(table));
    assert!(!editor.set_tones(M::Black));
}

#[test]
fn an_outline_makes_slides() {
    use crate::model::Outline;
    let mut editor = editor();
    assert!(editor.new_slide(None));
    editor.select_slides(&[0], 0);
    assert!(editor.add_section(0, "All"));
    let outline = Outline::read(b"One\n\tPoint\n\t\tdeeper\nTwo\n").unwrap();
    assert!(editor.insert_outline(&outline));
    check(&editor);
    assert_eq!((editor.document().slide_count(), editor.selected_slides()), (4, &[1, 2][..]));
    let texts: Vec<_> = editor.outline(1).into_iter().map(|text| (text.is_title, text.text)).collect();
    assert_eq!(texts, [(true, "One".to_owned()), (false, "Point\n\tdeeper".to_owned())]);
    assert_eq!(editor.document().sections()[0].slides.len(), 4);
    let own = Outline::of(editor.document());
    assert_eq!(own.slides[1..3], outline.slides[..]);
    assert!(editor.undo());
    assert_eq!(editor.document().slide_count(), 2);
    assert!(!editor.insert_outline(&Outline::default()));
}

#[test]
fn files_are_embedded_and_taken_out_again() {
    use crate::model::ObjectFile;
    let mut editor = editor();
    let text = ObjectFile::new("Notes about a long and very long name of a file.txt", b"Some text".to_vec());
    let id = editor.insert_object(&text, None, None).unwrap();
    check(&editor);
    let about = editor.object().unwrap();
    assert_eq!((about.program.as_str(), about.is_icon, about.link), ("Package", true, None));
    assert_eq!(editor.object_file().unwrap(), text);

    // A presentation is seen with its first slide.
    let show = ObjectFile::new("Show.pptx", Presentation::new().save().unwrap());
    let other = editor.insert_object(&show, None, Some(Point::new(100.0, 100.0))).unwrap();
    check(&editor);
    let about = editor.object().unwrap();
    assert_eq!((about.program.as_str(), about.is_icon), ("PowerPoint.Show.12", false));
    let bounds = editor.sheet().shape(other).unwrap().transform().unwrap().bounds;
    let middle = ferroui_openxml::units::pixels_to_emu(100.0);
    assert!((bounds.x + bounds.width / 2 - middle).abs() < 3 && bounds.width == editor.document().slide_size().0 / 2);

    let back = Presentation::open(editor.document().save().unwrap()).unwrap();
    let sheet = back.slide(0);
    let files: Vec<_> = sheet.shapes.iter().map(|shape| back.object_file(&sheet, shape).unwrap()).collect();
    assert_eq!(files, [text, show]);

    // Another version stays in the same place, and the old one is not in the file any more.
    editor.select(Selection::shape(id));
    let before = editor.sheet().shape(id).unwrap().transform().unwrap().bounds;
    let newer = ObjectFile::new("Notes.txt", b"Other text".to_vec());
    assert!(editor.replace_object(&newer, None));
    check(&editor);
    assert_eq!(editor.object_file().unwrap(), newer);
    assert_eq!(editor.sheet().shape(id).unwrap().transform().unwrap().bounds, before);
    let saved = Presentation::open(editor.document().save().unwrap()).unwrap();
    let parts = saved.package().parts().iter().filter(|part| part.uri().contains("/embeddings/"));
    assert_eq!(parts.count(), 2);
    assert!(editor.undo());
    assert_ne!(editor.object_file().unwrap(), newer);
    editor.select(Selection::default());
    assert!(editor.object().is_none() && !editor.replace_object(&newer, None));
}

#[test]
fn the_changes_of_an_object_are_one_step() {
    use crate::model::ObjectFile;
    let mut editor = editor();
    let picture = |red: u8, size| {
        let mut data = b"\x89PNG\r\n\x1a\n".to_vec();
        data.push(red);
        ObjectPicture { data: data.into(), size, is_icon: false }
    };
    let file = |text: &str| ObjectFile::new("Notes.txt", text.as_bytes().to_vec());
    let id = editor.insert_object(&file("One"), Some(&picture(1, (200_000, 100_000))), None).unwrap();
    let bounds = |editor: &Editor| editor.sheet().shape(id).unwrap().transform().unwrap().bounds;
    let first = bounds(&editor);
    assert_eq!((first.width, first.height), (200_000, 100_000));
    let about = editor.object().unwrap();
    assert!(about.extension.as_str() == "txt" && !about.is_icon);
    // A copy has the same parts, which stay as they are.
    assert!(editor.duplicate());
    let copy = editor.selection().single().unwrap();
    editor.select(Selection::shape(id));

    let parts = |editor: &Editor| editor.document().package().parts().len();
    let view = editor.view();
    assert!(editor.change_object(view, id, &file("Two"), Some(&picture(2, (400_000, 100_000))), (2.0, 1.0)));
    let count = parts(&editor);
    for (step, text) in [(3, "Three"), (4, "Four")] {
        assert!(editor.change_object(view, id, &file(text), Some(&picture(step, (400_000, 100_000))), (1.0, 1.0)));
    }
    check(&editor);
    assert_eq!(parts(&editor), count);
    assert_eq!(editor.object_file(), Some(file("Four")));
    assert_eq!((bounds(&editor).x, bounds(&editor).width, bounds(&editor).height), (first.x, 400_000, 100_000));
    editor.select(Selection::shape(copy));
    assert_eq!(editor.object_file(), Some(file("One")));
    editor.select(Selection::shape(id));

    // Without a picture the sheet shows what it did.
    let shown = |editor: &Editor| {
        let sheet = editor.sheet();
        let ShapeContent::Object { picture, .. } = &sheet.shape(id).unwrap().content else { panic!() };
        let blip = picture.as_ref().unwrap().picture_fill().unwrap().blip.embed.clone().unwrap();
        editor.document().package().part(&sheet.resolve(&blip).unwrap()).unwrap().data().unwrap()
    };
    let before = shown(&editor);
    assert_eq!(before.last(), Some(&4));
    assert!(editor.change_object(view, id, &file("Five"), None, (1.0, 1.0)));
    assert_eq!((shown(&editor), editor.object_file()), (before, Some(file("Five"))));
    let saved = Presentation::open(editor.document().save().unwrap()).unwrap();
    let count = |folder: &str| saved.package().parts().iter().filter(|part| part.uri().contains(folder)).count();
    assert_eq!((count("/embeddings/"), count("/media/")), (2, 2));

    // The selection ended the step before the last one.
    assert!(editor.undo());
    assert_eq!(editor.object_file(), Some(file("Four")));
    assert!(editor.undo());
    assert_eq!((editor.object_file(), bounds(&editor)), (Some(file("One")), first));
    assert!(editor.redo());
    assert_eq!(editor.object_file(), Some(file("Four")));
}

#[test]
fn transitions_and_effects_have_sounds() {
    let mut editor = editor();
    let id = add(&mut editor, place(100, 100, 200, 100));
    editor.insert_text("Words");
    editor.leave_text();
    editor.select(Selection::shape(id));
    let fade = Preset::all().iter().find(|preset| preset.name == "Fade").unwrap();
    editor.animate(Some(fade), None, true);
    editor.new_slide(None);
    let first = SheetRef::Slide(0);
    editor.set_view(first);

    // A sound is played from a part, which two slides share when the transition is given to both.
    assert!(editor.set_transition_sound(&SoundChoice::BuiltIn("Chime")));
    editor.change_transition(false, |transition| {
        let Some(TransitionSound::Play { is_looped, .. }) = &mut transition.sound else { panic!("no sound") };
        *is_looped = true;
    });
    assert!(editor.apply_transition_to_all());
    let part_of = |editor: &Editor, slide: usize| {
        let sheet = editor.document().sheet(SheetRef::Slide(slide)).unwrap();
        match Transition::of_sheet(&sheet).sound {
            Some(TransitionSound::Play { relationship, name, is_looped }) => {
                assert!(is_looped && name == "chime.wav");
                sheet.resolve(&relationship).unwrap()
            }
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(part_of(&editor, 0), part_of(&editor, 1));
    assert!(editor.set_transition_sound(&SoundChoice::StopPrevious));
    assert_eq!(editor.transition().sound, Some(TransitionSound::Stop));

    let data: Arc<[u8]> = crate::show::BuiltInSound::find("Click").unwrap().wave().into();
    let file = SoundFile { data, name: "My click.wav".to_owned(), content_type: "audio/wav".to_owned() };
    assert!(editor.set_effect_sound(0, &SoundChoice::File(file)));
    let sound = editor.timing().effects[0].sound.clone().unwrap();
    assert!(matches!(&sound, TransitionSound::Play { name, .. } if sound_title(name) == "My click"));
    assert_eq!(sound_title("drum roll.wav"), "Drum Roll");
    assert!(!editor.set_effect_sound(
        0,
        &SoundChoice::File(SoundFile {
            data: Arc::from(crate::show::BuiltInSound::find("Click").unwrap().wave()),
            name: "My click.wav".to_owned(),
            content_type: "audio/wav".to_owned(),
        })
    ));

    // The painter takes the sound to a shape of another slide, and what is after the effect.
    let after = AfterAnimation::Color(DrawingColor::rgb(0x80_8080));
    editor.change_timing("After", |timing| timing.effects[0].set_after_animation(&after));
    editor.select(Selection::shape(id));
    let copied = editor.copy_effects().unwrap();
    editor.set_view(SheetRef::Slide(1));
    let other = add(&mut editor, place(100, 300, 200, 100));
    editor.select(Selection::shape(other));
    assert!(editor.paste_effects(&copied));
    let effect = editor.timing().effects[0].clone();
    assert_eq!(effect.target, Target::Shape(other));
    assert_eq!(effect.after_animation(), after);
    assert!(effect.afterwards.iter().all(|behavior| behavior.target == effect.target));
    let Some(TransitionSound::Play { relationship, .. }) = &effect.sound else { panic!("no sound") };
    let uri = editor.sheet().resolve(relationship).unwrap();
    assert!(editor.document().package().part(&uri).is_some());

    let back = check(&editor);
    let sheet = back.sheet(SheetRef::Slide(1)).unwrap();
    let timing = Timing::read(sheet.timing.as_ref().unwrap());
    assert_eq!(timing.effects[0].after_animation(), after);
    assert!(matches!(&timing.effects[0].sound, Some(TransitionSound::Play { name, .. }) if name == "My click.wav"));
    assert!(editor.set_effect_sound(0, &SoundChoice::None));
    assert_eq!(editor.timing().effects[0].sound, None);
}

#[test]
fn effects_wait_for_bookmarks() {
    let mut editor = deck(&["a"]);
    assert!(!editor.add_bookmark("", 0.0) && editor.media_bookmarks().is_empty());
    let one = add(&mut editor, EmuRect::new(0, 0, 100, 100));
    let fade = Preset::all().iter().find(|preset| preset.name == "Fade").unwrap();
    assert!(editor.animate(Some(fade), None, false));
    editor.change_transition(false, |transition| {
        *transition = Transition::new(crate::transition::TransitionKind::Morph(crate::transition::MorphBy::Word));
    });
    let video = editor.insert_media(&sound(true), "clip", None).unwrap();
    assert!(editor.add_bookmark("", 2_000.04) && editor.add_bookmark(" Start ", 500.0) && editor.add_bookmark("", 0.0));
    assert!(!editor.add_bookmark("", 500.0) && !editor.add_bookmark("Start", 700.0), "both are there already");
    let marks = |editor: &Editor| {
        let marks = editor.media_bookmarks().into_iter();
        marks.map(|bookmark| (bookmark.name, bookmark.time)).collect::<Vec<_>>()
    };
    let (first, start, second) = ("Bookmark 1".to_owned(), "Start".to_owned(), "Bookmark 2".to_owned());
    assert_eq!(marks(&editor), [(second, 0.0), (start.clone(), 500.0), (first, 2_000.0)]);

    editor.select(Selection::shape(one));
    let trigger = EffectTrigger { shape: video, bookmark: Some(start) };
    assert!(editor.set_effect_trigger(Some(trigger.clone())));
    assert_eq!((editor.effect_trigger(), editor.timing().effects.len()), (Some(trigger), 0));
    // The file has the animations twice: a program that knows no bookmarks gets those without.
    let back = check(&editor);
    let slide = back.slide(0);
    assert!(slide.is_animated());
    assert_eq!(Timing::read(slide.timing.as_deref().unwrap()), editor.timing());
    assert_eq!(Transition::of_sheet(&slide), Transition::of_sheet(&editor.sheet()));
    let root = back.package().part(&slide.uri).unwrap().element().unwrap();
    let choices: Vec<_> = root.children_named(ferroui_openxml::Ns::MC, "AlternateContent").collect();
    let [_, timing] = choices[..] else { panic!("{}", root.to_xml()) };
    let has_bookmark = timing.elements().map(|branch| branch.to_xml().contains("bmkTgt")).collect::<Vec<_>>();
    assert_eq!(has_bookmark, [true, false]);
    let fallback = ferroui_openxml::compatibility::fallback(timing).unwrap();
    let old = Timing::read(fallback.child_local("timing").unwrap());
    assert_eq!((old.interactions.len(), old.media.len()), (1, 1), "the click on the video is still there");
    assert!(schema::validate(&fallback.child_local("timing").unwrap().clone(), 10).is_empty());

    // Without its bookmark the effect comes in the order of the slide.
    editor.select(Selection::shape(video));
    assert!(editor.remove_bookmark("Start") && !editor.remove_bookmark("Start"));
    assert_eq!((marks(&editor).len(), editor.timing().effects.len()), (2, 1));
    editor.undo();
    assert_eq!((marks(&editor).len(), editor.timing().effects.len()), (3, 0));
    editor.redo();
    for name in ["Bookmark 1", "Bookmark 2"] {
        assert!(editor.remove_bookmark(name));
    }
    assert!(!editor.sheet().shape(video).unwrap().application_properties().to_xml().contains("bmk"));
    check(&editor);
}
