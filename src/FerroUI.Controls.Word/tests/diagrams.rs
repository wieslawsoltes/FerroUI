//! SmartArt: inserting a graphic, writing into its nodes, and its changes.

use super::{run, settle, stage, Stage};
use crate::{WordCommand, WordFlyout, WordPane};
use ferroui_base::Point;
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_word_layout::read_diagram;
use ferroui_word_model::docx;
use ferroui_word_model::edit::Selection;

/// A document with the first kind of the gallery, a list of five nodes.
pub(super) fn diagram() -> Stage {
    let stage = stage();
    stage.write("Plan");
    stage.keys("Enter");
    let kinds = stage.editor.flyout_choices(WordFlyout::Diagram);
    assert!(kinds.expect("kinds of graphics").pick(0));
    settle();
    // The text pane comes with it and takes the keys.
    assert!(stage
        .session
        .view_options()
        .is_pane_open(WordPane::DiagramText));
    stage.editor.canvas().focus();
    let _ = stage.window.capture_rendered_frame();
    stage
}

impl Stage {
    /// The texts of the nodes, each with its level in front.
    fn nodes(&self) -> Vec<String> {
        let diagram = self.session.selected_diagram().expect("it is selected");
        let nodes = diagram.diagram.outline().into_iter();
        nodes
            .map(|node| format!("{} {}", node.level, node.text))
            .collect()
    }

    /// Where a node is in the window.
    fn node_at(&self, index: usize) -> Point {
        let diagram = self.session.selected_diagram().expect("it is selected");
        let id = &diagram.diagram.outline()[index].id;
        let corners = diagram.outlines(id)[0];
        let middle = Point::new(
            (corners[0].x + corners[2].x) / 2.0,
            (corners[0].y + corners[2].y) / 2.0,
        );
        self.chart_point(middle)
    }

    fn press_node(&self, index: usize) {
        let at = self.node_at(index);
        self.press(at, at);
    }
}

#[test]
fn text_is_written_into_the_nodes_of_a_graphic() {
    run(|| {
        let stage = diagram();
        let empty = stage.nodes();
        assert!(empty.len() > 2, "{empty:?}");
        // The first node was selected by its line in the text pane.
        let first = stage.session.diagram_node();
        assert!(first.is_some());
        stage.press_node(1);
        assert_ne!(stage.session.diagram_node(), first);
        stage.write("Middle");
        assert_eq!(stage.nodes()[1], "0 Middle");
        stage.keys("Back");
        assert_eq!(stage.nodes()[1], "0 Middl");
        // The next node, and a new one behind it.
        stage.keys("Tab");
        stage.write("Third");
        stage.keys("Enter");
        stage.write("Fourth");
        let nodes = stage.nodes();
        assert_eq!(nodes[1..4], ["0 Middl", "0 Third", "0 Fourth"]);
        assert_eq!(nodes.len(), empty.len() + 1);
        // Each text was one step.
        stage.keys("Ctrl+Z");
        assert_eq!(stage.nodes()[3], "0 ");
        stage.keys("Ctrl+Z");
        assert_eq!(stage.nodes().len(), empty.len());
        stage.keys("Ctrl+Z");
        assert_eq!(stage.nodes()[1..3], ["0 Middl", "0 "]);
        stage.keys("Ctrl+Y");
        assert_eq!(stage.nodes()[1..3], ["0 Middl", "0 Third"]);
        // The first Escape leaves the node, the next one the graphic.
        stage.press_node(0);
        stage.keys("Escape");
        assert!(stage.session.diagram_node().is_none());
        assert!(stage.session.has_diagram());
        stage.keys("Escape");
        assert!(!stage.session.has_diagram());
    });
}

#[test]
fn nodes_are_added_moved_and_deleted() {
    run(|| {
        let stage = diagram();
        for (index, name) in ["A", "B", "C"].into_iter().enumerate() {
            stage.press_node(index);
            stage.write(name);
        }
        let canvas = stage.editor.canvas();
        let count = stage.nodes().len();
        stage.press_node(1);
        assert!(canvas.run(WordCommand::MoveNodeUp));
        assert_eq!(stage.nodes()[..3], ["0 B", "0 A", "0 C"]);
        assert!(canvas.run(WordCommand::MoveNodeDown));
        assert!(canvas.run(WordCommand::DemoteNode));
        assert_eq!(stage.nodes()[..3], ["0 A", "1 B", "0 C"]);
        assert!(canvas.run(WordCommand::PromoteNode));
        assert!(canvas.run(WordCommand::AddNodeBefore));
        stage.write("New");
        assert_eq!(stage.nodes()[..4], ["0 A", "0 New", "0 B", "0 C"]);
        stage.keys("Delete");
        assert_eq!(stage.nodes()[..3], ["0 A", "0 B", "0 C"]);
        // Without a text the key for going back takes the node away too.
        stage.press_node(3);
        stage.keys("Back");
        assert_eq!(stage.nodes().len(), count - 1);
        let look = stage.session.diagram_look().expect("it is selected");
        assert!(look.can_be_reversed && !look.is_reversed);
        assert!(canvas.run(WordCommand::ReverseDiagram));
        let look = stage.session.diagram_look().expect("it is selected");
        assert!(look.is_reversed);
    });
}

#[test]
fn the_text_pane_follows_the_selected_graphic() {
    run(|| {
        let stage = diagram();
        let is_shown = || {
            let pane = stage.editor.pane(WordPane::DiagramText);
            pane.expect("the pane is open").view.is_visible()
        };
        assert!(is_shown());
        stage.press_node(2);
        stage.wait();
        assert!(is_shown());
        // The first Escape leaves the node, the next one the graphic.
        stage.keys("Escape");
        stage.keys("Escape");
        stage.wait();
        assert!(!is_shown());
        // It comes back with the next selection.
        let end = stage.session.read(|editor| editor.selection().range().end);
        let at = end.with_offset(0);
        let object = Selection::new(at.clone(), at.with_offset(1));
        stage.session.edit(|editor| editor.select(object));
        assert!(stage.session.has_diagram());
        stage.wait();
        assert!(is_shown());
    });
}

#[test]
fn another_layout_and_size_lay_a_graphic_out_again() {
    run(|| {
        let stage = diagram();
        stage.press_node(0);
        stage.write("First");
        let before = stage.node_at(1);
        let old = stage.session.diagram_look().and_then(|look| look.layout);
        let layouts = stage.editor.flyout_choices(WordFlyout::DiagramLayouts);
        assert!(layouts.expect("layouts").pick(4));
        settle();
        let look = stage.session.diagram_look().expect("it is selected");
        assert!(look.layout.is_some() && look.layout != old);
        assert_eq!(stage.nodes()[0], "0 First");
        let _ = stage.window.capture_rendered_frame();
        assert_ne!(stage.node_at(1), before);

        // What is saved has the shapes, and a change of the size takes them away.
        let shapes = |document: &ferroui_word_model::Document| document.diagrams_without_shapes();
        assert_eq!(shapes(&stage.session.document()).len(), 1);
        let whole = stage.session.document_for_file();
        assert!(shapes(&whole).is_empty());
        let data = docx::write_bytes(&whole, Default::default()).unwrap();
        // None of the parts that there were between two letters is in the file.
        let count = |name: &[u8]| {
            let names = data.windows(name.len());
            names.filter(|found| *found == name).count()
        };
        // A file has each name twice: with the part, and in the list at its end.
        assert_eq!(count(b"diagrams/data"), 2);
        assert_eq!(count(b"diagrams/drawing"), 2);
        let mut document = docx::read_bytes(data).unwrap();
        assert!(shapes(&document).is_empty());
        let at = stage.session.read(|editor| editor.selected_object());
        let at = at.expect("it is selected");
        let parts = document.diagram_at(&at).expect("it is saved");
        assert!(parts.shapes.is_some());
        let diagram = read_diagram(&parts).expect("it can be read");
        assert_eq!(diagram.outline()[0].text, "First");
        let mut editor = ferroui_word_model::edit::Editor::new(std::mem::take(&mut document));
        editor.change_drawing(&at, |drawing| {
            drawing.set_size(3_000_000, 2_000_000);
        });
        assert_eq!(shapes(editor.document()), [at]);
    });
}
