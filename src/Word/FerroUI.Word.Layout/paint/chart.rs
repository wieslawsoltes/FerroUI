//! Charts, and the shapes of diagrams.

use super::Sheet;
use ferroui_drawingml::diagram::{read_drawing, DiagramShape};
use ferroui_drawingml::drawing::{Image, ImageSource, Painter as ShapePainter, Scene, ShapeInput};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::{Appearance, FontIndex, Geometry, ShapeStyle, Styled};
use ferroui_drawingml::text::{
    BodyProperties, CharacterProperties, ListStyle, ParagraphProperties, TextBody, TextFont,
    TextInput, TextLayout,
};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::{Matrix, Rect, Size};
use ferroui_openxml::{rel, Element, Ns, Package};
use ferroui_openxml_charts::{ChartDrawing, ChartSpace, Defaults};
use std::rc::Rc;
use std::sync::Arc;

/// A chart of a document as it was drawn.
pub struct DocumentChart {
    pub space: ChartSpace,
    pub drawing: ChartDrawing,
}

/// The pictures that a part of the file refers to itself.
struct PartImages<'a> {
    package: &'a Package,
    part: &'a str,
}

impl ImageSource for PartImages<'_> {
    fn image(&self, relationship: &str) -> Option<Image> {
        let uri = self.package.resolve(self.part, relationship)?;
        let part = self.package.part(&uri)?;
        Some(Image {
            data: part.data().ok()?,
            content_type: part.content_type().into(),
        })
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
    /// Draws the chart a reference (`c:chart`) leads to.
    pub(super) fn chart(&self, scene: &mut Scene, item: &Element, size: Size, matrix: Matrix) {
        let document = &self.context.document;
        let Some(part) = item
            .attr_ns(Ns::R, "id")
            .and_then(|id| document.resources.of_attribute(id))
            .filter(|resource| !resource.external)
        else {
            return;
        };
        let package = document.package();
        let version = document.extended.get("AppVersion");
        let space = package
            .part(&part.target)
            .and_then(|part| part.data().ok())
            .and_then(|data| {
                ChartSpace::parse(&data, Defaults::of_version(version.as_deref())).ok()
            });
        let Some(space) = space else { return };
        let images = PartImages {
            package,
            part: &part.target,
        };
        let mut painter = self.shape_painter(&images);
        // A chart from another document keeps the colors it had there.
        let theme = package
            .related(&part.target, rel::THEME_OVERRIDE)
            .and_then(|uri| package.part(&uri)?.element().ok())
            .map(|own| painter.context.theme.with_override(&own));
        if let Some(theme) = &theme {
            painter.context.theme = theme;
        }
        let drawing = ferroui_openxml_charts::draw(&space, size, &painter, &self.context.text);
        scene.transformed(&Rc::new(drawing.scene()), matrix);
        *self.chart.borrow_mut() = Some(Rc::new(DocumentChart { space, drawing }));
    }

    /// Draws the shapes that a diagram (`dgm:relIds`) was saved with.
    pub(super) fn diagram(&self, scene: &mut Scene, ids: &Element, frame: &Transform2D) {
        let document = &self.context.document;
        let Some((part, drawing)) = document.diagram_shapes(ids) else {
            return;
        };
        let images = PartImages {
            package: document.package(),
            part,
        };
        let painter = self.shape_painter(&images);
        let (width, height) = (frame.bounds.width, frame.bounds.height);
        // The shapes are in the coordinates of the frame.
        let group = Transform2D {
            children: Some(EmuRect {
                x: 0,
                y: 0,
                width,
                height,
            }),
            ..*frame
        };
        for shape in &read_drawing(&drawing) {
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
