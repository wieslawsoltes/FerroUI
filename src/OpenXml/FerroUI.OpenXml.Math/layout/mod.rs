//! Equations as boxes with glyphs at their places.

mod arrays;
mod caret;
mod draw;
mod engine;
mod format;
mod lines;
mod marks;
mod objects;
mod parts;
mod row;

pub use caret::Caret;
pub use format::{DirectFormats, Formats, LayoutOptions, RunFormat};
pub(crate) use marks::combining;

use crate::font::MathContext;
use crate::model::Math;
use crate::position::Position;
use caret::CaretRow;
use draw::Ink;
use engine::Engine;
use ferroui_drawingml::drawing::Scene;
use ferroui_geometry::Rect;
use ferroui_openxml::units::twips_to_pixels;
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;
use parts::Laid;
use std::cell::OnceCell;
use std::rc::Rc;

/// A laid out equation, or the equations of a paragraph. Its origin is at the left edge on the
/// baseline of the first line, and y goes down.
pub struct MathLayout {
    /// The room it takes: that of its content, or the whole width for equations on lines of
    /// their own that are aligned in it.
    pub width: f64,
    /// The height above the baseline of the first line.
    pub ascent: f64,
    /// The depth below it, with the further lines.
    pub descent: f64,
    /// The room the document wants before and after equations on lines of their own.
    pub space_before: f64,
    pub space_after: f64,
    pub lines: Vec<MathLine>,
    ink: Vec<Ink>,
    rows: Vec<CaretRow>,
    render: Rc<dyn IPlatformRenderInterface>,
    scene: OnceCell<Rc<Scene>>,
}

/// A line of a [`MathLayout`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MathLine {
    /// The number of the equation it belongs to.
    pub equation: usize,
    pub x: f64,
    /// The baseline, from that of the first line down.
    pub baseline: f64,
    pub width: f64,
    pub ascent: f64,
    pub descent: f64,
}

impl MathContext {
    /// Lays out equations.
    pub fn lay_out(&self, math: &Math, options: &LayoutOptions<'_>) -> MathLayout {
        let mut engine = Engine::new(self, options);
        let (placed, width) = engine.paragraph(math);
        let mut layout = self.start(engine.rows, width);
        for line in placed {
            layout.add_line(
                line.laid,
                line.x,
                line.y,
                line.equation,
                options.format.size,
            );
        }
        if math.is_display {
            let space = |twips: Option<i32>| twips_to_pixels(twips.unwrap_or(0).clamp(0, 31_680));
            layout.space_before = space(options.defaults.space_before);
            layout.space_after = space(options.defaults.space_after);
        }
        layout
    }

    /// Lays out the first equation as pieces that a line of text may be broken between. Each
    /// one has its origin at its own left edge. Together they are as wide as the equation.
    pub fn lay_out_pieces(&self, math: &Math, options: &LayoutOptions<'_>) -> Vec<MathLayout> {
        let mut engine = Engine::new(self, options);
        let pieces = engine.pieces(math);
        let rows = engine.rows;
        let layout = |laid: Laid| {
            let mut layout = self.start(rows.clone(), laid.width);
            layout.add_line(laid, 0.0, 0.0, 0, options.format.size);
            layout.rows.retain(|row| !row.marks.is_empty());
            layout
        };
        pieces.into_iter().map(layout).collect()
    }

    fn start(&self, rows: Vec<Position>, width: f64) -> MathLayout {
        MathLayout {
            width,
            ascent: 0.0,
            descent: 0.0,
            space_before: 0.0,
            space_after: 0.0,
            lines: Vec::new(),
            ink: Vec::new(),
            rows: rows.into_iter().map(CaretRow::new).collect(),
            render: Rc::clone(&self.render),
            scene: OnceCell::new(),
        }
    }
}

impl MathLayout {
    fn add_line(&mut self, laid: Laid, x: f64, baseline: f64, equation: usize, size: f64) {
        // A line is never lower than one of text, which keeps the lines of a paragraph apart.
        let (ascent, descent) = (laid.ascent.max(0.7 * size), laid.descent.max(0.2 * size));
        self.lines.push(MathLine {
            equation,
            x,
            baseline,
            width: laid.full_width(),
            ascent,
            descent,
        });
        if self.lines.len() == 1 {
            self.ascent = ascent;
        }
        self.descent = self.descent.max(baseline + descent);
        self.flatten(laid, x, baseline);
    }

    pub fn height(&self) -> f64 {
        self.ascent + self.descent
    }

    /// The box around its origin.
    pub fn bounds(&self) -> Rect {
        Rect::new(0.0, -self.ascent, self.width, self.height())
    }
}
