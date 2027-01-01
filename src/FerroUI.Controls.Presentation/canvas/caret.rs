//! The caret: a visual of its own, so that its blinking draws nothing else again.

use super::SlideCanvas;
use crate::canvas::overlay::pen;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::DrawingContext;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect, Ref, StyledElementImpl, VisualImpl,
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
    color: Cell<u32>,
    timer: RefCell<Option<Subscription>>,
    is_on: Cell<bool>,
}

ferro_class!(CaretView: Control);
ferroui_base::ferro_class_info!(CaretView { new: CaretView::new });
ferro_impl_classes!(CaretView: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl, FerroObjectImpl);
ferro_impl_classes!(CaretView: InputElementImpl);

impl VisualImpl for CaretView {
    fn render(this: &Self, context: &mut DrawingContext) {
        if let Some((from, to)) = this.line.get() {
            context.draw_line(&pen(this.color.get(), 1.5), from, to);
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
            color: Cell::new(0xFF00_0000),
            timer: RefCell::default(),
            is_on: Cell::new(true),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this
    }

    /// Shows the caret at a place, or nowhere. It is seen at once and blinks from then on.
    fn show(&self, line: Option<(Point, Point)>, color: u32, restarts: bool) {
        if self.line.replace(line) != line || self.color.replace(color) != color {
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
                let Some(this) = weak.upgrade() else { return false };
                this.turn(!this.is_on.get());
                true
            };
            *self.timer.borrow_mut() = Some(DispatcherTimer::run(blink, BLINK, DispatcherPriority::BACKGROUND));
        }
    }

    fn turn(&self, is_on: bool) {
        self.is_on.set(is_on);
        self.set_opacity(if is_on { 1.0 } else { 0.0 });
    }
}

impl SlideCanvas {
    /// The ends of the caret in the control, when a text is edited.
    pub(crate) fn caret_line(&self) -> Option<(Point, Point)> {
        let (from, to) = self.read(|editor| {
            let (place, text, _) = editor.edited_text()?;
            let view = editor.text_view(place)?;
            let (from, to) = view.layout()?.caret(text.focus, text.trailing)?;
            let to_sheet = view.to_sheet();
            Some((from * to_sheet, to * to_sheet))
        })??;
        Some((self.to_canvas(from), self.to_canvas(to)))
    }

    /// Puts the caret where it is in the text now, and scrolls to it with `shows`.
    pub(super) fn update_caret(&self, shows: bool) {
        let is_seen = self.is_focused() && !self.is_read_only.get();
        let line = self.caret_line().filter(|_| is_seen);
        let is_moved = self.caret.line.get() != line;
        self.caret.show(line, self.caret_color(), is_moved);
        if let Some((from, to)) = line.filter(|_| shows && is_moved) {
            let area = Rect::from_points(from, to);
            let area =
                Rect::new(area.x.min(area.right()), area.y.min(area.bottom()), area.width.abs(), area.height.abs());
            self.bring_into_view_rect(area.inflate(8.0));
        }
    }

    /// Black or white, whichever is seen on what is behind the text.
    fn caret_color(&self) -> u32 {
        let color = self.read(|editor| editor.text_color()).flatten();
        color.map_or(0xFF00_0000, |color| {
            0xFF00_0000 | u32::from(color.r) << 16 | u32::from(color.g) << 8 | u32::from(color.b)
        })
    }
}
