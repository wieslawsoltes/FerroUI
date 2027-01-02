//! Sources, citations and tables of authorities with their dialogs and menus.

use super::{run, settle, stage, Stage};
use crate::{WordCommand, WordFlyout};
use ferroui_word_model::{CitedSource, Contributors, SourceKind, Sources, StoryId, TextRange};

impl Stage {
    fn sources(&self) -> Sources {
        self.session.read(|editor| editor.document().sources())
    }

    /// Writes into the fields of a dialog from the one with the focus on, and accepts it.
    fn fill(&self, fields: &[&str]) {
        settle();
        for (index, field) in fields.iter().enumerate() {
            if index > 0 {
                self.keys("Tab");
            }
            self.write(field);
        }
        self.keys("Enter");
        settle();
    }

    /// The text of the document without the codes of fields.
    fn shown(&self) -> String {
        self.session.read(|editor| {
            let document = editor.document();
            let body = TextRange {
                start: document.start_of(StoryId::BODY),
                end: document.end_of(StoryId::BODY),
            };
            document.text_of(&body)
        })
    }
}

fn known() -> Sources {
    let mut sources = Sources::default();
    for (tag, name, title, year) in [
        ("Doe06", "Doe, Ann", "Small Ponds", "2006"),
        ("Roe12", "Roe, Ben", "Night Frogs", "2012"),
    ] {
        let mut source = CitedSource::new(SourceKind::Book, tag);
        source.set_contributors("Author", &Contributors::parse(name));
        source.set("Title", title);
        source.set("Year", year);
        sources.put(source);
    }
    sources
}

#[test]
fn a_new_source_is_cited_where_the_caret_is() {
    run(|| {
        let stage = stage();
        stage.write("Frogs");
        assert!(stage.run(WordCommand::SourceDialog));
        stage.fill(&["Doe, Ann", "Small Ponds", "2006", "Cork", "Green Press"]);
        stage.write(".");
        assert_eq!(stage.shown(), "Frogs (Doe, 2006).");
        let sources = stage.sources();
        assert_eq!(sources.list.len(), 1);
        assert_eq!(sources.list[0].tag(), "Doe06");
        assert_eq!(sources.list[0].get("Publisher"), Some("Green Press"));

        assert!(stage.run(WordCommand::PlaceholderDialog));
        stage.fill(&["Later"]);
        assert!(stage.shown().ends_with(" (Later)"), "{}", stage.shown());
        stage.keys("Ctrl+Z");
        assert_eq!(stage.shown(), "Frogs (Doe, 2006).");
        assert_eq!(stage.sources().list.len(), 1);
    });
}

#[test]
fn a_citation_is_changed_in_its_dialog() {
    run(|| {
        let stage = stage();
        stage.session.edit(|editor| {
            editor.set_sources(&known());
            editor.insert_citation("Doe06")
        });
        stage.keys("Left");
        assert!(stage.run(WordCommand::CitationDialog));
        // The first field is the choice of the source.
        stage.fill(&["", "12-14"]);
        assert_eq!(stage.shown(), "(Doe, 2006, pp. 12-14)");

        // The same source under another name.
        assert!(stage.run(WordCommand::SourcesDialog));
        settle();
        for _ in 0..5 {
            stage.keys("Tab");
        }
        stage.keys("Ctrl+A");
        stage.fill(&["Poe, Eve"]);
        assert_eq!(stage.sources().list[0].tag(), "Doe06");
        assert_eq!(stage.shown(), "(Poe, 2006, pp. 12-14)");
    });
}

#[test]
fn the_style_and_the_list_of_sources_come_from_menus() {
    run(|| {
        let stage = stage();
        stage.session.edit(|editor| {
            editor.set_sources(&known());
            editor.insert_citation("Roe12");
            editor.new_paragraph();
        });
        let lists = stage.editor.flyout_choices(WordFlyout::Bibliography);
        let lists = lists.expect("lists of sources");
        assert!(lists.pick(2));
        settle();
        assert!(
            stage.shown().contains("Works Cited\nDoe, A. (2006)"),
            "{}",
            stage.shown()
        );
        for flyout in [WordFlyout::Citation, WordFlyout::CitationStyle] {
            assert!(flyout.is_menu());
            assert!(stage.editor.is_flyout_enabled(flyout));
        }
    });
}

#[test]
fn marked_citations_are_listed_in_a_table_of_authorities() {
    run(|| {
        let stage = stage();
        stage.write("Smith v. Jones");
        stage.keys("Ctrl+A");
        stage.keys("Alt+Shift+I");
        stage.fill(&[""]);
        stage.keys("Ctrl+Home");
        assert!(stage.run(WordCommand::AuthoritiesDialog));
        stage.fill(&[""]);
        assert!(
            stage.shown().starts_with("Cases\nSmith v. Jones\t1\n"),
            "{}",
            stage.shown()
        );
    });
}
