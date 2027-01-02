//! What screen readers find in a document, and what they can do with it.

use super::{run, settle, stage};
use crate::WordCommand;
use ferroui_base::Ref;
use ferroui_controls::automation::peers::{
    AutomationControlType, AutomationPeer, ControlAutomationPeer,
};
use ferroui_controls::automation::provider::{
    ISelectionItemProvider, ITextProvider, ITextProvider2, ITextRangeProvider, IValueProvider,
    TextAttribute, TextAttributeValue, TextPatternRangeEndpoint, TextUnit,
};
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use std::cell::Cell;
use std::rc::Rc;

fn text_of(range: &Rc<dyn ITextRangeProvider>) -> String {
    range.get_text(None).unwrap()
}

#[test]
fn a_screen_reader_reads_and_edits_the_text() {
    run(|| {
        let stage = stage();
        stage.window.key_text_input("One two");
        stage.session.edit(|editor| {
            editor.new_paragraph();
            editor.insert_table(2, 2)
        });
        stage.window.key_text_input("cell");
        settle();
        let peer = ControlAutomationPeer::create_peer_for_element(stage.editor.canvas());
        assert_eq!(
            peer.get_automation_control_type(),
            AutomationControlType::Document
        );
        let text = peer.get_provider::<dyn ITextProvider>().unwrap();
        let all = text.document_range().unwrap();
        assert!(text_of(&all).starts_with("One two\ncell\n"));
        let caret = peer.get_provider::<dyn ITextProvider2>().unwrap();
        let caret = caret.get_caret_range().unwrap().range.unwrap();
        assert_eq!(caret.text_offsets().unwrap(), Some(12..12));

        // Words, lines and paragraphs.
        let range = text.range_from_offsets(5..5).unwrap().unwrap();
        for (unit, wanted) in [
            (TextUnit::Character, "w"),
            (TextUnit::Word, "two"),
            (TextUnit::Line, "One two\n"),
            (TextUnit::Paragraph, "One two\n"),
        ] {
            let range = text.range_from_offsets(5..5).unwrap().unwrap();
            range.expand_to_enclosing_unit(unit).unwrap();
            assert_eq!(text_of(&range), wanted, "{unit:?}");
        }
        range.expand_to_enclosing_unit(TextUnit::Word).unwrap();
        assert_eq!(range.move_by(TextUnit::Word, -1).unwrap(), -1);
        assert_eq!(text_of(&range), "One ");
        let start = TextPatternRangeEndpoint::End;
        assert_eq!(
            range
                .move_endpoint_by_unit(start, TextUnit::Paragraph, 2)
                .unwrap(),
            2
        );
        assert_eq!(text_of(&range), "One two\ncell\n");
        let found = all.find_text("CELL", false, true).unwrap().unwrap();
        assert!(!found.get_bounding_rectangles().unwrap().is_empty());
        let place = found.get_bounding_rectangles().unwrap()[0];
        let hit = text.range_from_point(place.center()).unwrap();
        let hit = hit.text_offsets().unwrap().unwrap();
        assert!((8..=12).contains(&hit.start), "{hit:?}");
        assert!(text.get_visible_ranges().unwrap().len() == 1);

        // The selection goes both ways.
        let news = Rc::new(Cell::new(0));
        let told = news.clone();
        let handler = Rc::new(move || told.set(told.get() + 1));
        let watch = text.text_selection_changed(handler).unwrap();
        let word = all.find_text("two", false, false).unwrap().unwrap();
        word.select().unwrap();
        assert!(news.get() > 0);
        watch.dispose();
        assert!(stage.editor.run(WordCommand::Bold));
        settle();
        let bold = |range: &Rc<dyn ITextRangeProvider>| {
            range
                .get_attribute_value(TextAttribute::FontWeight)
                .unwrap()
        };
        assert_eq!(bold(&word), TextAttributeValue::Integer(700));
        assert_eq!(bold(&all), TextAttributeValue::Mixed);
        let selected = &text.get_selection().unwrap()[0];
        assert_eq!(text_of(selected), "two");

        // And so does the text.
        assert!(text.replace_text(4..7, "three").unwrap());
        settle();
        assert!(text_of(&text.document_range().unwrap()).starts_with("One three\ncell\n"));
        stage.window.close();
    });
}

#[test]
fn tables_and_their_cells_are_parts() {
    run(|| {
        let stage = stage();
        stage.session.edit(|editor| editor.insert_table(2, 3));
        stage.window.key_text_input("first");
        settle();
        let peer = ControlAutomationPeer::create_peer_for_element(stage.editor.canvas());
        let parts = |peer: &Ref<AutomationPeer>| peer.get_children().to_vec();
        let [table] = &parts(&peer)[..] else {
            panic!("one table expected")
        };
        assert_eq!(
            (table.get_automation_control_type(), &*table.get_name()),
            (AutomationControlType::Table, "Table 2 × 3")
        );
        let cells = parts(table);
        assert_eq!(cells.len(), 6);
        assert_eq!(cells[0].get_name(), "first");
        assert_eq!(cells[4].get_name(), "Row 2, Column 2");
        let bounds = cells[4].get_bounding_rectangle();
        assert!(bounds.width > 10.0 && table.get_bounding_rectangle().contains(bounds.center()));
        let value = cells[4].get_provider::<dyn IValueProvider>().unwrap();
        value.set_value(Some("new")).unwrap();
        settle();
        assert_eq!(value.value().as_deref(), Some("new"));
        assert_eq!(cells[4].get_name(), "new");
        // The text leads to the table.
        let text = peer.get_provider::<dyn ITextProvider>().unwrap();
        let children = text.document_range().unwrap().get_children().unwrap();
        assert!(children.len() == 1 && children[0] == *table);
        let range = text.range_from_child(table).unwrap();
        assert!(text_of(&range).starts_with("first\n"));
        assert!(cells[4]
            .get_provider::<dyn ISelectionItemProvider>()
            .is_none());
        stage.window.close();
    });
}
