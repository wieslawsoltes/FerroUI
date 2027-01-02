//! What is above a form while it is designed: the frame of its window, the marks of the selected
//! controls, and what the pointer and the keys do.

use super::{FormWindow, TITLE};
use crate::editor::{layout, VisualBasicCommand};
use crate::forms::{lay_out_title, pen, pen_with, FormHost, PIXELS};
use crate::style::brush;
use ferroui_base::input::{
    Cursor, InputElementImpl, InputElementImplExt, Key, KeyEventArgs, KeyModifiers, PointerCaptureLostEventArgs,
    PointerEventArgs, PointerPressedEventArgs, PointerReleasedEventArgs, StandardCursorType, TextInputEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::ImmutableDashStyle;
use ferroui_base::media::DrawingContext;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect, Ref, Size, StyledElementImpl, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl};
use ferroui_visualbasic_forms::{FormItem, ItemClass};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

const ACCENT: u32 = 0xFF00_78D7;
/// The side of a handle, and how far from its middle the pointer takes it.
const HANDLE: f64 = 7.0;
const REACH: f64 = 6.0;
/// How far the pointer goes before a press becomes a drag.
const STEP: f64 = 3.0;
/// How long a click waits for the second one.
const PAUSE: Duration = Duration::from_millis(400);
/// The edge of a frame that moves it.
const EDGE: f64 = 6.0;

/// The sides that a handle moves: -1 left or top, 1 right or bottom, 0 none.
type Handle = (i8, i8);

const HANDLES: [Handle; 8] = [(-1, -1), (0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0)];
/// Those of a form, whose place on the canvas is always the same.
const HANDLES_OF_FORM: [Handle; 3] = [(1, 0), (1, 1), (0, 1)];

/// What the pointer does since it was pressed.
enum Drag {
    /// Selects what it goes around in a surface.
    Band {
        from: Point,
        to: Point,
        within: FormItem,
        before: Vec<FormItem>,
    },
    /// Draws a new control.
    Draw {
        from: Point,
        to: Point,
        within: FormItem,
    },
    Move(Move),
    Size {
        handle: Handle,
        from: Point,
        starts: Vec<(FormItem, [f64; 4])>,
    },
    /// An end of a line.
    End {
        item: FormItem,
        is_last: bool,
        from: Point,
        start: [[f64; 2]; 2],
    },
}

/// Controls that the pointer takes along.
struct Move {
    from: Point,
    starts: Vec<(FormItem, [f64; 4])>,
    /// The control below the pointer, which a click without a move selects alone or takes out.
    pressed: FormItem,
    toggles: bool,
    /// Nothing else was selected before: another click edits its text.
    was_alone: bool,
    /// The pointer went far enough.
    is_moved: bool,
}

/// What is above a form while it is designed.
#[repr(C)]
pub struct DesignSurface {
    base: Control,
    window: RefCell<Weak<FormWindow>>,
    drag: RefCell<Option<Drag>>,
    /// The class of the control that the pointer draws next, and whether it is kept for more.
    tool: Cell<Option<&'static ItemClass>>,
    /// The wait after a click that can be the first one of two.
    wait: RefCell<Option<Subscription>>,
}

ferro_class!(DesignSurface: Control);
ferroui_base::ferro_class_info!(DesignSurface { new: DesignSurface::new });
ferro_impl_classes!(DesignSurface: StyledElementImpl, InteractiveImpl, ControlImpl, FerroObjectImpl);

fn square(middle: Point) -> Rect {
    Rect::new(middle.x - (HANDLE / 2.0).floor(), middle.y - (HANDLE / 2.0).floor(), HANDLE, HANDLE)
}

/// The middle of a handle of an area.
fn place_of_handle(area: Rect, (x, y): Handle) -> Point {
    let at = |start: f64, length: f64, side: i8| match side {
        -1 => start - 1.0,
        0 => (start + length / 2.0).floor(),
        _ => start + length + 1.0,
    };
    Point::new(at(area.x, area.width, x), at(area.y, area.height, y))
}

fn cursor_of((x, y): Handle) -> StandardCursorType {
    match (x, y) {
        (0, _) => StandardCursorType::SizeNorthSouth,
        (_, 0) => StandardCursorType::SizeWestEast,
        (-1, -1) | (1, 1) => StandardCursorType::TopLeftCorner,
        _ => StandardCursorType::TopRightCorner,
    }
}

/// The area between two points.
fn between(one: Point, two: Point) -> Rect {
    Rect::new(one.x.min(two.x), one.y.min(two.y), (one.x - two.x).abs(), (one.y - two.y).abs())
}

/// The control at a place of the canvas, the one in front of the others.
pub(super) fn item_at(window: &FormWindow, point: Point) -> Option<FormItem> {
    fn find(host: &FormHost, item: &FormItem, point: Point) -> Option<FormItem> {
        let place = host.place_of(item)?;
        if let Some(ends) = item.ends() {
            return is_on_line(line_in(place, ends), point).then(|| item.clone());
        }
        if !place.contains(point) {
            return None;
        }
        let is_pages = item.class().name == "MultiPage";
        if (is_pages || item.class().is_container()) && host.room_of(item)?.contains(point) {
            let inner = if is_pages { item.shown_part().into_iter().collect() } else { item.children().clone() };
            // Labels and figures of Visual Basic 6 are behind the others.
            for is_behind in [false, true] {
                let mut level = inner.iter().rev().filter(|own| own.is_on_surface() == is_behind);
                if let Some(found) = level.find_map(|child| find(host, child, point)) {
                    return Some(found);
                }
            }
        }
        Some(item.clone())
    }
    let origin = window.origin();
    find(&window.host(), &window.form(), Point::new(point.x - origin.x, point.y - origin.y))
}

/// The ends of a line in the area around it.
fn line_in(place: Rect, [from, to]: [[f64; 2]; 2]) -> [Point; 2] {
    let (low_x, high_x) = if from[0] <= to[0] { (place.x, place.right()) } else { (place.right(), place.x) };
    let (low_y, high_y) = if from[1] <= to[1] { (place.y, place.bottom()) } else { (place.bottom(), place.y) };
    [Point::new(low_x, low_y), Point::new(high_x, high_y)]
}

fn is_on_line([from, to]: [Point; 2], point: Point) -> bool {
    let (x, y) = (to.x - from.x, to.y - from.y);
    let length = x * x + y * y;
    let along = if length > 0.0 { ((point.x - from.x) * x + (point.y - from.y) * y) / length } else { 0.0 };
    let along = along.clamp(0.0, 1.0);
    (from.x + along * x - point.x).hypot(from.y + along * y - point.y) <= REACH - 1.0
}

/// The form, the frame or the page that new controls at a place are in.
pub(super) fn surface_of(item: &FormItem) -> Option<FormItem> {
    if item.class().name == "MultiPage" {
        return item.shown_part();
    }
    std::iter::successors(Some(item.clone()), FormItem::parent).find(|own| own.class().is_container())
}

impl DesignSurface {
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            window: RefCell::default(),
            drag: RefCell::default(),
            tool: Cell::new(None),
            wait: RefCell::default(),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_focusable(true);
        this.set_focus_adorner(None);
        this
    }

    pub(super) fn set_window(&self, window: &Weak<FormWindow>) {
        *self.window.borrow_mut() = window.clone();
    }

    fn window(&self) -> Option<Rc<FormWindow>> {
        self.window.borrow().upgrade()
    }

    /// Lets the pointer draw a control of a class, or select again.
    pub(in crate::editor) fn set_tool(&self, class: Option<&'static ItemClass>) {
        self.tool.set(class);
        self.set_cursor(class.map(|_| Cursor::new(StandardCursorType::Cross)));
    }

    /// The handle of the selection at a place.
    fn handle_at(window: &FormWindow, point: Point) -> Option<Handle> {
        let first = window.first();
        let is_form = first.class().is_form();
        if !is_form && !(first.is_control() && first.has_size()) || first.ends().is_some() {
            return None;
        }
        let area = window.place_of(&first)?;
        let handles: &[Handle] = if is_form { &HANDLES_OF_FORM } else { &HANDLES };
        let is_near = |middle: Point| (point.x - middle.x).abs() <= REACH && (point.y - middle.y).abs() <= REACH;
        handles.iter().copied().find(|handle| is_near(place_of_handle(area, *handle)))
    }

    /// The end of the selected line at a place, the last one first.
    fn end_at(window: &FormWindow, point: Point) -> Option<bool> {
        let first = window.first();
        let [from, to] = line_in(window.place_of(&first)?, first.ends()?);
        let is_near = |end: Point| (point.x - end.x).abs() <= REACH && (point.y - end.y).abs() <= REACH;
        [(to, true), (from, false)].into_iter().find(|own| is_near(own.0)).map(|own| own.1)
    }

    /// Whether a press at a place takes a control along. Inside of a frame it selects what is there.
    fn takes_along(window: &FormWindow, item: &FormItem, point: Point) -> bool {
        if item.class().is_form() || item.class().name == "Page" {
            return false;
        }
        if !item.class().is_container() {
            return true;
        }
        let (host, origin) = (window.host(), window.origin());
        let (Some(area), Some(room)) = (host.place_of(item), host.room_of(item)) else { return true };
        let point = Point::new(point.x - origin.x, point.y - origin.y);
        let inner =
            Rect::new(area.x + EDGE, area.y + EDGE, (area.width - 2.0 * EDGE).max(0.0), (area.height - 2.0 * EDGE).max(0.0));
        !(room.contains(point) && inner.contains(point))
    }

    fn press(&self, window: &Rc<FormWindow>, e: &PointerPressedEventArgs) {
        let point = e.get_position(Some(self));
        let keys = e.key_modifiers();
        let Some(item) = item_at(window, point).or_else(|| Some(window.form())) else { return };
        if !e.get_current_point(Some(self)).properties.is_left_button_pressed {
            // The menu is for what is below the pointer.
            if !window.is_selected(&item) {
                self.choose(window, &item, point);
            }
            return;
        }
        e.set_handled(true);
        if let Some(class) = self.tool.get() {
            let Some(within) = surface_of(&item).filter(|_| window.may_edit() && class.name != "UserForm") else { return };
            return self.begin(e, Drag::Draw { from: point, to: point, within });
        }
        if e.click_count() == 2 {
            if let Some(owner) = window.owner.upgrade() {
                owner.show_event(window, &item);
            }
            return;
        }
        if let Some((is_last, item)) = Self::end_at(window, point).map(|own| (own, window.first())) {
            let Some(start) = item.ends().filter(|_| window.may_edit()) else { return };
            return self.begin(e, Drag::End { item, is_last, from: point, start });
        }
        if let Some(handle) = Self::handle_at(window, point) {
            if !window.may_edit() {
                return;
            }
            let first = window.first();
            let items = if first.class().is_form() { vec![first] } else { window.controls() };
            let starts = items.into_iter().map(|own| (own.clone(), own.area())).collect();
            return self.begin(e, Drag::Size { handle, from: point, starts });
        }
        let adds = keys.intersects(KeyModifiers::CONTROL | KeyModifiers::SHIFT | KeyModifiers::META);
        if Self::takes_along(window, &item, point) {
            let was_selected = window.is_selected(&item);
            let was_alone = was_selected && window.selection().len() == 1;
            if adds && !was_selected {
                window.toggle(&item);
            } else if !adds {
                if !was_selected {
                    self.choose(window, &item, point);
                } else if self.show_tab(window, &item, point) {
                    return;
                }
            }
            let starts = window.controls().into_iter().map(|own| (own.clone(), own.area())).collect();
            let toggles = adds && was_selected;
            return self.begin(e, Drag::Move(Move { from: point, starts, pressed: item, toggles, was_alone, is_moved: false }));
        }
        let Some(within) = surface_of(&item) else { return };
        let before = if adds { window.selection() } else { Vec::new() };
        if !adds {
            self.choose(window, &item, point);
        }
        self.begin(e, Drag::Band { from: point, to: point, within, before });
    }

    /// Selects the control at a place: first the one with the pages, and then a page.
    fn choose(&self, window: &FormWindow, item: &FormItem, point: Point) {
        let pages = item.parent().filter(|_| item.class().name == "Page");
        if let Some(pages) = pages {
            let is_within = |own: &FormItem| *own == pages || own.is_in(&pages);
            if !window.selection().iter().any(is_within) {
                return window.select(vec![pages]);
            }
        }
        window.select(vec![item.clone()]);
        self.show_tab(window, item, point);
    }

    /// Shows the page of the tab at a place. Says whether there is a tab.
    fn show_tab(&self, window: &FormWindow, item: &FormItem, point: Point) -> bool {
        let origin = window.origin();
        let place = Point::new(point.x - origin.x, point.y - origin.y);
        let Some(at) = window.host().tab_at(item, place) else { return false };
        if item.whole("Value") != at as i32 && window.may_edit() {
            let _ = item.design("Value", (at as i32).into());
            window.commit(Some("page"));
        } else if let Some(page) = item.shown_part().filter(|_| item.class().name == "MultiPage") {
            window.select(vec![page]);
        }
        true
    }

    fn begin(&self, e: &PointerPressedEventArgs, drag: Drag) {
        *self.drag.borrow_mut() = Some(drag);
        e.pointer().capture(Some(&self.to_ref().upcast()));
    }

    fn move_to(&self, window: &Rc<FormWindow>, e: &PointerEventArgs) {
        let point = e.get_position(Some(self));
        let Some(mut drag) = self.drag.take() else {
            return self.show_cursor(window, point);
        };
        let grid = window.grid().filter(|_| !e.key_modifiers().contains(KeyModifiers::ALT));
        match &mut drag {
            Drag::Band { to, .. } | Drag::Draw { to, .. } => *to = point,
            Drag::Move(own) => {
                let (x, y) = (point.x - own.from.x, point.y - own.from.y);
                if !own.is_moved && x.abs().max(y.abs()) >= STEP && !own.starts.is_empty() {
                    own.is_moved = window.may_edit();
                    if !own.is_moved {
                        return self.release();
                    }
                }
                if own.is_moved {
                    // All go as far as the one that the others follow.
                    let scale = own.starts.last().map_or(PIXELS, |(item, _)| window.host().scale_of(item));
                    let first = own.starts.last().map_or([0.0; 4], |own| own.1);
                    let shift = [snapped(first[0] + x / scale, grid) - first[0], snapped(first[1] + y / scale, grid) - first[1]];
                    for (item, [left, top, width, height]) in &own.starts {
                        item.set_area([left + shift[0], top + shift[1], *width, *height]);
                    }
                }
            }
            Drag::Size { handle, from, starts } => {
                let scale = starts.last().map_or(PIXELS, |(item, _)| window.host().scale_of(item));
                let first = starts.last().map_or([0.0; 4], |own| own.1);
                let shift = |side: i8, start: f64, length: f64, by: f64| match side {
                    -1 => snapped(start + by / scale, grid) - start,
                    0 => 0.0,
                    _ => snapped(start + length + by / scale, grid) - start - length,
                };
                let is_form = starts.last().is_some_and(|own| own.0.class().is_form());
                let (left, top) = if is_form { (0.0, 0.0) } else { (first[0], first[1]) };
                let (x, y) =
                    (shift(handle.0, left, first[2], point.x - from.x), shift(handle.1, top, first[3], point.y - from.y));
                for (item, area) in &*starts {
                    item.set_area(resized(*area, *handle, x, y));
                }
                window.fit();
            }
            Drag::End { item, is_last, from, start } => {
                let scale = window.host().scale_of(item);
                let mut ends = *start;
                let end = &mut ends[usize::from(*is_last)];
                *end = [snapped(end[0] + (point.x - from.x) / scale, grid), snapped(end[1] + (point.y - from.y) / scale, grid)];
                item.set_ends(ends);
            }
        }
        *self.drag.borrow_mut() = Some(drag);
        self.invalidate_visual();
    }

    fn show_cursor(&self, window: &FormWindow, point: Point) {
        let kind = match (self.tool.get(), Self::handle_at(window, point)) {
            (Some(_), _) => Some(StandardCursorType::Cross),
            (None, Some(handle)) => Some(cursor_of(handle)),
            (None, None) if Self::end_at(window, point).is_some() => Some(StandardCursorType::Cross),
            (None, None) => {
                let item = item_at(window, point);
                item.is_some_and(|own| window.is_selected(&own) && Self::takes_along(window, &own, point))
                    .then_some(StandardCursorType::SizeAll)
            }
        };
        self.set_cursor(kind.map(Cursor::new));
    }

    /// The pointer lets go of everything.
    fn release(&self) {
        self.drag.take();
        self.invalidate_visual();
    }

    fn drop(&self, window: &Rc<FormWindow>, e: &PointerReleasedEventArgs) {
        let Some(drag) = self.drag.take() else { return };
        e.pointer().capture(None);
        e.set_handled(true);
        self.invalidate_visual();
        let point = e.get_position(Some(self));
        match drag {
            Drag::Band { from, to, within, mut before } => {
                let band = between(from, to);
                if band.width.max(band.height) < STEP {
                    return;
                }
                // Lines can have no width or no height.
                let is_met = |own: &&FormItem| {
                    own.is_control() && window.place_of(own).is_some_and(|place| place.inflate(0.5).intersects(band))
                };
                let found: Vec<FormItem> = within.children().iter().filter(is_met).cloned().collect();
                before.retain(|own| !found.contains(own) && !own.class().is_form());
                before.extend(found);
                window.select(if before.is_empty() { vec![within] } else { before });
            }
            Drag::Draw { from, to, within } => {
                let Some(class) = self.tool.get() else { return };
                let band = between(from, to);
                let size = (band.width.max(band.height) >= STEP + 1.0).then(|| band.size());
                if class.name == "Line" && size.is_some() {
                    window.insert_line(class, &within, from, to);
                } else {
                    window.insert(class, &within, band.position(), size);
                }
                if let Some(owner) = window.owner.upgrade() {
                    owner.tool_used();
                }
            }
            Drag::Move(own) if own.is_moved => {
                if e.key_modifiers().contains(KeyModifiers::CONTROL) {
                    window.leave_copies(&own.starts);
                }
                window.move_into(point);
                window.commit(None);
            }
            Drag::Move(own) => {
                if own.toggles {
                    window.toggle(&own.pressed);
                } else if window.selection().len() > 1
                    && !e.key_modifiers().intersects(KeyModifiers::CONTROL | KeyModifiers::SHIFT)
                {
                    window.select(vec![own.pressed]);
                } else if own.was_alone {
                    self.edit_soon(&own.pressed);
                }
            }
            Drag::Size { .. } | Drag::End { .. } => window.commit(None),
        }
    }

    /// Edits the text of a control in its place, where this is no double click.
    fn edit_soon(&self, item: &FormItem) {
        let (window, item) = (self.window.borrow().clone(), item.clone());
        let edit = move || {
            if let Some(window) = window.upgrade().filter(|window| window.first() == item) {
                window.edit_text(&item);
            }
        };
        *self.wait.borrow_mut() = Some(DispatcherTimer::run_once(edit, PAUSE, DispatcherPriority::INPUT));
    }

    /// Gives up what the pointer does now.
    fn give_up(&self) -> bool {
        let Some(drag) = self.drag.take() else { return false };
        match drag {
            Drag::Move(Move { starts, .. }) | Drag::Size { starts, .. } => {
                starts.iter().for_each(|(item, area)| item.set_area(*area));
                if let Some(window) = self.window() {
                    window.fit();
                }
            }
            Drag::End { item, start, .. } => item.set_ends(start),
            Drag::Band { .. } | Drag::Draw { .. } => {}
        }
        self.invalidate_visual();
        true
    }

    /// Runs the command for keys. Says whether there is one.
    fn use_key(&self, window: &Rc<FormWindow>, e: &KeyEventArgs) -> bool {
        use VisualBasicCommand as C;
        let Some(owner) = window.owner.upgrade() else { return false };
        for command in [C::Undo, C::Redo, C::Cut, C::Copy, C::Paste, C::SelectAll] {
            if layout::gesture_of(command).is_some_and(|keys| keys.matches(Some(e))) {
                owner.execute(command);
                return true;
            }
        }
        let keys = e.key_modifiers;
        let step = match e.key {
            Key::Left => (-1.0, 0.0),
            Key::Right => (1.0, 0.0),
            Key::Up => (0.0, -1.0),
            Key::Down => (0.0, 1.0),
            Key::Delete | Key::Back => {
                owner.execute(C::Delete);
                return true;
            }
            Key::Escape => {
                if !self.give_up() {
                    if self.tool.get().is_some() {
                        owner.choose_tool(None, false);
                    } else if let Some(parent) = window.first().parent() {
                        window.select(vec![parent]);
                    }
                }
                return true;
            }
            Key::Tab => {
                window.select_next(!keys.contains(KeyModifiers::SHIFT));
                return true;
            }
            _ => return false,
        };
        window.shift(step, keys.contains(KeyModifiers::SHIFT), keys.contains(KeyModifiers::CONTROL));
        true
    }

    fn draw(&self, context: &mut DrawingContext, window: &FormWindow) {
        let Some(form) = window.place_of(&window.form()) else { return };
        // The frame of the window, as Windows draws it.
        // The bar with the menus is between the title and the form.
        let title = form.y - window.host().height_of_bar() - TITLE;
        let frame = Rect::new(form.x - 1.0, title - 1.0, form.width + 2.0, form.bottom() - title + 2.0);
        let (edge, white) = (pen(0xFF70_7070, 1.0), brush(0xFFFF_FFFF));
        context.fill_rectangle(&white, Rect::new(form.x, title, form.width, TITLE), 0.0);
        let outline = Rect::new(frame.x + 0.5, frame.y + 0.5, frame.width - 1.0, frame.height - 1.0);
        context.draw_rectangle_outline(&edge, outline, 0.0);
        let cross = pen(0xFF00_0000, 1.0);
        let (x, y) = ((form.right() - 20.0).floor() + 0.5, title + TITLE / 2.0 + 0.5);
        context.draw_line(&cross, Point::new(x - 4.0, y - 4.5), Point::new(x + 5.0, y + 4.5));
        context.draw_line(&cross, Point::new(x + 5.0, y - 4.5), Point::new(x - 4.0, y + 4.5));
        let caption = window.form().text("Caption");
        if !caption.is_empty() && form.width > 60.0 {
            let layout = lay_out_title(&caption, form.width - 50.0);
            layout.draw(context, Point::new(form.x + 8.0, (title + TITLE / 2.0 - layout.height() / 2.0).round()));
        }
        let selection = window.selection();
        let (line, accent) = (pen(ACCENT, 1.0), brush(ACCENT));
        for (at, item) in selection.iter().enumerate() {
            let Some(area) = window.place_of(item) else { continue };
            let is_first = at + 1 == selection.len();
            let is_form = item.class().is_form();
            if let Some(ends) = item.ends() {
                for end in line_in(area, ends) {
                    let place = square(Point::new(end.x.round(), end.y.round()));
                    context.fill_rectangle(if is_first { &white } else { &accent }, place, 0.0);
                    let inner = Rect::new(place.x + 0.5, place.y + 0.5, place.width - 1.0, place.height - 1.0);
                    context.draw_rectangle_outline(&line, inner, 0.0);
                }
                continue;
            }
            let around = Rect::new(area.x - 0.5, area.y - 0.5, area.width + 1.0, area.height + 1.0);
            if !is_form {
                context.draw_rectangle_outline(&line, around, 0.0);
            }
            if !is_form && !(item.is_control() && item.has_size()) {
                continue;
            }
            for handle in if is_form { &HANDLES_OF_FORM[..] } else { &HANDLES[..] } {
                let place = square(place_of_handle(area, *handle));
                context.fill_rectangle(if is_first { &white } else { &accent }, place, 0.0);
                let inner = Rect::new(place.x + 0.5, place.y + 0.5, place.width - 1.0, place.height - 1.0);
                context.draw_rectangle_outline(&line, inner, 0.0);
            }
        }
        if let Some(Drag::Band { from, to, .. } | Drag::Draw { from, to, .. }) = &*self.drag.borrow() {
            let band = between(*from, *to);
            let band = Rect::new(band.x.floor() + 0.5, band.y.floor() + 0.5, band.width.round(), band.height.round());
            let dashes = Rc::new(ImmutableDashStyle::new(Some(&[3.0, 2.0]), 0.0));
            context.draw_rectangle_outline(&pen_with(0xFF00_0000, 1.0, Some(dashes)), band, 0.0);
        }
    }
}

/// The nearest line of the grid, or the nearest pixel.
fn snapped(value: f64, grid: Option<f64>) -> f64 {
    let step = grid.unwrap_or(0.75);
    (value / step).round() * step
}

/// An area whose sides were moved.
fn resized([left, top, width, height]: [f64; 4], handle: Handle, x: f64, y: f64) -> [f64; 4] {
    let side = |side: i8, start: f64, length: f64, by: f64| match side {
        -1 => {
            let by = by.min(length);
            (start + by, length - by)
        }
        0 => (start, length),
        _ => (start, (length + by).max(0.0)),
    };
    let ((left, width), (top, height)) = (side(handle.0, left, width, x), side(handle.1, top, height, y));
    [left, top, width, height]
}

impl LayoutableImpl for DesignSurface {
    fn measure_override(_: &Self, _: Size) -> Size {
        Size::default()
    }
}

impl VisualImpl for DesignSurface {
    fn render(this: &Self, context: &mut DrawingContext) {
        // The whole area takes the pointer.
        context.fill_rectangle(&brush(0x0100_0000), Rect::from_size(this.bounds().size()), 0.0);
        if let Some(window) = this.window() {
            this.draw(context, &window);
        }
    }
}

impl InputElementImpl for DesignSurface {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);
        this.focus();
        this.wait.take();
        if let Some(window) = this.window().filter(|_| !e.handled()) {
            this.press(&window, e);
        }
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_moved(this, e);
        if let Some(window) = this.window() {
            this.move_to(&window, e);
        }
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        Self::parent_on_pointer_released(this, e);
        if let Some(window) = this.window() {
            this.drop(&window, e);
        }
    }

    fn on_pointer_capture_lost(this: &Self, e: &PointerCaptureLostEventArgs) {
        Self::parent_on_pointer_capture_lost(this, e);
        this.give_up();
    }

    fn on_text_input(this: &Self, e: &TextInputEventArgs) {
        Self::parent_on_text_input(this, e);
        let owner = this.window().and_then(|window| window.owner.upgrade());
        let text = e.text.clone().unwrap_or_default();
        if let Some(owner) = owner.filter(|_| !e.handled() && !text.chars().any(char::is_control)) {
            if owner.write_property(&text) {
                e.set_handled(true);
            }
        }
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        this.wait.take();
        if let Some(window) = this.window().filter(|_| !e.handled()) {
            if this.use_key(&window, e) {
                e.set_handled(true);
            }
        }
        Self::parent_on_key_down(this, e);
    }
}
