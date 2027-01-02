//! Sheets in grays, and in black and white, as a printer without colors gets them.

use super::lay_out::LaidShape;
use super::SlideRenderer;
use crate::model::ShapeContent;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::drawing::{Scene, Tone, Tones};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{Appearance, BlackWhiteMode, Styled};

/// The colors that sheets are drawn with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SheetColors {
    #[default]
    Own,
    /// Fills and pictures in grays, black text and lines, and a white background.
    Grayscale,
    /// Only pictures and charts have grays.
    BlackAndWhite,
}

/// How a shape is drawn when its sheet has no colors; `None` for one that is not seen.
fn tones_of(mode: BlackWhiteMode, colors: SheetColors, content: &ShapeContent) -> Option<Tones> {
    use BlackWhiteMode as M;
    let mode = match mode {
        M::Automatic if colors == SheetColors::BlackAndWhite => M::BlackWhite,
        mode => mode,
    };
    // Black text has to be read on a fill.
    const FILL: Tone = Tone(0.45, 1.0);
    let has_grays = matches!(
        content,
        ShapeContent::Picture(_)
            | ShapeContent::Chart { .. }
            | ShapeContent::Object { .. }
            | ShapeContent::Graphic { .. }
    );
    let parts = |fill: Tone, line: Tone| Tones { fill, line, text: line, picture: Tone::GRAY };
    Some(match mode {
        M::Automatic | M::BlackWhite if has_grays => Tones { text: Tone::BLACK, ..Tones::all(Tone::GRAY) },
        // The lines between the cells of a table stay lighter than the cells.
        M::Automatic if matches!(content, ShapeContent::Table(_)) => {
            Tones { line: Tone::GRAY, ..parts(FILL, Tone::BLACK) }
        }
        M::Automatic | M::BlackGray => parts(FILL, Tone::BLACK),
        M::BlackWhite => parts(Tone::WHITE, Tone::BLACK),
        M::GrayWhite => parts(Tone::WHITE, Tone::GRAY),
        M::Gray => Tones::all(Tone::GRAY),
        M::LightGray => Tones::all(Tone::LIGHT),
        M::InverseGray => Tones::all(Tone::INVERSE),
        M::Black => Tones::all(Tone::BLACK),
        M::White => Tones::all(Tone::WHITE),
        M::Hidden | M::Color => return None,
    })
}

impl LaidShape {
    /// Whether the shape is drawn in other colors than its own.
    pub(super) fn is_toned(&self) -> bool {
        self.colors != SheetColors::Own && self.mode != BlackWhiteMode::Color
    }

    fn tones(&self) -> Option<Tones> {
        tones_of(self.mode, self.colors, &self.shape.content)
    }
}

impl SlideRenderer {
    /// A shape without its text, in the tones it has on its sheet.
    pub(super) fn toned_body(&self, laid: &LaidShape) -> Scene {
        let Some(tones) = laid.tones() else { return Scene::new() };
        let mut scene = Scene::new();
        if let ShapeContent::Group(_) | ShapeContent::Diagram(_) = laid.shape.content {
            // The shapes in it have tones of their own.
            if matches!(laid.shape.content, ShapeContent::Diagram(_)) {
                let frame = Appearance { effects: None, ..Appearance::clone(&laid.appearance) };
                scene = self.frame_of(laid, &frame).toned(&tones, &*self.render);
            }
            for child in laid.children.iter().filter(|child| !child.is_left_out) {
                scene.transformed(&self.scene(child), child.matrix);
            }
            return scene;
        }
        let has_fill = laid.appearance.fill.as_ref().is_some_and(|fill| fill.value != Fill::None);
        if has_fill && tones.fill == Tone::WHITE && tones.line != Tone::WHITE && self.needs_outline(laid) {
            let line = Line { width: Some(9_525), fill: Some(Fill::Solid(DrawingColor::rgb(0))), ..Line::default() };
            let line = Some(Styled { value: line, placeholder: None });
            let outlined = Appearance { line, effects: None, ..Appearance::clone(&laid.appearance) };
            return self.frame_of(laid, &outlined).toned(&tones, &*self.render);
        }
        let is_line = matches!(laid.shape.content, ShapeContent::Shape | ShapeContent::Connector) && !has_fill;
        // The ends of an arrow are filled with the color of its line.
        let tones = if is_line { Tones { fill: tones.line, ..tones } } else { tones };
        self.draw_shape(laid, Some(scene)).toned(&tones, &*self.render)
    }

    /// Whether a shape is only seen by the color that fills it, so that nothing is left of it in white.
    fn needs_outline(&self, laid: &LaidShape) -> bool {
        let has_line = |line: &Styled<Line>| line.value.fill.as_ref().is_some_and(|fill| *fill != Fill::None);
        if !matches!(laid.shape.content, ShapeContent::Shape)
            || laid.shape.uses_background
            || laid.appearance.line.as_ref().is_some_and(has_line)
        {
            return false;
        }
        match laid.appearance.fill.as_ref().map(|fill| (&fill.value, fill.placeholder)) {
            Some((Fill::Solid(color), placeholder)) => {
                let color = color.resolve(&laid.context.theme_context().colors(placeholder));
                color.alpha > 0.0 && color.red.min(color.green).min(color.blue) < 0.98
            }
            _ => true,
        }
    }

    /// The text of a shape in the tones it has on its sheet.
    pub(super) fn toned_text(&self, laid: &LaidShape, text: &Scene) -> Scene {
        let Some(tones) = laid.tones() else { return Scene::new() };
        // What is filled in a text is what marks it, or letters that are not painted with one color.
        let fill = if tones.fill == tones.text { tones.text } else { Tone::GRAY };
        text.toned(&Tones { fill, ..tones }, &*self.render)
    }
}
