//! Charts.

use super::Sheet;
use crate::page::Layout;
use ferroui_drawingml::drawing::{Image, ImageSource, Painter as ShapePainter, Scene};
use ferroui_drawingml::properties::ThemeContext;
use ferroui_geometry::{Matrix, Size};
use ferroui_openxml::{rel, Element, Ns, Package};
use ferroui_openxml_charts::{ChartDrawing, ChartSpace, Defaults};
use std::rc::Rc;

/// A chart of a document as it was drawn.
pub struct DocumentChart {
    pub space: Rc<ChartSpace>,
    pub drawing: ChartDrawing,
}

/// The pictures that a part of the file refers to itself.
pub(super) struct PartImages<'a> {
    pub package: &'a Package,
    pub part: &'a str,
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

impl super::PagePainter {
    /// Draws a chart that is not on a page, with the colors and the fonts of the document.
    pub fn draw_chart(&self, layout: &Layout, space: &ChartSpace, size: Size) -> ChartDrawing {
        let theme = self.theme(&layout.context);
        let painter = ShapePainter {
            render: &*self.ink.render,
            images: &self.images,
            source: &PartImages {
                package: layout.context.document.package(),
                part: "",
            },
            context: ThemeContext {
                theme: &theme.0,
                map: &theme.1,
            },
        };
        ferroui_openxml_charts::draw(space, size, &painter, &layout.context.text)
    }
}

impl Sheet<'_> {
    /// Draws the chart a reference (`c:chart` or `cx:chart`) leads to.
    pub(super) fn chart(&self, scene: &mut Scene, item: &Element, size: Size, matrix: Matrix) {
        let document = &self.context.document;
        let id = item.attr_ns(Ns::R, "id").unwrap_or_default();
        let Some(part) = document
            .resources
            .of_attribute(id)
            .filter(|resource| !resource.external)
        else {
            return;
        };
        let package = document.package();
        let version = document.extended.get("AppVersion");
        let style = id.parse().ok().and_then(|id| document.chart_style(id));
        let space = package
            .part(&part.target)
            .and_then(|part| part.element().ok())
            .and_then(|element| {
                let defaults = Defaults::of_version(version.as_deref());
                ChartSpace::read_styled(&element, style.as_ref(), defaults).ok()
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
        *self.chart.borrow_mut() = Some(Rc::new(DocumentChart {
            space: Rc::new(space),
            drawing,
        }));
    }
}
