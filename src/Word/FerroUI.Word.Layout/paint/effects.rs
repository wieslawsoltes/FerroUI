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
use ferroui_word_model::RunProps;
use std::rc::Rc;
use std::sync::Arc;

impl Sheet<'_> {
    /// Draws glyphs with the effects `w14` adds to a run.
    pub fn text_effects(
        &self,
        scene: &mut Scene,
        glyphs: &Rc<GlyphRun>,
        color: Rgb,
        effects: &[Arc<Element>],
    ) {
        let find = |name: &str, local: &str| RunProps::drawing_effect(effects, name, local);
        let bounds = glyphs.bounds();
        self.with_shapes(|painter, _| {
            let colors = painter.context.colors(None);
            let area = PaintArea::new(bounds);
            let fill = find("textFill", "fill").and_then(|fill| Fill::find(&fill));
            let line = find("textOutline", "ln").map(|line| Line::read(&line));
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
            let outline = glyphs.try_build_geometry_impl();
            let outline_bounds = outline.as_ref().map(|outline| outline.bounds());
            match (solid && pen.is_none(), brush, outline) {
                (true, Some(brush), _) | (_, Some(brush), None) => {
                    text.glyph_run(glyphs, brush, &*self.ink.render)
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
                list.children
                    .extend(find(own, name).map(ferroui_openxml::xml::Node::Element));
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
            // A reflection begins where the letters end, and not at the end of the line.
            let bounds = outline_bounds.unwrap_or(bounds);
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
