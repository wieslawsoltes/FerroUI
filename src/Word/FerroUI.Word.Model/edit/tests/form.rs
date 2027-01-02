//! Fields of forms in the older way.

use super::*;
use crate::docx::{read_bytes, write_bytes};
use crate::{
    FormCheck, FormData, FormKind, FormList, FormText, FormTextKind, Protection, ProtectionKind,
};

const EMPTY: &str = "\u{2002}\u{2002}\u{2002}\u{2002}\u{2002}";

fn protect(editor: &mut Editor) {
    let protection = Protection {
        kind: Some(ProtectionKind::Forms),
        enforced: true,
        ..Protection::default()
    };
    Arc::make_mut(&mut editor.document.settings).set_protection(&protection);
}

fn list(items: &[&str]) -> FormKind {
    FormKind::List(FormList {
        items: items.iter().map(|item| (*item).to_owned()).collect(),
        ..FormList::default()
    })
}

/// A paragraph with a text field, a check box and a list, and words before each.
fn form() -> Editor {
    let mut editor = editor(&["Name "]);
    let end = editor.document().end_of(StoryId::BODY);
    editor.set_caret(end);
    assert!(editor.insert_form(FormKind::Text(FormText::default())));
    editor.insert_text(" Member ");
    assert!(editor.insert_form(FormKind::Check(FormCheck::default())));
    editor.insert_text(" Color ");
    assert!(editor.insert_form(list(&["Red", "Green"])));
    editor
}

fn line(editor: &Editor) -> String {
    top(editor, 0).plain_text()
}

#[test]
fn fields_of_forms_are_put_in_and_kept() {
    let editor = form();
    assert_eq!(
        line(&editor),
        format!("Name {EMPTY} Member \u{2610} Color Red")
    );
    let names = |document: &Document| -> Vec<String> {
        let forms = document.forms(StoryId::BODY).into_iter();
        forms.map(|placed| placed.data.name).collect()
    };
    assert_eq!(names(editor.document()), ["Text1", "Check1", "Dropdown1"]);
    let bookmark = editor.document().bookmark("check1").unwrap();
    assert_eq!(editor.document().text_of(&bookmark.range), "\u{2610}");

    let file = write_bytes(editor.document(), Default::default()).unwrap();
    let read = read_bytes(file).unwrap();
    let forms = |document: &Document| -> Vec<FormData> {
        let forms = document.forms(StoryId::BODY).into_iter();
        forms.map(|placed| placed.data).collect()
    };
    assert_eq!(forms(&read), forms(editor.document()));
    let rtf = crate::rtf::write(editor.document());
    let read = crate::rtf::read(&rtf).unwrap();
    let kinds = |document: &Document| -> Vec<&'static str> {
        let forms = document.forms(StoryId::BODY).into_iter();
        forms.map(|placed| placed.data.kind.code()).collect()
    };
    assert_eq!(kinds(&read), ["FORMTEXT", "FORMCHECKBOX", "FORMDROPDOWN"]);
}

#[test]
fn a_protected_form_is_filled_in() {
    let mut editor = form();
    protect(&mut editor);
    editor.set_caret(at(0, 0));
    assert!(!editor.insert_text("x"));
    // From field to field, and around the end.
    assert!(editor.go_to_form(true));
    assert_eq!(
        editor.document().text_of(&editor.selection().range()),
        EMPTY
    );
    assert!(editor.insert_text("Ada"));
    assert!(editor.go_to_form(true));
    let check = editor.form().unwrap();
    assert!(editor.toggle_form_check(&check));
    assert!(editor.go_to_form(true));
    let colors = editor.form().unwrap();
    assert!(editor.choose_form_item(&colors, 1));
    assert!(!editor.choose_form_item(&colors, 2));
    assert_eq!(line(&editor), "Name Ada Member \u{2612} Color Green");
    assert!(editor.go_to_form(true));
    assert_eq!(
        editor.document().text_of(&editor.selection().range()),
        "Ada"
    );
    // An empty field gets its spaces when it is left.
    assert!(editor.delete_backward(None));
    assert!(editor.go_to_form(false));
    assert_eq!(editor.form().unwrap().data.name, "Dropdown1");
    assert_eq!(
        line(&editor),
        format!("Name {EMPTY} Member \u{2612} Color Green")
    );
    assert!(editor.reset_forms());
    assert_eq!(
        line(&editor),
        format!("Name {EMPTY} Member \u{2610} Color Red")
    );
    assert!(editor.undo());
    assert!(line(&editor).ends_with("Green"));
}

#[test]
fn text_fields_say_what_they_take() {
    let mut editor = editor(&[""]);
    let number = |default: &str, kind, format: &str, length| {
        FormKind::Text(FormText {
            kind,
            default: default.into(),
            format: format.into(),
            length,
        })
    };
    editor.insert_form(number("3", FormTextKind::Number, "0.00", Some(4)));
    editor.insert_text(" ");
    editor.insert_form(number("2", FormTextKind::Regular, "UPPERCASE", None));
    editor.insert_text(" ");
    editor.insert_form(number("=Text1*Text2", FormTextKind::Calculated, "", None));
    let forms = editor.document().forms(StoryId::BODY);
    for placed in forms.iter().rev() {
        let mut data = placed.data.clone();
        data.calculates = true;
        assert!(editor.set_form(placed, &data));
    }
    protect(&mut editor);
    editor.set_caret(at(0, 0));
    editor.go_to_form(true);
    editor.go_to_form(true);
    assert_eq!(line(&editor), "3.00 2 6");
    // The calculation is no stop, and no more than four characters can be typed.
    editor.go_to_form(true);
    assert_eq!(editor.form().unwrap().data.name, "Text1");
    editor.insert_text("12345");
    assert!(!editor.insert_text("6"));
    editor.go_to_form(true);
    editor.insert_text("4 or so");
    editor.go_to_form(true);
    assert_eq!(line(&editor), "1234.00 4 OR SO 4936");
}

#[test]
fn a_field_of_a_form_gets_another_name_and_default() {
    let mut editor = form();
    let placed = editor.document().forms(StoryId::BODY)[0].clone();
    let data = FormData {
        name: "Person".into(),
        status: "Your name".into(),
        kind: FormKind::Text(FormText {
            default: "Nobody".into(),
            ..FormText::default()
        }),
        ..placed.data.clone()
    };
    assert!(editor.set_form(&placed, &data));
    assert!(line(&editor).starts_with("Name Nobody Member"));
    assert!(editor.document().bookmark("Text1").is_none());
    let bookmark = editor.document().bookmark("Person").unwrap();
    assert_eq!(editor.document().text_of(&bookmark.range), "Nobody");
    assert!(editor.undo());
    assert!(editor.document().bookmark("Text1").is_some());
    // The next one gets a name that is free.
    editor.set_caret(at(0, 0));
    editor.insert_form(FormKind::Text(FormText::default()));
    assert_eq!(editor.document().forms(StoryId::BODY)[0].data.name, "Text2");
}

#[test]
fn a_formula_is_put_in_a_cell_and_changed() {
    let mut editor = editor(&[""]);
    editor.insert_table(3, 2);
    let cell = |row: usize, cell: usize| {
        Position::new(StoryId::BODY, Path::top(0).inside(row, cell, 0), 0)
    };
    for (row, number) in ["2", "3"].into_iter().enumerate() {
        editor.set_caret(cell(row, 1));
        editor.insert_text(number);
    }
    editor.set_caret(cell(2, 1));
    assert_eq!(editor.guessed_formula(), "SUM(ABOVE)");
    let mut compute = |code: &str| {
        let range = editor.set_formula(code).unwrap();
        editor.update_fields(Some(&range), FieldUpdate::All, &NoSource);
        let at = editor.selection().focus.with_offset(0);
        editor.document().paragraph(&at).unwrap().plain_text()
    };
    assert_eq!(compute("=SUM(ABOVE)"), "5");
    assert_eq!(compute("=PRODUCT(ABOVE) \\# \"0.0\""), "6.0");
    let (_, code) = editor.formula().unwrap();
    assert_eq!(code.argument(0), Some("PRODUCT(ABOVE)"));
    editor.set_caret(cell(0, 0));
    assert!(editor.formula().is_none());
    assert_eq!(editor.guessed_formula(), "");
}
