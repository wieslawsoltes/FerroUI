//! Dialogs: their fields show what is there, and only those that were changed change anything.

use super::{run, settle, stage, Stage};
use crate::WordCommand as C;
use ferroui_word_model::edit::{Editor, GradientDirection, PageFill};
use ferroui_word_model::{docx, Color, RunProps, StyleKind, TablePart};

impl Stage {
    fn file(&self) -> Vec<u8> {
        docx::write_bytes(&self.session.document(), Default::default()).unwrap()
    }

    /// Opens dialogs and closes them with their first button. Nothing may change by that.
    fn accept_untouched(&self, dialogs: &[C]) {
        for dialog in dialogs {
            let before = self.file();
            assert!(self.run(*dialog), "{dialog:?} opens");
            settle();
            self.keys("Enter");
            settle();
            assert!(self.file() == before, "{dialog:?} changed the document");
        }
    }
}

const TEXT: [C; 15] = [
    C::FontDialog,
    C::ParagraphDialog,
    C::TabsDialog,
    C::PageSetupDialog,
    C::ColumnsDialog,
    C::LineNumbersDialog,
    C::PageNumberDialog,
    C::PageBordersDialog,
    C::BordersDialog,
    C::WatermarkDialog,
    C::PageColorDialog,
    C::LanguageDialog,
    C::PropertiesDialog,
    C::OptionsDialog,
    C::DropCapDialog,
];

#[test]
fn dialogs_without_a_change_leave_the_text_as_it_is() {
    run(|| {
        let stage = stage();
        stage.write("Some words of a text");
        stage.accept_untouched(&TEXT);
        stage.run(C::Bold);
        stage.write(" that are bold");
        stage.keys("Enter");
        stage.run(C::AlignCenter);
        stage.run(C::Numbering);
        stage.write("One");
        // Text with more than one format, in paragraphs with more than one.
        stage.keys("Ctrl+A");
        stage.accept_untouched(&TEXT);
    });
}

#[test]
fn dialogs_without_a_change_leave_tables_and_pictures_as_they_are() {
    run(|| {
        let stage = stage();
        stage.session.edit(|editor| editor.insert_table(3, 3));
        stage.run(C::Bold);
        stage.write("Cell");
        let dialogs = [
            C::TableDialog,
            C::BordersDialog,
            C::ModifyTableStyleDialog,
            C::PageSetupDialog,
            C::ParagraphDialog,
            C::AltTextDialog,
        ];
        stage.accept_untouched(&dialogs[..5]);
        stage.run(C::SelectTable);
        stage.accept_untouched(&dialogs[..5]);
        stage.keys("Ctrl+End");
        let data = super::charts::POINT.to_vec().into();
        assert!(
            stage.session.insert_picture(data, "dot"),
            "the picture goes into the text"
        );
        settle();
        stage.accept_untouched(&[C::ObjectDialog, C::AltTextDialog]);
    });
}

#[test]
fn pages_get_a_gradient_and_a_pattern() {
    run(|| {
        let stage = stage();
        let fill = |stage: &Stage| stage.session.read(|editor| editor.document().page_fill());
        assert!(stage.run(C::PageColorDialog));
        // No fill, one color, and then a gradient.
        stage.keys("Down");
        stage.keys("Down");
        stage.keys("Enter");
        settle();
        let Some(PageFill::Gradient(gradient)) = fill(&stage) else {
            panic!("the page has a gradient");
        };
        assert_eq!(gradient.direction, GradientDirection::Horizontal);
        assert_eq!(gradient.colors.len(), 2);
        // The dialog shows it again, and a pattern takes its place.
        stage.accept_untouched(&[C::PageColorDialog]);
        assert!(stage.run(C::PageColorDialog));
        stage.keys("Down");
        stage.keys("Enter");
        settle();
        assert!(matches!(fill(&stage), Some(PageFill::Pattern(_))));
        stage.accept_untouched(&[C::PageColorDialog]);
        stage.keys("Ctrl+Z");
        stage.keys("Ctrl+Z");
        assert_eq!(fill(&stage), None);
    });
}

#[test]
fn a_table_gets_a_style_of_its_own() {
    run(|| {
        let stage = stage();
        stage.session.edit(|editor| editor.insert_table(3, 3));
        settle();
        assert!(stage.run(C::NewTableStyleDialog));
        stage.keys("Ctrl+A");
        stage.write("Ledger");
        // To the parts, and from the whole table to the header row.
        stage.keys("Tab");
        stage.keys("Tab");
        stage.keys("Down");
        // Over the sizes of the bands, the font and its size to the check for bold letters.
        for _ in 0..5 {
            stage.keys("Tab");
        }
        stage.keys("Space");
        stage.keys("Enter");
        settle();
        let document = stage.session.document();
        let style = document.styles.by_name("Ledger").unwrap().clone();
        assert_eq!(style.kind, StyleKind::Table);
        let head = style.part(TablePart::FirstRow).unwrap();
        assert_eq!(head.run.bold, Some(true));
        assert_eq!(style.props.run.bold, None);
        let now = stage
            .session
            .read(|editor| editor.table_props().unwrap().style.clone());
        assert_eq!(now, Some(style.id.clone()));
        stage.accept_untouched(&[C::ModifyTableStyleDialog]);
    });
}

#[test]
fn a_new_style_can_be_for_letters_or_for_both() {
    run(|| {
        let stage = stage();
        stage.write("Words");
        for (name, downs) in [("Mark", 1), ("Both", 2)] {
            stage.keys("Ctrl+A");
            assert!(stage.run(C::NewStyleDialog));
            stage.keys("Ctrl+A");
            stage.write(name);
            stage.keys("Tab");
            for _ in 0..downs {
                stage.keys("Down");
            }
            stage.keys("Enter");
            settle();
        }
        let document = stage.session.document();
        let mark = document.styles.by_name("Mark").unwrap();
        assert_eq!(mark.kind, StyleKind::Character);
        assert!(mark.next.is_none());
        let both = document.styles.by_name("Both").unwrap();
        let twin = document.styles.by_name("Both Char").unwrap();
        assert_eq!(
            (both.kind, twin.kind),
            (StyleKind::Paragraph, StyleKind::Character)
        );
        assert_eq!(both.link.as_ref(), Some(&twin.id));
        assert_eq!(twin.link.as_ref(), Some(&both.id));
        // What the paragraph style gets, its characters get too.
        stage.session.edit(|editor: &mut Editor| {
            let mut style = (**editor.document().styles.by_name("Both").unwrap()).clone();
            std::sync::Arc::make_mut(&mut style.props.run).color = Some(Color::Rgb([1, 2, 3]));
            editor.put_style(style)
        });
        let document = stage.session.document();
        let twin = document.styles.by_name("Both Char").unwrap();
        assert_eq!(twin.props.run.color, Some(Color::Rgb([1, 2, 3])));
    });
}

#[test]
fn a_date_is_put_in_the_language_of_the_text() {
    run(|| {
        let stage = stage();
        let language = RunProps {
            language: Some("de-DE".into()),
            ..RunProps::default()
        };
        stage.session.edit(|editor| editor.format_text(&language));
        stage.write("Heute ist ");
        assert!(stage.run(C::DateDialog));
        settle();
        stage.keys("Down");
        stage.keys("Enter");
        settle();
        let days = [
            "Montag, ",
            "Dienstag, ",
            "Mittwoch, ",
            "Donnerstag, ",
            "Freitag, ",
            "Samstag, ",
            "Sonntag, ",
        ];
        let text = stage.text(0);
        let date = text.strip_prefix("Heute ist ").unwrap();
        assert!(days.iter().any(|day| date.starts_with(day)), "{text}");
    });
}
