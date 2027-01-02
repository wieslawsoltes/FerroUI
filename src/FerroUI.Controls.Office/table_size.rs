//! The picker for the rows and columns of a new table.

use crate::tiles::{line, solid, subscribe};
use ferroui_base::input::{
    InputElement, InputElementImpl, InputElementImplExt, Key, KeyEventArgs, PointerEventArgs, PointerPressedEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::{Color, DrawingContext, FlowDirection, FormattedText, Typeface};
use ferroui_base::reactive::Subscription;
use ferroui_base::utilities::{HandlerList, Locale};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect, Ref, Size, StyledElementImpl, Visual,
    VisualImpl,
};
use ferroui_controls::documents::TextElement;
use ferroui_controls::{Control, ControlImpl};
use std::cell::Cell;
use std::rc::Rc;

const CELL: f64 = 20.0;
const TITLE: f64 = 26.0;
const COLUMNS: usize = 10;
const ROWS: usize = 8;

/// A grid of cells over which the pointer moves to say how large a table is.
#[repr(C)]
pub struct TableSizePicker {
    base: Control,
    /// The columns and rows that are marked.
    size: Cell<(usize, usize)>,
    picked: Rc<HandlerList<dyn Fn(usize, usize)>>,
    #[allow(clippy::type_complexity)]
    previewed: Rc<HandlerList<dyn Fn(Option<(usize, usize)>)>>,
}

ferro_class!(TableSizePicker: Control);
ferroui_base::ferro_class_info!(TableSizePicker { new: TableSizePicker::new, markup: { namespace: "FerroUI.Controls" } });
ferro_impl_classes!(TableSizePicker: StyledElementImpl, InteractiveImpl, ControlImpl, FerroObjectImpl);

impl LayoutableImpl for TableSizePicker {
    fn measure_override(_this: &Self, _available: Size) -> Size {
        Size::new(COLUMNS as f64 * CELL + 1.0, ROWS as f64 * CELL + TITLE + 1.0)
    }
}

impl VisualImpl for TableSizePicker {
    fn render(this: &Self, context: &mut DrawingContext) {
        let clear = solid(Color::from_argb(0, 255, 255, 255));
        context.draw_rectangle(
            Some(&clear),
            None,
            Rect::from_size(this.bounds().size()),
            0.0,
            0.0,
            &Default::default(),
        );
        let (columns, rows) = this.size.get();
        let title = if columns == 0 { "Insert Table".to_owned() } else { format!("{columns} × {rows} Table") };
        let foreground = TextElement::get_foreground(this);
        let typeface = Typeface::from(TextElement::get_font_family(this));
        let size = TextElement::get_font_size(this);
        let text = FormattedText::new(&title, Locale::UNKNOWN, FlowDirection::LeftToRight, typeface, size, foreground);
        context.draw_text(&text, Point::new(0.0, (TITLE - text.height()) / 2.0));
        let plain = line(Color::from_argb(0x90, 0x80, 0x80, 0x80), 1.0);
        let (marked, edge) =
            (solid(Color::from_argb(0x40, 0x2B, 0x7C, 0xD3)), line(Color::from_rgb(0x2B, 0x7C, 0xD3), 1.0));
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                let is_marked = column < columns && row < rows;
                let rect =
                    Rect::new(column as f64 * CELL + 1.5, TITLE + row as f64 * CELL + 1.5, CELL - 3.0, CELL - 3.0);
                let (fill, pen) = if is_marked { (Some(&marked), &edge) } else { (None, &plain) };
                context.draw_rectangle(fill, Some(pen), rect, 1.0, 1.0, &Default::default());
            }
        }
    }
}

impl InputElementImpl for TableSizePicker {
    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        this.mark(this.size_at(e.get_position(Some(this))));
        Self::parent_on_pointer_moved(this, e);
    }

    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        let (columns, rows) = this.size_at(e.get_position(Some(this)));
        if columns > 0 {
            e.set_handled(true);
            this.pick(columns, rows);
        }
        Self::parent_on_pointer_pressed(this, e);
    }

    fn on_pointer_exited(this: &Self, e: &PointerEventArgs) {
        this.mark((0, 0));
        Self::parent_on_pointer_exited(this, e);
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        let (columns, rows) = this.size.get();
        let size = match e.key {
            Key::Left => (columns.saturating_sub(1).max(1), rows.max(1)),
            Key::Right => ((columns + 1).min(COLUMNS), rows.max(1)),
            Key::Up => (columns.max(1), rows.saturating_sub(1).max(1)),
            Key::Down => (columns.max(1), (rows + 1).min(ROWS)),
            Key::Enter | Key::Space if columns > 0 => {
                e.set_handled(true);
                this.pick(columns, rows);
                return;
            }
            _ => return Self::parent_on_key_down(this, e),
        };
        this.mark(size);
        e.set_handled(true);
    }
}

impl TableSizePicker {
    fn static_constructor() {
        InputElement::focusable_property().override_default_value::<TableSizePicker>(true);
        Visual::affects_render::<Self>(&[TextElement::foreground_property().as_property()]);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            size: Cell::new((0, 0)),
            picked: Rc::new(HandlerList::new()),
            previewed: Rc::new(HandlerList::new()),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Calls a handler with the number of columns and the one of rows.
    pub fn picked(&self, handler: impl Fn(usize, usize) + 'static) -> Subscription {
        subscribe(&self.picked, Rc::new(handler))
    }

    /// Calls a handler with the size under the pointer, and with `None` when it leaves, for an
    /// editor that shows the table already.
    pub fn previewed(&self, handler: impl Fn(Option<(usize, usize)>) + 'static) -> Subscription {
        subscribe(&self.previewed, Rc::new(handler))
    }

    fn size_at(&self, point: Point) -> (usize, usize) {
        let (column, row) = (point.x / CELL, (point.y - TITLE) / CELL);
        let is_inside = column >= 0.0 && row >= 0.0 && column < COLUMNS as f64 && row < ROWS as f64;
        if is_inside {
            (column as usize + 1, row as usize + 1)
        } else {
            (0, 0)
        }
    }

    fn mark(&self, size: (usize, usize)) {
        if self.size.replace(size) != size {
            self.invalidate_visual();
            for (_, handler) in self.previewed.snapshot().iter() {
                handler((size.0 > 0).then_some(size));
            }
        }
    }

    /// Does what a click on a size does.
    pub fn pick(&self, columns: usize, rows: usize) {
        for (_, handler) in self.picked.snapshot().iter() {
            handler(columns, rows);
        }
    }
}
