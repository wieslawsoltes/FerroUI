//! SmartArt that is laid out here: graphics that were changed, or saved without their shapes.

use crate::drawings::DrawingPlace;
use crate::fit::Fitter;
use crate::layout::SheetLayout;
use ferroui_document_text::TextContext;
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::diagram::DiagramShape;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{Geometry, ShapeProperties, ThemeContext};
use ferroui_drawingml::theme::Theme;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::{Matrix, Point, Size};
use ferroui_openxml::units::{emu_to_pixels, pixels_to_emu};
use ferroui_openxml::SmallStr;
use ferroui_openxml_charts::figure::Figure;
use ferroui_openxml_diagram::model::{ConnectionKind, PointKind};
use ferroui_openxml_diagram::{Diagram, DiagramLayout};
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent};
use ferroui_spreadsheet_core::{SheetId, Workbook};
use ferroui_spreadsheet_xlsx::{theme_of, DrawingObject};
use rustc_hash::FxHashMap;
use std::rc::Rc;
use std::sync::Arc;

/// What a shape without a text shows while it can be edited.
const PROMPT: &str = "[Text]";

/// Lays out a diagram in a frame of a size in pixels. `shows_prompts` says whether shapes without a
/// text ask for one; they are as large as with the question also without it.
pub fn lay_out_diagram(
    diagram: &Diagram,
    size: Size,
    theme: ThemeContext<'_>,
    context: &TextContext,
    shows_prompts: bool,
) -> DiagramLayout {
    let (width, height) = (pixels_to_emu(size.width), pixels_to_emu(size.height));
    let is_empty = |index: &usize| {
        let point = &diagram.data.points[*index];
        point.is_node() && point.text.as_ref().is_none_or(|text| text.is_empty())
    };
    let empty: Vec<usize> = (0..diagram.data.points.len()).filter(is_empty).collect();
    if empty.is_empty() {
        return diagram.layout(width, height, theme, context);
    }
    let mut filled = diagram.clone();
    for index in empty {
        filled.data.points[index].text.get_or_insert_default().set_text(PROMPT);
    }
    let mut layout = filled.layout(width, height, theme, context);
    if !shows_prompts {
        for text in layout.shapes.iter_mut().filter_map(|shape| shape.text.as_mut()) {
            for paragraph in &mut text.paragraphs {
                if paragraph.runs.len() == 1 && &*paragraph.runs[0].text == PROMPT {
                    let paragraph = Arc::make_mut(paragraph);
                    paragraph.end = paragraph.runs.pop().map(|run| run.properties);
                }
            }
        }
    }
    layout
}

/// A shape of a diagram that stands for a node.
struct NodeShape {
    node: SmallStr,
    shape: DiagramShape,
}

impl NodeShape {
    fn place(&self) -> Transform2D {
        self.shape.properties.transform.unwrap_or_default()
    }

    /// From the coordinates of the shape, which is as large as 1 x 1, to pixels in the frame.
    fn matrix(&self) -> Matrix {
        let place = self.place();
        let bounds = place.bounds;
        let (width, height) = (emu_to_pixels(bounds.width), emu_to_pixels(bounds.height));
        let (x, y) = (emu_to_pixels(bounds.x) + width / 2.0, emu_to_pixels(bounds.y) + height / 2.0);
        Matrix::create_translation(-0.5, -0.5)
            * Matrix::create_scale(width.max(1.0), height.max(1.0))
            * Matrix::create_rotation(place.rotation_degrees().to_radians())
            * Matrix::create_translation(x, y)
    }
}

/// A diagram as it was drawn, which says where its nodes are.
pub struct PaintedDiagram {
    pub diagram: Rc<Diagram>,
    shapes: Vec<NodeShape>,
}

impl PaintedDiagram {
    pub(crate) fn new(diagram: Diagram, shapes: &[DiagramShape]) -> Self {
        let data = &diagram.data;
        let index = data.index();
        let is_node = |id: &str| index.get(id).is_some_and(|at| data.points[*at].is_node());
        let mut owners: FxHashMap<&str, (u32, &SmallStr)> = FxHashMap::default();
        for connection in data.connections.iter().filter(|connection| connection.kind == ConnectionKind::PresentationOf) {
            let own = (connection.destination_order, &connection.source);
            let known = owners.entry(&*connection.destination).or_insert(own);
            if own.0 < known.0 {
                *known = own;
            }
        }
        let shape_of = |shape: &DiagramShape| {
            let presentation = || SmallStr::from(data.points[*index.get(&*shape.model_id)?].property("presAssocID")?).into();
            let node = owners.get(&*shape.model_id).map(|(_, node)| SmallStr::clone(node)).or_else(presentation)?;
            is_node(&node).then(|| NodeShape { node, shape: shape.clone() })
        };
        let shapes = shapes.iter().filter_map(shape_of).collect();
        Self { diagram: Rc::new(diagram), shapes }
    }

    /// The node that is in front at a point of the frame, in pixels at 100 %.
    pub fn hit(&self, at: Point) -> Option<&SmallStr> {
        let is_in = |shape: &&NodeShape| {
            let Some(back) = shape.matrix().try_invert() else { return false };
            let inside = at.transform(back);
            (0.0..=1.0).contains(&inside.x) && (0.0..=1.0).contains(&inside.y)
        };
        self.shapes.iter().rev().find(is_in).map(|shape| &shape.node)
    }

    /// The shape with the text of a node, or else the one in front.
    fn main_shape(&self, node: &str) -> Option<&NodeShape> {
        let own = || self.shapes.iter().rev().filter(|shape| *shape.node == *node);
        own().find(|shape| shape.shape.text.is_some()).or_else(|| own().next())
    }

    /// The shape that shows a node. Its model is the presentation point, which keeps what a user
    /// changes of it.
    pub fn shape_of(&self, node: &str) -> Option<&DiagramShape> {
        self.main_shape(node).map(|found| &found.shape)
    }

    /// The corners of the shape that shows a node, from its upper left one on.
    pub fn corners(&self, node: &str) -> Option<[Point; 4]> {
        let matrix = self.main_shape(node)?.matrix();
        Some([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(x, y)| Point::new(x, y).transform(matrix)))
    }

    /// The diagram with all shapes of a node moved.
    pub fn with_node_moved(&self, node: &str, by: (f64, f64)) -> Diagram {
        let mut diagram = Diagram::clone(&self.diagram);
        for shape in self.shapes.iter().filter(|shape| *shape.node == *node) {
            let Some(point) = diagram.data.point_mut(&shape.shape.model_id).filter(|point| point.kind == PointKind::Presentation)
            else {
                continue;
            };
            let number = |name: &str| -> f64 {
                let value = point.property(name).and_then(|value| value.trim_end_matches('%').trim().parse::<f64>().ok());
                value.unwrap_or(0.0)
            };
            // The offsets are in parts of the size that the shape had before the layout turned it.
            let place = shape.place();
            let turn = place.rotation_degrees() - number("custAng") / 60_000.0;
            let is_sideways = (turn.rem_euclid(180.0) - 90.0).abs() < 1.0;
            let bounds = place.bounds;
            let (width, height) = if is_sideways { (bounds.height, bounds.width) } else { (bounds.width, bounds.height) };
            let moved = |name: &str, neighbor: &str, by: f64, length: i64| {
                let sum = number(name) + number(neighbor) + by / emu_to_pixels(length).max(1.0) * 100_000.0;
                (sum.round() != 0.0).then(|| sum.clamp(-1e8, 1e8).round().to_string())
            };
            let (x, y) = (
                moved("custLinFactX", "custLinFactNeighborX", by.0, width),
                moved("custLinFactY", "custLinFactNeighborY", by.1, height),
            );
            for (name, value) in
                [("custLinFactX", x), ("custLinFactY", y), ("custLinFactNeighborX", None), ("custLinFactNeighborY", None)]
            {
                point.set_property(name, value.as_deref());
            }
        }
        diagram
    }
}

/// What the whole frame of a diagram is filled and framed with.
pub(crate) fn ground_of(diagram: &Diagram, size: Size) -> Option<Figure> {
    let line = diagram.data.whole.as_ref().and_then(|whole| whole.child_local("ln")).map(|line| Arc::new(Line::read(line)));
    let fill = diagram.data.background.as_ref().and_then(Fill::find);
    if line.is_none() && fill.is_none() {
        return None;
    }
    let bounds = EmuRect { x: 0, y: 0, width: pixels_to_emu(size.width), height: pixels_to_emu(size.height) };
    let geometry = Some(Geometry::rectangle());
    let transform = Some(Transform2D::new(bounds));
    let properties = ShapeProperties { transform, geometry, fill, line, ..ShapeProperties::default() };
    Figure::of_shapes(vec![DiagramShape { properties, ..DiagramShape::default() }]).pop()
}

fn diagram_object(drawing: &Drawing) -> Option<&DrawingObject> {
    match &drawing.content {
        DrawingContent::Other(payload) => payload.as_any().downcast_ref::<DrawingObject>().filter(|object| object.has_diagram()),
        DrawingContent::Picture(_) | DrawingContent::Slicer(_) | DrawingContent::Control(_) => None,
    }
}

fn size_of(layout: &SheetLayout, drawing: &Drawing) -> Size {
    DrawingPlace::new(layout, drawing, 0).size
}

impl Fitter {
    /// Changes the diagrams of a workbook for which `change` has another object.
    fn change_diagrams(
        &self,
        workbook: &mut Workbook,
        change: impl Fn(&Workbook, SheetId, &SheetLayout, &Drawing, &DrawingObject) -> Option<DrawingObject>,
    ) {
        let mut all = Vec::new();
        for sheet in workbook.sheets() {
            if !sheet.drawings.iter().any(|drawing| diagram_object(drawing).is_some()) {
                continue;
            }
            let layout = SheetLayout::new(sheet, self.scale(workbook));
            for (index, drawing) in sheet.drawings.iter().enumerate() {
                let object = diagram_object(drawing).and_then(|object| change(workbook, sheet.id, &layout, drawing, object));
                all.extend(object.map(|object| (sheet.id, index, object)));
            }
        }
        for (sheet, index, object) in all {
            let Some(sheet) = workbook.sheet_mut(sheet) else { continue };
            Arc::make_mut(&mut sheet.drawings)[index].content = DrawingContent::Other(Arc::new(object));
        }
    }

    /// Forgets the saved shapes of the diagrams that have another size than `before`, so that they are
    /// laid out anew.
    pub fn release_diagrams(&self, workbook: &mut Workbook, before: &Workbook) {
        self.change_diagrams(workbook, |workbook, id, layout, drawing, object| {
            object.diagram_shapes()?;
            let (old, new) = (before.sheet(id)?, workbook.sheet(id)?);
            let is_same = Arc::ptr_eq(&old.drawings, &new.drawings)
                && Arc::ptr_eq(&old.rows, &new.rows)
                && Arc::ptr_eq(&old.columns, &new.columns);
            if is_same {
                return None;
            }
            let known = old.drawings.iter().find(|known| known.id == drawing.id)?;
            let (one, two) = (size_of(&SheetLayout::new(old, self.scale(before)), known), size_of(layout, drawing));
            let is_other = (one.width - two.width).abs() > 1.0 || (one.height - two.height).abs() > 1.0;
            is_other.then(|| object.without_diagram_shapes()).flatten()
        });
    }

    /// Gives the diagrams that have none the shapes that other programs show. `theme` is that of the
    /// file.
    pub fn complete_diagrams(&self, workbook: &mut Workbook, theme: &Theme) {
        self.change_diagrams(workbook, |workbook, _, layout, drawing, object| {
            if object.diagram_shapes().is_some() {
                return None;
            }
            let (diagram, theme, map) = (object.diagram()?, theme_of(theme, workbook), ColorMap::default());
            let context = ThemeContext { theme: &theme, map: &map };
            let shapes = lay_out_diagram(&diagram, size_of(layout, drawing), context, self.text_context(), false);
            Some(object.with_diagram(&diagram, Some(&shapes)))
        });
    }
}
