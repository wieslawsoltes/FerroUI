use crate::media::text_formatting::{ITextDrawingSink, TextRun};
use crate::media::IBrush;
use crate::{Point, Size};
use std::rc::Rc;

/// A text run that supports drawing content.
///
/// Implementors also return `Some(self)` from [`TextRun::as_drawable`].
pub trait DrawableTextRun: TextRun {
    /// Gets the size.
    fn size(&self) -> Size;

    /// Run baseline in ratio relative to run height.
    fn baseline(&self) -> f64;

    /// Draws the run at the given origin.
    fn draw(&self, drawing_context: &mut dyn ITextDrawingSink, origin: Point);

    /// Draws the run at the given origin using `foreground` instead of the run's own foreground
    /// brush, without re-shaping or rebuilding the run.
    #[doc(hidden)]
    fn draw_with_foreground(
        &self,
        drawing_context: &mut dyn ITextDrawingSink,
        origin: Point,
        foreground: (Option<&Rc<dyn IBrush>>,),
    ) {
        let _ = foreground;
        self.draw(drawing_context, origin);
    }
}
