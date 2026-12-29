use std::rc::Rc;
use std::sync::Arc;

use crate::media::{GlyphRun, IBrush, IPen};
use crate::platform::IGlyphRunImpl;
use crate::{Matrix, Point, Rect};

/// The drawing calls text needs.
///
/// Upstream draws text lines, glyph runs and decorations onto a
/// `DrawingContext`. Text is written against this trait, which mirrors the
/// corresponding `DrawingContext` members one to one; the drawing context
/// implements it, so a drawing context is passed wherever a sink is taken.
pub trait ITextDrawingSink {
    /// Draws a glyph run (`DrawingContext.DrawGlyphRun(IBrush? foreground, GlyphRun glyphRun)`).
    fn draw_glyph_run(&mut self, foreground: Option<&Rc<dyn IBrush>>, glyph_run: &Rc<GlyphRun>);

    /// Draws the platform glyph run `glyph_run` gives moved to `origin`: what
    /// [`push_transform`](Self::push_transform), [`draw_glyph_run`](Self::draw_glyph_run) and
    /// [`pop_transform`](Self::pop_transform) draw with a [`GlyphRun`] that has it. `false`, with
    /// nothing drawn and `glyph_run` not asked for, when the sink needs the glyph run itself,
    /// which is what a sink does that does not say otherwise.
    #[doc(hidden)]
    fn draw_glyph_run_at(
        &mut self,
        _foreground: &Rc<dyn IBrush>,
        _origin: Point,
        _glyph_run: &dyn Fn() -> Arc<dyn IGlyphRunImpl>,
    ) -> bool {
        false
    }

    /// Draws a rectangle with the specified brush and pen
    /// (`DrawingContext.DrawRectangle(IBrush? brush, IPen? pen, Rect rect)`).
    fn draw_rectangle(&mut self, brush: Option<&Rc<dyn IBrush>>, pen: Option<&Rc<dyn IPen>>, rect: Rect);

    /// Draws a rectangle with a uniform corner radius. Sinks that only support
    /// rectangular fills and strokes can use the square-corner fallback.
    fn draw_rounded_rectangle(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        rect: Rect,
        _radius: f64,
    ) {
        self.draw_rectangle(brush, pen, rect);
    }

    /// Draws a line (`DrawingContext.DrawLine(IPen pen, Point p1, Point p2)`).
    fn draw_line(&mut self, pen: &Rc<dyn IPen>, p1: Point, p2: Point);

    /// Pushes a matrix transformation (`DrawingContext.PushTransform(Matrix matrix)`).
    /// Every push is balanced by one [`ITextDrawingSink::pop_transform`].
    fn push_transform(&mut self, matrix: Matrix);

    /// Pops the transformation pushed last (disposing upstream's `PushedState`).
    fn pop_transform(&mut self);
}
