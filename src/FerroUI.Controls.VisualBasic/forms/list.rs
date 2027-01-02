//! The rows of a list: those of a list box, and those that a combo box opens.

use super::bar::{Bar, BarPart, THICKNESS};
use super::look::{fill, lettering, outline, Lettering, GRAY_TEXT, HIGHLIGHT, PIXELS, WHITE};
use super::paint::{draw_box, Look};
use super::FormHost;
use ferroui_base::input::{
    InputElementImpl, InputElementImplExt, KeyModifiers, PointerCaptureLostEventArgs, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs, PointerWheelEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::DrawingContext;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect, Ref, StyledElementImpl, Vector, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl};
use ferroui_visualbasic_forms::FormItem;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// The space at both sides of a text in a cell.
const SIDE: f64 = 3.0;

/// Shows the rows of a list, and lets the user choose some.
#[repr(C)]
pub struct FormList {
    base: Control,
    item: RefCell<Option<FormItem>>,
    host: RefCell<Weak<FormHost>>,
    /// Pixels of a unit of the form.
    scale: Cell<f64>,
    /// Whether it is the list that a combo box opened. Then the row below the pointer is marked, and
    /// a click chooses it.
    is_open: Cell<bool>,
    marked: Cell<Option<usize>>,
    /// Where a range of rows begins that Shift selects.
    anchor: Cell<Option<usize>>,
    hot: Cell<Option<BarPart>>,
    pressed: Cell<Option<(BarPart, Point, f64)>>,
    is_choosing: Cell<bool>,
}

ferro_class!(FormList: Control);
ferroui_base::ferro_class_info!(FormList { new: FormList::new });
ferro_impl_classes!(FormList: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl, FerroObjectImpl);

impl FormList {
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            item: RefCell::default(),
            host: RefCell::default(),
            scale: Cell::new(PIXELS),
            is_open: Cell::new(false),
            marked: Cell::new(None),
            anchor: Cell::new(None),
            hot: Cell::new(None),
            pressed: Cell::new(None),
            is_choosing: Cell::new(false),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_clip_to_bounds(true);
        this
    }

    pub(crate) fn of(host: &Rc<FormHost>, item: &FormItem, scale: f64, is_open: bool) -> Ref<Self> {
        let this = Self::new();
        *this.item.borrow_mut() = Some(item.clone());
        *this.host.borrow_mut() = Rc::downgrade(host);
        this.scale.set(scale);
        this.is_open.set(is_open);
        this.marked.set(item.rows().current().filter(|_| is_open));
        this
    }

    fn item(&self) -> Option<FormItem> {
        self.item.borrow().clone()
    }

    pub(crate) fn set_scale(&self, scale: f64) {
        self.scale.set(scale);
        self.invalidate_visual();
    }

    fn lettering(&self, item: &FormItem) -> Lettering {
        lettering(item, self.scale.get() / PIXELS)
    }

    /// The height of a row in pixels.
    pub(crate) fn row_height(item: &FormItem, scale: f64) -> f64 {
        let text = lettering(item, scale / PIXELS).line_height();
        if item.whole("ListStyle") == 1 {
            text.max((13.0 * scale / PIXELS).round() + 2.0)
        } else {
            text
        }
    }

    fn height_of_heads(item: &FormItem, row: f64) -> f64 {
        if item.flag("ColumnHeads") {
            row + 1.0
        } else {
            0.0
        }
    }

    /// How many whole rows are seen at once.
    fn seen(&self, item: &FormItem) -> usize {
        let row = Self::row_height(item, self.scale.get());
        (((self.bounds().height - Self::height_of_heads(item, row)) / row) as usize).max(1)
    }

    fn bar(&self, item: &FormItem) -> Option<Bar> {
        let (rows, seen) = (item.rows().len(), self.seen(item));
        let size = self.bounds().size();
        let width = (THICKNESS * self.scale.get() / PIXELS).round().min(size.width);
        (rows > seen).then(|| Bar {
            area: Rect::new(size.width - width, 0.0, width, size.height),
            is_vertical: true,
            low: 0.0,
            high: (rows - seen) as f64,
            value: item.rows().top() as f64,
            page: seen as f64,
        })
    }

    /// The left edges of the columns and their widths.
    fn columns(&self, item: &FormItem, width: f64) -> Vec<(f64, f64)> {
        let widths = item.column_widths();
        let scale = self.scale.get();
        let given: f64 = widths.iter().flatten().map(|own| own * scale).sum();
        let free = widths.iter().filter(|own| own.is_none()).count();
        // Those without a width share what is left, and have a usual one where nothing is.
        let least = if widths.len() == 1 { 0.0 } else { 72.0 * scale };
        let share = ((width - given) / free.max(1) as f64).max(least);
        let last = widths.len() - 1;
        let mut x = 0.0;
        let place = |(at, own): (usize, &Option<f64>)| {
            let own = own.map_or(share, |own| own * scale);
            let begin = x;
            x += own;
            // The last one goes to the edge.
            (begin, if at == last && own > 0.0 { own.max(width - begin) } else { own })
        };
        widths.iter().enumerate().map(place).collect()
    }

    /// Scrolls so that a row is seen.
    pub(crate) fn show_row(&self, row: usize) {
        let Some(item) = self.item() else { return };
        let (top, seen) = (item.rows().top(), self.seen(&item));
        if row < top {
            item.scroll_rows(row);
        } else if row >= top + seen {
            item.scroll_rows(row + 1 - seen);
        }
        self.invalidate_visual();
    }

    /// The row that is marked in a list that is open.
    pub(crate) fn marked(&self) -> Option<usize> {
        self.marked.get()
    }

    pub(crate) fn mark(&self, row: Option<usize>) {
        if self.marked.replace(row) != row {
            if let Some(row) = row {
                self.show_row(row);
            }
            self.invalidate_visual();
        }
    }

    /// Moves the chosen row, as the keys do. Gives the row that it goes to.
    pub(crate) fn moved(&self, step: RowStep) -> Option<usize> {
        let item = self.item()?;
        let count = item.rows().len();
        let last = count.checked_sub(1)?;
        let current = if self.is_open.get() { self.marked.get() } else { item.rows().current() };
        let page = self.seen(&item).saturating_sub(1).max(1);
        Some(match (step, current) {
            (RowStep::First, _) => 0,
            (RowStep::Last, _) => last,
            (RowStep::Previous, None) | (RowStep::PageUp, None) => 0,
            (RowStep::Previous, Some(at)) => at.saturating_sub(1),
            (RowStep::PageUp, Some(at)) => at.saturating_sub(page),
            (RowStep::Next, None) => 0,
            (RowStep::Next, Some(at)) => (at + 1).min(last),
            (RowStep::PageDown, at) => (at.unwrap_or(0) + page).min(last),
        })
    }

    fn row_at(&self, item: &FormItem, point: Point) -> Option<usize> {
        let row = Self::row_height(item, self.scale.get());
        let y = point.y - Self::height_of_heads(item, row);
        if item.rows().is_empty() {
            return None;
        }
        let at = (y / row).floor() as i64 + item.rows().top() as i64;
        usize::try_from(at).ok().filter(|at| *at < item.rows().len())
    }

    /// Chooses a row as the user does, with the keys that are held.
    pub(crate) fn choose(&self, row: usize, keys: KeyModifiers, is_moved_by_key: bool) {
        let (Some(item), Some(host)) = (self.item(), self.host.borrow().upgrade()) else { return };
        if item.flag("Locked") {
            return;
        }
        let kind = item.whole("MultiSelect");
        self.show_row(row);
        if kind == 0 || item.role() == "ComboBox" {
            host.act(move |machine| item.use_row(machine, Some(row), true));
            return;
        }
        let was_selected = item.rows().is_selected(row);
        let from = self.anchor.get().unwrap_or(row);
        let is_range = kind == 2 && keys.contains(KeyModifiers::SHIFT);
        if !is_range {
            self.anchor.set(Some(row));
        }
        if kind == 1 {
            // The arrows only move; the space bar selects.
            let is_selected = if is_moved_by_key { was_selected } else { !was_selected };
            host.act(move |machine| item.use_row(machine, Some(row), is_selected));
            return;
        }
        let adds = keys.contains(KeyModifiers::CONTROL);
        if adds && !is_range {
            let is_selected = if is_moved_by_key { was_selected } else { !was_selected };
            host.act(move |machine| item.use_row(machine, Some(row), is_selected));
            return;
        }
        let wanted = if is_range { from.min(row)..=from.max(row) } else { row..=row };
        host.act(move |machine| item.use_rows(machine, row, wanted, adds));
    }

    /// Selects the row with the focus or not: the space bar.
    pub(crate) fn toggle(&self) {
        let (Some(item), Some(host)) = (self.item(), self.host.borrow().upgrade()) else { return };
        let Some(row) = item.rows().current().filter(|_| item.whole("MultiSelect") != 0 && !item.flag("Locked")) else { return };
        let is_selected = !item.rows().is_selected(row);
        host.act(move |machine| item.use_row(machine, Some(row), is_selected));
    }

    fn scroll_to(&self, item: &FormItem, value: f64) {
        let most = item.rows().len().saturating_sub(self.seen(item));
        item.scroll_rows((value.round().max(0.0) as usize).min(most));
        self.invalidate_visual();
    }

    /// What a part of the scroll bar does.
    fn press_bar(&self, item: &FormItem, part: BarPart) {
        let (top, page) = (item.rows().top() as f64, self.seen(item) as f64);
        self.scroll_to(
            item,
            match part {
                BarPart::Less => top - 1.0,
                BarPart::LessPage => top - page,
                BarPart::More => top + 1.0,
                BarPart::MorePage => top + page,
                BarPart::Thumb => top,
            },
        );
    }

    fn draw(&self, context: &mut DrawingContext, item: &FormItem, host: &FormHost) {
        let size = self.bounds().size();
        let is_open = self.is_open.get();
        let area = Rect::from_size(size);
        if is_open {
            fill(context, super::look::color(item, "BackColor"), area);
        }
        let bar = self.bar(item);
        let width = size.width - bar.map_or(0.0, |bar| bar.area.width);
        let lettering = self.lettering(item);
        let row = Self::row_height(item, self.scale.get());
        let heads = Self::height_of_heads(item, row);
        let has_boxes = item.whole("ListStyle") == 1;
        let side = if has_boxes { (13.0 * self.scale.get() / PIXELS).round() } else { 0.0 };
        let indent = if has_boxes { side + 4.0 } else { 0.0 };
        let columns = self.columns(item, width - indent);
        let is_enabled = host.is_enabled(item);
        let plain = if is_enabled { super::look::color(item, "ForeColor") } else { GRAY_TEXT };
        let align = item.whole("TextAlign");
        let is_multi = item.whole("MultiSelect") != 0 && item.role() == "ListBox";
        let is_focused = host.is_focused(item);
        let cell = |context: &mut DrawingContext, text: &str, color: u32, (x, own): (f64, f64), y: f64| {
            let space = own - 2.0 * SIDE;
            if own <= 0.0 || space <= 0.0 || text.is_empty() {
                return;
            }
            let layout = lettering.line(text, color, space);
            let free = (space - layout.width()).max(0.0);
            let shift = match align {
                2 => (free / 2.0).round(),
                3 => free,
                _ => 0.0,
            };
            let clip = context.push_clip(Rect::new(indent + x, y, own, row));
            layout.draw(context, Point::new(indent + x + SIDE + shift, y + ((row - layout.height()) / 2.0).round()));
            context.pop(clip);
        };
        let clip = context.push_clip(Rect::new(0.0, 0.0, width, size.height));
        let rows = item.rows();
        if heads > 0.0 {
            for (at, place) in columns.iter().enumerate() {
                cell(context, rows.head(at), plain, *place, 0.0);
            }
            fill(context, 0xFF80_8080, Rect::new(0.0, row, width, 1.0));
        }
        let (mut y, mut at) = (heads, rows.top());
        while y < size.height && at < rows.len() {
            let is_marked = match () {
                () if is_open => self.marked.get() == Some(at),
                () if is_multi => rows.is_selected(at),
                () => rows.current() == Some(at),
            };
            let place = Rect::new(0.0, y, width, row);
            if is_marked {
                fill(context, if is_enabled { HIGHLIGHT } else { 0xFFCC_CCCC }, place);
            }
            let color = if is_marked && is_enabled { WHITE } else { plain };
            if has_boxes {
                let look = Look {
                    item,
                    size,
                    scale: self.scale.get(),
                    pictures: host.pictures(),
                    is_hot: false,
                    is_pressed: false,
                    is_focused: false,
                    is_default: false,
                    is_enabled,
                    hot: None,
                    pressed: None,
                };
                let is_on = if is_multi { rows.is_selected(at) } else { rows.current() == Some(at) };
                let place = Rect::new(2.0, y + ((row - side) / 2.0).round(), side, side);
                draw_box(context, &look, place, !is_multi, Some(is_on));
            }
            // The folders in others stand a little more to the right.
            let shift = (folder_level(item, at) as f64 * 8.0 * self.scale.get() / PIXELS).round();
            for (column, (x, own)) in columns.iter().enumerate() {
                cell(context, &rows.text(at, column), color, (x + shift, own - shift), y);
            }
            if is_multi && is_focused && rows.current() == Some(at) {
                outline(context, if is_marked { WHITE } else { 0xFF80_8080 }, place);
            }
            y += row;
            at += 1;
        }
        context.pop(clip);
        if let Some(bar) = bar {
            bar.draw(context, self.hot.get(), self.pressed.get().map(|own| own.0), is_enabled);
        }
    }

    /// Repeats what a button of the scroll bar does as long as it is held.
    fn hold(&self) {
        let weak = self.to_ref().downgrade();
        super::repeat(Duration::from_millis(400), Duration::from_millis(50), move || {
            let Some(this) = weak.upgrade() else { return false };
            let (Some((part, ..)), Some(item)) = (this.pressed.get(), this.item()) else { return false };
            this.press_bar(&item, part);
            true
        });
    }
}

/// How many folders are around the one in a row of a list of folders.
fn folder_level(item: &FormItem, row: usize) -> usize {
    if !item.is_classic() || item.class().name != "DirListBox" {
        return 0;
    }
    row.min(item.folder_depth())
}

/// Where the keys go in a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowStep {
    Previous,
    Next,
    PageUp,
    PageDown,
    First,
    Last,
}

impl VisualImpl for FormList {
    fn render(this: &Self, context: &mut DrawingContext) {
        // The whole area takes the pointer.
        fill(context, 0x0100_0000, Rect::from_size(this.bounds().size()));
        if let (Some(item), Some(host)) = (this.item(), this.host.borrow().upgrade()) {
            this.draw(context, &item, &host);
        }
    }
}

impl InputElementImpl for FormList {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);
        let Some(item) = this.item() else { return };
        let point = e.get_position(Some(this));
        if !e.get_current_point(Some(this)).properties.is_left_button_pressed {
            return;
        }
        if let Some(bar) = this.bar(&item) {
            if let Some(part) = bar.part_at(point) {
                this.pressed.set(Some((part, point, bar.value)));
                e.pointer().capture(Some(&this.to_ref().upcast()));
                if part != BarPart::Thumb {
                    this.press_bar(&item, part);
                    this.hold();
                }
                this.invalidate_visual();
                e.set_handled(this.is_open.get());
                return;
            }
        }
        if this.is_open.get() {
            e.set_handled(true);
            return;
        }
        if let Some(row) = this.row_at(&item, point) {
            let host = this.host.borrow().upgrade();
            if let Some(host) = host.filter(|_| e.click_count() % 2 == 0 && item.class().name == "DirListBox") {
                host.act(move |machine| item.open_folder(machine, row));
                return;
            }
            this.is_choosing.set(true);
            e.pointer().capture(Some(&this.to_ref().upcast()));
            this.choose(row, e.key_modifiers(), false);
        }
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_moved(this, e);
        let Some(item) = this.item() else { return };
        let point = e.get_position(Some(this));
        let bar = this.bar(&item);
        if let (Some((BarPart::Thumb, from, value)), Some(bar)) = (this.pressed.get(), bar) {
            let bar = Bar { value, ..bar };
            this.scroll_to(&item, bar.dragged(Vector::new(point.x - from.x, point.y - from.y)));
            return;
        }
        let hot = bar.and_then(|bar| bar.part_at(point));
        if this.hot.replace(hot) != hot {
            this.invalidate_visual();
        }
        if hot.is_some() || this.pressed.get().is_some() {
            return;
        }
        if this.is_open.get() {
            if let Some(row) = this.row_at(&item, point) {
                if this.marked.replace(Some(row)) != Some(row) {
                    this.invalidate_visual();
                }
            }
        } else if this.is_choosing.get() && item.whole("MultiSelect") != 1 {
            // The choice follows the pointer.
            let most = item.rows().len().saturating_sub(1);
            let row = match this.row_at(&item, point) {
                Some(row) => row,
                None if point.y < 0.0 => item.rows().top().saturating_sub(1),
                None => most,
            };
            if item.rows().current() != Some(row) && !item.rows().is_empty() {
                let keys = if item.whole("MultiSelect") == 2 { KeyModifiers::SHIFT } else { KeyModifiers::NONE };
                this.choose(row, keys, false);
            }
        }
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        Self::parent_on_pointer_released(this, e);
        this.is_choosing.set(false);
        if this.pressed.take().is_some() {
            e.pointer().capture(None);
            this.invalidate_visual();
            return;
        }
        let (Some(item), Some(host)) = (this.item(), this.host.borrow().upgrade()) else { return };
        if this.is_open.get() {
            e.set_handled(true);
            if let Some(row) = this.row_at(&item, e.get_position(Some(this))) {
                host.close_list(Some(row));
            }
        } else {
            e.pointer().capture(None);
        }
    }

    fn on_pointer_capture_lost(this: &Self, e: &PointerCaptureLostEventArgs) {
        Self::parent_on_pointer_capture_lost(this, e);
        this.is_choosing.set(false);
        if this.pressed.take().is_some() {
            this.invalidate_visual();
        }
    }

    fn on_pointer_exited(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_exited(this, e);
        if this.hot.take().is_some() {
            this.invalidate_visual();
        }
    }

    fn on_pointer_wheel_changed(this: &Self, e: &PointerWheelEventArgs) {
        Self::parent_on_pointer_wheel_changed(this, e);
        let Some(item) = this.item() else { return };
        if this.bar(&item).is_some() {
            this.scroll_to(&item, item.rows().top() as f64 - e.delta().y * 3.0);
            e.set_handled(true);
        }
    }
}
