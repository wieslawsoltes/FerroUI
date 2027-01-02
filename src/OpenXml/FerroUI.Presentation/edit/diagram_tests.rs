use super::diagram::data_of;
use super::tests::{check, editor, picture};
use super::*;
use crate::model::{PasteLook, Shape, ShapeContent};
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::text::{Paragraph, TextBody, TextPosition};
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml_diagram::{ColorsKind, LayoutKind, NodePlace, StyleKind};

/// A slide with a diagram of some texts, which is selected.
fn with(kind: LayoutKind, texts: &[(usize, &str)]) -> (Editor, u32) {
    let mut editor = editor();
    let id = editor.insert_diagram(kind, texts).unwrap();
    (editor, id)
}

fn outline(editor: &Editor, id: u32) -> Vec<(usize, String)> {
    editor.select_outline(id)
}

impl Editor {
    fn select_outline(&self, id: u32) -> Vec<(usize, String)> {
        let sheet = self.sheet();
        let diagram = sheet.shape(id).unwrap().diagram().unwrap();
        let read = diagram.read(self.document().package(), &sheet).unwrap();
        read.outline().into_iter().map(|entry| (entry.level, entry.text)).collect()
    }

    /// The shape in a diagram with a text.
    fn part_of(&self, id: u32, text: &str) -> u32 {
        let sheet = self.sheet();
        let parts = sheet.shape(id).unwrap().parts().to_vec();
        let has = |shape: &&Arc<Shape>| shape.text.as_ref().is_some_and(|own| own.text().starts_with(text));
        parts.iter().find(has).unwrap_or_else(|| panic!("no shape with {text}")).id
    }

    fn write_in(&mut self, shape: u32, at: TextPosition) {
        self.select(Selection { text: Some(TextSelection::caret(at)), ..Selection::shape(shape) });
    }
}

fn lines(texts: &[(usize, &str)]) -> Vec<(usize, String)> {
    texts.iter().map(|(level, text)| (*level, (*text).to_owned())).collect()
}

#[test]
fn every_layout_is_inserted_and_saved() {
    for &kind in LayoutKind::ALL {
        let mut editor = editor();
        let id = editor.insert_diagram(kind, &[(0, ""), (1, ""), (0, ""), (0, "")]).unwrap();
        let sheet = editor.sheet();
        let parts = sheet.shape(id).unwrap().parts();
        assert!(!parts.is_empty(), "{kind:?}");
        assert_eq!(editor.diagram_format().unwrap().layout, Some(kind));
        // What is seen of a saved diagram is the same as before.
        let back = check(&editor);
        let saved = back.slide(0);
        let saved = saved.shape(id).unwrap().parts();
        assert_eq!(saved.len(), parts.len(), "{kind:?}");
        for (own, saved) in parts.iter().zip(saved) {
            assert_eq!((own.id, own.transform()), (saved.id, saved.transform()), "{kind:?}");
            assert_eq!(
                own.text.as_ref().map(|text| text.text()),
                saved.text.as_ref().map(|text| text.text()),
                "{kind:?}"
            );
        }
    }
}

#[test]
fn text_is_typed_into_the_shapes() {
    let (mut editor, id) = with(LayoutKind::BasicBlockList, &[(0, "One"), (0, "Two"), (0, "Three")]);
    let shape = editor.part_of(id, "Two");
    let size = |editor: &Editor, shape: u32| {
        let sheet = editor.sheet();
        let text = sheet.shape(shape).unwrap().text.clone().unwrap();
        text.list_style.levels[0].as_ref().unwrap().characters.as_ref().unwrap().size.unwrap()
    };
    let before = size(&editor, shape);
    editor.write_in(shape, TextPosition::new(0, 3));
    for letter in " is a much longer text that needs smaller letters to be in the shape".chars() {
        assert!(editor.insert_text(&letter.to_string()));
    }
    assert_eq!(outline(&editor, id)[1].1, "Two is a much longer text that needs smaller letters to be in the shape");
    assert!(size(&editor, shape) < before, "the text gets smaller");
    assert_eq!(size(&editor, shape), size(&editor, editor.part_of(id, "One")), "and that of the others too");
    let back = check(&editor);
    assert!(data_of(&editor, id).unwrap().points.len() > 3);
    assert_eq!(back.slide(0).shape(id).unwrap().parts().len(), 3);
    editor.undo();
    assert_eq!(outline(&editor, id), lines(&[(0, "One"), (0, "Two"), (0, "Three")]));
    assert!(!editor.sheet().shape(id).unwrap().parts().is_empty());
}

#[test]
fn a_new_paragraph_under_a_bullet_is_a_node() {
    let (mut editor, id) = with(LayoutKind::VerticalBulletList, &[(0, "Top"), (1, "First"), (1, "Last")]);
    let shape = editor.part_of(id, "First");
    editor.write_in(shape, TextPosition::new(0, 5));
    assert!(editor.insert_text("\n"));
    assert!(editor.insert_text("Middle"));
    assert_eq!(outline(&editor, id), lines(&[(0, "Top"), (1, "First"), (1, "Middle"), (1, "Last")]));
    // Joined with the one before it, it is none any more.
    let shape = editor.part_of(id, "First");
    editor.write_in(shape, TextPosition::new(1, 0));
    assert!(editor.delete_text(false, false));
    assert_eq!(outline(&editor, id), lines(&[(0, "Top"), (1, "FirstMiddle"), (1, "Last")]));
    check(&editor);
    // In the shape of a node, it is another paragraph of it.
    let top = editor.part_of(id, "Top");
    editor.write_in(top, TextPosition::new(0, 3));
    assert!(editor.insert_text("\nmost"));
    assert_eq!(outline(&editor, id).len(), 3);
    assert_eq!(editor.sheet().shape(top).unwrap().text.as_ref().unwrap().paragraphs.len(), 2);
}

#[test]
fn a_size_that_a_user_chose_stays_with_its_node() {
    let (mut editor, id) = with(LayoutKind::VerticalBulletList, &[(0, "Top"), (1, "First"), (1, "Last")]);
    let shape = editor.part_of(id, "First");
    let selected = TextSelection { focus: TextPosition::new(0, 5), ..TextSelection::caret(TextPosition::default()) };
    editor.select(Selection { text: Some(selected), ..Selection::shape(shape) });
    assert!(editor.set_font_size(9.0));
    let kept = |editor: &Editor| -> Vec<(String, bool)> {
        let data = data_of(editor, id).unwrap();
        let nodes = data.points.iter().filter(|point| point.is_node());
        nodes.map(|point| (point.text.as_ref().unwrap().text(), point.keeps_text_size())).collect()
    };
    let named = |names: &[(&str, bool)]| -> Vec<(String, bool)> {
        names.iter().map(|(name, keeps)| ((*name).to_owned(), *keeps)).collect()
    };
    assert_eq!(kept(&editor), named(&[("Top", false), ("First", true), ("Last", false)]));
    // The shape shows that size, and the other line has the one that fits.
    let sizes = |editor: &Editor| -> Vec<Option<i32>> {
        let text = editor.sheet().shape(editor.part_of(id, "First")).unwrap().text.clone().unwrap();
        let of_level = |level: u8| {
            let style = text.list_style.levels[usize::from(level)].as_ref()?;
            style.characters.as_ref()?.size
        };
        let size = |paragraph: &Arc<Paragraph>| {
            paragraph.runs[0].properties.size.or_else(|| of_level(paragraph.properties.level.unwrap_or(0)))
        };
        text.paragraphs.iter().map(size).collect()
    };
    let before = sizes(&editor);
    assert!(before[0] == Some(900) && before[1] != Some(900), "{before:?}");
    // A line that is added behind it has the same size.
    editor.write_in(editor.part_of(id, "First"), TextPosition::new(0, 5));
    assert!(editor.insert_text("\n") && editor.insert_text("More"));
    let names = [("Top", false), ("First", true), ("More", true), ("Last", false)];
    let mut nodes = kept(&editor);
    nodes.sort_by_key(|(name, _)| names.iter().position(|(other, _)| other == name));
    assert_eq!(nodes, named(&names));
    assert_eq!(sizes(&editor)[..2], [Some(900); 2]);
    check(&editor);
}

#[test]
fn shapes_are_moved_resized_and_turned() {
    let (mut editor, id) = with(LayoutKind::BasicProcess, &[(0, "One"), (0, "Two"), (0, "Three")]);
    let shape = editor.part_of(id, "Two");
    let place = |editor: &Editor, shape: u32| editor.sheet().shape(shape).unwrap().transform().unwrap();
    let close = |one: i64, two: i64| (one - two).abs() < 200;
    let before = place(&editor, shape);
    editor.select(Selection::shape(shape));
    assert!(editor.move_shapes(300_000, -200_000));
    let moved = place(&editor, shape);
    assert!(close(moved.bounds.x, before.bounds.x + 300_000) && close(moved.bounds.y, before.bounds.y - 200_000));
    let options = ResizeOptions::default();
    assert!(editor.resize_shapes(shape, ResizeHandle { x: 1, y: 1 }, (-20.0, 30.0), options));
    let resized = place(&editor, shape);
    let pixel = ferroui_openxml::units::EMU_PER_PIXEL;
    assert!(close(resized.bounds.width, moved.bounds.width - 20 * pixel), "{resized:?} {moved:?}");
    assert!(close(resized.bounds.height, moved.bounds.height + 30 * pixel), "{resized:?} {moved:?}");
    assert!(
        close(resized.bounds.x, moved.bounds.x) && close(resized.bounds.y, moved.bounds.y),
        "{resized:?} {moved:?}"
    );
    editor.rotate_shapes(30.0);
    assert!((place(&editor, shape).rotation_degrees() - 30.0).abs() < 0.01);
    assert_eq!(check(&editor).slide(0).shape(shape).unwrap().transform(), Some(place(&editor, shape)));
    assert!(editor.reset_diagram());
    assert_eq!(place(&editor, shape), before);
}

#[test]
fn shapes_get_looks_and_pictures() {
    let (mut editor, id) = with(LayoutKind::BasicBlockList, &[(0, "One"), (0, "Two")]);
    let shape = editor.part_of(id, "Two");
    editor.select(Selection::shape(shape));
    let red = Fill::Solid(DrawingColor::rgb(0xAA0000));
    assert!(editor.set_fill(&red));
    let fill = |editor: &Editor, shape: u32| editor.sheet().shape(shape).unwrap().properties.fill.clone();
    assert_eq!(fill(&editor, shape), Some(red.clone()));
    assert!(editor.change_diagram("Layout", |diagram| {
        diagram.set_layout(LayoutKind::BasicProcess);
        true
    }));
    check(&editor);
    let shape = editor.part_of(id, "One");
    editor.select(Selection::shape(shape));
    assert!(editor.fill_with_picture(&picture()));
    assert!(matches!(fill(&editor, shape), Some(Fill::Picture(_))));
    let back = check(&editor);
    assert!(matches!(back.slide(0).shape(shape).unwrap().properties.fill, Some(Fill::Picture(_))));
    // The fill of the frame is the one behind all shapes.
    editor.select(Selection::shape(id));
    assert!(editor.set_fill(&red));
    assert_eq!(fill(&editor, id), Some(red.clone()));
    assert!(matches!(fill(&editor, shape), Some(Fill::Picture(_))));
    assert_eq!(check(&editor).slide(0).shape(id).unwrap().properties.fill, Some(red));
}

#[test]
fn a_node_shows_a_picture() {
    let mut editor = editor();
    let id = editor.insert_diagram(LayoutKind::PictureCaptionList, &[(0, "One"), (0, "Two")]).unwrap();
    let shape = editor.part_of(id, "Two");
    editor.select(Selection::shape(shape));
    assert!(editor.can_have_diagram_picture() && editor.set_diagram_picture(&picture()));
    let has_picture = |document: &Presentation| {
        let sheet = document.slide(0);
        let parts = sheet.shape(id).unwrap().parts();
        parts.iter().filter(|shape| matches!(shape.properties.fill, Some(Fill::Picture(_)))).count()
    };
    assert_eq!(has_picture(editor.document()), 1);
    assert_eq!(has_picture(&check(&editor)), 1);
}

#[test]
fn nodes_are_added_moved_and_deleted() {
    let (mut editor, id) = with(LayoutKind::OrganizationChart, &[(0, "Head"), (1, "One"), (1, "Two")]);
    let one = editor.part_of(id, "One");
    editor.select(Selection::shape(one));
    assert!(editor.add_diagram_node(NodePlace::After));
    assert_eq!(outline(&editor, id), lines(&[(0, "Head"), (1, "One"), (1, ""), (1, "Two")]));
    assert!(editor.diagram_node().is_some(), "the new node is selected");
    assert!(editor.demote_diagram_node());
    assert_eq!(outline(&editor, id), lines(&[(0, "Head"), (1, "One"), (2, ""), (1, "Two")]));
    assert!(editor.promote_diagram_node());
    assert!(editor.move_diagram_node(true));
    assert_eq!(outline(&editor, id), lines(&[(0, "Head"), (1, "One"), (1, "Two"), (1, "")]));
    let empty = editor.selection().single().unwrap();
    assert!(editor.sheet().shape(empty).unwrap().text.is_some(), "an empty node has a place for its text");
    assert!(editor.delete());
    assert_eq!(outline(&editor, id), lines(&[(0, "Head"), (1, "One"), (1, "Two")]));
    assert_eq!(editor.selection().single(), Some(id));
    editor.select(Selection::shape(editor.part_of(id, "Two")));
    assert!(editor.duplicate());
    assert_eq!(outline(&editor, id), lines(&[(0, "Head"), (1, "One"), (1, "Two"), (1, "Two")]));
    assert!(editor.add_diagram_node(NodePlace::Assistant));
    check(&editor);
}

#[test]
fn a_diagram_gets_other_looks_and_sizes() {
    let (mut editor, id) = with(LayoutKind::BasicProcess, &[(0, "One"), (0, "Two"), (0, "Three")]);
    let width = |editor: &Editor| {
        let parts = editor.sheet().shape(id).unwrap().parts().to_vec();
        parts.iter().map(|shape| shape.transform().unwrap().bounds).map(|own| own.x + own.width).max().unwrap()
    };
    let before = width(&editor);
    assert!(editor.set_size(Some(3_000_000), Some(2_000_000), false));
    assert!(width(&editor) <= 3_000_100 && width(&editor) < before, "the shapes fit into the frame again");
    assert!(editor.change_diagram("Style", |diagram| {
        diagram.set_style(StyleKind::ALL[3]);
        true
    }));
    let colors = ColorsKind::all().last().unwrap();
    assert!(editor.change_diagram("Colors", |diagram| {
        diagram.set_colors(colors);
        true
    }));
    assert!(editor.change_diagram("Right to Left", |diagram| diagram.set_reversed(true)));
    let format = editor.diagram_format().unwrap();
    assert_eq!((format.style, format.colors, format.is_reversed), (Some(StyleKind::ALL[3]), Some(colors), true));
    let back = check(&editor);
    let again = Editor::new(std::rc::Rc::clone(editor.renderer()), back);
    let sheet = again.sheet();
    assert_eq!(sheet.shape(id).unwrap().parts().len(), editor.sheet().shape(id).unwrap().parts().len());
}

#[test]
fn a_diagram_becomes_text_and_shapes() {
    let texts = [(0, "One"), (1, "Deeper"), (0, "Two")];
    let (mut editor, id) = with(LayoutKind::VerticalBulletList, &texts);
    assert!(editor.diagram_to_text());
    let sheet = editor.sheet();
    let body = sheet.shape(id).unwrap().text.clone().unwrap();
    assert_eq!(body.text(), "One\nDeeper\nTwo");
    assert_eq!(body.paragraphs[1].properties.level, Some(1));
    check(&editor);
    let id = editor.text_to_diagram(LayoutKind::BasicBlockList).unwrap();
    assert_eq!(outline(&editor, id), lines(&texts));
    assert!(editor.ungroup());
    let sheet = editor.sheet();
    let group = sheet.shape(id).unwrap();
    assert!(group.is_group() && group.children().len() == 2);
    assert!(group.children().iter().all(|shape| shape.id < 1_000 && shape.diagram_point().is_none()));
    let back = check(&editor);
    assert!(back.package().parts().iter().all(|part| !part.uri().starts_with("/ppt/diagrams/")), "no part is left");
}

#[test]
fn slides_do_not_share_a_changed_diagram() {
    let (mut editor, id) = with(LayoutKind::BasicProcess, &[(0, "One"), (0, "Two")]);
    assert!(editor.duplicate_slides());
    assert_eq!(editor.slide(), Some(1));
    editor.select(Selection::shape(id));
    let shape = editor.part_of(id, "One");
    editor.write_in(shape, TextPosition::new(0, 3));
    assert!(editor.insert_text(" more"));
    assert_eq!(outline(&editor, id)[0].1, "One more");
    editor.set_view(SheetRef::Slide(0));
    assert_eq!(outline(&editor, id)[0].1, "One");
    let back = check(&editor);
    let again = Editor::new(std::rc::Rc::clone(editor.renderer()), back);
    assert_eq!(outline(&again, id)[0].1, "One");
}

#[test]
fn diagrams_are_copied_into_other_files() {
    let (mut editor, id) = with(LayoutKind::BasicProcess, &[(0, "One"), (0, "Two")]);
    let shape = editor.part_of(id, "One");
    editor.select(Selection::shape(shape));
    assert!(editor.fill_with_picture(&picture()));
    let part = editor.copy().unwrap();
    editor.select(Selection::shape(id));
    let whole = editor.copy().unwrap();
    let mut other = super::tests::editor();
    assert!(other.paste(&whole, PasteLook::Destination));
    let id = other.selection().single().unwrap();
    assert_eq!(outline(&other, id), lines(&[(0, "One"), (0, "Two")]));
    let sheet = other.sheet();
    assert!(!sheet.shape(id).unwrap().parts().is_empty());
    // One of its shapes is like any other one.
    assert!(other.paste(&part, PasteLook::Destination));
    let sheet = other.sheet();
    let pasted = sheet.shape(other.selection().single().unwrap()).unwrap();
    assert!(matches!(pasted.content, ShapeContent::Shape) && pasted.diagram_point().is_none());
    assert!(matches!(pasted.properties.fill, Some(Fill::Picture(_))));
    check(&other);
}

#[test]
fn text_is_replaced_in_diagrams_of_all_slides() {
    let (mut editor, id) = with(LayoutKind::BasicProcess, &[(0, "One"), (0, "Two")]);
    editor.insert_shape(
        "Text",
        Shape::text_box(TextBody::new("One"), EmuRect::new(0, 0, 1_000_000, 500_000)),
        "Text Box",
    );
    assert!(editor.duplicate_slides());
    assert_eq!(editor.replace_all(&FindOptions { text: "One".into(), ..FindOptions::default() }, "Eins"), 4);
    for slide in [0, 1] {
        editor.set_view(SheetRef::Slide(slide));
        assert_eq!(outline(&editor, id)[0].1, "Eins");
    }
    check(&editor);
}

#[test]
fn links_lead_from_the_text_of_a_shape() {
    let (mut editor, id) = with(LayoutKind::BasicProcess, &[(0, "One"), (0, "Two")]);
    let shape = editor.part_of(id, "One");
    let words = TextSelection { anchor: TextPosition::new(0, 0), ..TextSelection::caret(TextPosition::new(0, 3)) };
    editor.select(Selection { text: Some(words), ..Selection::shape(shape) });
    let action = crate::show::LinkAction::Open("https://example.com/".into());
    assert!(editor.set_link(Some(&action), None, false));
    assert_eq!(editor.link().map(|link| link.0), Some(action.clone()));
    let back = check(&editor);
    let mut again = Editor::new(std::rc::Rc::clone(editor.renderer()), back);
    again.select(Selection { text: Some(words), ..Selection::shape(shape) });
    assert_eq!(again.link().map(|link| link.0), Some(action));
}

#[test]
fn shapes_without_a_saved_drawing_are_laid_out() {
    let (editor, id) = with(LayoutKind::BasicProcess, &[(0, "One"), (0, "Two")]);
    let mut document = editor.document().clone();
    let bytes = {
        document.change_slide(0, |sheet| {
            let drawing = ferroui_openxml::rel::DIAGRAM_PERSIST_LAYOUT;
            Arc::make_mut(&mut sheet.relationships).retain(|known| known.rel_type != drawing);
        });
        document.save().unwrap()
    };
    let again = Editor::new(std::rc::Rc::clone(editor.renderer()), Presentation::open(bytes).unwrap());
    assert!(!again.is_modified());
    assert_eq!(again.sheet().shape(id).unwrap().parts().len(), editor.sheet().shape(id).unwrap().parts().len());
    assert_eq!(again.laid().shape(id).unwrap().children.len(), again.sheet().shape(id).unwrap().parts().len());
}

#[test]
fn the_texts_of_saved_shapes_have_the_colors_of_the_diagram() {
    use ferroui_openxml::{rel, Package};
    let (editor, id) = with(LayoutKind::BasicProcess, &[(0, "One"), (0, "Two"), (0, "Three")]);
    let mut package = Package::open(editor.document().save().unwrap()).unwrap();
    let uri = package.parts().iter().map(|part| part.uri()).find(|uri| uri.contains("/colors")).unwrap().to_owned();
    let part = package.part(&uri).unwrap();
    let text = String::from_utf8(part.data().unwrap().to_vec()).unwrap();
    // The nodes get two colors in turn.
    let node = text.find(r#"name="node1""#).unwrap();
    let from = node + text[node..].find("<dgm:txFillClrLst").unwrap();
    let end = from + text[from..].find("<dgm:txEffectClrLst").unwrap();
    let colors =
        r#"<dgm:txFillClrLst meth="repeat"><a:srgbClr val="123456"/><a:srgbClr val="654321"/></dgm:txFillClrLst>"#;
    let changed = format!("{}{colors}{}", &text[..from], &text[end..]);
    let kind = part.content_type().to_owned();
    package.add_part(&uri, &kind, changed.into_bytes());
    let document = Presentation::open(package.save().unwrap()).unwrap();
    assert!(document.slide(0).relationships.iter().any(|known| known.rel_type == rel::DIAGRAM_PERSIST_LAYOUT));
    let sheet = document.slide(0);
    let color = |text: &str| {
        let has = |shape: &&Arc<Shape>| shape.text.as_ref().is_some_and(|own| own.text() == text);
        let shape = sheet.shape(id).unwrap().parts().iter().find(has).unwrap();
        shape.style.as_ref().unwrap().font_color.clone()
    };
    let (first, second) = (DrawingColor::rgb(0x12_3456), DrawingColor::rgb(0x65_4321));
    assert_eq!([color("One"), color("Two"), color("Three")], [Some(first.clone()), Some(second), Some(first)]);
}

#[test]
fn the_shapes_come_one_by_one() {
    use crate::edit::EffectBuild;
    use crate::timing::{EffectClass, Preset, Target, Trigger};
    let mut editor = editor();
    let texts = [(0, "One"), (1, "Two"), (2, "Three"), (1, "Four")];
    let frame = editor.insert_diagram(LayoutKind::OrganizationChart, &texts).unwrap();
    let node = editor.diagram_outline().unwrap()[1].id.clone();
    // A shape of the diagram stands for all of it.
    assert!(editor.select_diagram_node(&node));
    let preset = Preset::all().iter().find(|preset| preset.class == EffectClass::Entrance).unwrap();
    assert!(editor.animate(Some(preset), None, false));
    assert_eq!(editor.effect_build(), Some(EffectBuild::AsOne));
    assert_eq!(editor.effect_builds(), [EffectBuild::AsOne, EffectBuild::Nodes, EffectBuild::Levels]);
    let clicks = |editor: &Editor| {
        let effects = editor.selected_effects();
        assert!(effects.iter().all(|effect| effect.target.shape() == Some(frame)));
        (effects.len(), effects.iter().filter(|effect| effect.trigger == Trigger::Click).count())
    };
    assert_eq!(clicks(&editor), (1, 1));
    // A line comes with the node that it goes to.
    assert!(editor.set_effect_build(EffectBuild::Nodes));
    assert_eq!((clicks(&editor), editor.effect_build()), ((7, 4), Some(EffectBuild::Nodes)));
    let targets: Vec<_> = editor.selected_effects().into_iter().map(|effect| effect.target).collect();
    assert!(targets.iter().all(|target| matches!(target, Target::Diagram(..))));
    assert!(editor.set_effect_build(EffectBuild::Levels));
    assert_eq!((clicks(&editor), editor.effect_build()), ((7, 3), Some(EffectBuild::Levels)));
    // The file has them too.
    let saved = Presentation::open(editor.document().save().unwrap()).unwrap();
    let mut again = Editor::new(Rc::clone(editor.renderer()), saved);
    again.select(Selection::shape(frame));
    assert_eq!((clicks(&again), again.effect_build()), ((7, 3), Some(EffectBuild::Levels)));
    assert!(editor.set_effect_build(EffectBuild::AsOne));
    assert_eq!(clicks(&editor), (1, 1));
}

#[test]
fn another_layout_keeps_the_node_selected() {
    let mut editor = editor();
    editor.insert_diagram(LayoutKind::BasicCycle, &[(0, "One"), (0, "Two"), (0, "Three")]).unwrap();
    let node = editor.diagram_outline().unwrap()[2].id.clone();
    assert!(editor.select_diagram_node(&node));
    for kind in [LayoutKind::BasicBlockList, LayoutKind::BasicProcess, LayoutKind::OrganizationChart] {
        assert!(editor.change_diagram("Layout", |diagram| {
            diagram.set_layout(kind);
            true
        }));
        assert_eq!(editor.diagram_node().as_ref(), Some(&node), "{kind:?}");
    }
}

/// How long a letter takes in a large diagram. Run with `--ignored --nocapture`.
#[test]
#[ignore]
fn typing_speed() {
    let texts: Vec<(usize, String)> = (0..40).map(|index| (index % 3, format!("Node number {index}"))).collect();
    let texts: Vec<(usize, &str)> = texts.iter().map(|(level, text)| (*level, text.as_str())).collect();
    let (mut editor, id) = with(LayoutKind::HierarchyList, &texts);
    let shape = editor.part_of(id, "Node number 4");
    editor.write_in(shape, TextPosition::new(0, 3));
    editor.laid();
    let start = std::time::Instant::now();
    for _ in 0..100 {
        editor.insert_text("a");
        editor.laid();
    }
    println!("{:.2} ms a letter", start.elapsed().as_secs_f64() * 10.0);
    let _ = Geometry::rectangle();
}
