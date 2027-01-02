//! Mail merge: letters, labels, lists and envelopes.

use super::*;
use crate::docx::{read_bytes, write_bytes, SaveOptions};
use crate::merge::*;

fn people() -> Merge {
    Merge::new(MergeData::from_text(
        "First Name,Last Name,City,Amount,Since,Note\n\
         Ann,Doe,New York,1234.5,5/3/2021,\n\
         Ben,Roe,Oslo,20,12/24/2022,Late\n\
         Cy,Poe,Cork,7,1/2/2023,\n",
    ))
}

fn codes(editor: &Editor) -> Vec<String> {
    let body = editor.document().body();
    let fields = body.fields(StoryId::BODY).into_iter();
    fields.map(|field| body.parsed_code(&field).name).collect()
}

/// A letter with a field for each line of it.
fn letter() -> Editor {
    let mut editor = editor(&["Dear ", "You owe ", "", "Bye"]);
    editor.set_caret(at(0, 5));
    assert!(editor.insert_merge_field("First Name"));
    editor.insert_text(" ");
    assert!(editor.insert_merge_field("Last Name"));
    editor.set_caret(at(1, 8));
    editor.insert_named_field("MERGEFIELD Amount \\# \"$#,##0.00\" \\b \"(\" \\f \")\"");
    editor.insert_text(" since ");
    editor.insert_named_field("MERGEFIELD Since \\@ \"MMMM d, yyyy\"");
    editor.set_caret(at(2, 0));
    editor.insert_merge_field("Note");
    editor
}

fn merged(editor: &Editor, kind: MergeKind, merge: &Merge) -> Editor {
    let letters = 0..merge.len();
    Editor::new(editor.document().merged(kind, merge, letters, &NoSource))
}

#[test]
fn the_fields_show_a_letter_or_their_names() {
    let mut editor = letter();
    let names = "Dear \u{AB}First Name\u{BB} \u{AB}Last Name\u{BB}\n\
                 You owe \u{AB}Amount\u{BB} since \u{AB}Since\u{BB}\n\u{AB}Note\u{BB}\nBye\n";
    assert_eq!(text(&editor), names);
    let merge = people();
    assert!(editor.show_letter(Some((&merge, 0)), &NoSource));
    let first = "Dear Ann Doe\nYou owe ($1,234.50) since May 3, 2021\n\nBye\n";
    assert_eq!(text(&editor), first);
    assert!(editor.show_letter(Some((&merge, 1)), &NoSource));
    assert!(
        text(&editor).starts_with("Dear Ben Roe\nYou owe ($20.00) since December 24, 2022\nLate")
    );
    // All that was looked at is one step.
    assert!(editor.undo());
    assert_eq!(text(&editor), names);
    editor.redo();
    assert!(editor.show_letter(None, &NoSource));
    assert_eq!(text(&editor), names);
    assert!(editor.document().has_merge_fields());
    let columns = editor.document().merge_columns();
    assert_eq!(
        columns,
        ["First_Name", "Last_Name", "Amount", "Since", "Note"]
    );
}

#[test]
fn each_record_gets_a_letter_with_pages_of_its_own() {
    let mut editor = letter();
    editor.set_caret(at(3, 3));
    let note = editor.insert_note(false, None).unwrap();
    editor.set_caret(editor.document().end_of(note));
    editor.insert_text("About ");
    editor.insert_merge_field("City");
    let whole = merged(&editor, MergeKind::Letters, &people());
    assert!(codes(&whole).is_empty());
    let body = text(&whole);
    assert!(body.starts_with("Dear Ann Doe\nYou owe ($1,234.50) since May 3, 2021\nBye"));
    assert!(body.contains("\nDear Ben Roe\nYou owe ($20.00) since December 24, 2022\nLate\nBye"));
    let document = whole.document();
    let sections = document.sections();
    assert_eq!(sections.len(), 3);
    for (_, section) in &sections {
        let start = section.page_numbers.as_ref().and_then(|own| own.start);
        assert_eq!(start, Some(1));
    }
    let notes: Vec<String> = document
        .footnotes
        .iter()
        .filter(|note| note.separator.is_none())
        .map(|note| document.story(note.story).unwrap().plain_text())
        .collect();
    assert_eq!(notes.len(), 3, "{notes:?}");
    assert!(notes[1].contains("About Oslo"), "{notes:?}");

    let bytes = write_bytes(document, SaveOptions::default()).unwrap();
    let again = Editor::new(read_bytes(bytes).unwrap());
    assert_eq!(text(&again), body);
    assert_eq!(again.document().sections().len(), 3);
}

#[test]
fn rules_choose_texts_and_leave_letters_out() {
    let mut editor = editor(&["", "Hello ", "In ", ""]);
    editor.set_caret(at(0, 0));
    assert!(editor.insert_merge_rule("SKIPIF", "City", "=", "Cork", None));
    editor.set_caret(at(1, 6));
    editor.insert_named_field("FILLIN \"Which word?\" \\d \"friend\"");
    editor.set_caret(at(2, 3));
    let texts = Some(["the \"big\" city", "a town"]);
    assert!(editor.insert_merge_rule("IF", "City", "=", "New York", texts));
    editor.set_caret(at(3, 0));
    editor.insert_named_field("MERGEREC");
    editor.insert_text("/");
    editor.insert_named_field("MERGESEQ");
    let questions = editor.document().merge_questions();
    assert_eq!(questions[0].text, "Which word?");
    assert_eq!(questions[0].usual, "friend");

    let mut merge = people();
    merge.answers = vec![("Which word?".into(), "world".into())];
    merge.chosen = vec![2, 1, 0];
    let whole = merged(&editor, MergeKind::Letters, &merge);
    assert_eq!(
        text(&whole),
        "Hello world\nIn a town\n2/1\nHello world\nIn the \"big\" city\n1/2\n"
    );
}

#[test]
fn a_directory_is_one_list() {
    let mut editor = editor(&["", ""]);
    editor.set_caret(at(0, 0));
    editor.insert_merge_field("Last Name");
    editor.insert_text(": ");
    editor.insert_merge_field("City");
    editor.toggle_list(&AbstractList::numbers(NumberFormat::Decimal, "%1."));
    editor.set_caret(at(1, 0));
    editor.insert_merge_field("Note");
    let whole = merged(&editor, MergeKind::Directory, &people());
    assert_eq!(text(&whole), "Doe: New York\nRoe: Oslo\nLate\nPoe: Cork\n");
    assert_eq!(whole.document().sections().len(), 1);
    // The numbers of a list go on, and those of letters begin anew.
    let list = |editor: &Editor, block: usize| top(editor, block).props.list.unwrap().list;
    assert_eq!(list(&whole, 0), list(&whole, 1));
    let whole = merged(&editor, MergeKind::Letters, &people());
    assert_ne!(list(&whole, 0), list(&whole, 1));
}

#[test]
fn many_letters_are_made_at_once() {
    let mut editor = letter();
    editor.open_header(0, false, PageKind::Default);
    editor.insert_text("The same for all");
    let mut merge = people();
    merge.chosen = (0..2000).map(|index| index % 3).collect();
    let start = std::time::Instant::now();
    let whole = merged(&editor, MergeKind::Letters, &merge);
    assert!(start.elapsed().as_secs() < 20);
    let sections = whole.document().sections();
    assert_eq!(sections.len(), 2000);
    let header = |index: usize| sections[index].1.headers.as_ref().unwrap()[0].story;
    assert_eq!(header(0), header(1999));
}

#[test]
fn labels_go_through_the_records() {
    let sheet = &LABEL_SHEETS[4];
    let mut editor = Editor::new(sheet.document("", false));
    let first = Position::new(StoryId::BODY, editor.document().body().first(), 0);
    editor.set_caret(first);
    editor.insert_merge_field("Last Name");
    editor.insert_text("\n");
    editor.insert_merge_field("Note");
    assert!(editor.spread_labels());
    let fields = codes(&editor);
    let count = |name: &str| fields.iter().filter(|own| *own == name).count();
    assert_eq!((count("NEXT"), count("MERGEFIELD")), (5, 12));

    let whole = merged(&editor, MergeKind::Labels, &people());
    let shown = cells(&whole, 0);
    assert_eq!(shown[0], ["Doe", "", "Roe\nLate"]);
    assert_eq!(shown[1], ["Poe", "", ""]);
    assert_eq!(whole.document().sections().len(), 1);
    // More records than labels need another sheet.
    let mut many = people();
    many.chosen = (0..8).map(|index| index % 3).collect();
    let whole = merged(&editor, MergeKind::Labels, &many);
    assert_eq!(whole.document().sections().len(), 2);
    assert_eq!(cells(&whole, 2)[0][0], "Doe");
}

#[test]
fn an_address_has_lines_and_a_greeting_has_a_name() {
    let mut editor = editor(&["", ""]);
    let format = AddressFormat {
        country: CountryLine::Unless("USA".into()),
        ..AddressFormat::default()
    };
    editor.set_caret(at(0, 0));
    assert!(editor.insert_named_field(&format.to_code()));
    editor.set_caret(at(1, 0));
    assert!(editor.insert_named_field(&GreetingFormat::default().to_code()));
    let merge = Merge::new(MergeData::from_text(
        "Title;First;Last;Company;Address;City;State;Zip;Country\n\
         Ms.;Ann;Doe;Night Frogs;12 Pond Lane;Boston;MA;02101;USA\n\
         Dr.;Ben;Roe;;7 Marsh Road;Oslo;;0150;Norway\n\
         ;;;;1 Short Street;Cork;;;Ireland\n",
    ));
    let bytes = write_bytes(editor.document(), SaveOptions::default()).unwrap();
    for document in [editor.document().clone(), read_bytes(bytes).unwrap()] {
        let whole = merged(&Editor::new(document), MergeKind::Letters, &merge);
        assert_eq!(
            text(&whole),
            "Ms. Ann Doe\nNight Frogs\n12 Pond Lane\nBoston, MA 02101\nDear Ms. Doe,\n\
             Dr. Ben Roe\n7 Marsh Road\nOslo 0150\nNorway\nDear Dr. Roe,\n\
             1 Short Street\nCork\nIreland\nDear Sir or Madam,\n"
        );
    }
}

#[test]
fn a_document_remembers_its_merge() {
    let mut editor = letter();
    let merge = people();
    let settings = MergeSettings {
        kind: MergeKind::Email,
        source: Some("/home/ann/my list.csv".into()),
        parts: merge.parts.clone(),
        keeps_blank_lines: true,
        record: 2,
        shows_data: true,
    };
    editor.change_settings(|own| own.set_merge(Some(&settings), Some(&merge.data)));
    let bytes = write_bytes(editor.document(), SaveOptions::default()).unwrap();
    let again = read_bytes(bytes).unwrap();
    assert_eq!(again.settings.merge(), Some(settings.clone()));
    // Once more, from a file that has it.
    let mut editor = Editor::new(again);
    let other = MergeSettings {
        source: Some("C:\\Lists\\people.xlsx".into()),
        ..settings
    };
    editor.change_settings(|own| own.set_merge(Some(&other), Some(&merge.data)));
    let bytes = write_bytes(editor.document(), SaveOptions::default()).unwrap();
    let again = read_bytes(bytes).unwrap();
    assert_eq!(again.settings.merge(), Some(other));
    let package = again.package();
    let uri = "/word/settings.xml";
    assert_eq!(package.rels(uri).iter().count(), 1);
    assert!(merged(&editor, MergeKind::Letters, &merge)
        .document()
        .settings
        .merge()
        .is_none());
}

#[test]
fn an_envelope_comes_before_the_letter() {
    let mut editor = editor(&["Dear Ann", "Bye"]);
    let mut envelope = Envelope {
        size: ENVELOPES[0],
        address: "Ann Doe\n1 Long Road\nCork".into(),
        sender: "Ben Roe\nOslo".into(),
    };
    assert!(editor.add_envelope(&envelope));
    assert_eq!(
        text(&editor),
        "Ann Doe\n1 Long Road\nCork\nBen Roe\nOslo\nDear Ann\nBye\n"
    );
    let size = editor.document().section_at(0).page_size.unwrap();
    assert!(size.width > size.height);
    // Another one takes its place.
    envelope.address = "Cy Poe".into();
    assert!(editor.add_envelope(&envelope));
    assert_eq!(text(&editor), "Cy Poe\nBen Roe\nOslo\nDear Ann\nBye\n");
    assert_eq!(editor.document().sections().len(), 2);
    assert!(editor.undo());
    assert!(editor.undo());
    assert_eq!(text(&editor), "Dear Ann\nBye\n");
    assert_eq!(envelope.document().sections().len(), 1);
}

#[test]
fn the_caret_stays_behind_a_field_that_shows_more() {
    let mut editor = editor(&["x"]);
    editor.set_caret(at(0, 0));
    assert!(editor.insert_merge_field("Name"));
    let merge = Merge::new(MergeData::from_text("Name\nA much longer name\nB\n"));
    let behind = |editor: &Editor| {
        let caret = editor.selection().focus.clone();
        let end = editor.document().end_of(StoryId::BODY);
        let rest = TextRange { start: caret, end };
        editor.document().text_of(&rest)
    };
    assert_eq!(behind(&editor), "x");
    for letter in [0, 1, 0] {
        editor.show_letter(Some((&merge, letter)), &NoSource);
        assert_eq!(behind(&editor), "x", "{letter}");
    }
    editor.show_letter(None, &NoSource);
    assert_eq!(behind(&editor), "x");
}
