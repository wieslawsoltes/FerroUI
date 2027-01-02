use super::tests::{check, editor};
use super::*;
use crate::model::{FileKind, Shape, TagOwner};
use crate::show::LinkAction;
use crate::timing::{Effect, Trigger};
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml_diagram::LayoutKind;

fn rectangle(editor: &mut Editor) -> u32 {
    let shape = Shape::drawn(Geometry::rectangle(), EmuRect::new(0, 0, 914_400, 914_400));
    editor.insert_shape("Insert Shape", shape, "Rectangle").unwrap()
}

#[test]
fn many_commands_are_one_step() {
    let mut editor = editor();
    editor.begin_step("Macro");
    let ids = [rectangle(&mut editor), rectangle(&mut editor)];
    editor.begin_step("Another");
    editor.change_text_of(TextPlace { shape: ids[0], cell: None }, &mut |body| *body = TextBody::new("One"));
    assert!(editor.is_in_step());
    editor.end_step();
    editor.end_step();
    assert_eq!(editor.undo_name(), Some("Macro"));
    assert_eq!(editor.sheet().shapes.len(), 2);
    assert!(editor.undo());
    assert_eq!(editor.sheet().shapes.len(), 0);
    assert_eq!(editor.undo_name(), None);
    assert!(editor.redo());
    assert_eq!(editor.sheet().shape(ids[0]).unwrap().text.as_ref().unwrap().text(), "One");
    // A step without a change is none.
    editor.begin_step("Nothing");
    editor.end_step();
    assert_eq!(editor.undo_name(), Some("Macro"));
}

#[test]
fn commands_for_other_slides_leave_what_is_selected() {
    let mut editor = editor();
    let own = rectangle(&mut editor);
    for _ in 0..2 {
        editor.change_document("New Slide", |document| document.add_slide(1, 0, 6));
    }
    editor.select(Selection::shape(own));
    let other = editor.on_sheet(SheetRef::Slide(2), Selection::default(), rectangle);
    assert_eq!((editor.view(), editor.selection().single()), (SheetRef::Slide(0), Some(own)));
    assert!(editor.document().slide(2).shape(other).is_some());

    // The slide that the user sees moves.
    editor.on_slides(&[0], |editor| editor.move_slides(3));
    assert_eq!((editor.view(), editor.selection().single()), (SheetRef::Slide(2), Some(own)));
    assert_eq!(editor.selected_slides(), [2]);
    // It is gone.
    editor.on_slides(&[2], |editor| editor.delete_slides());
    assert_eq!(editor.document().slide_count(), 2);
    assert!(editor.selection().shapes.is_empty() && editor.slide().is_some());
}

#[test]
fn sections_layouts_and_notes_are_changed() {
    let mut editor = editor();
    editor.change_document("Test", |document| {
        document.insert_section(0, "First");
        document.insert_section(1, "Second");
        assert!(document.add_slide(1, 0, 6) && document.add_slide(2, 0, 6));
        let last = document.slide_id(2).unwrap();
        document.move_to_section(&[last], 1);
        true
    });
    let document = check(&editor);
    let sections = document.sections();
    let found: Vec<_> = sections.iter().map(|section| (&*section.name, section.slides.len())).collect();
    assert_eq!(found, [("First", 2), ("Second", 1)]);

    let names = |editor: &Editor| -> Vec<String> {
        let document = editor.document();
        (0..3).map(|layout| document.layout(0, layout).unwrap().name.to_string()).collect()
    };
    let before = names(&editor);
    assert!(editor.change_document("Move Layout", |document| document.move_layout(0, 2, 0)));
    assert_eq!(names(&editor), [before[2].clone(), before[0].clone(), before[1].clone()]);
    assert!(!editor.change_document("Move Layout", |document| document.move_layout(0, 99, 0)));

    assert!(editor.document().notes_sheet(0).is_none());
    editor.change_document("Notes", |document| {
        document.ensure_notes(0);
        true
    });
    assert!(check(&editor).notes_sheet(0).is_some());
}

#[test]
fn tags_are_kept_in_files() {
    let mut editor = editor();
    let id = rectangle(&mut editor);
    let (slide, shape) = (TagOwner::Sheet(SheetRef::Slide(0)), TagOwner::Shape(SheetRef::Slide(0), id));
    let tags = |text: &str| vec![("KEY".to_owned(), text.to_owned()), ("OTHER".to_owned(), "&<2>".to_owned())];
    editor.change_document("Tags", |document| {
        document.set_tags(TagOwner::Presentation, &tags("whole"));
        document.set_tags(slide, &tags("slide"));
        document.set_tags(shape, &tags("shape"));
        true
    });
    let document = check(&editor);
    assert_eq!(document.tags(TagOwner::Presentation), tags("whole"));
    assert_eq!(document.tags(slide), tags("slide"));
    assert_eq!(document.tags(shape), tags("shape"));
    editor.change_document("Tags", |document| {
        document.set_tags(slide, &[]);
        true
    });
    let document = check(&editor);
    assert!(document.tags(slide).is_empty());
    assert_eq!(document.tags(shape), tags("shape"));
}

#[test]
fn an_effect_of_its_own_and_a_macro_are_kept() {
    let mut editor = editor();
    let id = rectangle(&mut editor);
    editor.select(Selection::shape(id));
    assert!(editor.set_link(Some(&LinkAction::Macro("Main".into())), None, false));
    editor.change_timing("Animation", |timing| timing.effects.push(Effect::custom(id, Trigger::Click)));
    let document = check(&editor);
    let read = Editor::new(editor.renderer().clone(), document);
    assert_eq!(read.timing().effects.len(), 1);
    assert!(read.timing().effects[0].is_bare());
    let mut read = read;
    read.select(Selection::shape(id));
    assert_eq!(read.link(), Some((LinkAction::Macro("Main".into()), None)));
}

#[test]
fn a_diagram_goes_where_it_is_wanted() {
    let mut editor = editor();
    let bounds = EmuRect::new(100_000, 200_000, 3_000_000, 2_000_000);
    let levels: Vec<_> = LayoutKind::OrganizationChart.usual_levels().iter().map(|level| (*level, "")).collect();
    let id = editor.insert_diagram_at(LayoutKind::OrganizationChart, &levels, Some(bounds)).unwrap();
    assert_eq!(editor.laid().shape(id).unwrap().transform.bounds, bounds);
    assert_eq!(editor.diagram().unwrap().outline().len(), 4);
    check(&editor);
}

#[test]
fn kinds_of_files_are_known_by_their_names() {
    for (extension, kind, has_macros) in [
        ("pptx", FileKind::Presentation, false),
        ("PPTM", FileKind::Presentation, true),
        ("potx", FileKind::Template, false),
        ("potm", FileKind::Template, true),
        ("ppsx", FileKind::Show, false),
        ("ppsm", FileKind::Show, true),
    ] {
        assert_eq!(FileKind::of_extension(extension), Some((kind, has_macros)));
        assert_eq!(kind.extension(has_macros), extension.to_lowercase());
        let data = Presentation::new().save_as(kind, has_macros).unwrap();
        assert_eq!(Presentation::open(data).unwrap().file_kind(), kind);
    }
    assert_eq!(FileKind::of_extension("docx"), None);
}
