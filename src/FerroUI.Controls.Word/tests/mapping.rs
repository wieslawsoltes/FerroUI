//! The data of the document in its content controls, and the pane for it.

use super::{run, settle, stage, Stage};
use crate::menus::Entry;
use crate::{WordCommand, WordFlyout, WordPane};
use ferroui_openxml::Element;
use ferroui_word_model::edit::{Editor, Selection};
use ferroui_word_model::{ControlKind, Path, Position, StoryId};

const ORDER: &str = "<order><customer>Fish</customer>\
                     <part><name>Net</name></part><part><name>Rod</name></part></order>";

impl Stage {
    fn take_order(&self) {
        let data = Element::parse(ORDER).unwrap();
        self.session.edit(|editor| editor.add_data(data)).unwrap();
        self.wait();
    }

    fn data(&self) -> String {
        let document = self.session.document();
        document.data_parts()[0].element.to_xml()
    }

    /// Goes down in the list of the pane.
    fn choose(&self, rows: usize) {
        let pane = self.editor.pane(WordPane::Mapping);
        pane.expect("the pane is open").focus();
        settle();
        self.keys("Home");
        for _ in 0..rows {
            self.keys("Down");
        }
    }
}

#[test]
fn the_pane_puts_data_into_the_text() {
    run(|| {
        let stage = stage();
        stage.write("For ");
        assert!(stage.run(WordCommand::MappingPane));
        stage.take_order();
        // The order, and then the customer.
        stage.choose(1);
        stage.keys("Enter");
        settle();
        assert_eq!(stage.body(), "For Fish\n");
        stage.write(" & Co");
        assert!(stage.data().contains("<customer>Fish &amp; Co</customer>"));
        stage.wait();
        let value = |editor: &Editor| editor.control().and_then(|placed| placed.control.title);
        assert_eq!(stage.session.read(value).as_deref(), Some("customer"));

        // Without the mapping the control keeps its text, and the data stays.
        assert!(stage.run(WordCommand::ControlDialog));
        stage.keys("Escape");
        let placed = stage.session.read(Editor::control).unwrap();
        stage
            .session
            .edit(|editor| editor.bind_control(&placed, None));
        stage.write("!");
        assert_eq!(stage.body(), "For Fish & Co!\n");
        assert!(stage.data().contains("<customer>Fish &amp; Co</customer>"));
    });
}

#[test]
fn properties_are_in_the_menu() {
    run(|| {
        let stage = stage();
        let menu = stage.editor.flyout_menu(WordFlyout::QuickParts).unwrap();
        let Some(Entry::Menu("Document Property", properties)) = menu.into_iter().next() else {
            panic!("the properties are in front");
        };
        let title = properties.iter().find_map(|entry| match entry {
            Entry::Other(name, _, run) if name == "Title" => Some(run),
            _ => None,
        });
        title.unwrap()(&stage.editor);
        settle();
        assert_eq!(stage.body(), "[Title]\n");
        stage.write("Ponds");
        assert_eq!(stage.body(), "Ponds\n");
        let document = stage.session.document();
        assert_eq!(document.core.get("title"), Some("Ponds".to_owned()));
    });
}

#[test]
fn items_are_added_and_deleted() {
    run(|| {
        let stage = stage();
        stage.write("One");
        assert!(!stage.run(WordCommand::RepeatItem));
        assert!(stage.run(WordCommand::RepeatingControl));
        assert!(!stage.run(WordCommand::RemoveItem));
        assert!(stage.run(WordCommand::RepeatItem));
        assert_eq!(stage.body(), "One\nOne\n");
        stage.write("2");
        assert!(stage.run(WordCommand::RemoveItem));
        assert_eq!(stage.body(), "One\n");
        let at = |offset| Position::new(StoryId::BODY, Path::top(0), offset);
        let all = Selection::new(at(0), at(3));
        stage.session.edit(|editor| editor.select(all));
        let kind = |editor: &Editor| editor.control().map(|placed| placed.control.kind);
        let kind = stage.session.read(kind);
        assert_eq!(kind, Some(ControlKind::RepeatingItem));
    });
}
