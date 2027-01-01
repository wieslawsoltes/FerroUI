//! The part with the shapes that a diagram came out with (`dsp:drawing`), which programs show that
//! do not lay out diagrams.
//!
//! In the file the rotation of a text adds to the one of its shape. Here the place of a text is the
//! one it is drawn at, whatever the shape does.

use ferroui_drawingml::diagram::{read_drawing, DiagramShape};
use ferroui_drawingml::properties::ShapeProperties;
use ferroui_drawingml::transform::Transform2D;
use ferroui_openxml::{Element, Ns, SmallStr};

const FULL_TURN: i32 = 21_600_000;

/// Reads the shapes of `dsp:drawing`, from the back to the front.
pub fn read(drawing: &Element) -> Vec<DiagramShape> {
    let mut shapes = read_drawing(drawing);
    shapes.iter_mut().for_each(|shape| to_place(shape, 0));
    shapes
}

fn to_place(shape: &mut DiagramShape, depth: usize) {
    if depth > 32 {
        return;
    }
    let own = shape.properties.transform.unwrap_or_default();
    if let Some(text) = &mut shape.text_transform {
        // The first versions left out that the text of a shape on its side is upright. Its box is
        // then as wide as the shape is high.
        let is_upright = text.rotation == 0
            && own.is_sideways()
            && (text.bounds.width > text.bounds.height) != (own.bounds.width > own.bounds.height);
        if !is_upright {
            text.rotation = (text.rotation + own.rotation).rem_euclid(FULL_TURN);
        }
    }
    shape
        .children
        .iter_mut()
        .for_each(|child| to_place(child, depth + 1));
}

/// Writes the shapes of a diagram as `dsp:drawing`.
pub fn write(shapes: &[DiagramShape]) -> Element {
    let tree = Element::new(Ns::DSP, "spTree")
        .with_child(names("nvGrpSpPr", "cNvGrpSpPr", ""))
        .with_child(Element::new(Ns::DSP, "grpSpPr"))
        .with_children(shapes.iter().map(write_shape));
    Element::new(Ns::DSP, "drawing")
        .with_declaration(Ns::DGM)
        .with_declaration(Ns::DSP)
        .with_declaration(Ns::A)
        .with_child(tree)
}

fn names(all: &str, kind: &str, name: &str) -> Element {
    let own = Element::new(Ns::DSP, "cNvPr")
        .with_attr("id", "0")
        .with_attr("name", name);
    Element::new(Ns::DSP, all)
        .with_child(own)
        .with_child(Element::new(Ns::DSP, kind))
}

fn write_shape(shape: &DiagramShape) -> Element {
    let model_id = if shape.model_id.is_empty() {
        SmallStr::from("0")
    } else {
        shape.model_id.clone()
    };
    if !shape.children.is_empty() {
        return Element::new(Ns::DSP, "grpSp")
            .with_child(names("nvGrpSpPr", "cNvGrpSpPr", &shape.name))
            .with_child(shape.properties.write(Ns::DSP, "grpSpPr"))
            .with_children(shape.children.iter().map(write_shape));
    }
    let mut properties = ShapeProperties::clone(&shape.properties);
    properties
        .geometry
        .get_or_insert_with(ferroui_drawingml::properties::Geometry::rectangle);
    let mut element = Element::new(Ns::DSP, "sp")
        .with_attr("modelId", model_id)
        .with_child(names("nvSpPr", "cNvSpPr", &shape.name))
        .with_child(properties.write(Ns::DSP, "spPr"));
    if let Some(style) = &shape.style {
        element.push(style.write(Ns::DSP));
    }
    if let Some(text) = &shape.text {
        element.push(text.write(Ns::DSP, "txBody"));
        if let Some(place) = shape.text_transform {
            let own = properties
                .transform
                .map_or(0, |transform| transform.rotation);
            // Office writes the shorter way around.
            let mut rotation = (place.rotation - own).rem_euclid(FULL_TURN);
            if rotation > FULL_TURN / 2 {
                rotation -= FULL_TURN;
            }
            let place = Transform2D { rotation, ..place };
            let mut transform = place.write(Ns::DSP);
            transform.local = "txXfrm".into();
            element.push(transform);
        }
    }
    element
}
