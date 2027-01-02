//! A control of a form on the screen: it draws what a [`FormItem`] is, and holds the controls in it.

use super::bar::{Bar, BarPart};
use super::drawn::{space_of_line, Drawn};
use super::list::FormList;
use super::look::{color, inside_edge, lettering, pen_with, PIXELS};
use super::paint::{content_size, drop_button, halves, paint, places_of_tabs, room, Look, Part};
use super::FormHost;
use crate::style::brush;
use ferroui_base::input::{
    Cursor, InputElementImpl, InputElementImplExt, PointerCaptureLostEventArgs, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs, PointerWheelEventArgs, StandardCursorType,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, VerticalAlignment};
use ferroui_base::media::immutable::ImmutableDashStyle;
use ferroui_base::media::{DrawingContext, TextAlignment, TextWrapping};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect, Ref, Size, StyledElementImpl, Thickness,
    VisualImpl,
};
use ferroui_controls::primitives::{Popup, ScrollBarVisibility};
use ferroui_controls::{Canvas, Control, ControlImpl, Panel, PanelImpl, ScrollViewer, TextBox, ToolTip};
use ferroui_visualbasic_forms::FormItem;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// A form or one of its controls.
#[repr(C)]
pub struct FormControl {
    base: Panel,
    pub(super) item: RefCell<Option<FormItem>>,
    pub(super) host: RefCell<Weak<FormHost>>,
    /// Holds the controls that are in it.
    content: RefCell<Option<Ref<Canvas>>>,
    /// Where the user writes.
    pub(super) input: RefCell<Option<Ref<TextBox>>>,
    pub(super) list: RefCell<Option<Ref<FormList>>>,
    /// The list that is open.
    popup: RefCell<Option<Ref<Popup>>>,
    drawn: Drawn,
    pub(super) state: State,
}

/// What the pointer does with a control.
#[derive(Default)]
pub(super) struct State {
    pub is_hot: Cell<bool>,
    pub is_pressed: Cell<bool>,
    pub hot: Cell<Option<Part>>,
    pub pressed: Cell<Option<Part>>,
    /// Where a thumb was taken, and the value then.
    pub from: Cell<(Point, f64)>,
    /// The text is given to the box, and is not what the user writes.
    pub is_given: Cell<bool>,
    /// The second click of two: it does nothing more than the event for both.
    pub is_second: Cell<bool>,
}

ferro_class!(FormControl: Panel);
ferroui_base::ferro_class_info!(FormControl { new: FormControl::new });
ferro_impl_classes!(
    FormControl: StyledElementImpl, InteractiveImpl, ControlImpl, PanelImpl, FerroObjectImpl
);

impl FormControl {
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Panel::construct(),
            item: RefCell::default(),
            host: RefCell::default(),
            content: RefCell::default(),
            input: RefCell::default(),
            list: RefCell::default(),
            popup: RefCell::default(),
            drawn: Drawn::default(),
            state: State::default(),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_focus_adorner(None);
        this.set_clip_to_bounds(true);
        this
    }

    pub(super) fn of(host: &Rc<FormHost>, item: &FormItem) -> Ref<Self> {
        let this = Self::new();
        *this.item.borrow_mut() = Some(item.clone());
        *this.host.borrow_mut() = Rc::downgrade(host);
        let role = item.role();
        if item.class().is_container() || role == "MultiPage" {
            let content = Canvas::new();
            content.set_clip_to_bounds(true);
            this.children().add(content.clone());
            *this.content.borrow_mut() = Some(content);
        }
        if matches!(role, "TextBox" | "ComboBox") {
            let input = super::text::text_box();
            this.children().add(input.clone());
            let weak = this.downgrade();
            input.text_changing(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.text_typed();
                }
            });
            let weak = this.downgrade();
            input
                .selection_changed(move || {
                    if let Some(this) = weak.upgrade() {
                        this.keep_selection();
                    }
                })
                .detach();
            *this.input.borrow_mut() = Some(input);
        }
        if role == "ListBox" || is_open_combo(item) {
            let list = FormList::of(host, item, host.scale_of(item), false);
            this.children().add(list.clone());
            *this.list.borrow_mut() = Some(list);
        }
        this.set_focusable(item.class().is_form() || item.is_focusable());
        // The pointer goes through the lines to what is behind them.
        this.set_is_hit_test_visible(!matches!(role, "Line" | "Shape") || host.is_design());
        this
    }

    pub(super) fn item(&self) -> Option<FormItem> {
        self.item.borrow().clone()
    }

    pub(super) fn host(&self) -> Option<Rc<FormHost>> {
        self.host.borrow().upgrade()
    }

    pub(super) fn input(&self) -> Option<Ref<TextBox>> {
        self.input.borrow().clone()
    }

    pub(super) fn list(&self) -> Option<Ref<FormList>> {
        self.list.borrow().clone()
    }

    fn scale(&self) -> f64 {
        match (self.item(), self.host()) {
            (Some(item), Some(host)) => host.scale_of(&item),
            _ => PIXELS,
        }
    }

    /// The scale of what is in the control, which has its own zoom.
    fn inner_scale(item: &FormItem, scale: f64) -> f64 {
        if item.class().property("Zoom").is_some() {
            scale * f64::from(item.whole("Zoom").clamp(10, 400)) / 100.0
        } else {
            scale
        }
    }

    /// Puts other controls into it, the one at the back first.
    pub(super) fn set_controls(&self, controls: &[Ref<Self>]) {
        let Some(content) = self.content.borrow().clone() else { return };
        content.children().clear();
        for control in controls {
            content.children().add(control.clone());
        }
        self.place_controls();
    }

    /// Gives the controls in it their places.
    pub(super) fn place_controls(&self) {
        let (Some(item), Some(host)) = (self.item(), self.host()) else { return };
        let scale = self.scale();
        let inner = Self::inner_scale(&item, scale);
        let size = self.wanted_size();
        if item.role() == "MultiPage" {
            let (_, client) = places_of_tabs(&item, size, scale);
            for (at, page) in item.children().iter().enumerate() {
                let Some(control) = host.control_of(page) else { continue };
                control.set_width(client.width.max(0.0));
                control.set_height(client.height.max(0.0));
                control.set_is_visible(at as i32 == item.whole("Value"));
                control.set_is_enabled(page.flag("Enabled"));
            }
            return;
        }
        let (left, top) = (item.number("ScrollLeft") * inner, item.number("ScrollTop") * inner);
        for child in item.children().iter() {
            let Some(control) = host.control_of(child) else { continue };
            let at = |name: &str| (child.number(name) * inner).round();
            let space = if child.role() == "Line" { space_of_line(child.whole("BorderWidth")) } else { 0.0 };
            Canvas::set_left(&control, at("Left") - left.round() - space);
            Canvas::set_top(&control, at("Top") - top.round() - space);
            control.set_width(at("Width").max(0.0) + 2.0 * space);
            control.set_height(at("Height").max(0.0) + 2.0 * space);
            control.set_is_visible(child.class().property("Visible").is_none() || child.flag("Visible") || host.is_design());
            control.set_is_enabled(child.class().property("Enabled").is_none() || child.flag("Enabled") || host.is_design());
        }
    }

    /// The place for the controls in it.
    pub(super) fn content_place(&self) -> Rect {
        let Some(item) = self.item() else { return Rect::default() };
        let size = self.wanted_size();
        match item.role() {
            "MultiPage" => places_of_tabs(&item, size, self.scale()).1,
            _ => room(&item, size, Self::inner_scale(&item, self.scale())).0,
        }
    }

    /// Draws the grid of a designer.
    fn draw_grid(&self, context: &mut DrawingContext, item: &FormItem, units: f64) {
        if !item.class().is_container() {
            return;
        }
        let step = units * Self::inner_scale(item, self.scale());
        let area = self.content_place();
        if step < 3.0 {
            return;
        }
        let shift = |name: &str| (item.number(name) * Self::inner_scale(item, self.scale())).rem_euclid(step);
        let (left, top) = (shift("ScrollLeft"), shift("ScrollTop"));
        // A line of dots for each row: one pixel, and the rest of the step without one.
        let dashes = Rc::new(ImmutableDashStyle::new(Some(&[1.0, step - 1.0]), 0.0));
        let dots = pen_with(0xFF90_9090, 1.0, Some(dashes));
        let mut y = area.y - top + step;
        while y < area.bottom() {
            let line = y.round() + 0.5;
            context.draw_line(&dots, Point::new(area.x - left + step, line), Point::new(area.right(), line));
            y += step;
        }
    }

    /// The size of the control in pixels, before it was laid out.
    pub(super) fn wanted_size(&self) -> Size {
        let Some(item) = self.item() else { return Size::default() };
        if item.class().is_form() {
            let (width, height) = item.inside_size();
            return Size::new((width * PIXELS).round(), (height * PIXELS).round());
        }
        Size::new(finite(self.width()), finite(self.height()))
    }

    fn look<'a>(&self, item: &'a FormItem, host: &'a FormHost) -> Look<'a> {
        Look {
            item,
            size: self.wanted_size(),
            scale: host.scale_of(item),
            pictures: host.pictures(),
            is_hot: self.state.is_hot.get(),
            is_pressed: self.state.is_pressed.get() && self.state.is_hot.get(),
            is_focused: !host.is_design() && self.is_keyboard_focus_within() && host.is_focused(item),
            is_default: host.default_button().as_ref() == Some(item),
            is_enabled: host.is_enabled(item),
            hot: self.state.hot.get(),
            pressed: self.state.pressed.get(),
        }
    }

    /// The size that the control has with `AutoSize`, in units of the form.
    pub(super) fn content_size(&self) -> Option<Size> {
        let (item, host) = (self.item()?, self.host()?);
        let look = self.look(&item, &host);
        let size = content_size(&look)?;
        Some(Size::new(size.width / look.scale, size.height / look.scale))
    }

    /// Where the text is written.
    fn text_area(&self, item: &FormItem) -> Rect {
        let size = self.wanted_size();
        let mut area = inside_edge(item, Rect::from_size(size));
        if item.role() == "ComboBox" {
            let is_focused = self.is_keyboard_focus_within();
            if let Some(button) = drop_button(item, size, self.scale(), is_focused) {
                area.width = (area.width - button.width).max(0.0);
            }
        }
        if is_open_combo(item) {
            area.height = self.height_of_field(item).min(area.height);
        }
        area
    }

    /// The height of the field above a list that is always open.
    fn height_of_field(&self, item: &FormItem) -> f64 {
        lettering(item, self.scale() / PIXELS).line_height() + 6.0
    }

    /// Shows the values of the item again.
    pub(super) fn refresh(&self, name: &str) {
        let (Some(item), Some(host)) = (self.item(), self.host()) else { return };
        if matches!(name, "" | "ControlTipText") && item.class().property("ControlTipText").is_some() && !host.is_design() {
            let tip = item.text("ControlTipText");
            ToolTip::set_tip(self, if tip.is_empty() { None } else { Some(Rc::new(tip)) });
        }
        if matches!(name, "" | "MousePointer") {
            self.set_cursor(cursor_of(item.whole("MousePointer")));
        }
        if let Some(input) = self.input() {
            self.refresh_input(&item, &input, name);
        }
        if let Some(list) = self.list() {
            list.set_scale(self.scale());
        }
        if self.content.borrow().is_some() {
            self.place_controls();
            self.invalidate_arrange();
        }
        self.invalidate_visual();
    }

    fn refresh_input(&self, item: &FormItem, input: &Ref<TextBox>, name: &str) {
        if matches!(name, "" | "Value" | "Text") {
            let text = item.shown_text();
            if input.text().unwrap_or_default() != text {
                self.state.is_given.set(true);
                input.set_text(Some(&text));
                self.state.is_given.set(false);
            }
        }
        if matches!(name, "SelStart" | "SelLength" | "Value" | "Text") {
            let (start, end) = item.selection();
            if name.starts_with("Sel") && (input.selection_start(), input.selection_end()) != (start as i32, end as i32) {
                self.state.is_given.set(true);
                input.set_selection_start(start as i32);
                input.set_selection_end(end as i32);
                self.state.is_given.set(false);
            }
        }
        if matches!(name, "Value" | "Text" | "SelStart" | "SelLength") {
            return;
        }
        let is_list = item.role() == "ComboBox" && item.whole("Style") == 2;
        let lettering = lettering(item, self.scale() / PIXELS);
        input.set_font_family(lettering.face.font_family().clone());
        input.set_font_size(lettering.size);
        input.set_font_weight(lettering.face.weight());
        input.set_font_style(lettering.face.style());
        let ink =
            if self.host().is_none_or(|host| host.is_enabled(item)) { color(item, "ForeColor") } else { super::look::GRAY_TEXT };
        input.set_foreground(Some(brush(ink)));
        input.set_caret_brush(Some(brush(ink)));
        input.set_text_alignment(match item.whole("TextAlign") {
            2 => TextAlignment::Center,
            3 => TextAlignment::Right,
            _ => TextAlignment::Left,
        });
        let has_lines = item.role() == "TextBox" && item.flag("MultiLine");
        input.set_text_wrapping(if has_lines && item.flag("WordWrap") { TextWrapping::Wrap } else { TextWrapping::NoWrap });
        input.set_accepts_return(has_lines);
        input.set_vertical_content_alignment(if has_lines { VerticalAlignment::Top } else { VerticalAlignment::Center });
        input.set_is_read_only(item.flag("Locked"));
        input.set_max_length(item.whole("MaxLength").max(0));
        input.set_new_line("\r\n");
        // A combo box that only has the values of its list takes the pointer and the keys itself.
        input.set_is_hit_test_visible(!is_list);
        input.set_focusable(!is_list);
        let sign = if item.role() == "TextBox" { item.text("PasswordChar").chars().next() } else { None };
        input.set_password_char(sign.unwrap_or('\0'));
        let bars = if has_lines { item.whole("ScrollBars") } else { 0 };
        let shown = |is: bool| if is { ScrollBarVisibility::Auto } else { ScrollBarVisibility::Hidden };
        ScrollViewer::set_horizontal_scroll_bar_visibility_on(
            input,
            if has_lines && item.flag("WordWrap") { ScrollBarVisibility::Disabled } else { shown(bars & 1 != 0) },
        );
        ScrollViewer::set_vertical_scroll_bar_visibility_on(input, shown(bars & 2 != 0));
        let side = (3.0 * self.scale() / PIXELS).round();
        input.set_padding(Thickness::new(side, 1.0, side, 1.0));
        self.invalidate_arrange();
    }

    /// The user wrote something.
    fn text_typed(&self) {
        let (Some(item), Some(host), Some(input)) = (self.item(), self.host(), self.input()) else { return };
        if self.state.is_given.get() {
            return;
        }
        let text = input.text().unwrap_or_default();
        let is_full =
            item.flag("AutoTab") && item.whole("MaxLength") > 0 && text.chars().count() as i32 >= item.whole("MaxLength");
        host.act(move |machine| item.use_text(machine, &text));
        if is_full {
            host.move_focus(true);
        }
    }

    /// Writes a text at the caret. In a combo box that completes what is typed, the rest of the first
    /// row that begins so comes with it and is selected.
    pub(super) fn write(&self, typed: &str) {
        let (Some(item), Some(host), Some(input)) = (self.item(), self.host(), self.input()) else { return };
        if input.is_read_only() {
            return;
        }
        let units: Vec<u16> = input.text().unwrap_or_default().encode_utf16().collect();
        let (one, two) = (input.selection_start(), input.selection_end());
        let (start, end) = (one.min(two).max(0) as usize, one.max(two).max(0) as usize);
        let begin = String::from_utf16_lossy(&units[..start.min(units.len())]) + typed;
        let is_at_end = self.completes() && end >= units.len() && typed != "\r\n";
        let Some(text) = item.row_with(&begin).filter(|_| is_at_end).map(|row| item.row_text(row)) else {
            input.set_selected_text(Some(typed));
            return;
        };
        self.state.is_given.set(true);
        input.set_text(Some(&text));
        input.set_selection_start(begin.encode_utf16().count() as i32);
        input.set_selection_end(text.encode_utf16().count() as i32);
        self.state.is_given.set(false);
        self.keep_selection();
        host.act(move |machine| item.use_text(machine, &text));
    }

    /// Whether what is typed is completed with the rows of the list.
    pub(super) fn completes(&self) -> bool {
        self.item().is_some_and(|item| item.role() == "ComboBox" && item.whole("Style") != 2 && item.whole("MatchEntry") == 1)
    }

    fn keep_selection(&self) {
        if let (Some(item), Some(input)) = (self.item(), self.input()) {
            let (one, two) = (input.selection_start(), input.selection_end());
            let (start, end) = (one.min(two).max(0) as usize, one.max(two).max(0) as usize);
            item.keep_selection(start, end - start);
        }
    }

    /// The scroll bars of a surface: the one at the bottom, and the one at the side.
    fn bars(&self, item: &FormItem) -> [Option<Bar>; 2] {
        match item.role() {
            "ScrollBar" => {
                let bar = Bar::of_control(item, Rect::from_size(self.wanted_size()), self.scale());
                if bar.is_vertical {
                    [None, Some(bar)]
                } else {
                    [Some(bar), None]
                }
            }
            _ if item.class().property("ScrollBars").is_some() && item.role() != "TextBox" => {
                let (_, bottom, side) = room(item, self.wanted_size(), Self::inner_scale(item, self.scale()));
                [bottom, side]
            }
            _ => [None, None],
        }
    }

    /// The part of a scroll bar or a button at a place.
    pub(super) fn part_at(&self, point: Point) -> Option<Part> {
        let item = self.item().filter(|own| !is_open_combo(own))?;
        let size = self.wanted_size();
        match item.role() {
            "SpinButton" => {
                let (less, more) = halves(&item, size);
                let part = match () {
                    () if more.contains(point) => BarPart::More,
                    () if less.contains(point) => BarPart::Less,
                    () => return None,
                };
                Some((part, true))
            }
            "ComboBox" => {
                let button = drop_button(&item, size, self.scale(), self.is_keyboard_focus_within());
                let is_list = item.whole("Style") == 2 && Rect::from_size(size).contains(point);
                (is_list || button.is_some_and(|button| button.contains(point))).then_some((BarPart::More, true))
            }
            _ => self.bars(&item).into_iter().flatten().find_map(|bar| Some((bar.part_at(point)?, bar.is_vertical))),
        }
    }

    pub(super) fn bar(&self, is_vertical: bool) -> Option<Bar> {
        let item = self.item()?;
        self.bars(&item).into_iter().flatten().find(|bar| bar.is_vertical == is_vertical)
    }

    /// Scrolls a surface to a place in pixels.
    pub(super) fn scroll_to(&self, is_vertical: bool, value: f64) {
        let Some(item) = self.item() else { return };
        let Some(bar) = self.bar(is_vertical) else { return };
        let scale = Self::inner_scale(&item, self.scale());
        let name = if is_vertical { "ScrollTop" } else { "ScrollLeft" };
        item.place_scroll(name, value.clamp(0.0, bar.high.max(0.0)) / scale);
    }

    /// Keeps the list that is open beside the control, where it finds the window.
    pub(super) fn hold_popup(&self, popup: Option<&Ref<Popup>>) {
        if let Some(old) = self.popup.replace(popup.cloned()) {
            self.children().remove(&old);
        }
        if let Some(popup) = popup {
            self.children().add(popup.clone());
        }
    }

    /// Scrolls a surface by steps of `fmScrollAction`.
    pub(super) fn scroll_by(&self, x: i32, y: i32) {
        for (is_vertical, action) in [(false, x), (true, y)] {
            let Some(bar) = self.bar(is_vertical) else { continue };
            let value = match action {
                1 => bar.value - 16.0,
                2 => bar.value + 16.0,
                3 => bar.value - bar.page,
                4 => bar.value + bar.page,
                5 => 0.0,
                6 => bar.high,
                _ => continue,
            };
            self.scroll_to(is_vertical, value);
        }
    }

    /// The tab at a place.
    pub(super) fn tab_at(&self, point: Point) -> Option<usize> {
        let item = self.item().filter(|own| matches!(own.role(), "MultiPage" | "TabStrip"))?;
        let (places, _) = places_of_tabs(&item, self.wanted_size(), self.scale());
        places.iter().position(|place| place.contains(point))
    }

    /// The place of a caret or of the controls, in units of the form.
    pub(super) fn client_area(&self) -> Option<[f64; 4]> {
        let item = self.item()?;
        let scale = self.scale();
        let (_, client) = places_of_tabs(&item, self.wanted_size(), scale);
        Some([client.x / scale, client.y / scale, client.width / scale, client.height / scale])
    }
}

/// Whether a field has its list below it at all times, as in Visual Basic 6 with `Style` 1.
fn is_open_combo(item: &FormItem) -> bool {
    item.is_classic() && item.role() == "ComboBox" && item.whole("ShowDropButtonWhen") == 0
}

/// A length that was given, or nothing.
fn finite(length: f64) -> f64 {
    if length.is_finite() {
        length
    } else {
        0.0
    }
}

/// The cursor with a number of `fmMousePointer`.
fn cursor_of(number: i32) -> Option<Rc<Cursor>> {
    let kind = match number {
        1 => StandardCursorType::Arrow,
        2 => StandardCursorType::Cross,
        3 => StandardCursorType::Ibeam,
        6 => StandardCursorType::TopRightCorner,
        7 => StandardCursorType::SizeNorthSouth,
        8 => StandardCursorType::TopLeftCorner,
        9 => StandardCursorType::SizeWestEast,
        10 => StandardCursorType::UpArrow,
        11 => StandardCursorType::Wait,
        12 => StandardCursorType::No,
        13 => StandardCursorType::AppStarting,
        14 => StandardCursorType::Help,
        15 => StandardCursorType::SizeAll,
        _ => return None,
    };
    Some(Cursor::new(kind))
}

impl LayoutableImpl for FormControl {
    fn measure_override(this: &Self, _available: Size) -> Size {
        let size = this.wanted_size();
        for child in this.children().to_vec() {
            child.measure(size);
        }
        size
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        let Some(item) = this.item() else { return final_size };
        let size = this.wanted_size();
        if let Some(content) = &*this.content.borrow() {
            content.arrange(this.content_place());
        }
        if let Some(input) = this.input() {
            let area = this.text_area(&item);
            input.measure(area.size());
            input.arrange(area);
        }
        if let Some(list) = this.list() {
            let mut area = inside_edge(&item, Rect::from_size(size));
            if is_open_combo(&item) {
                let field = this.height_of_field(&item).min(area.height);
                area = Rect::new(area.x, area.y + field, area.width, area.height - field);
            }
            list.arrange(area);
        }
        final_size
    }
}

impl VisualImpl for FormControl {
    fn render(this: &Self, context: &mut DrawingContext) {
        // The whole area takes the pointer, also where nothing is drawn.
        super::look::fill(context, 0x0100_0000, Rect::from_size(this.bounds().size()));
        if let (Some(item), Some(host)) = (this.item(), this.host()) {
            paint(context, &this.look(&item, &host));
            if let Some(canvas) = item.canvas() {
                this.drawn.draw(context, canvas, this.content_place(), this.scale(), host.pictures());
            }
            if let Some(units) = host.grid.get() {
                this.draw_grid(context, &item, units);
            }
        }
    }
}

impl InputElementImpl for FormControl {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);
        this.pressed(e);
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_moved(this, e);
        this.moved(e);
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        Self::parent_on_pointer_released(this, e);
        this.released(e);
    }

    fn on_pointer_entered(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_entered(this, e);
        this.state.is_hot.set(true);
        this.invalidate_visual();
    }

    fn on_pointer_exited(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_exited(this, e);
        this.state.is_hot.set(false);
        this.state.hot.set(None);
        this.invalidate_visual();
    }

    fn on_pointer_capture_lost(this: &Self, e: &PointerCaptureLostEventArgs) {
        Self::parent_on_pointer_capture_lost(this, e);
        this.give_up();
    }

    fn on_pointer_wheel_changed(this: &Self, e: &PointerWheelEventArgs) {
        Self::parent_on_pointer_wheel_changed(this, e);
        this.wheel(e);
    }
}

/// The control as the base of all of them.
pub(super) fn plain(control: &Ref<FormControl>) -> Ref<Control> {
    control.clone().upcast()
}
