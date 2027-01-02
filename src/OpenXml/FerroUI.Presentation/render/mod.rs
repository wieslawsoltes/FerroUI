//! Slides as they are seen.
//!
//! A [`SlideRenderer`] lays a sheet out into a [`LaidSheet`]: where every shape is, its outline, how
//! it is painted, and the lines of its text. What is drawn for a shape is a
//! [`Scene`](ferroui_drawingml::drawing::Scene) that is made when it is first drawn, and kept. When
//! a sheet is laid out again, the shapes that did not change are taken over with their scenes, so a
//! change costs as much as the shapes it is about.

mod animated;
mod charts;
mod equation;
mod fields;
mod hit;
mod lay_out;
mod morph;
mod paint;
#[cfg(test)]
pub(crate) mod tests;
mod tones;

pub use animated::{ShapeLook, States};
pub use charts::SlideChart;
pub use equation::LaidEquation;
pub(crate) use equation::{equation_in, Equations};
pub use fields::{FieldValues, SlideTime};
pub use hit::{Hit, HitPart};
pub use lay_out::{LaidShape, LaidSheet, LaidText};
pub use paint::{GraphicInput, GraphicRenderer};
pub use tones::SheetColors;

use crate::model::{SheetContext, SheetKind};
use ferroui_document_text::TextContext;
use ferroui_drawingml::drawing::ImageCache;
use ferroui_openxml_math::MathContext;
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;
use std::cell::RefCell;
use std::rc::Rc;

/// For whom a sheet is laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderOptions {
    pub fields: FieldValues,
    /// Whether empty placeholders show what they are for, as in an editor. In a show and in a
    /// picture of a slide they are not seen.
    pub shows_prompts: bool,
    pub colors: SheetColors,
}

/// The shapes of a layout or a master, which many slides show behind their own.
struct Behind {
    context: SheetContext,
    kind: SheetKind,
    fields: FieldValues,
    colors: SheetColors,
    shapes: Rc<[Rc<LaidShape>]>,
}

/// Lays out and draws sheets with a render backend. It belongs to one thread, and holds what slides
/// have in common: fonts, decoded pictures, and the shapes of layouts and masters.
pub struct SlideRenderer {
    render: Rc<dyn IPlatformRenderInterface>,
    text: Rc<TextContext>,
    math: MathContext,
    images: ImageCache,
    graphics: Vec<Box<dyn GraphicRenderer>>,
    behind: RefCell<Vec<Behind>>,
}

impl SlideRenderer {
    pub fn new(render: Rc<dyn IPlatformRenderInterface>, text: TextContext) -> Self {
        let images = ImageCache::default();
        images.add_vector_reader(ferroui_metafile::vector_reader());
        let text = Rc::new(text);
        let math = MathContext::new(Rc::clone(&text), Rc::clone(&render));
        Self { render, text, math, images, graphics: Vec::new(), behind: RefCell::default() }
    }

    /// Adds a renderer of charts or of other graphics in frames.
    pub fn add_graphics(&mut self, renderer: Box<dyn GraphicRenderer>) {
        self.graphics.push(renderer);
    }

    pub fn text_context(&self) -> &TextContext {
        &self.text
    }

    /// The fonts of equations.
    pub fn math_context(&self) -> &MathContext {
        &self.math
    }

    pub fn images(&self) -> &ImageCache {
        &self.images
    }

    pub fn render_interface(&self) -> &Rc<dyn IPlatformRenderInterface> {
        &self.render
    }
}
