//! The dialogs for Asian typography.

use super::{run, settle, stage, Stage};
use crate::WordCommand as C;
use ferroui_word_model::edit::Enclosure;

impl Stage {
    /// Opens a dialog, presses keys in it and accepts it.
    pub(super) fn answer(&self, dialog: C, keys: &[&str]) {
        assert!(self.run(dialog), "{dialog:?} opens");
        settle();
        for key in keys {
            match key.len() {
                1 => self.write(key),
                _ => self.keys(key),
            }
        }
        self.keys("Enter");
        settle();
        assert!(!self.editor.has_dialog(), "{dialog:?} is closed");
    }
}

#[test]
fn small_text_is_typed_over_characters() {
    run(|| {
        let stage = stage();
        stage.write("See \u{6F22}\u{5B57}");
        stage.keys("Ctrl+Shift+Left");
        stage.keys("Shift+Left");
        stage.answer(C::PhoneticDialog, &["k", "a", "n", "Tab", "j", "i"]);
        let guide = stage.session.ask(|editor| editor.phonetic_guide()).unwrap();
        let words: Vec<&str> = guide.words.iter().map(|word| &*word.guide).collect();
        assert_eq!(words, ["kan", "ji"]);
        assert_eq!(stage.text(0), "See ##");
        stage.keys("Ctrl+Z");
        assert_eq!(stage.text(0), "See \u{6F22}\u{5B57}");
        // Without words there is only a note that says so.
        stage.keys("Ctrl+End");
        stage.keys("Enter");
        assert!(stage.run(C::PhoneticDialog));
        settle();
        stage.keys("Escape");
        settle();
        assert!(!stage.editor.has_dialog());
    });
}

#[test]
fn characters_are_enclosed_combined_and_fitted() {
    run(|| {
        let stage = stage();
        stage.write("Take 12 of these");
        stage.keys("Home");
        stage.keys("Ctrl+Right");
        stage.keys("Ctrl+Shift+Right");
        stage.answer(C::EncloseDialog, &[]);
        let enclosed = stage.session.read(|editor| editor.enclosed_text()).unwrap();
        assert_eq!(
            (&*enclosed.text, enclosed.enclosure),
            ("12", Enclosure::Circle)
        );
        stage.keys("End");
        stage.keys("Ctrl+Shift+Left");
        stage.answer(C::CombineCharactersDialog, &["a", "b", "c"]);
        let combined = stage.session.ask(|editor| editor.combined_text()).unwrap();
        assert_eq!(combined.text, "abc");
        // Two lines, text that is level, and both taken away again.
        stage.keys("Home");
        stage.keys("Ctrl+Shift+Right");
        let layout = |stage: &Stage| stage.session.ask(|editor| editor.east_asian_layout());
        stage.answer(C::TwoLinesDialog, &["Down"]);
        let brackets = layout(&stage).and_then(|layout| layout.combine_brackets);
        assert_eq!(brackets.as_deref(), Some("round"));
        stage.answer(C::LevelTextDialog, &[]);
        assert!(layout(&stage).is_some_and(|layout| layout.vertical && !layout.combine));
        stage.keys("Ctrl+Z");
        stage.keys("Ctrl+Z");
        assert_eq!(layout(&stage), None);
        let width = stage.session.selected_width().unwrap();
        stage.answer(C::FitTextDialog, &["2"]);
        let wide = stage.session.read(|editor| editor.fit_width());
        assert!(wide.is_some_and(|wide| f64::from(wide) > width));
        settle();
        let now = stage.session.selected_width().unwrap();
        assert!((now - f64::from(wide.unwrap())).abs() < 30.0, "{now}");
    });
}
