//! What has the focus while a shape is typed into: a layer over the cells that draws only the caret
//! and speaks with input methods. Its blinking draws nothing else again.

use super::SpreadsheetGrid;
use ferroui_base::input::text_input::{TextInputMethodClient, TextInputMethodClientEvents, TextSelection};
use ferroui_base::input::{FocusChangedEventArgs, InputElement, InputElementImpl, InputElementImplExt};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::DrawingContext;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect, Ref, StyledElementImpl, Visual, VisualImpl,
    WeakRef,
};
use ferroui_controls::{Control, ControlImpl};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// How long the caret is seen, and then not.
const BLINK: Duration = Duration::from_millis(530);

/// The caret in the text of a shape of a [`SpreadsheetGrid`].
#[repr(C)]
pub struct ShapeTextView {
    base: Control,
    grid: RefCell<Option<WeakRef<SpreadsheetGrid>>>,
    client: RefCell<Option<Rc<ShapeTextClient>>>,
    line: Cell<Option<(Point, Point)>>,
    color: Cell<u32>,
    timer: RefCell<Option<Subscription>>,
    is_on: Cell<bool>,
}

ferro_class!(ShapeTextView: Control);
ferroui_base::ferro_class_info!(ShapeTextView { new: ShapeTextView::new });
ferro_impl_classes!(ShapeTextView: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl, FerroObjectImpl);

impl VisualImpl for ShapeTextView {
    fn render(this: &Self, context: &mut DrawingContext) {
        if let Some((from, to)) = this.line.get().filter(|_| this.is_focused()) {
            context.draw_line(&crate::util::pen(this.color.get(), 1.5), from, to);
        }
    }
}

impl InputElementImpl for ShapeTextView {
    fn on_got_focus(this: &Self, e: &FocusChangedEventArgs) {
        Self::parent_on_got_focus(this, e);
        this.invalidate_visual();
    }

    fn on_lost_focus(this: &Self, e: &FocusChangedEventArgs) {
        Self::parent_on_lost_focus(this, e);
        // What is selected stays, for a command.
        this.invalidate_visual();
    }
}

impl ShapeTextView {
    fn static_constructor() {
        InputElement::focusable_property().override_default_value::<ShapeTextView>(true);
        InputElement::text_input_method_client_requested_event()
            .add_class_handler::<ShapeTextView>(|view, e| {
                let client = view.client.borrow().clone();
                e.set_client(client.map(|client| client as Rc<dyn TextInputMethodClient>));
            })
            .detach();
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            grid: RefCell::default(),
            client: RefCell::default(),
            line: Cell::new(None),
            color: Cell::new(0xFF00_0000),
            timer: RefCell::default(),
            is_on: Cell::new(true),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this.set_is_tab_stop(false);
        this.set_focus_adorner(None);
        this
    }

    pub(super) fn set_grid(&self, grid: &SpreadsheetGrid) {
        let grid = grid.to_ref().downgrade();
        let events = TextInputMethodClientEvents::new();
        *self.client.borrow_mut() = Some(Rc::new(ShapeTextClient { grid: grid.clone(), events }));
        *self.grid.borrow_mut() = Some(grid);
    }

    /// Shows the caret at a place, or nowhere. It is seen at once and blinks from then on.
    pub(super) fn update(&self, line: Option<(Point, Point)>, color: u32) {
        self.color.set(color);
        self.line.set(line);
        self.invalidate_visual();
        if line.is_none() {
            *self.timer.borrow_mut() = None;
            return;
        }
        self.turn(true);
        let weak = self.to_ref().downgrade();
        let blink = move || {
            let Some(this) = weak.upgrade() else { return false };
            this.turn(!this.is_on.get());
            true
        };
        *self.timer.borrow_mut() = Some(DispatcherTimer::run(blink, BLINK, DispatcherPriority::BACKGROUND));
    }

    fn turn(&self, is_on: bool) {
        self.is_on.set(is_on);
        self.set_opacity(if is_on { 1.0 } else { 0.0 });
    }

    /// Tells an input method that the text or the caret is another.
    pub(super) fn notify_client(&self) {
        let client = self.client.borrow().clone().filter(|_| self.is_focused());
        if let Some(client) = client {
            client.raise_cursor_rectangle_changed();
            client.raise_surrounding_text_changed();
            client.raise_selection_changed();
        }
    }

    /// What an input method is given, for the tests.
    #[cfg(test)]
    pub(crate) fn text_client(&self) -> Option<Rc<dyn TextInputMethodClient>> {
        self.client.borrow().clone().map(|client| client as Rc<dyn TextInputMethodClient>)
    }
}

/// What an input method sees of the text. What it composes is shown in the shape, but it is in the
/// workbook only when it is finished.
struct ShapeTextClient {
    grid: WeakRef<SpreadsheetGrid>,
    events: TextInputMethodClientEvents,
}

impl TextInputMethodClient for ShapeTextClient {
    fn events(&self) -> &TextInputMethodClientEvents {
        &self.events
    }

    fn input_method_owner(&self) -> Option<Ref<InputElement>> {
        self.grid.upgrade().map(|grid| grid.shape_view().clone().upcast())
    }

    fn text_view_visual(&self) -> Option<Ref<Visual>> {
        self.grid.upgrade().map(Ref::upcast)
    }

    fn supports_preedit(&self) -> bool {
        true
    }

    fn supports_surrounding_text(&self) -> bool {
        true
    }

    fn surrounding_text(&self) -> String {
        let text = self.grid.upgrade().and_then(|grid| grid.surrounding_text());
        text.map(|(text, ..)| text).unwrap_or_default()
    }

    fn cursor_rectangle(&self) -> Rect {
        let line = self.grid.upgrade().and_then(|grid| grid.caret_line());
        line.map_or_else(Rect::default, |(from, to)| {
            let corner = Point::new(from.x.min(to.x), from.y.min(to.y));
            Rect::new(corner.x, corner.y, (from.x - to.x).abs().max(1.0), (from.y - to.y).abs().max(1.0))
        })
    }

    fn selection(&self) -> TextSelection {
        let Some((_, anchor, focus)) = self.grid.upgrade().and_then(|grid| grid.surrounding_text()) else {
            return TextSelection::default();
        };
        // The part of a longer selection that is in another paragraph is not seen here.
        let start = if anchor.paragraph == focus.paragraph { anchor.offset } else { focus.offset };
        TextSelection::new(start as i32, focus.offset as i32)
    }

    fn set_selection(&self, value: TextSelection) {
        if let Some(grid) = self.grid.upgrade() {
            grid.select_surrounding(value.start.max(0) as usize, value.end.max(0) as usize);
        }
    }

    fn set_preedit_text(&self, text: Option<&str>) {
        if let Some(grid) = self.grid.upgrade() {
            grid.compose_in_shape(text.filter(|text| !text.is_empty()));
        }
    }
}
