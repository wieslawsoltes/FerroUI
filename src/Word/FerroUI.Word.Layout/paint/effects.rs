//! The effects of text in newer files: fills, outlines, shadows, glows and reflections.

use super::Sheet;
use crate::context::Rgb;
use ferroui_drawingml::drawing::{fill_brush, line_pen, PaintArea, Scene, ShapeInput};
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::ShapeGeometry;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{Appearance, Styled};
use ferroui_geometry::{Matrix, Size};
use ferroui_openxml::{Element, Ns};
use ferroui_rendering_contracts::media::GlyphRun;
use std::rc::Rc;
use std::sync::Arc;

/// An element of the word processor in the names of DrawingML, which it follows.
fn drawing_element(element: &Element, local: &str) -> Element {
    let mut copy = element.clone();
    copy.visit_mut(&mut |element| {
        element.ns = Ns::A;
        element
            .attributes
            .iter_mut()
            .for_each(|attribute| attribute.ns = Ns::NONE);
    });
    copy.local = local.into();
    copy
}

impl Sheet<'_> {
    /// Draws glyphs with the effects `w14` adds to a run.
    pub fn text_effects(
        &self,
        scene: &mut Scene,
        glyphs: &Rc<GlyphRun>,
        color: Rgb,
        effects: &[Arc<Element>],
    ) {
        let find = |local: &str| effects.iter().find(|effect| &*effect.local == local);
        let bounds = glyphs.bounds();
        self.with_shapes(|painter, _| {
            let colors = painter.context.colors(None);
            let area = PaintArea::new(bounds);
            let fill = find("textFill").and_then(|fill| Fill::find(&drawing_element(fill, "fill")));
            let line = find("textOutline").map(|line| Line::read(&drawing_element(line, "ln")));
            let brush = match &fill {
                Some(Fill::None) => None,
                Some(fill) => fill_brush(painter, fill, &colors, &area),
                None => Some(self.ink.brush(color)),
            };
            let pen = line.filter(Line::is_visible).and_then(|line| {
                let brush = fill_brush(painter, line.fill.as_ref()?, &colors, &area)?;
                Some(line_pen(&line, &brush))
            });
            let mut text = Scene::new();
            let solid = matches!(fill, None | Some(Fill::Solid(_)));
            match (
                solid && pen.is_none(),
                brush,
                glyphs.try_build_geometry_impl(),
            ) {
                (true, Some(brush), _) | (_, Some(brush), None) => {
                    text.glyphs(glyphs.platform_impl(), brush)
                }
                (_, brush, Some(outline)) => {
                    text.geometry(&outline, brush.map(|brush| brush as _), pen)
                }
                _ => {}
            }
            let mut list = Element::new(Ns::A, "effectLst");
            let names = [
                ("glow", "glow"),
                ("shadow", "outerShdw"),
                ("reflection", "reflection"),
            ];
            for (own, name) in names {
                if let Some(effect) = find(own) {
                    list.push(drawing_element(effect, name));
                }
            }
            let effects = Effects::read(&list);
            if effects.is_empty() {
                scene.append(&text);
                return;
            }
            // The effects of a shape without fill and line are those of its text.
            let appearance = Appearance {
                effects: Some(Styled {
                    value: Arc::new(effects),
                    placeholder: None,
                }),
                ..Appearance::default()
            };
            let (x, y) = (bounds.x, bounds.y);
            let mut moved = Scene::new();
            moved.transformed(&Rc::new(text), Matrix::create_translation(-x, -y));
            let drawn = painter.shape(&ShapeInput {
                size: Size::new(bounds.width, bounds.height),
                geometry: &ShapeGeometry::default(),
                appearance: &appearance,
                content: Some(Rc::new(moved)),
                transform: Matrix::IDENTITY,
            });
            scene.transformed(&Rc::new(drawn), Matrix::create_translation(x, y));
        });
    }
}
