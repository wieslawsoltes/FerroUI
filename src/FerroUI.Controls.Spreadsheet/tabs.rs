//! The tabs of the worksheets below the cells.

use crate::session::SpreadsheetSession;
use crate::util::brush;
use ferroui_base::input::{
    InputElementImpl, InputElementImplExt, Key, KeyEventArgs, KeyModifiers, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs, PointerWheelEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, VerticalAlignment};
use ferroui_base::media::{
    DrawingContext, FlowDirection, FontWeight, FormattedText, IBrush, Pen, PenLineCap, TextWrapping, Typeface,
};
use ferroui_base::reactive::Subscription;
use ferroui_base::utilities::{current_locale, HandlerList};
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Point, Rect, Ref, Size, StyledElementImpl, StyledProperty, Thickness, VisualImpl,
};
use ferroui_controls::automation::peers::AutomationPeer;
use ferroui_controls::{ControlImpl, Panel, PanelImpl, TextBox};
use ferroui_controls_office::PartsAutomationPeer;
use ferroui_spreadsheet_core::{SheetId, Visibility};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The height of the tabs.
const HEIGHT: f64 = 26.0;
/// The width of the two arrows and of the plus sign.
const BUTTON: f64 = 22.0;
/// The room beside the name of a worksheet.
const PADDING: f64 = 12.0;
/// How far the pointer moves before a tab is dragged.
const DRAG_DISTANCE: f64 = 5.0;

/// A tab as it is drawn.
#[derive(Clone)]
struct Tab {
    sheet: SheetId,
    name: String,
    color: Option<u32>,
    is_active: bool,
    /// Selected together with the one that is shown.
    is_grouped: bool,
    /// From the first tab, not from the edge of the control.
    left: f64,
    width: f64,
}

/// What is at a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Previous,
    Next,
    Tab(SheetId),
    Add,
}

struct DraggedTab {
    sheet: SheetId,
    start: Point,
    now: Point,
    is_moved: bool,
    copies: bool,
    /// What happens when the tab was not dragged.
    toggles: bool,
}

/// The names of the worksheets, of which one is chosen. They can be renamed and dragged to another
/// place.
#[repr(C)]
pub struct SheetTabs {
    base: Panel,
    session: RefCell<Option<Rc<SpreadsheetSession>>>,
    changes: RefCell<Option<Subscription>>,
    tabs: RefCell<Vec<Tab>>,
    offset: Cell<f64>,
    hovered: Cell<Option<Part>>,
    drag: RefCell<Option<DraggedTab>>,
    is_read_only: Cell<bool>,
    name_box: Ref<TextBox>,
    renamed: Cell<Option<SheetId>>,
    /// Asked before another worksheet is shown, such as to end typing.
    gate: RefCell<Option<Rc<dyn Fn() -> bool>>>,
    #[allow(clippy::type_complexity)]
    menus: Rc<HandlerList<dyn Fn(Point)>>,
}

ferro_class!(SheetTabs: Panel);
ferroui_base::ferro_class_info!(SheetTabs { new: SheetTabs::new, markup: { namespace: "FerroUI.Controls" } });
ferro_impl_classes!(SheetTabs: StyledElementImpl, InteractiveImpl, PanelImpl);

#[ferroui_base::ferro_override]
impl ControlImpl for SheetTabs {
    fn on_create_automation_peer(this: &Self) -> Ref<AutomationPeer> {
        crate::automation::tabs_peer(this)
    }
}

ferro_properties! {
    impl SheetTabs {
        /// The color of the names.
        pub fn foreground_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<SheetTabs, _>("Foreground", None)
        }

        /// What is behind the name of the worksheet that is shown.
        pub fn active_background_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<SheetTabs, _>("ActiveBackground", None)
        }

        /// What is behind the name under the pointer.
        pub fn hover_background_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<SheetTabs, _>("HoverBackground", None)
        }

        /// The lines between the names.
        pub fn line_brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<SheetTabs, _>("LineBrush", None)
        }

        /// The color of the chosen name.
        pub fn accent_brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<SheetTabs, _>("AccentBrush", None)
        }
    }
}

impl FerroObjectImpl for SheetTabs {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        this.invalidate_visual();
    }
}

impl LayoutableImpl for SheetTabs {
    fn measure_override(this: &Self, available: Size) -> Size {
        this.measure_tabs();
        this.name_box.measure(Size::new(f64::INFINITY, HEIGHT));
        let wanted = 2.0 * BUTTON + this.length() + BUTTON + 4.0;
        Size::new(if available.width.is_finite() { available.width.min(wanted) } else { wanted }, HEIGHT)
    }

    fn arrange_override(this: &Self, size: Size) -> Size {
        let place = this.renamed.get().and_then(|sheet| this.place_of(sheet));
        let rect = place.map_or(Rect::default(), |place| {
            let width = place.width.max(this.name_box.desired_size().width).max(60.0);
            Rect::new(place.x, 1.0, width, HEIGHT - 2.0)
        });
        // The panel would give it all of the room.
        this.name_box.arrange(rect);
        size
    }
}

impl VisualImpl for SheetTabs {
    fn render(this: &Self, context: &mut DrawingContext) {
        this.draw(context);
    }
}

impl InputElementImpl for SheetTabs {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);
        let point = e.get_current_point(Some(this));
        let Some(part) = this.part_at(point.position) else {
            return;
        };
        if e.handled() || !this.finish_rename(true) {
            return;
        }
        e.set_handled(true);
        let is_left = point.properties.is_left_button_pressed;
        match part {
            Part::Previous | Part::Next => {
                if point.properties.is_right_button_pressed {
                    this.show_menu(point.position);
                } else {
                    this.scroll(if part == Part::Next { 1.0 } else { -1.0 } * 120.0);
                }
            }
            Part::Add if is_left => this.add_sheet(),
            Part::Add => {}
            Part::Tab(sheet) => {
                let keys = e.key_modifiers();
                let toggles = is_left && keys.contains(KeyModifiers::CONTROL);
                if is_left && keys.contains(KeyModifiers::SHIFT) {
                    this.select_to(sheet);
                    return;
                }
                let is_selected = point.properties.is_right_button_pressed && this.is_grouped(sheet);
                if !toggles && !is_selected && !this.choose(sheet) {
                    return;
                }
                if point.properties.is_right_button_pressed {
                    this.show_menu(point.position);
                } else if is_left && e.click_count() == 2 && !toggles {
                    this.begin_rename(sheet);
                } else if is_left {
                    let (start, copies) = (point.position, false);
                    let drag = DraggedTab { sheet, start, now: start, is_moved: false, copies, toggles };
                    *this.drag.borrow_mut() = Some(drag);
                    e.pointer().capture(Some(&this.to_ref().upcast()));
                }
            }
        }
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_moved(this, e);
        let at = e.get_position(Some(this));
        let is_dragged = {
            let mut drag = this.drag.borrow_mut();
            if let Some(drag) = drag.as_mut() {
                drag.now = at;
                drag.copies = e.key_modifiers().contains(KeyModifiers::CONTROL);
                drag.is_moved |= Point::distance(at, drag.start) >= DRAG_DISTANCE;
            }
            drag.is_some()
        };
        let part = if is_dragged { None } else { this.part_at(at) };
        if this.hovered.replace(part) != part || is_dragged {
            this.invalidate_visual();
        }
    }

    fn on_pointer_exited(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_exited(this, e);
        this.hovered.set(None);
        this.invalidate_visual();
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        Self::parent_on_pointer_released(this, e);
        let drag = this.drag.take();
        if let Some(drag) = drag {
            e.pointer().capture(None);
            if drag.is_moved {
                this.drop_tab(&drag);
            } else if drag.toggles {
                this.toggle(drag.sheet);
            }
            this.invalidate_visual();
            e.set_handled(true);
        }
    }

    fn on_pointer_wheel_changed(this: &Self, e: &PointerWheelEventArgs) {
        Self::parent_on_pointer_wheel_changed(this, e);
        let delta = e.delta();
        this.scroll(-if delta.x == 0.0 { delta.y } else { delta.x } * 60.0);
        e.set_handled(true);
    }
}

impl SheetTabs {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Panel::construct(),
            session: RefCell::default(),
            changes: RefCell::default(),
            tabs: RefCell::default(),
            offset: Cell::new(0.0),
            hovered: Cell::new(None),
            drag: RefCell::default(),
            is_read_only: Cell::new(false),
            name_box: TextBox::new(),
            renamed: Cell::new(None),
            gate: RefCell::default(),
            menus: Rc::new(HandlerList::new()),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_height(HEIGHT);
        this.set_clip_to_bounds(true);
        let name_box = &this.name_box;
        name_box.set_is_visible(false);
        name_box.set_min_height(0.0);
        name_box.set_font_size(12.0);
        name_box.set_padding(Thickness::symmetric(6.0, 0.0));
        name_box.set_vertical_content_alignment(VerticalAlignment::Center);
        name_box.set_text_wrapping(TextWrapping::NoWrap);
        this.children().add(name_box.clone());
        let weak = this.downgrade();
        name_box.key_down(move |_, e: &KeyEventArgs| {
            let Some(this) = weak.upgrade() else { return };
            match e.key {
                Key::Enter | Key::Tab => this.finish_rename(true),
                Key::Escape => this.finish_rename(false),
                _ => return,
            };
            e.set_handled(true);
        });
        let weak = this.downgrade();
        name_box.lost_focus(move |_, _| {
            if let Some(this) = weak.upgrade() {
                if !this.finish_rename(true) {
                    this.finish_rename(false);
                }
            }
        });
        this
    }

    pub fn session(&self) -> Option<Rc<SpreadsheetSession>> {
        self.session.borrow().clone()
    }

    pub fn set_session(&self, session: Option<&Rc<SpreadsheetSession>>) {
        self.finish_rename(false);
        *self.session.borrow_mut() = session.cloned();
        let weak = self.to_ref().downgrade();
        *self.changes.borrow_mut() = session.map(|session| {
            session.changed(move |change| {
                let Some(this) = weak.upgrade() else { return };
                if change.workbook || change.sheet || change.reset {
                    this.update();
                    if change.sheet || change.reset {
                        this.show_active();
                    }
                }
            })
        });
        self.offset.set(0.0);
        self.update();
    }

    pub fn set_is_read_only(&self, value: bool) {
        self.is_read_only.set(value);
        self.invalidate_visual();
    }

    /// Sets what is asked before another worksheet is shown. Where it says no, this one stays.
    pub fn set_gate(&self, gate: Option<Rc<dyn Fn() -> bool>>) {
        *self.gate.borrow_mut() = gate;
    }

    /// Runs a handler when the menu of the worksheet that is shown is wanted.
    pub fn menu_requested(&self, handler: impl Fn(Point) + 'static) -> Subscription {
        crate::util::subscribe(&self.menus, Rc::new(handler))
    }

    fn show_menu(&self, at: Point) {
        for (_, handler) in self.menus.snapshot().iter() {
            handler(at);
        }
    }

    /// The worksheets that have a tab.
    pub(crate) fn sheets(&self) -> Vec<SheetId> {
        self.tabs.borrow().iter().map(|tab| tab.sheet).collect()
    }

    /// The name of a tab, whether its worksheet is selected, and where it is.
    pub(crate) fn sheet_state(&self, sheet: SheetId) -> Option<(String, bool, Rect)> {
        let place = self.place_of(sheet)?;
        self.tabs
            .borrow()
            .iter()
            .find(|tab| tab.sheet == sheet)
            .map(|tab| (tab.name.clone(), tab.is_active || tab.is_grouped, place))
    }

    fn update(&self) {
        self.measure_tabs();
        PartsAutomationPeer::refresh(self);
        self.invalidate_measure();
        self.invalidate_visual();
    }

    fn text(&self, text: &str, is_bold: bool, brush: Option<Rc<dyn IBrush>>) -> FormattedText {
        let weight = if is_bold { FontWeight::SemiBold } else { FontWeight::Normal };
        let usual = Typeface::default();
        let typeface = Typeface::with_style(usual.font_family().clone(), usual.style(), weight, usual.stretch());
        FormattedText::new(text, current_locale(), FlowDirection::LeftToRight, typeface, 12.0, brush)
    }

    fn measure_tabs(&self) {
        let Some(session) = self.session() else {
            self.tabs.borrow_mut().clear();
            return;
        };
        let mut tabs = session.read_workbook(|workbook| {
            let shown = workbook.sheets().filter(|sheet| sheet.visibility == Visibility::Visible);
            let group = workbook.grouped_sheets();
            let tab = |sheet: &ferroui_spreadsheet_core::Worksheet| Tab {
                sheet: sheet.id,
                name: sheet.name.to_string(),
                color: sheet.tab_color.and_then(|color| workbook.palette.resolve(color)),
                is_active: sheet.id == workbook.active_sheet,
                is_grouped: group.len() > 1 && group.contains(&sheet.id),
                left: 0.0,
                width: 0.0,
            };
            shown.map(tab).collect::<Vec<_>>()
        });
        let mut left = 0.0;
        for tab in &mut tabs {
            // The width of a name does not change when it is chosen.
            tab.width = self.text(&tab.name, true, None).width().ceil() + 2.0 * PADDING;
            tab.left = left;
            left += tab.width;
        }
        *self.tabs.borrow_mut() = tabs;
    }

    /// The width of all tabs.
    fn length(&self) -> f64 {
        self.tabs.borrow().last().map_or(0.0, |tab| tab.left + tab.width)
    }

    fn most_offset(&self) -> f64 {
        (self.length() + 3.0 * BUTTON - self.bounds().width).max(0.0)
    }

    fn offset(&self) -> f64 {
        self.offset.get().clamp(0.0, self.most_offset())
    }

    fn scroll(&self, by: f64) {
        self.offset.set((self.offset() + by).clamp(0.0, self.most_offset()));
        self.invalidate_visual();
        self.invalidate_arrange();
    }

    /// Scrolls so that the tab of the worksheet that is shown is seen.
    fn show_active(&self) {
        let active = self.tabs.borrow().iter().find(|tab| tab.is_active).map(|tab| (tab.left, tab.width));
        let room = self.bounds().width - 3.0 * BUTTON;
        if let Some((left, width)) = active.filter(|_| room > 0.0) {
            let offset = self.offset();
            let offset = offset.min(left).max(left + width - room).max(0.0);
            self.offset.set(offset);
            self.invalidate_visual();
        }
    }

    fn place_of(&self, sheet: SheetId) -> Option<Rect> {
        let tabs = self.tabs.borrow();
        let tab = tabs.iter().find(|tab| tab.sheet == sheet)?;
        Some(Rect::new(2.0 * BUTTON + tab.left - self.offset(), 0.0, tab.width, HEIGHT))
    }

    fn part_at(&self, at: Point) -> Option<Part> {
        if at.y < 0.0 || at.y > HEIGHT {
            return None;
        }
        if at.x < 2.0 * BUTTON {
            return Some(if at.x < BUTTON { Part::Previous } else { Part::Next });
        }
        let x = at.x - 2.0 * BUTTON + self.offset();
        let tab = self.tabs.borrow().iter().find(|tab| x >= tab.left && x < tab.left + tab.width).map(|tab| tab.sheet);
        tab.map(Part::Tab).or_else(|| (x >= self.length() && x < self.length() + BUTTON + 4.0).then_some(Part::Add))
    }

    fn is_grouped(&self, sheet: SheetId) -> bool {
        self.tabs.borrow().iter().any(|tab| tab.sheet == sheet && tab.is_grouped)
    }

    /// Ends typing, where a change of the selected tabs would change what is typed into.
    fn may_change(&self) -> Option<Rc<SpreadsheetSession>> {
        let gate = self.gate.borrow().clone();
        self.session().filter(|_| gate.is_none_or(|gate| gate()))
    }

    /// Selects every worksheet from the one that is shown to another one.
    pub fn select_to(&self, sheet: SheetId) {
        let Some(session) = self.may_change() else { return };
        let (sheets, active) = (self.sheets(), session.active_sheet());
        let place = |wanted: SheetId| sheets.iter().position(|sheet| *sheet == wanted);
        if let (Some(from), Some(to)) = (place(active), place(sheet)) {
            session.group_sheets(&sheets[from.min(to)..=from.max(to)]);
        }
    }

    /// Selects a worksheet together with those that are, or not any more.
    pub fn toggle(&self, sheet: SheetId) {
        let Some(session) = self.may_change() else { return };
        let mut group = session.grouped_sheets();
        if !group.contains(&sheet) {
            group.push(sheet);
        } else if group.len() > 1 {
            group.retain(|other| *other != sheet);
            if sheet == session.active_sheet() {
                session.activate(group[0]);
            }
        }
        session.group_sheets(&group);
    }

    /// Selects every worksheet, or only the one that is shown.
    pub fn select_all(&self, is_all: bool) {
        if let Some(session) = self.may_change() {
            session.group_sheets(&if is_all { self.sheets() } else { Vec::new() });
        }
    }

    /// Selects the worksheet before or after those that are selected, too, and shows it.
    pub fn select_next(&self, forward: bool) -> bool {
        let Some(session) = self.may_change() else {
            return false;
        };
        let (sheets, active) = (self.sheets(), session.active_sheet());
        let Some(at) = sheets.iter().position(|sheet| *sheet == active) else {
            return false;
        };
        let next = if forward { sheets.get(at + 1) } else { at.checked_sub(1).and_then(|at| sheets.get(at)) };
        let Some(next) = next.copied() else { return false };
        let mut group = session.grouped_sheets();
        group.push(next);
        session.activate(next);
        session.group_sheets(&group);
        true
    }

    /// Shows another worksheet. Says whether it is shown now.
    pub fn choose(&self, sheet: SheetId) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        // With every tab selected, a press on any of them selects only that.
        let is_all = session.active_sheet() == sheet && self.tabs.borrow().iter().all(|tab| tab.is_grouped);
        if session.active_sheet() == sheet && !is_all {
            return true;
        }
        let gate = self.gate.borrow().clone();
        if gate.is_some_and(|gate| !gate()) {
            return false;
        }
        if is_all {
            session.group_sheets(&[]);
        } else {
            session.activate(sheet);
        }
        true
    }

    /// Adds a worksheet after the one that is shown, or as many as are selected.
    pub fn add_sheet(&self) {
        let Some(session) = self.session() else {
            return;
        };
        let gate = self.gate.borrow().clone();
        if self.is_read_only.get() || gate.is_some_and(|gate| !gate()) {
            return;
        }
        let active = session.active_sheet();
        session.edit("Insert Sheet", None, |workbook| {
            workbook.check_sheets_change()?;
            let position = workbook.sheet_position(active).map_or(0, |position| position + 1);
            for added in 0..workbook.grouped_sheets().len() {
                let name = workbook.free_sheet_name("Sheet");
                let id = workbook.insert_sheet(position + added, name)?;
                if added == 0 {
                    workbook.active_sheet = id;
                }
            }
            Ok(())
        });
    }

    /// Lets the name of a worksheet be typed over in its tab.
    pub fn begin_rename(&self, sheet: SheetId) {
        if self.is_read_only.get() || self.session().is_none() {
            return;
        }
        let name = self.tabs.borrow().iter().find(|tab| tab.sheet == sheet).map(|tab| tab.name.clone());
        let Some(name) = name else { return };
        self.renamed.set(Some(sheet));
        self.name_box.set_text(Some(&name));
        self.name_box.set_is_visible(true);
        self.invalidate_arrange();
        self.name_box.focus();
        self.name_box.select_all();
    }

    /// Ends typing a name. Says whether it is over: a name that is not possible can be changed.
    fn finish_rename(&self, keeps: bool) -> bool {
        let Some(sheet) = self.renamed.get() else {
            return true;
        };
        let (Some(session), name) = (self.session(), self.name_box.text().unwrap_or_default()) else {
            return true;
        };
        let old = self.tabs.borrow().iter().find(|tab| tab.sheet == sheet).map(|tab| tab.name.clone());
        if keeps && old.as_deref() != Some(name.as_str()) {
            let renamed = session.edit("Rename Sheet", None, |workbook| {
                workbook.check_sheets_change()?;
                Ok(workbook.rename_sheet(sheet, name.as_str())?)
            });
            if renamed.is_none() {
                return false;
            }
        }
        self.renamed.set(None);
        self.name_box.set_is_visible(false);
        true
    }

    /// The tab before which a dragged one is dropped, counted from the first that is shown.
    fn drop_position(&self, at: Point) -> usize {
        let x = at.x - 2.0 * BUTTON + self.offset();
        self.tabs.borrow().iter().take_while(|tab| x > tab.left + tab.width / 2.0).count()
    }

    fn drop_tab(&self, drag: &DraggedTab) {
        let Some(session) = self.session() else {
            return;
        };
        if self.is_read_only.get() {
            return;
        }
        let position = self.drop_position(drag.now);
        let before = self.tabs.borrow().get(position).map(|tab| tab.sheet);
        let group = session.grouped_sheets();
        let moved = if group.contains(&drag.sheet) { group } else { vec![drag.sheet] };
        if drag.copies {
            session.edit("Copy Sheet", None, |workbook| {
                workbook.check_sheets_change()?;
                workbook.copy_sheets(&moved, before).map(drop)
            });
            return;
        }
        if moved.len() == 1 && before == Some(moved[0]) {
            return;
        }
        session.edit("Move Sheet", None, |workbook| {
            workbook.check_sheets_change()?;
            workbook.move_sheets(&moved, before)
        });
    }

    fn draw(&self, context: &mut DrawingContext) {
        let size = self.bounds().size();
        // Every point of the control can be pressed.
        context.draw_rectangle(Some(&brush(0)), None, Rect::from_size(size), 0.0, 0.0, &Default::default());
        let (ink, accent) = (self.get_value(Self::foreground_property()), self.get_value(Self::accent_brush_property()));
        let ink = ink.unwrap_or_else(|| brush(0xFF20_2020));
        let accent = accent.unwrap_or_else(|| brush(0xFF21_7346));
        let line_brush = self.get_value(Self::line_brush_property()).unwrap_or_else(|| brush(0xFFC8_C8C8));
        let pen = |brush: &Rc<dyn IBrush>, thickness: f64| -> Rc<dyn ferroui_base::media::IPen> {
            let pen = Pen::new();
            pen.set_brush(Some(Rc::clone(brush)));
            pen.set_thickness(thickness);
            pen.set_line_cap(PenLineCap::Round);
            pen.into()
        };
        let line = pen(&line_brush, 1.0);
        let hover = self.get_value(Self::hover_background_property()).unwrap_or_else(|| brush(0x1880_8080));
        let hovered = self.hovered.get();
        let fill = |context: &mut DrawingContext, brush: &Rc<dyn IBrush>, rect: Rect| {
            context.draw_rectangle(Some(brush), None, rect, 0.0, 0.0, &Default::default());
        };
        // The arrows.
        let can = [self.offset() > 0.0, self.offset() < self.most_offset()];
        for (at, is_on) in can.into_iter().enumerate() {
            let center = Point::new(BUTTON * (at as f64 + 0.5), HEIGHT / 2.0);
            let part = if at == 0 { Part::Previous } else { Part::Next };
            if hovered == Some(part) && is_on {
                fill(context, &hover, Rect::new(BUTTON * at as f64, 1.0, BUTTON, HEIGHT - 2.0));
            }
            let (pen, step) = (pen(&ink, 1.5), if at == 0 { 3.0 } else { -3.0 });
            let state = context.push_opacity(if is_on { 1.0 } else { 0.35 });
            context.draw_line(
                &pen,
                Point::new(center.x + step / 2.0, center.y - 4.0),
                Point::new(center.x - step / 2.0, center.y),
            );
            context.draw_line(
                &pen,
                Point::new(center.x - step / 2.0, center.y),
                Point::new(center.x + step / 2.0, center.y + 4.0),
            );
            context.pop(state);
        }
        let clip = context.push_clip(Rect::new(2.0 * BUTTON, 0.0, (size.width - 2.0 * BUTTON).max(0.0), HEIGHT));
        let start = 2.0 * BUTTON - self.offset();
        for tab in self.tabs.borrow().iter() {
            let place = Rect::new((start + tab.left).round(), 0.0, tab.width, HEIGHT);
            if place.right() < 0.0 || place.x > size.width {
                continue;
            }
            let mut text_brush = if tab.is_active { accent.clone() } else { ink.clone() };
            if tab.is_active || tab.is_grouped {
                if let Some(back) = self.get_value(Self::active_background_property()) {
                    fill(context, &back, place);
                }
            } else if let Some(color) = tab.color {
                fill(context, &brush(0xFF00_0000 | color), place);
                text_brush = brush(if crate::grid::luminance(0xFF00_0000 | color) < 0.5 { 0xFFFF_FFFF } else { 0xFF00_0000 });
            }
            if hovered == Some(Part::Tab(tab.sheet)) && !tab.is_active {
                fill(context, &hover, place);
            }
            let text = self.text(&tab.name, tab.is_active, Some(text_brush));
            let at = Point::new(place.x + (place.width - text.width()) / 2.0, (HEIGHT - text.height()) / 2.0);
            context.draw_text(&text, at);
            if tab.is_active {
                let under = tab.color.map_or_else(|| accent.clone(), |color| brush(0xFF00_0000 | color));
                fill(context, &under, Rect::new(place.x, HEIGHT - 3.0, place.width, 3.0));
            } else if tab.is_grouped {
                let under = tab.color.map_or_else(|| accent.clone(), |color| brush(0xFF00_0000 | color));
                fill(context, &under, Rect::new(place.x, HEIGHT - 1.0, place.width, 1.0));
            }
            let x = place.right() - 0.5;
            context.draw_line(&line, Point::new(x, 4.0), Point::new(x, HEIGHT - 4.0));
        }
        // The plus sign.
        if !self.is_read_only.get() {
            let center = Point::new(start + self.length() + 2.0 + BUTTON / 2.0, HEIGHT / 2.0);
            if hovered == Some(Part::Add) {
                fill(context, &hover, Rect::new(center.x - BUTTON / 2.0, 2.0, BUTTON, HEIGHT - 4.0));
            }
            let pen = pen(&ink, 1.5);
            context.draw_line(&pen, Point::new(center.x - 5.0, center.y), Point::new(center.x + 5.0, center.y));
            context.draw_line(&pen, Point::new(center.x, center.y - 5.0), Point::new(center.x, center.y + 5.0));
        }
        if let Some(drag) = self.drag.borrow().as_ref().filter(|drag| drag.is_moved) {
            let position = self.drop_position(drag.now);
            let tabs = self.tabs.borrow();
            let x =
                start + tabs.get(position).map_or_else(|| tabs.last().map_or(0.0, |tab| tab.left + tab.width), |tab| tab.left);
            let pen = pen(&accent, 2.0);
            context.draw_line(&pen, Point::new(x, 2.0), Point::new(x, HEIGHT - 2.0));
            context.draw_line(&pen, Point::new(x - 4.0, 2.0), Point::new(x + 4.0, 2.0));
        }
        context.pop(clip);
    }
}

impl SheetTabs {
    /// The place of the tab of a worksheet in the control.
    pub fn tab_rect(&self, sheet: SheetId) -> Option<Rect> {
        self.place_of(sheet)
    }
}
