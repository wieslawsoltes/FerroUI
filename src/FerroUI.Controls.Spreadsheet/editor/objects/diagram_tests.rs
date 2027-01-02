//! Tests of SmartArt: its nodes, the pane with their text, and how it is saved.

use crate::charts::object_of;
use crate::commands::EditorCommand as C;
use crate::editor::SpreadsheetEditor;
use crate::tests::{run, session_with, settle, window_with, Stage, NONE};
use ferroui_base::input::Key;
use ferroui_base::{Point, Visual};
use ferroui_controls_office::DiagramOutline;
use ferroui_drawingml::properties::ShapeProperties;
use ferroui_openxml_diagram::{Diagram, LayoutKind};
use ferroui_spreadsheet_xlsx::{DrawingObject, FileFormat};
use std::rc::Rc;

fn stage(kind: LayoutKind) -> Stage<SpreadsheetEditor> {
    let session = session_with(&[("A1", "Fruit")]);
    let control = SpreadsheetEditor::new();
    control.set_session(Some(&session));
    let window = window_with(control.clone(), 1300.0, 900.0);
    settle();
    assert!(control.insert_diagram(kind));
    settle();
    Stage { window, control, session }
}

impl Stage<SpreadsheetEditor> {
    fn diagram(&self) -> Rc<Diagram> {
        self.control.grid().selected_diagram().expect("a diagram")
    }

    fn texts(&self) -> Vec<(usize, String)> {
        self.diagram().outline().into_iter().map(|entry| (entry.level, entry.text)).collect()
    }

    fn object(&self) -> DrawingObject {
        let find = |sheet: &ferroui_spreadsheet_core::Worksheet| sheet.drawings.last().and_then(object_of).cloned();
        self.session.read_sheet(|_, sheet| find(sheet)).flatten().expect("an object")
    }

    /// The middle of a node in the window.
    fn middle_of_node(&self, index: usize) -> Point {
        let grid = self.control.grid();
        let shown = grid.shown_diagram().expect("a diagram");
        let node = shown.painted.diagram.outline()[index].id.clone();
        let corners = shown.painted.corners(&node).expect("a shape");
        let middle = Point::new((corners[0].x + corners[2].x) / 2.0, (corners[0].y + corners[2].y) / 2.0);
        grid.translate_point(shown.frame.to_grid(middle), &self.window).unwrap()
    }

    fn node(&self) -> Option<usize> {
        let node = self.control.grid().diagram_node()?;
        self.diagram().outline().iter().position(|entry| entry.id == node)
    }

    fn does(&self, command: C) -> bool {
        let is_done = self.control.execute(command);
        settle();
        is_done
    }
}

fn steps(stage: &Stage<SpreadsheetEditor>) -> usize {
    stage.session.read(|document| document.undo_names().len())
}

#[test]
fn a_new_graphic_is_written_in_its_pane() {
    run(|| {
        let stage = stage(LayoutKind::BasicProcess);
        assert!(stage.control.shows_diagram_pane());
        let before = steps(&stage);
        // The caret is in the first line of the pane.
        stage.text("One");
        stage.key(Key::Enter, NONE);
        stage.text("Two");
        stage.key(Key::Tab, NONE);
        settle();
        let expected = [(0, "One"), (1, "Two"), (0, ""), (0, "")].map(|(level, text)| (level, text.to_owned()));
        assert_eq!(stage.texts(), expected);
        // What is typed in a line is one step.
        assert_eq!(steps(&stage), before + 4);
        for _ in 0..4 {
            stage.session.undo();
        }
        settle();
        assert_eq!(stage.texts(), [(0, String::new()), (0, String::new()), (0, String::new())]);
        let outlines = stage
            .control
            .get_visual_descendants()
            .filter_map(|visual: ferroui_base::Ref<Visual>| visual.cast::<DiagramOutline>());
        assert_eq!(outlines.map(|outline| outline.inputs().len()).sum::<usize>(), 3);
        stage.close();
    });
}

#[test]
fn nodes_are_selected_moved_and_deleted() {
    run(|| {
        let stage = stage(LayoutKind::BasicProcess);
        stage.control.set_shows_diagram_pane(false);
        stage.control.grid().select_diagram_node(None);
        stage.control.focus_cells();
        settle();
        let middle = stage.middle_of_node(1);
        stage.click_at(middle, NONE);
        assert_eq!(stage.node(), Some(1));
        stage.key(Key::Right, NONE);
        assert_eq!(stage.node(), Some(2));
        // A node is dragged beside its place.
        let start = stage.middle_of_node(2);
        stage.drag(start, Point::new(start.x, start.y + 40.0), NONE);
        let moved = stage.middle_of_node(2);
        assert!((moved.y - start.y - 40.0).abs() < 2.0 && (moved.x - start.x).abs() < 2.0, "{start:?} {moved:?}");
        assert!(stage.does(C::ResetDiagram));
        assert!((stage.middle_of_node(2).y - start.y).abs() < 1.0);
        // Nodes are added beside the selected one, and deleted.
        assert!(stage.does(C::AddNodeBefore) && stage.does(C::DemoteNode));
        assert_eq!(stage.texts().iter().map(|(level, _)| *level).collect::<Vec<_>>(), [0, 0, 1, 0]);
        stage.key(Key::Delete, NONE);
        assert_eq!((stage.texts().len(), stage.node()), (3, None));
        assert_eq!(stage.control.grid().selected_drawings().len(), 1);
        stage.key(Key::Delete, NONE);
        assert!(stage.control.grid().selected_drawings().is_empty());
        stage.close();
    });
}

#[test]
fn a_node_has_a_look_of_its_own() {
    run(|| {
        let stage = stage(LayoutKind::BasicBlockList);
        let grid = stage.control.grid();
        let node = stage.diagram().outline()[1].id.clone();
        grid.select_diagram_node(Some(&node));
        settle();
        assert!(stage.does(C::Bold));
        let text = stage.diagram().text(&node).cloned().unwrap();
        let first = |text: &ferroui_drawingml::text::TextBody| {
            let paragraph = text.paragraphs[0].clone();
            paragraph.runs.first().map(|run| run.properties.bold).or(paragraph.end.as_ref().map(|end| end.bold))
        };
        assert_eq!(first(&text), Some(Some(true)));
        assert!(stage.control.change_objects(|objects| objects.fill(&ferroui_drawingml::fill::Fill::None)));
        settle();
        let shape = stage.control.grid().shown_diagram().unwrap().painted.shape_of(&node).cloned().unwrap();
        assert_eq!(shape.properties.fill, Some(ferroui_drawingml::fill::Fill::None));
        // The whole graphic has a ground.
        grid.select_diagram_node(None);
        settle();
        let white = ferroui_drawingml::color::DrawingColor::rgb(0xFF_FFFF);
        assert!(stage.control.change_objects(|objects| objects.fill(&ferroui_drawingml::fill::Fill::Solid(white))));
        assert!(stage.diagram().data.background.is_some());
        stage.close();
    });
}

#[test]
fn a_saved_graphic_has_its_shapes() {
    run(|| {
        let stage = stage(LayoutKind::OrganizationChart);
        stage.text("Chief");
        settle();
        assert!(stage.object().diagram_shapes().is_none());
        let bytes = stage.session.to_bytes(FileFormat::Workbook).expect("a file");
        stage.session.open_bytes(bytes, None).expect("the same workbook");
        settle();
        let object = stage.object();
        assert!(object.diagram_shapes().is_some());
        let diagram = object.diagram().unwrap();
        assert_eq!(diagram.outline()[0].text, "Chief");
        // What the shapes were saved for is gone with another size.
        let id = stage.session.read_sheet(|_, sheet| sheet.drawings[0].id).unwrap();
        stage.control.grid().select_drawings(&[id]);
        settle();
        stage.control.set_number(crate::editor::EditorNumber::DrawingWidth, 3.0);
        settle();
        assert!(stage.object().diagram_shapes().is_none());
        assert!(stage.does(C::DiagramToShapes));
        let object = stage.object();
        assert_eq!((object.has_diagram(), &*object.content().local), (false, "grpSp"));
        let shapes = object.content().elements().filter(|element| element.local == "sp");
        let texts: Vec<bool> = shapes
            .map(|shape| {
                let properties = shape.child_local("spPr").map(ShapeProperties::read).unwrap_or_default();
                properties.transform.is_some()
            })
            .collect();
        assert!(texts.len() >= 4 && texts.iter().all(|has| *has));
        stage.close();
    });
}
