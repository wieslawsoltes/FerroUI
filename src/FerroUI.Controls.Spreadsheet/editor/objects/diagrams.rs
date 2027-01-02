//! The looks and the texts of SmartArt: of the selected node, or of the whole graphic.

use super::Objects;
use crate::charts::object_of;
use crate::commands::EditorCommand;
use crate::editor::SpreadsheetEditor;
use ferroui_drawingml::diagram::DiagramShape;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::picture::{Blip, PictureFill};
use ferroui_drawingml::properties::{Appearance, ShapeProperties, Styled};
use ferroui_drawingml::text::TextBody;
use ferroui_openxml::units::pixels_to_emu;
use ferroui_openxml::{Element, Ns, SmallStr};
use ferroui_openxml_diagram::{Diagram, LayoutKind, NodePlace};
use ferroui_spreadsheet_core::drawing::DrawingContent;
use ferroui_spreadsheet_rendering::lay_out_diagram;
use ferroui_spreadsheet_xlsx::{DrawingObject, RelatedPart};
use std::sync::Arc;

impl Objects {
    fn diagram_object(&self) -> Option<&DrawingObject> {
        match &self.drawings[..] {
            [drawing] => object_of(drawing).filter(|object| object.has_diagram()),
            _ => None,
        }
    }

    /// Whether all that is selected is a SmartArt graphic.
    pub(crate) fn has_diagram(&self) -> bool {
        self.diagram_object().is_some()
    }

    /// Changes the graphic, when `change` says that it did something.
    pub(crate) fn change_diagram(&mut self, name: &'static str, change: impl FnOnce(&mut Diagram) -> bool) -> bool {
        let Some(object) = self.diagram_object() else { return false };
        let Some(mut diagram) = object.diagram() else { return false };
        if !change(&mut diagram) {
            return false;
        }
        let object = object.with_diagram(&diagram, None);
        self.drawings[0].content = DrawingContent::Other(Arc::new(object));
        self.changed(name);
        true
    }

    /// The selected nodes: one, or all of them while the whole graphic is selected.
    fn chosen_nodes(&self, diagram: &Diagram) -> Vec<SmallStr> {
        match &self.chosen.node {
            Some(node) => vec![node.clone()],
            None => diagram.outline().into_iter().map(|entry| entry.id.as_str().into()).collect(),
        }
    }

    /// The first of the selected nodes as it is shown.
    pub(super) fn node_shape(&self) -> Option<&DiagramShape> {
        let painted = self.chosen.diagram.as_ref()?;
        painted.shape_of(self.chosen_nodes(&painted.diagram).first()?)
    }

    pub(super) fn diagram_look(&self) -> Option<Appearance> {
        if self.chosen.node.is_some() {
            let shape = self.node_shape()?;
            return Some(Appearance::resolve(&[&shape.properties], shape.style.as_ref(), None, self.context()));
        }
        // The ground and the frame of the whole graphic.
        let diagram = Arc::new(self.diagram_object()?.diagram()?);
        let line = diagram.data.whole.as_ref().and_then(|whole| whole.child_local("ln")).map(Line::read);
        let fill = diagram.data.background.as_ref().and_then(Fill::find);
        Some(Appearance {
            fill: fill.map(|value| Styled { value, placeholder: None }),
            line: line.map(|value| Styled { value, placeholder: None }),
            effects: None,
            scene: None,
            shape: None,
        })
    }

    /// Changes the look of the selected node. Without one, the whole graphic gets the fill and the
    /// line.
    pub(super) fn change_diagram_look(&mut self, name: &'static str, change: &dyn Fn(&mut ShapeProperties, &Appearance)) -> bool {
        let Some(seen) = self.look().cloned() else { return false };
        let shape = match self.chosen.node {
            Some(_) => match self.node_shape() {
                Some(shape) => Some(shape.model_id.clone()),
                None => return false,
            },
            None => None,
        };
        self.change_diagram(name, |diagram| {
            let data = &mut diagram.data;
            let Some(shape) = shape else {
                let old = ShapeProperties {
                    fill: data.background.as_ref().and_then(Fill::find),
                    line: data.whole.as_ref().and_then(|whole| whole.child_local("ln")).map(|line| Arc::new(Line::read(line))),
                    ..ShapeProperties::default()
                };
                let mut own = old.clone();
                change(&mut own, &seen);
                let part = |name: &str, child: Option<Element>| {
                    let part = Element::new(Ns::DGM, name);
                    Some(child.map_or_else(|| part.clone(), |child| part.clone().with_child(child)))
                };
                if own.fill != old.fill {
                    data.background = part("bg", own.fill.as_ref().map(Fill::write));
                }
                if own.line != old.line {
                    data.whole = part("whole", own.line.as_ref().map(|line| line.write("ln")));
                }
                return true;
            };
            let Some(point) = data.point_mut(&shape) else { return false };
            let mut own = point.shape.as_ref().map(ShapeProperties::read).unwrap_or_default();
            change(&mut own, &seen);
            point.shape = Some(own.write(Ns::DGM, "spPr"));
            true
        })
    }

    /// The text of the first selected node, as it is shown.
    pub(super) fn diagram_text(&self) -> Option<TextBody> {
        self.node_shape()?.text.clone()
    }

    /// Changes the texts of the selected nodes. `has_size` is for a size of their own, which then is
    /// not fitted to the shape.
    pub(super) fn change_diagram_texts(&mut self, name: &'static str, has_size: bool, change: &dyn Fn(&mut TextBody)) -> bool {
        let painted = self.chosen.diagram.clone();
        let Some(chosen) = painted.as_ref().map(|painted| self.chosen_nodes(&painted.diagram)) else { return false };
        self.change_diagram(name, |diagram| {
            for node in chosen {
                let mut text = diagram.text(&node).cloned().unwrap_or_else(|| TextBody::new(""));
                change(&mut text);
                diagram.set_text_body(&node, text);
                let shape = painted.as_ref().and_then(|painted| painted.shape_of(&node)).filter(|_| has_size);
                if let Some(point) = shape.and_then(|shape| diagram.data.point_mut(&shape.model_id)) {
                    point.set_property("custT", Some("1"));
                }
            }
            true
        })
    }

    /// Shows an image where the layout has a place for one of the selected node.
    fn set_node_picture(&mut self, data: &Arc<[u8]>, content_type: &str) {
        let Some(node) = self.chosen.node.clone() else { return };
        let Some(object) = self.diagram_object() else { return };
        let Some((object, relationship)) = object.with_diagram_image(data, content_type) else { return };
        self.drawings[0].content = DrawingContent::Other(Arc::new(object));
        self.change_diagram("Insert Picture", |diagram| diagram.set_picture(&node, Some(&relationship)));
    }

    /// Fills the selected node with an image.
    pub(super) fn fill_node_with_image(&mut self, data: &Arc<[u8]>, content_type: &str) {
        let Some(object) = self.diagram_object() else { return };
        let Some((object, relationship)) = object.with_diagram_image(data, content_type) else { return };
        self.drawings[0].content = DrawingContent::Other(Arc::new(object));
        let blip = Blip::embedded(relationship);
        let fill = Fill::Picture(Box::new(PictureFill::stretched(blip)));
        self.change_diagram_look("Shape Fill", &|own, _| own.fill = Some(fill.clone()));
    }
}

impl SpreadsheetEditor {
    /// Inserts a SmartArt graphic with a layout, and shows the pane to write its text in.
    pub fn insert_diagram(&self, kind: LayoutKind) -> bool {
        let object = DrawingObject::of_diagram(&ferroui_controls_office::sample_diagram(kind));
        self.insert_object("Insert SmartArt", "Diagram", object, (4_572_000, 2_743_200)) && self.write_in_diagram()
    }

    /// The images that the selected SmartArt graphic refers to.
    pub(crate) fn diagram_images(&self) -> Vec<RelatedPart> {
        self.objects().and_then(|objects| objects.diagram_object().map(DrawingObject::diagram_images)).unwrap_or_default()
    }

    /// Does what a command does with the selected SmartArt graphic.
    pub(in crate::editor) fn run_diagram(&self, command: EditorCommand) -> bool {
        use EditorCommand as C;
        let grid = self.grid();
        let on_node = |name: &'static str, change: fn(&mut Diagram, &str) -> bool| {
            grid.diagram_node().is_some_and(|node| grid.change_diagram(name, false, |diagram| change(diagram, &node)))
        };
        match command {
            C::AddNodeAfter => grid.add_diagram_node(NodePlace::After),
            C::AddNodeBefore => grid.add_diagram_node(NodePlace::Before),
            C::AddNodeAbove => grid.add_diagram_node(NodePlace::Above),
            C::AddNodeBelow => grid.add_diagram_node(NodePlace::Below),
            C::AddAssistant => grid.add_diagram_node(NodePlace::Assistant),
            C::PromoteNode => on_node("Promote", Diagram::promote),
            C::DemoteNode => on_node("Demote", Diagram::demote),
            C::MoveNodeUp => on_node("Move Up", Diagram::move_up),
            C::MoveNodeDown => on_node("Move Down", Diagram::move_down),
            C::ReverseDiagram => grid.change_diagram("Right to Left", false, |diagram| {
                let is_reversed = diagram.is_reversed();
                diagram.set_reversed(!is_reversed)
            }),
            C::ResetDiagram => grid.change_diagram("Reset Graphic", false, |diagram| {
                diagram.reset_shapes();
                (diagram.data.background, diagram.data.whole) = (None, None);
                true
            }),
            C::DiagramToShapes => self.diagram_to_shapes(),
            C::DiagramTextPane if self.shows_diagram_pane() => {
                self.set_shows_diagram_pane(false);
                true
            }
            C::DiagramTextPane => self.write_in_diagram(),
            C::DiagramPicture => self.pick_picture(|this, data, content_type| {
                this.change_objects(|objects| objects.set_node_picture(&data, content_type));
            }),
            _ => false,
        }
    }

    /// Makes a group of shapes of the selected SmartArt graphic.
    fn diagram_to_shapes(&self) -> bool {
        let [id] = self.grid().selected_drawings()[..] else { return false };
        let (Some(size), Some(session)) = (self.grid().size_of(id), self.session()) else { return false };
        self.grid().select_diagram_node(None);
        self.change_objects(|objects| {
            let Some(object) = objects.diagram_object() else { return };
            let Some(diagram) = object.diagram() else { return };
            let layout = lay_out_diagram(&diagram, size, objects.context(), session.text_context(), false);
            let group = object.of_diagram_shapes(&layout, pixels_to_emu(size.width), pixels_to_emu(size.height));
            objects.drawings[0].content = DrawingContent::Other(Arc::new(group));
            objects.changed("Convert to Shapes");
        })
    }
}
