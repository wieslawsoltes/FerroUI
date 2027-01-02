//! The result of a comparison, and the dialog for it.

use super::{run, settle, stage};
use crate::{WordCommand, WordPane};
use ferroui_base::input::{Key, PhysicalKey, RawInputModifiers};
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_word_model::edit::{ChangeKind, CompareSettings};
use ferroui_word_model::{Document, StoryId};

#[test]
fn a_comparison_is_shown_with_the_list_of_its_changes() {
    run(|| {
        let stage = stage();
        stage.window.key_text_input("One old line");
        settle();
        let old = stage.session.document();
        stage.editor.run(WordCommand::SelectAll);
        stage.window.key_text_input("One new line");
        settle();
        let new = stage.session.document();
        // The dialog does nothing without the other version.
        for command in [WordCommand::CompareDialog, WordCommand::CombineDialog] {
            assert!(stage.editor.run(command));
            settle();
            assert!(stage.editor.has_dialog());
            let press = |key| {
                let none = RawInputModifiers::NONE;
                stage.window.key_press(key, none, PhysicalKey::None, None);
                settle();
            };
            press(Key::Enter);
            assert!(stage.editor.has_dialog());
            press(Key::Escape);
            assert!(!stage.editor.has_dialog());
        }
        stage.session.saved_to(None);
        let result = Document::compare(&old, &new, &CompareSettings::default());
        assert!(stage.editor.show_changes(result));
        settle();
        let changes = stage.session.document().changes(StoryId::BODY);
        let kinds: Vec<_> = changes.iter().map(|change| change.kind).collect();
        assert_eq!(kinds, [ChangeKind::Deleted, ChangeKind::Inserted]);
        let view = stage.session.view_options();
        assert!(view.is_pane_open(WordPane::Changes));
        stage.window.close();
    });
}
