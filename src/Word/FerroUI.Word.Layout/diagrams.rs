//! The diagrams (SmartArt) of a document for an editor: the shapes as they are drawn with the nodes
//! that they show, and the shapes for the file after a change.

use crate::{read_diagram, write_diagram, Layout, PagePainter};
use ferroui_drawingml::color::Rgba;
use ferroui_drawingml::diagram::DiagramShape;
use ferroui_drawingml::properties::ThemeContext;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::{Point, Rect, Size};
use ferroui_openxml::SmallStr;
use ferroui_openxml_diagram::model::{ConnectionKind, DataModel};
use ferroui_openxml_diagram::Diagram;
use ferroui_word_model::{Document, Drawing};
use rustc_hash::FxHashMap;

/// A diagram of a document as it is drawn.
pub struct DocumentDiagram {
    pub diagram: Diagram,
    /// From the back to the front.
    shapes: Vec<PlacedShape>,
}

/// A place for a text that is still empty, in pixels.
#[derive(Clone, Copy, Debug)]
pub struct EmptyPlace {
    pub middle: Point,
    pub size: Size,
    /// The color that its text would have.
    pub color: Option<Rgba>,
}

struct PlacedShape {
    /// The size of its first characters, in hundredths of a point.
    size: Option<i32>,
    place: Transform2D,
    /// The place of the text where it is not the one of the shape.
    text: Option<Transform2D>,
    has_text: bool,
    color: Option<Rgba>,
    /// The nodes whose texts are in the shape, or the one that it stands for.
    nodes: Vec<SmallStr>,
}

/// The nodes that the shapes of a diagram show, in their order, by the point that a shape is for.
fn shown_nodes(data: &DataModel) -> FxHashMap<&str, Vec<&SmallStr>> {
    let index = data.index();
    let node = |id: &str| {
        let point = &data.points[*index.get(id)?];
        point.is_node().then_some(&point.id)
    };
    let mut shown: FxHashMap<&str, Vec<(u32, &SmallStr)>> = FxHashMap::default();
    for connection in &data.connections {
        if connection.kind == ConnectionKind::PresentationOf {
            if let Some(node) = node(&connection.source) {
                let nodes = shown.entry(&connection.destination).or_default();
                nodes.push((connection.destination_order, node));
            }
        }
    }
    let mut all: FxHashMap<&str, Vec<&SmallStr>> = FxHashMap::default();
    for point in &data.points {
        let mut nodes = shown.remove(&*point.id).unwrap_or_default();
        nodes.sort_by_key(|(order, _)| *order);
        let mut nodes: Vec<&SmallStr> = nodes.into_iter().map(|(_, node)| node).collect();
        if nodes.is_empty() {
            // A shape without text stands for a node all the same.
            nodes.extend(node(point.property("presAssocID").unwrap_or(&point.id)));
        }
        all.insert(&point.id, nodes);
    }
    all
}

/// The corners of a shape in the frame of the diagram, in pixels.
fn corners(place: &Transform2D) -> [Point; 4] {
    let (matrix, area) = (place.matrix(), Rect::from_size(place.size()));
    let corners = [
        area.top_left(),
        area.top_right(),
        area.bottom_right(),
        area.bottom_left(),
    ];
    corners.map(|corner| matrix.transform(corner))
}

impl DocumentDiagram {
    fn new(
        diagram: Diagram,
        shapes: &[DiagramShape],
        frame: EmuRect,
        theme: ThemeContext<'_>,
    ) -> Self {
        fn place(
            shape: &DiagramShape,
            outer: &Transform2D,
            shown: &FxHashMap<&str, Vec<&SmallStr>>,
            theme: ThemeContext<'_>,
            placed: &mut Vec<PlacedShape>,
        ) {
            let own = shape.properties.transform.unwrap_or_default();
            let mut transform = own.out_of_group(outer);
            if !shape.children.is_empty() {
                transform.children.get_or_insert(own.bounds);
                for child in &shape.children {
                    place(child, &transform, shown, theme, placed);
                }
                return;
            }
            let nodes = shown.get(&*shape.model_id).into_iter().flatten();
            let color = shape
                .style
                .as_ref()
                .and_then(|style| style.font_color.as_ref());
            let first = shape.text.as_ref().and_then(|text| {
                let run = text.paragraphs.first()?.runs.first()?;
                run.properties.size
            });
            placed.push(PlacedShape {
                size: first,
                place: transform,
                text: shape.text_transform.map(|text| text.out_of_group(outer)),
                has_text: shape.text.is_some(),
                color: color.map(|color| theme.resolve(color)),
                nodes: nodes.map(|node| SmallStr::clone(node)).collect(),
            });
        }
        let frame = Transform2D {
            children: Some(frame),
            ..Transform2D::new(frame)
        };
        let mut placed = Vec::new();
        {
            let shown = shown_nodes(&diagram.data);
            for shape in shapes {
                place(shape, &frame, &shown, theme, &mut placed);
            }
        }
        Self {
            diagram,
            shapes: placed,
        }
    }

    /// The size that the text of a node has in its shape, in hundredths of a point.
    pub fn text_size(&self, node: &str) -> Option<i32> {
        let mut shapes = self.shapes.iter().filter(|shape| shape.has_text);
        let is_first = |shape: &&PlacedShape| shape.nodes.first().is_some_and(|id| id == node);
        shapes.find(is_first)?.size
    }

    /// The node whose shape is at a point of the frame, in pixels.
    pub fn hit(&self, at: Point) -> Option<&SmallStr> {
        let is_hit = |place: &Transform2D| {
            let inverse = place.matrix().try_invert();
            let point = inverse.map(|inverse| inverse.transform(at));
            point.is_some_and(|point| Rect::from_size(place.size()).contains(point))
        };
        let shapes = self.shapes.iter().rev();
        let mut shapes = shapes.filter(|shape| !shape.nodes.is_empty());
        let hit = shapes.find(|shape| {
            is_hit(&shape.place) || shape.has_text && shape.text.as_ref().is_some_and(is_hit)
        });
        hit?.nodes.first()
    }

    /// The corners of the shapes of a node in the frame, in pixels: of those with its text, or of
    /// all where none has one.
    pub fn outlines(&self, node: &str) -> Vec<[Point; 4]> {
        let of_node = |shape: &&PlacedShape| shape.nodes.iter().any(|shown| shown == node);
        let shapes: Vec<&PlacedShape> = self.shapes.iter().filter(of_node).collect();
        let has_text = shapes.iter().any(|shape| shape.has_text);
        let shapes = shapes.iter().filter(|shape| shape.has_text || !has_text);
        shapes.map(|shape| corners(&shape.place)).collect()
    }

    /// The places for texts that are still empty.
    pub fn empty_places(&self) -> Vec<EmptyPlace> {
        let data = &self.diagram.data;
        let is_empty = |node: &SmallStr| {
            let text = data.point(node).and_then(|point| point.text.as_ref());
            text.is_none_or(|text| text.is_empty())
        };
        let shapes = self.shapes.iter().filter(|shape| {
            shape.has_text && !shape.nodes.is_empty() && shape.nodes.iter().all(is_empty)
        });
        let place = |shape: &PlacedShape| {
            let place = shape.text.as_ref().unwrap_or(&shape.place);
            let size = place.size();
            let middle = Point::new(size.width / 2.0, size.height / 2.0);
            EmptyPlace {
                middle: place.matrix().transform(middle),
                size,
                color: shape.color,
            }
        };
        shapes.map(place).collect()
    }
}

impl PagePainter {
    /// The diagram in a drawing with the shapes that are drawn for it; `None` for another drawing.
    pub fn diagram(&self, layout: &Layout, drawing: &Drawing) -> Option<DocumentDiagram> {
        let document = &layout.context.document;
        let ids = drawing.diagram_ids()?;
        let diagram = read_diagram(&document.diagram_parts(ids)?)?;
        let size = (drawing.width, drawing.height);
        let saved = document.diagram_shapes(ids);
        let saved = saved.map(|(_, shapes)| ferroui_openxml_diagram::drawing::read(&shapes));
        let shapes = saved
            .filter(|shapes| !shapes.is_empty())
            .unwrap_or_else(|| self.lay_out_diagram(layout, &diagram, size).shapes);
        let frame = EmuRect {
            x: 0,
            y: 0,
            width: size.0,
            height: size.1,
        };
        let theme = self.theme(&layout.context);
        let theme = ThemeContext {
            theme: &theme.0,
            map: &theme.1,
        };
        Some(DocumentDiagram::new(diagram, &shapes, frame, theme))
    }

    /// Gives the changed diagrams of a document the shapes that other programs show. It is to be
    /// called before the document is written to a file.
    pub fn complete_diagrams(&self, layout: &Layout, document: &mut Document) {
        for at in document.diagrams_without_shapes() {
            let Some(drawing) = document.drawing_at(&at) else {
                continue;
            };
            let size = (drawing.width, drawing.height);
            let Some(parts) = document.diagram_at(&at) else {
                continue;
            };
            if let Some(diagram) = read_diagram(&parts) {
                let shapes = self.lay_out_diagram(layout, &diagram, size).shapes;
                let parts = write_diagram(&diagram, Some(&shapes), parts.pictures);
                document.complete_diagram(&at, &parts);
            }
        }
    }
}
