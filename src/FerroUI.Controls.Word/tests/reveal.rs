//! The pane that tells how text is formatted.

use super::{run, settle, stage, Stage};
use crate::panes::WordPane;
use crate::WordCommand as C;
use ferroui_controls::{CheckBox, TextBlock};

impl Stage {
    /// The lines of the pane, without the samples of the text.
    fn revealed(&self) -> Vec<String> {
        let texts = self.in_pane::<TextBlock>(WordPane::Reveal);
        texts.iter().filter_map(|text| text.text()).collect()
    }

    fn tick(&self, name: &str) {
        let boxes = self.in_pane::<CheckBox>(WordPane::Reveal);
        let found = boxes.into_iter().find(|check| {
            let content = check.content();
            let content = content.as_ref().and_then(|it| it.downcast_ref::<String>());
            content.is_some_and(|content| content == name)
        });
        found.expect("the pane has it").set_is_checked(Some(true));
        settle();
        self.show();
    }
}

#[test]
fn formatting_is_told_with_its_source() {
    run(|| {
        let stage = stage();
        stage.write("Plain text");
        stage.run(C::Heading1);
        stage.keys("Ctrl+A");
        stage.keys("Ctrl+I");
        assert!(stage.run(C::RevealPane));
        settle();
        stage.show();
        let lines = stage.revealed();
        let has = |lines: &[String], text: &str| lines.iter().any(|line| line == text);
        for text in [
            "Font",
            "Paragraph",
            "Section",
            "Italic",
            "Portrait",
            "Level 1",
        ] {
            assert!(has(&lines, text), "{text} in {lines:?}");
        }
        assert!(
            !lines.iter().any(|line| line.starts_with("Not ")),
            "{lines:?}"
        );

        stage.tick("Distinguish style source");
        let lines = stage.revealed();
        let place = |text: &str| lines.iter().rposition(|line| line == text);
        let style = place("Paragraph style: Heading 1").unwrap();
        assert!(place("Document defaults") < Some(style), "{lines:?}");
        assert!(place("Level 1") > Some(style), "{lines:?}");
        let italic = place("Italic").unwrap();
        assert_eq!(lines[italic - 1], "Direct formatting");
    });
}

#[test]
fn two_selections_are_compared() {
    run(|| {
        let stage = stage();
        stage.write("One");
        stage.keys("Ctrl+A");
        stage.keys("Ctrl+B");
        assert!(stage.run(C::RevealPane));
        settle();
        stage.tick("Compare to another selection");
        let same = "No formatting differences".to_owned();
        assert!(stage.revealed().contains(&same));
        stage.keys("End");
        stage.keys("Ctrl+B");
        stage.keys("Enter");
        stage.keys("Ctrl+E");
        stage.write("Two");
        settle();
        std::thread::sleep(std::time::Duration::from_millis(200));
        settle();
        stage.show();
        let lines = stage.revealed();
        for text in [
            "Bold \u{2192} not",
            "Left \u{2192} not",
            "not \u{2192} Centered",
        ] {
            assert!(lines.iter().any(|line| line == text), "{text} in {lines:?}");
        }
    });
}
