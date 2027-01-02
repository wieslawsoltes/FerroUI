//! The caret: a visual of its own, so that its blinking draws nothing else again.

use super::overlay::pen;
use super::WordCanvas;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::DrawingContext;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect, Ref,
    StyledElementImpl, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl};
use std::cell::{Cell, RefCell};
use std::time::Duration;

/// How long the caret is seen, and then not.
const BLINK: Duration = Duration::from_millis(530);

#[repr(C)]
pub struct CaretView {
    base: Control,
    line: Cell<Option<(Point, Point)>>,
    width: Cell<f64>,
    timer: RefCell<Option<Subscription>>,
    is_on: Cell<bool>,
}

ferro_class!(CaretView: Control);
ferroui_base::ferro_class_info!(CaretView {
    new: CaretView::new
});
ferro_impl_classes!(CaretView: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl);
ferro_impl_classes!(CaretView: InputElementImpl, FerroObjectImpl);

impl VisualImpl for CaretView {
    fn render(this: &Self, context: &mut DrawingContext) {
        if let Some((from, to)) = this.line.get() {
            context.draw_line(&pen(0xFF00_0000, this.width.get()), from, to);
        }
    }
}

impl CaretView {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            line: Cell::new(None),
            width: Cell::new(1.0),
            timer: RefCell::default(),
            is_on: Cell::new(true),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this
    }

    pub(super) fn hide(&self) {
        self.show(None, 1.0, false);
    }

    /// Shows the caret at a place, or nowhere. It is seen at once and blinks from then on.
    fn show(&self, line: Option<(Point, Point)>, width: f64, restarts: bool) {
        if self.line.replace(line) != line || self.width.replace(width) != width {
            self.invalidate_visual();
        }
        if line.is_none() {
            *self.timer.borrow_mut() = None;
            return;
        }
        if restarts || self.timer.borrow().is_none() {
            self.turn(true);
            let weak = self.to_ref().downgrade();
            let blink = move || {
                let Some(this) = weak.upgrade() else {
                    return false;
                };
                this.turn(!this.is_on.get());
                true
            };
            *self.timer.borrow_mut() = Some(DispatcherTimer::run(
                blink,
                BLINK,
                DispatcherPriority::BACKGROUND,
            ));
        }
    }

    fn turn(&self, is_on: bool) {
        self.is_on.set(is_on);
        self.set_opacity(if is_on { 1.0 } else { 0.0 });
    }
}

impl WordCanvas {
    /// The ends of the caret in the control, from its top to its bottom.
    pub(crate) fn caret_line(&self) -> Option<(Point, Point)> {
        let caret = match self.equation_caret() {
            Some(caret) => caret,
            None => self.session()?.locate(|editor, locator| {
                let selection = editor.selection();
                locator.caret(&selection.focus, selection.trailing, self.focus_page.get())
            })?,
        };
        let (rect, matrix) = (caret.place.rect, caret.place.matrix);
        let end = |y: f64| self.to_canvas(caret.page, matrix.transform(Point::new(rect.x, y)));
        Some((end(rect.y), end(rect.bottom())))
    }

    /// Where the caret is drawn.
    #[cfg(test)]
    pub(crate) fn drawn_caret(&self) -> Option<(Point, Point)> {
        self.caret.line.get()
    }

    /// Puts the caret where it is in the text now, and scrolls to it with `shows`.
    pub(super) fn update_caret(&self, shows: bool) {
        // With text selected, or an object, only the end of the selection would be seen.
        let is_caret = match self.equation() {
            Some((_, part)) => part.is_empty(),
            None => self.read(|editor| editor.selection().is_caret()) == Some(true),
        };
        if shows && self.page_rect(self.focus_page.get()).is_none() {
            // The page is new, and has no place in the scrolled area yet.
            self.update_layout();
        }
        let is_seen = self.is_focused() && !self.is_read_only() && is_caret;
        let line = self.caret_line();
        let scale = self.render_scale();
        let width = (self.zoom.get() * scale).round().clamp(1.0, 3.0) / scale;
        // On whole pixels it is as sharp as it can be.
        let drawn = line.filter(|_| is_seen).map(|(from, to)| {
            let sharp = |x: f64| ((x * scale).round() / scale) + width / 2.0;
            let is_upright = from.x == to.x;
            let at = |point: Point| {
                if is_upright {
                    Point::new(sharp(point.x), point.y)
                } else {
                    point
                }
            };
            (at(from), at(to))
        });
        let is_moved = self.caret.line.get() != drawn;
        self.caret.show(drawn, width, is_moved);
        if let Some((from, to)) = line.filter(|_| shows) {
            let (left, top) = (from.x.min(to.x), from.y.min(to.y));
            let area = Rect::new(left, top, (from.x - to.x).abs(), (from.y - to.y).abs());
            // A place far off is shown with some of what is around it.
            let seen = self.viewport.get();
            let is_near = seen
                .inflate(area.height.max(20.0) * 2.0)
                .contains(area.center());
            let around = if is_near || seen.height <= 0.0 {
                8.0
            } else {
                (seen.height / 6.0).max(8.0)
            };
            self.bring_into_view_rect(Rect::new(
                area.x - 8.0,
                area.y - around,
                area.width + 16.0,
                area.height + 2.0 * around,
            ));
        }
    }
}
