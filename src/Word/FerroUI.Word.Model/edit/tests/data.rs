//! Content controls that are bound to data.

use super::*;
use crate::docx::{read_bytes, write_bytes, SaveOptions};
use crate::{ControlDate, DataBinding, DocumentProperty};
use ferroui_openxml::Element;

const ORDER: &str = "<order xmlns=\"urn:order\"><name>Ann</name><paid>0</paid>\
                     <size>2</size><day>2024-05-06</day><note/></order>";

/// Every control with what it shows.
fn shown(editor: &Editor) -> Vec<String> {
    let document = editor.document();
    let controls = document.controls(StoryId::BODY);
    let text = |placed: &PlacedControl| document.text_of(&placed.range);
    controls.iter().map(text).collect()
}

fn value(editor: &Editor, path: &str) -> String {
    let binding = order(path);
    editor.document().bound_value(&binding).expect("a value")
}

fn order(name: &str) -> DataBinding {
    DataBinding {
        path: format!("/o:order/o:{name}").into(),
        prefixes: "xmlns:o='urn:order'".into(),
        ..DataBinding::default()
    }
}

fn placed(editor: &Editor, index: usize) -> PlacedControl {
    editor.document().controls(StoryId::BODY).remove(index)
}

/// Lines with a control for each part of an order, and the name twice.
fn ordered() -> Editor {
    let mut editor = editor(&["", "", "", "", "", "x"]);
    editor.add_data(Element::parse(ORDER).unwrap());
    let sizes = ControlList {
        items: vec![("Small".into(), "1".into()), ("Large".into(), "2".into())],
        last_value: None,
    };
    let date = ControlDate {
        format: Some("MMMM d, yyyy".into()),
        store_as: Some("date".into()),
        ..ControlDate::default()
    };
    let kinds = [
        ("name", ControlKind::Text { multi_line: false }),
        ("paid", ControlKind::CheckBox(ControlCheck::default())),
        ("size", ControlKind::DropDown(sizes)),
        ("day", ControlKind::Date(date)),
        ("note", ControlKind::Text { multi_line: true }),
        ("name", ControlKind::Text { multi_line: false }),
    ];
    for (index, (name, kind)) in kinds.into_iter().enumerate() {
        editor.set_caret(at(index, 0));
        assert!(editor.insert_control(kind));
        let control = placed(&editor, index);
        assert!(editor.bind_control(&control, Some(&order(name))));
    }
    editor
}

#[test]
fn controls_show_their_data() {
    let mut editor = ordered();
    let empty = "Click or tap here to enter text.";
    let all = ["Ann", "\u{2610}", "Large", "May 6, 2024", empty, "Ann"];
    assert_eq!(shown(&editor), all);

    // Typing into one of them is one step, which changes the other.
    editor.set_caret(at(0, 3));
    for letter in ["a", " ", "L"] {
        editor.insert_text(letter);
    }
    assert_eq!(value(&editor, "name"), "Anna L");
    assert_eq!(shown(&editor)[5], "Anna L");
    assert!(text(&editor).ends_with("Anna Lx\n"));
    assert_eq!(editor.selection().focus, at(0, 6));
    editor.undo();
    assert_eq!(value(&editor, "name"), "Ann");
    assert_eq!(shown(&editor), all);
    editor.redo();
    assert_eq!(shown(&editor)[5], "Anna L");

    let check = placed(&editor, 1);
    assert!(editor.toggle_check(&check));
    assert_eq!(value(&editor, "paid"), "1");
    let size = placed(&editor, 2);
    assert!(editor.choose_item(&size, 0));
    assert_eq!(value(&editor, "size"), "1");
    let day = placed(&editor, 3);
    let date = crate::DateTime::parse("2025-12-24").unwrap();
    assert!(editor.set_control_date(&day, date, &crate::English));
    assert_eq!(value(&editor, "day"), "2025-12-24");
    let note = placed(&editor, 4);
    assert!(editor.set_control_text(&note, "One\nTwo"));
    assert_eq!(value(&editor, "note"), "One\nTwo");

    // Nothing in the data is a placeholder in every control.
    editor.select_range(placed(&editor, 0).range);
    editor.delete_backward(None);
    assert_eq!(value(&editor, "name"), "");
    assert_eq!(shown(&editor)[5], empty);

    // Without the binding they have nothing to do with each other.
    let name = placed(&editor, 0);
    editor.bind_control(&name, None);
    let name = placed(&editor, 0);
    editor.set_control_text(&name, "Ben");
    assert_eq!(value(&editor, "name"), "");
}

#[test]
fn data_that_another_program_changed_is_shown() {
    let mut editor = ordered();
    let id = editor.document().data_parts()[0].id.clone();
    let part = editor.document().data_parts()[0].clone();
    let binding = part.binding(&[0], None).unwrap();
    assert_eq!(&*binding.path, "/ns0:order[1]/ns0:name[1]");
    assert_eq!(binding.store, id);
    let name = placed(&editor, 0);
    editor.bind_control(&name, Some(&binding));

    let bytes = write_bytes(editor.document(), SaveOptions::default()).unwrap();
    let read = read_bytes(bytes.clone()).unwrap();
    assert_eq!(shown(&Editor::new(read)), shown(&editor));

    let mut package = ferroui_openxml::Package::open(bytes).unwrap();
    let uri = "/customXml/item1.xml";
    let new = ORDER
        .replace("Ann", "Zoe")
        .replace(">2<", ">7<")
        .replace(">0<", ">true<");
    package.part_mut(uri).unwrap().set_data(new.into_bytes());
    let editor = Editor::new(crate::docx::read(package).unwrap());
    let all = shown(&editor);
    assert_eq!(all[..3], ["Zoe", "\u{2612}", "7"]);
    assert_eq!(all[5], "Zoe");
}

#[test]
fn properties_of_the_document_are_in_its_text() {
    let mut editor = editor(&["", "", "", ""]);
    editor.change_document(Action::Properties, |document| {
        document.core.title = Some("Ponds".into());
    });
    let properties = [
        DocumentProperty::Title,
        DocumentProperty::Company,
        DocumentProperty::Abstract,
        DocumentProperty::PublishDate,
    ];
    for (index, property) in properties.into_iter().enumerate() {
        editor.set_caret(at(index, 0));
        assert!(editor.insert_property(property));
    }
    let all = ["Ponds", "[Company]", "[Abstract]", "[Publish Date]"];
    assert_eq!(shown(&editor), all);
    assert_eq!(
        placed(&editor, 0).control.property(),
        Some(DocumentProperty::Title)
    );

    editor.set_caret(at(0, 5));
    editor.insert_text(" 2");
    assert_eq!(editor.document().core.title.as_deref(), Some("Ponds 2"));
    let company = placed(&editor, 1);
    editor.set_control_text(&company, "Night Frogs");
    let own = editor.document().extended.get("Company");
    assert_eq!(own.as_deref(), Some("Night Frogs"));
    let day = placed(&editor, 3);
    let date = crate::DateTime::parse("2025-12-24").unwrap();
    editor.set_control_date(&day, date, &crate::English);
    assert_eq!(shown(&editor)[3], "12/24/2025");

    // The other way: the properties change in a dialog.
    editor.change_document(Action::Properties, |document| {
        document.core.title = Some("Frogs".into());
    });
    assert_eq!(shown(&editor)[0], "Frogs");
    editor.undo();
    assert_eq!(shown(&editor)[0], "Ponds 2");

    let bytes = write_bytes(editor.document(), SaveOptions::default()).unwrap();
    let read = Editor::new(read_bytes(bytes).unwrap());
    assert_eq!(
        shown(&read),
        ["Ponds 2", "Night Frogs", "[Abstract]", "12/24/2025"]
    );
    assert_eq!(read.document().data_parts().len(), 1);
}

#[test]
fn a_binding_that_leads_nowhere_changes_nothing() {
    let mut editor = editor(&["Ann"]);
    editor.select_range(TextRange {
        start: at(0, 0),
        end: at(0, 3),
    });
    assert!(editor.insert_control(ControlKind::Text { multi_line: false }));
    let control = placed(&editor, 0);
    editor.bind_control(&control, Some(&order("name")));
    assert_eq!(shown(&editor), ["Ann"]);
    editor.set_caret(at(0, 3));
    editor.insert_text("a");
    assert_eq!(shown(&editor), ["Anna"]);
}

/// The number, the name and the price of every item in the data.
fn items(editor: &Editor) -> Vec<String> {
    let element = &editor.document().data_parts()[0].element;
    element.elements().map(Element::text).collect()
}

/// A table with a head and a row for the parts of an order.
fn repeated(data: &str) -> Editor {
    let mut editor = with_table(2, 2);
    let bound = |path: &str, kind: ControlKind, id: i32| {
        let mut control = Control {
            kind,
            id: Some(id),
            ..Control::default()
        };
        control.set_binding(Some(&DataBinding {
            path: path.into(),
            ..DataBinding::default()
        }));
        WrapKind::Control(control)
    };
    let section = bound("/o/part", ControlKind::RepeatingSection(None), 1);
    let item = WrapKind::Control(Control {
        kind: ControlKind::RepeatingItem,
        id: Some(2),
        ..Control::default()
    });
    let item = Wrap::new(Some(Wrap::new(None, section)), item);
    let text = || ControlKind::Text { multi_line: false };
    editor.change(Action::Table, |editor| {
        editor.update_table(StoryId::BODY, &Path::top(0), |table| {
            let row = Arc::make_mut(&mut table.rows[1]);
            row.wrap = Some(item);
            for (cell, name) in row.cells.iter_mut().zip(["name", "price"]) {
                let control = bound(&format!("/o/part[1]/{name}"), text(), 3);
                Arc::make_mut(cell).wrap = Some(Wrap::new(None, control));
            }
        });
    });
    editor.add_data(Element::parse(data).unwrap());
    editor
}

#[test]
fn controls_are_around_cells_and_rows() {
    let data = "<o><part><name>Net</name><price>5</price></part></o>";
    let mut editor = repeated(data);
    let inside = |row: usize, cell: usize| Path::top(0).inside(row, cell, 0);
    let place = |row, cell| Position::new(StoryId::BODY, inside(row, cell), 0);
    let around = editor.document().controls_at(&place(1, 1));
    let kinds: Vec<bool> = around
        .iter()
        .map(|placed| matches!(placed.control.kind, ControlKind::Text { .. }))
        .collect();
    assert_eq!(kinds, [true, false, false]);
    assert_eq!(around[0].range.start.path, inside(1, 1));
    assert_eq!(around[2].range.start.path, inside(1, 0));
    assert_eq!(around[2].range.end.path, inside(1, 1));
    assert!(editor.document().controls_at(&place(0, 1)).is_empty());
    assert_eq!(editor.document().controls(StoryId::BODY).len(), 4);

    let price = around[0].clone();
    assert!(editor.set_control_text(&price, "7"));
    assert_eq!(items(&editor), ["Net7"]);
    editor.set_caret(place(1, 1).with_offset(1));
    editor.insert_text("5");
    assert_eq!(items(&editor), ["Net75"]);
    assert_eq!(cells(&editor, 0)[1], ["Net", "75"]);
    let price = editor.document().controls_at(&place(1, 1)).remove(0);
    assert!(editor.remove_control(&price));
    assert_eq!(editor.document().controls(StoryId::BODY).len(), 3);
}

#[test]
fn a_repeating_section_has_an_item_for_everything_in_the_data() {
    let data = "<o><part><name>Net</name><price>5</price></part></o>";
    let mut editor = repeated(data);
    let place = |row: usize, cell: usize| {
        Position::new(StoryId::BODY, Path::top(0).inside(row, cell, 0), 0)
    };
    let empty = "Click or tap here to enter text.";
    editor.set_caret(place(1, 1));
    assert!(editor.is_in_item() && !editor.can_remove_item());
    assert!(editor.repeat_item());
    assert_eq!(cells(&editor, 0)[1..], [["Net", "5"], [empty, empty]]);
    assert_eq!(items(&editor), ["Net5", ""]);
    let name = editor.document().controls_at(&place(2, 0)).remove(0);
    assert_eq!(&*name.control.binding().unwrap().path, "/o/part[2]/name");
    editor.set_control_text(&name, "Rod");
    assert_eq!(items(&editor), ["Net5", "Rod"]);

    // One between them.
    editor.set_caret(place(1, 0));
    assert!(editor.repeat_item());
    assert_eq!(items(&editor), ["Net5", "", "Rod"]);
    let name = editor.document().controls_at(&place(3, 0)).remove(0);
    assert_eq!(&*name.control.binding().unwrap().path, "/o/part[3]/name");
    editor.set_control_text(&name, "Reel");
    assert_eq!(items(&editor), ["Net5", "", "Reel"]);
    editor.set_caret(place(1, 1));
    assert!(editor.remove_item());
    assert_eq!(items(&editor), ["", "Reel"]);
    assert_eq!(cells(&editor, 0)[1..], [[empty, empty], ["Reel", empty]]);
    for _ in 0..3 {
        editor.undo();
    }
    assert_eq!(items(&editor), ["Net5", "Rod"]);

    // The file of a program that knows more parts.
    let bytes = write_bytes(editor.document(), SaveOptions::default()).unwrap();
    let mut package = ferroui_openxml::Package::open(bytes).unwrap();
    let new = "<o><part><name>A</name><price>1</price></part><part><name>B</name><price/></part>\
               <part><name>C</name><price>3</price></part></o>";
    package
        .part_mut("/customXml/item1.xml")
        .unwrap()
        .set_data(new.as_bytes());
    let read = Editor::new(crate::docx::read(package.clone()).unwrap());
    let all = [["A", "1"], ["B", empty], ["C", "3"]];
    assert_eq!(cells(&read, 0)[1..], all);
    let less = "<o><part><name>A</name><price>1</price></part></o>";
    package
        .part_mut("/customXml/item1.xml")
        .unwrap()
        .set_data(less.as_bytes());
    let read = Editor::new(crate::docx::read(package).unwrap());
    assert_eq!(cells(&read, 0)[1..], [["A", "1"]]);
}

#[test]
fn rows_become_the_items_of_the_data() {
    let mut editor = with_table(2, 2);
    let data = "<o><part><name>Net</name><price>5</price></part>\
                <part><name>Rod</name><price>12</price></part></o>";
    editor.add_data(Element::parse(data).unwrap());
    let place = |row: usize, cell: usize| {
        Position::new(StoryId::BODY, Path::top(0).inside(row, cell, 0), 0)
    };
    for (cell, name) in ["name", "price"].into_iter().enumerate() {
        let start = place(1, cell);
        editor.select(Selection::new(start.clone(), start.with_offset(2)));
        let binding = DataBinding {
            path: format!("/o/part[1]/{name}").into(),
            ..DataBinding::default()
        };
        let kind = ControlKind::Text { multi_line: false };
        assert!(editor.insert_bound(kind, name, &binding));
    }
    assert_eq!(cells(&editor, 0), [["00", "01"], ["Net", "5"]]);
    let section = || ControlKind::RepeatingSection(None);
    let binding = DataBinding {
        path: "/o/part".into(),
        ..DataBinding::default()
    };
    // Only whole rows can have a control around them.
    let cells_of = |from, to| {
        Selection::of_cells(editor.document(), StoryId::BODY, &Path::top(0), from, to).unwrap()
    };
    let (part, whole) = (cells_of((0, 0), (1, 0)), cells_of((1, 0), (1, 1)));
    editor.select(part);
    assert!(!editor.insert_bound(section(), "part", &binding));
    editor.select(whole);
    assert!(editor.insert_bound(section(), "part", &binding));
    let all = [["00", "01"], ["Net", "5"], ["Rod", "12"]];
    assert_eq!(cells(&editor, 0), all);
    assert_eq!(items(&editor), ["Net5", "Rod12"]);
    let controls = editor.document().controls(StoryId::BODY);
    assert_eq!(controls.len(), 7);
    let again = Editor::new(reread(&editor));
    assert_eq!(cells(&again, 0), all);
    assert_eq!(again.document().controls(StoryId::BODY).len(), 7);
    assert!(editor.undo());
    assert_eq!(cells(&editor, 0), all[..2]);
}

#[test]
fn a_control_is_around_those_of_single_paragraphs() {
    let mut editor = editor(&["One", "Two"]);
    editor.select(Selection::new(at(1, 0), at(1, 3)));
    assert!(editor.insert_control(ControlKind::RichText));
    editor.select(Selection::new(at(0, 0), at(1, 3)));
    assert!(editor.insert_control(ControlKind::Group));
    let kinds = |place: &Position| -> Vec<ControlKind> {
        let around = editor.document().controls_at(place);
        around
            .into_iter()
            .map(|placed| placed.control.kind)
            .collect()
    };
    assert_eq!(kinds(&at(0, 1)), [ControlKind::Group]);
    assert_eq!(
        kinds(&at(1, 1)),
        [ControlKind::RichText, ControlKind::Group]
    );
}
