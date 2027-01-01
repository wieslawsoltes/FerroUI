//! SVG images in documents: the reader that the drawing crate asks for, on top of `ferroui-svg`.

use crate::recorder::record;
use ferroui_base::Rect;
use ferroui_drawingml::drawing::VectorReader;
use ferroui_svg::SvgDocument;
use std::rc::Rc;

/// The media type of SVG.
const SVG: &str = "image/svg+xml";

/// A reader of SVG images for the image cache of a document. It needs the services of a running
/// application.
///
/// ```ignore
/// renderer.images().add_vector_reader(svg_reader());
/// ```
pub fn svg_reader() -> Box<VectorReader> {
    Box::new(|image, render| {
        if &*image.content_type != SVG {
            return None;
        }
        let document = SvgDocument::parse(&image.data).ok()?;
        let (drawing, area) = (document.to_image(), Rect::from_size(document.size()));
        Some((Rc::new(record(render, |context| drawing.draw(context, area, area))), area.size()))
    })
}
