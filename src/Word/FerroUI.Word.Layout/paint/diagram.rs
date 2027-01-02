//! Diagrams (SmartArt): their shapes, as they were saved or as the layout of the diagram makes
//! them.

use super::chart::PartImages;
use super::{PagePainter, PaintOptions, Sheet};
use crate::Layout;
use ferroui_drawingml::diagram::DiagramShape;
use ferroui_drawingml::drawing::{Painter as ShapePainter, Scene, ShapeInput};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::{
    Appearance, FontIndex, Geometry, ShapeStyle, Styled, ThemeContext,
};
use ferroui_drawingml::text::{
    BodyProperties, CharacterProperties, ListStyle, ParagraphProperties, TextBody, TextFont,
    TextInput, TextLayout,
};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::{Matrix, Rect, Size};
use ferroui_openxml::{Element, Relationships};
use ferroui_openxml_diagram::{Diagram, DiagramLayout};
use ferroui_word_model::edit::DiagramParts;
use std::rc::Rc;
use std::sync::Arc;

/// Reads what is in the parts of a diagram.
pub fn read_diagram(parts: &DiagramParts) -> Option<Diagram> {
    use ferroui_openxml_diagram::model::*;
    Some(Diagram {
        data: DataModel::read(&parts.data).ok()?,
        layout: LayoutDefinition::read(parts.layout.clone()).ok()?,
        style: StyleDefinition::read(parts.style.clone()).ok()?,
        colors: ColorsDefinition::read(parts.colors.clone()).ok()?,
    })
}

/// The parts of a diagram for a document. `shapes` are those that other programs show. They can be
/// left away while the diagram is edited, see [`PagePainter::complete_diagrams`]. `pictures` are
/// those of the nodes.
pub fn write_diagram(
    diagram: &Diagram,
    shapes: Option<&[DiagramShape]>,
    pictures: Relationships,
) -> DiagramParts {
    let mut data = diagram.data.clone();
    // The name that the relationship of the shapes gets is known when the document is written.
    data.set_drawing_relationship(shapes.map(|_| "rId0"));
    DiagramParts {
        data: data.write(),
        layout: Element::clone(diagram.layout.element()),
        style: Element::clone(diagram.style.element()),
        colors: Element::clone(diagram.colors.element()),
        shapes: shapes.map(ferroui_openxml_diagram::drawing::write),
        pictures,
    }
}

impl PagePainter {
    /// Lays out a diagram with the fonts and the colors of a document. The size is in EMU.
    pub fn lay_out_diagram(
        &self,
        layout: &Layout,
        diagram: &Diagram,
        size: (i64, i64),
    ) -> DiagramLayout {
        let theme = self.theme(&layout.context);
        let theme = ThemeContext {
            theme: &theme.0,
            map: &theme.1,
        };
        diagram.layout(size.0, size.1, theme, &layout.context.text)
    }

    /// Draws a diagram that is not on a page, with the colors and the fonts of the document. The
    /// size is in pixels.
    pub fn draw_diagram(&self, layout: &Layout, diagram: &Diagram, size: Size) -> Scene {
        let bounds = EmuRect::from_pixels(Rect::from_size(size));
        let made = self.lay_out_diagram(layout, diagram, (bounds.width, bounds.height));
        let sheet = layout.sheet(0, self, PaintOptions::default());
        let images = PartImages {
            package: layout.context.document.package(),
            part: "",
        };
        let group = Transform2D {
            children: Some(bounds),
            ..Transform2D::new(bounds)
        };
        let mut scene = Scene::new();
        for shape in &made.shapes {
            sheet.diagram_shape(
                &mut scene,
                &sheet.shape_painter(&images),
                shape,
                &group,
                None,
            );
        }
        scene
    }
}

/// The font and the color that the style of a shape gives to its text.
fn font_of(style: &ShapeStyle) -> ListStyle {
    let fonts = match style.font {
        FontIndex::Major => Some(["+mj-lt", "+mj-ea", "+mj-cs"]),
        FontIndex::Minor => Some(["+mn-lt", "+mn-ea", "+mn-cs"]),
        FontIndex::None => None,
    };
    let font = |index: usize| fonts.map(|fonts| TextFont::new(fonts[index]));
    let characters = CharacterProperties {
        fill: style.font_color.clone().map(Fill::Solid),
        latin: font(0),
        east_asian: font(1),
        complex: font(2),
        ..CharacterProperties::default()
    };
    ListStyle::uniform(ParagraphProperties {
        characters: Some(Arc::new(characters)),
        ..ParagraphProperties::default()
    })
}

impl Sheet<'_> {
    /// Draws a diagram from the identifiers of its parts (`dgm:relIds`): the shapes that it was
    /// saved with, or else those of its layout.
    pub(super) fn diagram(&self, scene: &mut Scene, ids: &Element, frame: &Transform2D) {
        let document = &self.context.document;
        let bounds = frame.bounds;
        let shapes = || {
            let (part, drawing) = document.diagram_shapes(ids)?;
            Some((part, ferroui_openxml_diagram::drawing::read(&drawing)))
        };
        let layout = || {
            let part = document.diagram_data_part(ids)?;
            let diagram = read_diagram(&document.diagram_parts(ids)?)?;
            let theme = self.theme_context();
            let layout = diagram.layout(bounds.width, bounds.height, theme, &self.context.text);
            Some((part, layout.shapes))
        };
        let saved = shapes().filter(|(_, shapes)| !shapes.is_empty());
        let Some((part, shapes)) = saved.or_else(layout) else {
            return;
        };
        let images = PartImages {
            package: document.package(),
            part,
        };
        let painter = self.shape_painter(&images);
        // The shapes are in the coordinates of the frame.
        let group = Transform2D {
            children: Some(EmuRect {
                x: 0,
                y: 0,
                ..bounds
            }),
            ..*frame
        };
        for shape in &shapes {
            self.diagram_shape(scene, &painter, shape, &group, None);
        }
    }

    fn diagram_shape(
        &self,
        scene: &mut Scene,
        painter: &ShapePainter<'_>,
        shape: &DiagramShape,
        outer: &Transform2D,
        group_fill: Option<&Styled<Fill>>,
    ) {
        let own = shape.properties.transform.unwrap_or_default();
        let transform = own.out_of_group(outer);
        if !shape.children.is_empty() {
            let mut group = transform;
            group.children.get_or_insert(own.bounds);
            let fill = match &shape.properties.fill {
                Some(Fill::Group) | None => group_fill.cloned(),
                Some(fill) => Some(Styled {
                    value: fill.clone(),
                    placeholder: None,
                }),
            };
            for child in &shape.children {
                self.diagram_shape(scene, painter, child, &group, fill.as_ref());
            }
            return;
        }
        let size = transform.size();
        let geometry = match &shape.properties.geometry {
            Some(geometry) => geometry.evaluate(size),
            None => Geometry::rectangle().evaluate(size),
        };
        let appearance = Appearance::resolve(
            &[&shape.properties],
            shape.style.as_ref(),
            group_fill,
            painter.context,
        );
        let matrix = transform.matrix();
        let text = shape.text.as_ref().filter(|text| !text.is_empty());
        // The text of a diagram has a place of its own, which can be turned the other way.
        let place = shape.text_transform.map(|place| place.out_of_group(outer));
        let area = match &place {
            Some(place) => Rect::from_size(place.size()),
            None => geometry.text_rectangle,
        };
        let text_matrix = match &place {
            Some(place) => place.matrix(),
            None => Transform2D {
                flips_horizontally: false,
                flips_vertically: false,
                ..transform
            }
            .matrix(),
        };
        let input = ShapeInput {
            size,
            geometry: &geometry,
            appearance: &appearance,
            content: None,
            transform: matrix,
        };
        scene.transformed(&Rc::new(painter.shape(&input)), matrix);
        if let Some(text) = text {
            let drawn = self.diagram_text(painter, text, shape.style.as_ref(), area, text_matrix);
            scene.transformed(&Rc::new(drawn), text_matrix);
        }
    }

    fn diagram_text(
        &self,
        painter: &ShapePainter<'_>,
        text: &TextBody,
        style: Option<&ShapeStyle>,
        area: Rect,
        matrix: Matrix,
    ) -> Scene {
        let properties: &BodyProperties = &text.properties;
        let styles = style.map(font_of).unwrap_or_default();
        let layout = TextLayout::new(
            &self.context.text,
            TextInput {
                body: text,
                properties,
                styles: &styles,
                fonts: &painter.context.theme.fonts,
                area,
                field: &|_| None,
            },
        );
        painter.text(&layout, matrix.m12.atan2(matrix.m11))
    }
}
