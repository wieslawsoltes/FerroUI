//! What new shapes, lines and text boxes look like: the theme keeps it as the defaults of its
//! objects (ECMA-376 Part 1, 20.1.6.7).

use super::Editor;
use crate::model::{Shape, ShapeContent};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{ShapeProperties, ShapeStyle};
use ferroui_drawingml::text::{BodyProperties, CharacterProperties, ListStyle, ParagraphProperties};
use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

/// The kinds of objects with a default of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DefaultKind {
    Shape,
    Line,
    TextBox,
}

impl DefaultKind {
    /// The kind of a shape; `None` for pictures, tables and the like, which have no default.
    pub fn of(shape: &Shape) -> Option<Self> {
        match shape.content {
            ShapeContent::Connector => Some(Self::Line),
            ShapeContent::Shape if shape.is_text_box() => Some(Self::TextBox),
            ShapeContent::Shape => Some(Self::Shape),
            _ => None,
        }
    }

    fn element(self) -> &'static str {
        match self {
            Self::Shape => "spDef",
            Self::Line => "lnDef",
            Self::TextBox => "txDef",
        }
    }
}

/// A fill that the theme can have: pictures belong to the slide, and groups to their shapes.
fn kept(fill: &Option<Fill>) -> Option<Fill> {
    fill.clone().filter(|fill| !matches!(fill, Fill::Picture(_) | Fill::Group))
}

/// The look of a shape as the default of its kind.
fn default_of(shape: &Shape, kind: DefaultKind) -> Element {
    let own = &shape.properties;
    let properties = ShapeProperties {
        fill: kept(&own.fill),
        line: own.line.clone(),
        effects: own.effects.clone(),
        scene: own.scene.clone(),
        shape: own.shape.clone(),
        ..ShapeProperties::default()
    };
    let (mut body, mut paragraph) = (BodyProperties::default(), ParagraphProperties::default());
    if let Some(text) = shape.text.as_deref() {
        body = BodyProperties { other: Vec::new(), ..BodyProperties::clone(&text.properties) };
        if let Some(first) = text.paragraphs.first() {
            let characters = first.runs.first().map(|run| &run.properties).or(first.end.as_ref());
            let characters = characters.map(|characters| CharacterProperties {
                fill: kept(&characters.fill),
                language: None,
                alternative_language: None,
                click: None,
                hover: None,
                other: Vec::new(),
                extensions: None,
                ..CharacterProperties::clone(characters)
            });
            paragraph = ParagraphProperties {
                level: None,
                characters: Some(Arc::new(characters.unwrap_or_default())),
                extensions: None,
                ..ParagraphProperties::clone(&first.properties)
            };
        }
    }
    let list = ListStyle { default: Some(Arc::new(paragraph)), ..ListStyle::default() };
    let mut element = Element::new(Ns::A, kind.element())
        .with_child(properties.write(Ns::A, "spPr"))
        .with_child(body.write())
        .with_child(list.write(Ns::A, "lstStyle"));
    if let Some(style) = &shape.style {
        element = element.with_child(style.write(Ns::A));
    }
    element
}

/// Gives a new shape the look of a default. What the shape says because of how it was drawn stays.
fn start_from(shape: &mut Shape, kind: DefaultKind, default: &Element) {
    let properties = default.child_local("spPr").map(ShapeProperties::read).unwrap_or_default();
    let style = default.child_local("style").map(ShapeStyle::read);
    // Without a style the default has to say the look itself, or there would be none.
    if style.is_some() || properties.fill.is_some() || properties.line.is_some() {
        shape.style = style.map(Arc::new);
    }
    let own = shape.properties_mut();
    let fill = kept(&properties.fill);
    own.fill = match kind {
        // A line that was drawn by hand has no fill, whatever shapes have.
        DefaultKind::Shape => own.fill.take().or(fill),
        _ => fill.or(own.fill.take()),
    };
    own.line = match (properties.line, own.line.take()) {
        (Some(line), Some(own)) => {
            let mut line = Line::clone(&line);
            (line.head, line.tail) = (own.head.or(line.head), own.tail.or(line.tail));
            Some(Arc::new(line))
        }
        (line, own) => line.or(own),
    };
    own.effects = properties.effects;
    (own.scene, own.shape) = (properties.scene, properties.shape);
    let Some(text) = shape.text.as_mut().map(Arc::make_mut) else { return };
    if let Some(mut body) = default.child_local("bodyPr").map(BodyProperties::read) {
        let own = Arc::make_mut(&mut text.properties);
        body.anchor = body.anchor.or(own.anchor);
        if kind == DefaultKind::TextBox {
            // How wide the box gets is from how it was drawn.
            (body.wrap, body.autofit) = (own.wrap.take(), own.autofit.take());
        }
        *own = body;
    }
    let list = default.child_local("lstStyle").map(ListStyle::read).unwrap_or_default();
    let Some(level) = list.level(0) else { return };
    let mut paragraph = ParagraphProperties::clone(level);
    let characters = paragraph.characters.take();
    text.change_paragraphs(text.all(), |own| own.apply(&paragraph));
    if let Some(characters) = characters.filter(|characters| **characters != CharacterProperties::default()) {
        text.change_characters(text.all(), |own| own.apply(&characters));
    }
}

impl Editor {
    /// The kind of the selected shape, when new ones can get its look.
    pub fn default_kind(&self) -> Option<DefaultKind> {
        match self.state.selection.shapes[..] {
            [shape] => DefaultKind::of(&self.laid().shape(shape)?.shape),
            _ => None,
        }
    }

    /// Lets new shapes of the kind of the selected one look like it, in all slides with this theme.
    pub fn set_as_default(&mut self) -> bool {
        let (Some(kind), [shape]) = (self.default_kind(), &self.state.selection.shapes[..]) else { return false };
        let Some(shape) = self.laid().shape(*shape).map(|laid| Arc::clone(&laid.shape)) else { return false };
        let master = self.master();
        let default = default_of(&shape, kind);
        self.run("Set as Default", None, |editor| {
            editor.state.document.change_theme(master, |theme| theme.set_object_default(default));
            true
        })
    }

    /// Gives a shape that is about to be added the look that the theme has for new ones.
    pub fn start_from_default(&self, shape: &mut Shape) {
        let Some(kind) = DefaultKind::of(shape) else { return };
        let theme = self.document().theme(self.master());
        if let Some(default) = theme.object_default(kind.element()) {
            start_from(shape, kind, default);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{check, editor};
    use super::*;
    use crate::edit::{ConnectorEnd, ConnectorKind, Selection, TextPlace};
    use ferroui_drawingml::color::DrawingColor;
    use ferroui_drawingml::properties::Geometry;
    use ferroui_drawingml::transform::EmuRect;
    use ferroui_geometry::Point;

    fn place(x: i64) -> EmuRect {
        EmuRect::new(x, 1_000_000, 1_000_000, 1_000_000)
    }

    #[test]
    fn a_new_shape_starts_from_the_default() {
        let mut editor = editor();
        let red = Fill::Solid(DrawingColor::rgb(0xFF_0000));
        let first = Shape::drawn(Geometry::of_name("rect"), place(0));
        let first = editor.insert_shape("Insert Shape", first, "Rectangle").unwrap();
        editor.set_fill(&red);
        editor.edit_shape(TextPlace { shape: first, cell: None }, false);
        editor.insert_text("One");
        editor.select(Selection::shape(first));
        editor.change_characters("Bold", |own, _| own.bold = Some(true));
        assert_eq!(editor.default_kind(), Some(DefaultKind::Shape));
        assert!(editor.set_as_default());
        let mut shape = Shape::drawn(Geometry::of_name("ellipse"), place(2_000_000));
        editor.start_from_default(&mut shape);
        assert_eq!(shape.properties.fill, Some(red));
        assert!(
            matches!(&shape.properties.geometry, Some(Geometry::Preset(preset)) if preset.shape.name() == "ellipse")
        );
        let id = editor.insert_shape("Insert Shape", shape, "Oval").unwrap();
        editor.edit_shape(TextPlace { shape: id, cell: None }, false);
        editor.insert_text("Two");
        let back = check(&editor);
        let sheet = back.slide(0);
        let text = sheet.shape(id).unwrap().text.clone().unwrap();
        assert_eq!((text.text().as_str(), text.paragraphs[0].runs[0].properties.bold), ("Two", Some(true)));
        assert!(back.theme(0).object_default("spDef").is_some());
        // An open line keeps being one.
        let path = [Point::new(0.0, 0.0), Point::new(50.0, 50.0)];
        let path = [
            ferroui_drawingml::geometry::PathCommand::MoveTo(path[0]),
            ferroui_drawingml::geometry::PathCommand::LineTo(path[1]),
        ];
        let mut line = Shape::drawn_path(&path).unwrap();
        editor.start_from_default(&mut line);
        assert_eq!(line.properties.fill, Some(Fill::None));
        // Undo takes the default away again.
        while editor.undo() {}
        let mut shape = Shape::drawn(Geometry::of_name("rect"), place(0));
        editor.start_from_default(&mut shape);
        assert_eq!(shape.properties.fill, None);
    }

    #[test]
    fn lines_and_text_boxes_have_defaults_of_their_own() {
        let mut editor = editor();
        let end = |x: f64| ConnectorEnd { point: Point::new(x, 100.0), connection: None };
        editor.insert_connector(ConnectorKind::Straight, end(0.0), end(100.0), |_| {}).unwrap();
        let green = Line::solid(DrawingColor::rgb(0x00_FF00), 38_100);
        editor.change_shapes("Shape Outline", |shape, _| {
            shape.properties_mut().line = Some(Arc::new(green.clone()));
        });
        assert_eq!(editor.default_kind(), Some(DefaultKind::Line));
        assert!(editor.set_as_default());
        let arrow = ferroui_drawingml::line::LineEnd::new(ferroui_drawingml::line::ArrowKind::Triangle);
        let id = editor
            .insert_connector(ConnectorKind::Straight, end(0.0), end(50.0), |shape| {
                let mut line = shape.properties.line.as_deref().cloned().unwrap_or_default();
                line.tail = Some(arrow);
                shape.properties_mut().line = Some(Arc::new(line));
            })
            .unwrap();
        let line = editor.sheet().shape(id).unwrap().properties.line.clone().unwrap();
        assert_eq!(*line, Line { tail: line.tail, ..green });
        assert!(line.tail.is_some());

        let filled = Fill::Solid(DrawingColor::rgb(0x00FF_FF00));
        editor.insert_shape("Text Box", Shape::drawn_text_box(place(0), true), "TextBox").unwrap();
        editor.set_fill(&filled);
        assert!(editor.set_as_default());
        let mut text = Shape::drawn_text_box(place(0), false);
        let wrap = text.text.as_ref().unwrap().properties.wrap;
        editor.start_from_default(&mut text);
        assert_eq!(text.properties.fill, Some(filled));
        assert_eq!(text.text.as_ref().unwrap().properties.wrap, wrap);
        check(&editor);
    }
}
