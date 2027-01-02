//! Fields of forms: what they are, and filling them in.

use super::{run, settle, stage, Stage};
use crate::WordCommand as C;
use ferroui_base::Point;
use ferroui_word_model::edit::PlacedForm;
use ferroui_word_model::{FormKind, FormTextKind, Protection, ProtectionKind, StoryId};

impl Stage {
    fn forms(&self) -> Vec<PlacedForm> {
        self.session
            .read(|editor| editor.document().forms(StoryId::BODY))
    }

    /// The first paragraph as it is read.
    fn line(&self) -> String {
        let body = self.session.read(|editor| editor.document().body().clone());
        body.blocks[0].paragraph().unwrap().plain_text()
    }

    /// Clicks on a field, a quarter of its width from its left side.
    fn click_form(&self, index: usize) {
        let range = self.forms()[index].field.range();
        let patches = self
            .session
            .locate(|_, locator| locator.selection(0, &range));
        let area = patches[0].bounds();
        let at = Point::new(area.x + area.width / 4.0, area.center().y);
        self.click(self.on_page(at));
    }

    fn protect_form(&self) {
        let protection = Protection {
            kind: Some(ProtectionKind::Forms),
            enforced: true,
            ..Protection::default()
        };
        self.session
            .edit(|editor| editor.change_settings(|settings| settings.set_protection(&protection)));
        settle();
    }
}

#[test]
fn a_form_is_made_and_filled_in() {
    run(|| {
        let stage = stage();
        stage.write("Name ");
        assert!(stage.run(C::TextFormField));
        stage.write(" here ");
        assert!(stage.run(C::CheckBoxFormField));
        stage.write(" so ");
        assert!(stage.run(C::DropDownFormField));
        settle();
        // The field with the caret behind it is selected by a click on it.
        stage.click_form(2);
        // The first item is added with the button, the last one with the dialog.
        let keys = [
            "R",
            "e",
            "d",
            "Tab",
            "Space",
            "Shift+Tab",
            "B",
            "l",
            "u",
            "e",
        ];
        stage.answer(C::FormFieldDialog, &keys);
        let FormKind::List(list) = &stage.forms()[2].data.kind else {
            panic!("it is a list");
        };
        assert_eq!(list.items, ["Red", "Blue"]);

        stage.protect_form();
        stage.click_form(1);
        let is_ticked = |stage: &Stage| match &stage.forms()[1].data.kind {
            FormKind::Check(check) => check.is_checked(),
            _ => panic!("it is a check box"),
        };
        assert!(is_ticked(&stage));
        stage.write(" ");
        assert!(!is_ticked(&stage));
        // The list opens, and its second item is chosen.
        stage.keys("Tab");
        stage.keys("F4");
        settle();
        for key in ["Down", "Down", "Enter"] {
            stage.keys(key);
        }
        settle();
        assert!(stage.line().ends_with(" so Blue"), "{}", stage.line());
        stage.keys("Tab");
        stage.write("Ada");
        stage.keys("Tab");
        assert!(stage.line().starts_with("Name Ada here"));
        // Nothing else can be written.
        stage.session.edit(|editor| {
            let end = editor.document().end_of(StoryId::BODY);
            editor.set_caret(end);
        });
        stage.write("x");
        assert!(stage.line().ends_with(" so Blue"));
    });
}

#[test]
fn a_field_changes_what_it_takes() {
    run(|| {
        let stage = stage();
        stage.run(C::TextFormField);
        settle();
        stage.click_form(0);
        // The second kind is a number; the length is two fields further on.
        stage.answer(C::FormFieldDialog, &["Down", "Tab", "1", "2", "Tab", "4"]);
        let data = stage.forms()[0].data.clone();
        let FormKind::Text(text) = data.kind else {
            panic!("it is text");
        };
        assert_eq!(text.kind, FormTextKind::Number);
        assert_eq!((&*text.default, text.length), ("12", Some(4)));
        assert_eq!(stage.line(), "12");
    });
}

#[test]
fn a_formula_adds_the_cells_above() {
    run(|| {
        let stage = stage();
        stage.session.edit(|editor| editor.insert_table(3, 1));
        for key in ["2", "Down", "5", "Down"] {
            match key.len() {
                1 => stage.write(key),
                _ => stage.keys(key),
            }
        }
        stage.answer(C::FormulaDialog, &[]);
        let sum = stage.session.read(|editor| {
            let at = editor.selection().focus.clone();
            editor.document().paragraph(&at).unwrap().plain_text()
        });
        assert_eq!(sum, "7");
    });
}
