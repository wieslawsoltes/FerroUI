//! Shapes that are as high as their text, and text that gets smaller to fit into its shape.

use super::Editor;
use crate::model::ShapeContent;
use crate::render::{Equations, LaidShape, SlideRenderer};
use ferroui_drawingml::text::{Autofit, FitStep, TextAlignment, TextAnchor, TextInput, TextLayout, TextObjects};
use ferroui_drawingml::transform::Transform2D;
use ferroui_geometry::{Point, Rect, Size};
use ferroui_openxml::units::pixels_to_emu;
use std::sync::Arc;

/// What a shape has to be changed to for its text.
enum Fitted {
    Text(Autofit),
    /// A size, and the point of the shape that stays where it is, in parts of the size.
    Shape(Size, Point),
}

impl SlideRenderer {
    fn fitted(&self, laid: &LaidShape) -> Option<Fitted> {
        if let (Some(table), ShapeContent::Table(_)) = (&laid.table, &laid.shape.content) {
            let size = table.size();
            return Some(Fitted::Shape(size, Point::new(0.0, 0.0)));
        }
        let (text, body) = (laid.text.as_ref()?, laid.shape.text.as_ref()?);
        let fonts = &laid.context().theme.fonts;
        let equations = Equations { math: self.math_context(), context: laid.context(), shows_empty: true };
        let objects = Some(&equations as &dyn TextObjects);
        let input = |area: Rect| TextInput {
            body,
            properties: &text.properties,
            styles: &text.styles,
            fonts,
            area,
            field: &|_| None,
        };
        match text.properties.autofit? {
            Autofit::None => None,
            Autofit::Shrink { .. } => {
                let step = match body.is_empty() {
                    true => FitStep::FULL,
                    false => TextLayout::fit_with_objects(self.text_context(), input(text.area), objects).step,
                };
                Some(Fitted::Text(step.autofit()))
            }
            Autofit::Shape => {
                let size = laid.size();
                let layout = TextLayout::with_objects(self.text_context(), input(text.area), objects);
                let needed = layout.needed_size(&text.properties);
                let is_turned = layout.is_turned();
                // What the outline leaves around the area for the text stays as it is.
                let around = (size.width - text.area.width, size.height - text.area.height);
                let (is_free, is_fixed) = (!text.properties.wraps(), text.properties.wraps());
                let (width, height) = match is_turned {
                    // The lines of such a text go down.
                    true => (needed.width + around.0, if is_fixed { size.height } else { needed.height + around.1 }),
                    false => (if is_free { needed.width + around.0 } else { size.width }, needed.height + around.1),
                };
                let across = match text.properties.anchor() {
                    TextAnchor::Top => 0.0,
                    TextAnchor::Bottom => 1.0,
                    _ => 0.5,
                };
                let first = layout.paragraphs.first().and_then(|paragraph| paragraph.properties.alignment);
                let along = match first.unwrap_or(TextAlignment::Left) {
                    TextAlignment::Center => 0.5,
                    TextAlignment::Right => 1.0,
                    _ => 0.0,
                };
                // Text that runs from top to bottom has its first line at the right.
                let fixed = if is_turned { Point::new(1.0 - across, along) } else { Point::new(along, across) };
                Some(Fitted::Shape(Size::new(width, height), fixed))
            }
        }
    }
}

/// Gives a place another size. `fixed` is the point that does not move, in parts of the size.
pub(super) fn resized(transform: &Transform2D, size: (i64, i64), fixed: Point) -> Transform2D {
    let mut result = *transform;
    (result.bounds.width, result.bounds.height) = (size.0.max(0), size.1.max(0));
    let at = |transform: &Transform2D| {
        let size = transform.size();
        Point::new(size.width * fixed.x, size.height * fixed.y) * transform.matrix()
    };
    let (before, after) = (at(transform), at(&result));
    result.bounds.x += pixels_to_emu(before.x - after.x);
    result.bounds.y += pixels_to_emu(before.y - after.y);
    result
}

impl Editor {
    /// Lets shapes of the sheet grow with their text, or the text shrink.
    pub(super) fn fit(&mut self, shapes: &[u32]) {
        let laid = self.laid();
        for id in shapes {
            let Some(shape) = laid.shape(*id) else { continue };
            let fitted = self.renderer.fitted(shape);
            let transform = shape.transform;
            match fitted {
                Some(Fitted::Text(autofit)) => {
                    let current = shape.text.as_ref().and_then(|text| text.properties.autofit);
                    if current.is_none_or(|current| current != autofit) {
                        self.change_sheet(|sheet| {
                            sheet.change_shape(*id, |shape| {
                                Arc::make_mut(&mut shape.text_mut().properties).autofit = Some(autofit);
                            })
                        });
                    }
                }
                Some(Fitted::Shape(size, fixed)) => {
                    let old = transform.bounds;
                    let new = (pixels_to_emu(size.width), pixels_to_emu(size.height));
                    // Half a pixel is nothing that was typed.
                    let is_close = |one: i64, two: i64| (one - two).abs() < 4_762;
                    if !is_close(new.0, old.width) || !is_close(new.1, old.height) {
                        let changed = resized(&transform, new, fixed);
                        self.set_transforms(&[(*id, changed)]);
                    }
                }
                None => {}
            }
        }
    }
}
