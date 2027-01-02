//! Mail merge with its menus and dialogs, labels and envelopes.

use super::{run, settle, stage, Stage};
use crate::mailing::lists_in;
use crate::{WordCommand, WordFlyout, WordNumber};
use ferroui_word_model::edit::LABEL_SHEETS;
use ferroui_word_model::files::FileFormat;
use ferroui_word_model::merge::{MergeData, MergeKind};
use ferroui_word_model::{Cell, StoryId};
use std::path::Path;

const PEOPLE: &str = "Title,First Name,Last Name,Address,City,Zip,Amount\n\
                      Ms.,Ann,Doe,12 Pond Lane,Cork,T12,20\n\
                      Dr.,Ben,Roe,7 Marsh Road,Oslo,0150,5\n\
                      ,Cy,Poe,3 Short Street,Boston,02101,120\n";

impl Stage {
    pub(super) fn body(&self) -> String {
        let document = self.session.document();
        document.body().plain_text()
    }

    fn take_people(&self) {
        let list = MergeData::from_text(PEOPLE);
        assert!(self
            .session
            .set_recipients(list, Some(Path::new("/lists/people.csv"))));
        settle();
    }

    /// The last names of those who get the document, in their order.
    fn names(&self) -> Vec<String> {
        let merge = self.session.recipients().unwrap();
        let letters = 0..merge.len();
        let name = |letter| merge.value(letter, "Last Name").unwrap().to_owned();
        letters.map(name).collect()
    }

    fn open(&self, command: WordCommand) {
        assert!(self.run(command), "{command:?}");
        settle();
    }
}

#[test]
fn letters_are_looked_at_before_they_are_made() {
    run(|| {
        let stage = stage();
        stage.write("About us");
        assert!(!stage.run(WordCommand::PreviewMerge));
        stage.keys("Enter");
        stage.take_people();
        assert_eq!(stage.session.merge_kind(), Some(MergeKind::Letters));
        stage.open(WordCommand::AddressBlockDialog);
        stage.keys("Enter");
        settle();
        stage.keys("Enter");
        stage.open(WordCommand::GreetingLineDialog);
        stage.keys("Enter");
        settle();
        let names = "About us\n\u{AB}AddressBlock\u{BB}\n\u{AB}GreetingLine\u{BB}\n";
        assert_eq!(stage.body(), names);

        assert!(stage.run(WordCommand::PreviewMerge));
        let first = "About us\nMs. Ann Doe\n12 Pond Lane\nCork T12\nDear Ms. Doe,\n";
        assert_eq!(stage.body(), first);
        assert!(stage.run(WordCommand::LastRecord));
        assert!(stage
            .body()
            .contains("Cy Poe\n3 Short Street\nBoston 02101\nDear Poe,"));
        assert!(!stage.run(WordCommand::NextRecord));
        let format = stage.editor.canvas().format().unwrap();
        let record = stage.editor.number(WordNumber::MergeRecord, &format);
        assert_eq!(record, Some(3.0));
        assert!(stage.editor.set_number(WordNumber::MergeRecord, 2.0));
        assert!(stage.body().contains("Dear Dr. Roe,"));

        // What is put in while a letter is shown has its data.
        stage.keys("Enter");
        stage
            .session
            .edit_merge(|editor| editor.insert_merge_field("Amount"));
        assert!(stage.body().ends_with("\n5\n"), "{}", stage.body());
        stage.open(WordCommand::FindRecipientDialog);
        stage.write("lane");
        stage.keys("Enter");
        stage.keys("Escape");
        settle();
        assert!(stage.body().ends_with("\n20\n"), "{}", stage.body());

        // The file knows the letter and the list, but not what is in it.
        let saved = stage.session.document_for_file().settings.merge().unwrap();
        assert!(saved.shows_data);
        assert_eq!(saved.record, 0);
        assert!(stage.run(WordCommand::PreviewMerge));
        assert!(stage.body().starts_with(names.trim_end()));
        stage.session.open(stage.session.document(), None);
        assert!(stage.session.recipients().is_none());
        let path = stage.session.recipients_path();
        assert_eq!(path.as_deref(), Some(Path::new("/lists/people.csv")));
        assert!(stage.session.set_merge_kind(None));
        assert!(stage.session.recipients_path().is_none());
    });
}

#[test]
fn the_list_is_changed_in_its_dialog() {
    run(|| {
        let stage = stage();
        stage.take_people();
        stage.open(WordCommand::RecipientsDialog);
        // The first field is that of the title.
        stage.keys("Tab");
        stage.keys("Tab");
        stage.keys("Ctrl+A");
        stage.write("Zoe");
        for _ in 0..5 {
            stage.keys("Tab");
        }
        // Not this one.
        stage.keys("Space");
        stage.keys("Enter");
        settle();
        assert_eq!(stage.names(), ["Roe", "Poe"]);
        let merge = stage.session.recipients().unwrap();
        assert_eq!(merge.data.cell(0, 2), "Zoe");

        // By the amount, which has numbers.
        stage.open(WordCommand::RecipientsDialog);
        for _ in 0..8 {
            stage.keys("Tab");
        }
        for _ in 0..7 {
            stage.keys("Down");
        }
        stage.keys("Enter");
        settle();
        assert_eq!(stage.names(), ["Roe", "Poe"]);
        let rows = stage.session.recipients().unwrap();
        assert_eq!(rows.chosen, [1, 2]);

        // A list that is typed.
        stage.open(WordCommand::NewRecipientsDialog);
        stage.keys("Tab");
        stage.write("Eve");
        stage.keys("Tab");
        stage.write("Low");
        stage.keys("Enter");
        settle();
        assert_eq!(stage.names(), ["Low"]);
        assert!(stage.session.recipients_path().is_none());
    });
}

#[test]
fn rules_and_questions_are_answered_when_the_letters_are_made() {
    run(|| {
        let stage = stage();
        stage.take_people();
        stage.open(WordCommand::IfRuleDialog);
        stage.keys("Ctrl+A");
        stage.write("City");
        stage.keys("Tab");
        stage.keys("Tab");
        stage.write("Oslo");
        stage.keys("Tab");
        stage.write("Hei");
        stage.keys("Tab");
        stage.write("Hello");
        // A return is for another line here.
        stage.keys("Shift+Tab");
        stage.keys("Shift+Tab");
        stage.keys("Enter");
        settle();
        stage.write(" from ");
        stage.open(WordCommand::FillInDialog);
        stage.write("Who writes?");
        stage.keys("Tab");
        stage.write("us");
        stage.keys("Enter");
        settle();
        assert_eq!(stage.body(), "Hello from us\n");
        stage.session.saved_to(None);

        stage.open(WordCommand::MergeToDocumentDialog);
        stage.keys("Ctrl+A");
        stage.write("Eve");
        stage.keys("Enter");
        settle();
        assert_eq!(
            stage.body(),
            "Hello from Eve\nHei from Eve\nHello from Eve\n"
        );
        assert_eq!(stage.session.document().sections().len(), 3);
        assert!(stage.session.merge_kind().is_none());
    });
}

#[test]
fn labels_and_envelopes_are_made_of_the_address() {
    run(|| {
        let stage = stage();
        for line in ["Ann Doe", "12 Pond Lane", "Cork", "", "Dear Ann,"] {
            stage.write(line);
            stage.keys("Enter");
        }
        stage.open(WordCommand::EnvelopeDialog);
        stage.keys("Tab");
        stage.write("Ben Roe");
        // The lines of the address can have returns; the size cannot.
        stage.keys("Tab");
        stage.keys("Enter");
        settle();
        assert!(
            stage
                .body()
                .starts_with("Ann Doe\n12 Pond Lane\nCork\nBen Roe\nAnn Doe\n"),
            "{}",
            stage.body()
        );
        assert_eq!(stage.session.document().sections().len(), 2);

        stage.take_people();
        stage.session.set_merge_kind(Some(MergeKind::Labels));
        stage.session.saved_to(None);
        stage.open(WordCommand::LabelDialog);
        stage.keys("Enter");
        settle();
        let document = stage.session.document();
        let table = document.body().blocks[0].table().unwrap();
        assert_eq!(table.rows.len(), LABEL_SHEETS[0].rows);
        assert_eq!(stage.session.merge_kind(), Some(MergeKind::Labels));
        assert!(stage.run(WordCommand::PreviewMerge));
        let document = stage.session.document();
        let table = document.body().blocks[0].table().unwrap();
        let text = |cell: &Cell| {
            let paragraph = cell.blocks[0].paragraph().unwrap();
            paragraph.plain_text()
        };
        assert!(text(&table.rows[0].cells[0]).contains("Ms. Ann Doe"));
        assert!(text(&table.rows[0].cells[2]).contains("Dr. Ben Roe"));
        assert!(text(&table.rows[0].cells[4]).contains("Cy Poe"));
        assert_eq!(text(&table.rows[1].cells[0]), "");
    });
}

#[test]
fn lists_are_read_from_texts_documents_and_workbooks() {
    let plain = lists_in(PEOPLE.as_bytes(), "people.csv").unwrap();
    assert_eq!(plain[0].1.rows.len(), 3);
    let mut editor = ferroui_word_model::edit::Editor::new(ferroui_word_model::Document::blank());
    editor.insert_table(2, 2);
    for (row, texts) in [["Name", "City"], ["Ann", "Cork"]].iter().enumerate() {
        for (column, text) in texts.iter().enumerate() {
            let path = ferroui_word_model::Path::top(0).inside(row, column, 0);
            editor.set_caret(ferroui_word_model::Position::new(StoryId::BODY, path, 0));
            editor.insert_text(text);
        }
    }
    let data = FileFormat::default().write(editor.document()).unwrap();
    let table = lists_in(&data, "people.docx").unwrap();
    assert_eq!(table[0].1.columns, ["Name", "City"]);
    assert_eq!(table[0].1.rows, [["Ann", "Cork"]]);

    let book =
        ferroui_spreadsheet_xlsx::csv::read_csv(PEOPLE.as_bytes(), "People", Default::default());
    let data = ferroui_spreadsheet_xlsx::write(&book, &Default::default()).unwrap();
    let sheet = lists_in(&data, "people.xlsx").unwrap();
    assert_eq!(sheet[0].0, "People");
    assert_eq!(sheet[0].1.rows[2][6], "120");
    assert!(lists_in(b"only this", "people.txt").is_err());
}

#[test]
fn the_menus_follow_the_merge() {
    run(|| {
        let stage = stage();
        let kinds = [
            WordFlyout::StartMerge,
            WordFlyout::Recipients,
            WordFlyout::MergeFields,
            WordFlyout::MergeRules,
        ];
        for flyout in kinds {
            assert!(flyout.is_menu());
            assert!(stage.editor.is_flyout_enabled(flyout));
        }
        assert!(!stage.editor.is_flyout_enabled(WordFlyout::FinishMerge));
        stage.take_people();
        assert!(stage.editor.is_flyout_enabled(WordFlyout::FinishMerge));
        assert!(stage.run(WordCommand::HighlightMergeFields));
        assert!(stage.session.highlights_merge_fields());
    });
}
