//! The pane with what is hard to use for someone, and the dialog with what is personal.

use super::{run, settle, stage, Stage};
use crate::panes::WordPane;
use crate::WordCommand as C;
use ferroui_base::{ObjectType, Point, Ref};
use ferroui_controls::{Button, TextBox};
use ferroui_word_model::edit::{IssueKind, Personal};
use ferroui_word_model::RunProps;

impl Stage {
    /// The parts of a kind that are seen in an open pane.
    pub(super) fn in_pane<T: ObjectType>(&self, pane: WordPane) -> Vec<Ref<T>> {
        let pane = self.editor.pane(pane).expect("the pane is open");
        let parts = pane.view.get_visual_descendants();
        let parts = parts.filter(|part| part.is_effectively_visible());
        parts.filter_map(|part| part.downcast().ok()).collect()
    }

    /// Clicks a button of an open pane.
    pub(super) fn click_in_pane(&self, pane: WordPane, name: &str) {
        let button = self
            .in_pane::<Button>(pane)
            .into_iter()
            .find(|button| {
                let content = button.content();
                let content = content.as_ref().and_then(|it| it.downcast_ref::<String>());
                content.is_some_and(|content| content == name)
            })
            .unwrap_or_else(|| panic!("the pane has {name}"));
        let bounds = button.bounds();
        let middle = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let at = button.translate_point(middle, &self.window);
        self.click(at.expect("the pane is in the window"));
        settle();
    }

    fn issues(&self) -> Vec<IssueKind> {
        let issues = self.session.ask(|editor| editor.accessibility_issues());
        issues.iter().map(|issue| issue.kind).collect()
    }
}

#[test]
fn issues_are_chosen_and_mended_in_the_pane() {
    run(|| {
        let stage = stage();
        let data = super::charts::POINT.to_vec().into();
        assert!(stage.session.insert_picture(data, "dot"));
        settle();
        assert!(stage.run(C::AccessibilityPane));
        settle();
        assert_eq!(
            stage.issues(),
            [IssueKind::NoDescription, IssueKind::NoTitle]
        );
        stage.keys("Space");
        settle();
        let input = || {
            let inputs = stage.in_pane::<TextBox>(WordPane::Accessibility);
            inputs.first().expect("a text is asked for").clone()
        };
        // Nothing is done without a text.
        stage.click_in_pane(WordPane::Accessibility, "Save Description");
        assert_eq!(stage.issues().len(), 2);
        input().set_text(Some("A dot"));
        stage.click_in_pane(WordPane::Accessibility, "Save Description");
        assert_eq!(stage.issues(), [IssueKind::NoTitle]);
        // The next one is chosen then.
        input().set_text(Some("Dots"));
        stage.click_in_pane(WordPane::Accessibility, "Save Title");
        assert_eq!(stage.issues(), []);
        assert_eq!(stage.session.document().core.title.as_deref(), Some("Dots"));
        stage.keys("Ctrl+Z");
        settle();
        assert_eq!(stage.issues(), [IssueKind::NoTitle]);
    });
}

#[test]
fn what_is_chosen_in_the_dialog_is_removed_in_one_step() {
    run(|| {
        let stage = stage();
        stage.write("Seen ");
        let hidden = RunProps {
            vanish: Some(true),
            ..RunProps::default()
        };
        stage.session.edit(|editor| {
            editor.format_text(&hidden);
            editor.insert_text("hidden");
            editor.change_document(ferroui_word_model::edit::Action::Properties, |document| {
                document.core.creator = Some("Ada".into());
            })
        });
        let count = |what| stage.session.ask(|editor| editor.count_personal(what));
        let all = || Personal::ALL.map(count).iter().sum::<usize>();
        assert!(all() >= 2);
        assert!(stage.run(C::InspectDialog));
        settle();
        stage.keys("Enter");
        settle();
        assert_eq!(all(), 0);
        assert_eq!(stage.text(0), "Seen ");
        stage.keys("Ctrl+Z");
        assert!(all() >= 2);
        stage.keys("Ctrl+Y");
        // With nothing to remove the dialog only says so.
        assert!(stage.run(C::InspectDialog));
        settle();
        stage.keys("Escape");
        settle();
        assert!(!stage.editor.has_dialog());
    });
}
