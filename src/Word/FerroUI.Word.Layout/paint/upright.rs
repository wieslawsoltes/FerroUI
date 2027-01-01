//! What East Asian text has of its own: upright characters in lines from top to bottom, and marks
//! over characters.

use super::Sheet;
use crate::context::Rgb;
use crate::objects::MIDDLE;
use crate::turn::{stand, Stand};
use ferroui_document_text::VisualRun;
use ferroui_drawingml::drawing::Scene;
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_rendering_contracts::media::{GlyphInfoList, GlyphRun};
use ferroui_word_model::Emphasis;
use std::rc::Rc;

/// Draws the glyphs of a line that goes from top to bottom: what is upright is turned back.
pub(super) fn glyphs(
    scene: &mut Scene,
    run: &Rc<GlyphRun>,
    size: f64,
    draw: impl Fn(&mut Scene, &Rc<GlyphRun>),
) {
    let infos = run.glyph_list();
    let characters = run.characters();
    let stand_of = |cluster: i32| {
        let unit = characters.span().get(cluster.max(0) as usize);
        unit.map_or(Stand::Turned, |unit| stand(*unit))
    };
    let origin = run.baseline_origin();
    let mut x = origin.x;
    let mut first = 0;
    while first < infos.len() {
        let kind = stand_of(infos[first].glyph_cluster);
        // Letters stay together, and so do the glyphs of one character.
        let same = |index: usize| match kind {
            Stand::Turned => stand_of(infos[index].glyph_cluster) == kind,
            _ => infos[index].glyph_cluster == infos[first].glyph_cluster,
        };
        let count = (first..infos.len())
            .take_while(|index| same(*index))
            .count();
        let part = &infos[first..first + count];
        let width: f64 = part.iter().map(|glyph| glyph.glyph_advance).sum();
        let one = GlyphRun::new(
            run.glyph_typeface().clone(),
            run.font_rendering_em_size(),
            characters.clone(),
            GlyphInfoList::from(part.to_vec()),
            Some(Point::new(x, origin.y)),
            run.bidi_level(),
        );
        if kind == Stand::Turned {
            draw(scene, &one);
        } else {
            let mut upright = Scene::new();
            draw(&mut upright, &one);
            let (middle_x, middle_y) = (x + width.min(size) / 2.0, origin.y - size * MIDDLE);
            let mut turn = Matrix::create_translation(-middle_x, -middle_y)
                * Matrix::new(0.0, -1.0, 1.0, 0.0, middle_x, middle_y);
            if kind == Stand::Corner {
                // From the lower left corner of the square to the upper right one.
                turn *= Matrix::create_translation(-size * 0.5, -size * 0.55);
            }
            scene.transformed(&Rc::new(upright), turn);
        }
        x += width;
        first += count;
    }
}

impl Sheet<'_> {
    /// Draws a mark over each character of a run, or under it.
    pub(super) fn emphasis(
        &self,
        scene: &mut Scene,
        text: &[u16],
        run: &VisualRun<'_>,
        (x, baseline): (f64, f64),
        color: Rgb,
        mark: Emphasis,
    ) {
        if mark == Emphasis::None {
            return;
        }
        let size = run.size;
        let over = baseline - size * (MIDDLE + 0.68);
        let y = if mark == Emphasis::UnderDot {
            baseline + size * (0.64 - MIDDLE)
        } else {
            over
        };
        for (index, unit) in text[run.start..run.end].iter().enumerate() {
            let character = char::from_u32(u32::from(*unit));
            if character.is_some_and(|character| character.is_whitespace()) {
                continue;
            }
            let (from, width) = run.place_of(run.start + index);
            if width <= 0.0 {
                continue;
            }
            let middle = x + from + width / 2.0;
            let round = |across: f64| {
                let half = across / 2.0;
                let rect = Rect::new(middle - half, y - half, across, across);
                self.ink.render.create_ellipse_geometry(rect)
            };
            match mark {
                Emphasis::Circle => {
                    let pen = self.ink.pen(color, (size * 0.035).max(0.5), None, false);
                    scene.geometry(&round(size * 0.17), None, Some(pen));
                }
                Emphasis::Comma => {
                    // A drop that leans to the right.
                    let mut drop = Scene::new();
                    let half = size * 0.055;
                    let rect = Rect::new(-half, -half * 2.0, half * 2.0, half * 4.0);
                    let shape = self.ink.render.create_ellipse_geometry(rect);
                    drop.geometry(&shape, Some(self.ink.plain_brush(color)), None);
                    let lean =
                        Matrix::create_rotation(-0.6) * Matrix::create_translation(middle, y);
                    scene.transformed(&Rc::new(drop), lean);
                }
                _ => {
                    scene.geometry(&round(size * 0.14), Some(self.ink.plain_brush(color)), None);
                }
            }
        }
    }
}
