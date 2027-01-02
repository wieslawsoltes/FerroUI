//! The windows of user forms: they show the controls of a form, and give what the user does with them
//! to the program.

mod bar;
mod control;
mod drawn;
mod input;
mod list;
mod look;
mod menu;
mod paint;
#[cfg(test)]
mod tests;
mod text;

pub use control::FormControl;
pub use list::FormList;
#[cfg(feature = "editor")]
pub(crate) use look::{color_of, lay_out_title, number_of, pen, pen_with, PIXELS, SYSTEM_NAMES};

use crate::desk::{Desk, DeskWindow, WindowOptions, WindowState};
use crate::runner::MacroRunner;
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
#[cfg(feature = "editor")]
use ferroui_base::Rect;
use ferroui_base::{IntoRef, Point, Ref, Size, Thickness};
use ferroui_controls::primitives::Popup;
use ferroui_controls::{Border, Control, PlacementMode};
use ferroui_visualbasic_forms::{Change, CloseReason, FormItem, FormView, MenuRequest, Question, Stage, Task};
use ferroui_visualbasic_host::Macros;
use ferroui_visualbasic_runtime::{Machine, Outcome, Value};
use look::Pictures;
#[cfg(not(feature = "editor"))]
use look::PIXELS;
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// Does something after a while, and again and again until it says `false`.
fn repeat(wait: Duration, every: Duration, step: impl Fn() -> bool + 'static) {
    let begin = Cell::new(Some(step));
    let run = move || {
        if let Some(step) = begin.take().filter(|step| step()) {
            DispatcherTimer::run(step, every, DispatcherPriority::INPUT).detach();
        }
    };
    DispatcherTimer::run_once(run, wait, DispatcherPriority::INPUT).detach();
}

/// The list of a combo box that is open.
struct OpenList {
    popup: Ref<Popup>,
    list: Ref<FormList>,
    item: FormItem,
}

/// A form with its controls on the screen.
pub(crate) struct FormHost {
    own: Weak<Self>,
    form: FormItem,
    root: RefCell<Option<Ref<FormControl>>>,
    controls: RefCell<FxHashMap<usize, Ref<FormControl>>>,
    pictures: Pictures,
    /// What runs the procedures of the form; a form that is designed has nothing.
    program: Option<(Weak<MacroRunner>, Weak<Macros>)>,
    window: RefCell<Option<Rc<DeskWindow>>>,
    open: RefCell<Option<OpenList>>,
    /// The control that is pressed does not take the focus.
    keeps_focus: Cell<bool>,
    is_modal: Cell<bool>,
    /// The distance of the dots of the grid in units of the form.
    grid: Cell<Option<f64>>,
    menus: menu::Menus,
    /// The form of Visual Basic 6 was unloaded. When it is loaded again it gets another window.
    is_gone: Cell<bool>,
}

impl FormHost {
    /// Shows a form, whose procedures a runner runs if there is one.
    pub fn new(form: &FormItem, program: Option<(Weak<MacroRunner>, Weak<Macros>)>) -> Rc<Self> {
        let this = Rc::new_cyclic(|own| Self {
            own: own.clone(),
            form: form.clone(),
            root: RefCell::default(),
            controls: RefCell::default(),
            pictures: Pictures::new(),
            program,
            window: RefCell::default(),
            open: RefCell::default(),
            keeps_focus: Cell::new(false),
            is_modal: Cell::new(false),
            grid: Cell::new(None),
            menus: menu::Menus::default(),
            is_gone: Cell::new(false),
        });
        let root = this.build(form);
        this.refresh_all();
        this.listen(&root);
        *this.root.borrow_mut() = Some(root);
        let view: Weak<dyn FormView> = this.own.clone();
        form.set_view(Some(view));
        if !this.is_design() {
            // Texts can be wider here than where the form was made.
            form.controls().iter().for_each(FormItem::fit);
        }
        this
    }
}

/// What a designer needs.
#[cfg(feature = "editor")]
impl FormHost {
    pub fn form(&self) -> &FormItem {
        &self.form
    }

    /// The bar with the menus, where `choose` gets the entries that the user clicks.
    pub fn bar_to_design(&self, choose: impl Fn(&FormItem) + 'static) -> Option<Ref<Control>> {
        let choose = move |item: &FormItem| {
            // Those that open others only open them.
            if item.children().is_empty() {
                choose(item);
            }
        };
        self.menus.bar(&self.form, Rc::new(choose)).map(IntoRef::into_ref)
    }

    /// The height of the bar with the menus; 0 if there is none.
    pub fn height_of_bar(&self) -> f64 {
        self.menus.height(&self.form)
    }

    /// The place of a control, a page or the form itself in the form, in pixels.
    pub fn place_of(&self, item: &FormItem) -> Option<Rect> {
        if *item == self.form {
            return Some(Rect::from_size(self.inside_size()));
        }
        let parent = item.parent()?;
        let (around, inside) = (self.place_of(&parent)?, self.control_of(&parent)?.content_place());
        let (x, y) = (around.x + inside.x, around.y + inside.y);
        if parent.role() == "MultiPage" {
            return Some(Rect::new(x, y, inside.width, inside.height));
        }
        let scale = self.scale_of(item);
        let at = |name: &str| (item.number(name) * scale).round();
        let scrolled = |name: &str| (parent.number(name) * scale).round();
        let (left, top) = (at("Left") - scrolled("ScrollLeft"), at("Top") - scrolled("ScrollTop"));
        Some(Rect::new(x + left, y + top, at("Width").max(0.0), at("Height").max(0.0)))
    }

    /// The place for the controls of a form, a frame or a page, or for the pages, in pixels.
    pub fn room_of(&self, item: &FormItem) -> Option<Rect> {
        let (around, inside) = (self.place_of(item)?, self.control_of(item)?.content_place());
        Some(Rect::new(around.x + inside.x, around.y + inside.y, inside.width, inside.height))
    }

    /// The tab at a place of the form.
    pub fn tab_at(&self, item: &FormItem, point: Point) -> Option<usize> {
        let place = self.place_of(item)?;
        self.control_of(item)?.tab_at(Point::new(point.x - place.x, point.y - place.y))
    }

    /// Shows a grid on the surfaces while the form is designed.
    pub fn set_grid(&self, units: Option<f64>) {
        if self.grid.replace(units) != units {
            self.all().iter().for_each(|own| own.invalidate_visual());
        }
    }
}

impl FormHost {
    /// The control with all others in it.
    pub fn root(&self) -> Option<Ref<FormControl>> {
        self.root.borrow().clone()
    }

    fn is_design(&self) -> bool {
        self.program.is_none()
    }

    fn pictures(&self) -> &Pictures {
        &self.pictures
    }

    pub fn control_of(&self, item: &FormItem) -> Option<Ref<FormControl>> {
        self.controls.borrow().get(&item.address()).cloned()
    }

    /// The control for an item, with those in it.
    fn build(self: &Rc<Self>, item: &FormItem) -> Ref<FormControl> {
        let control = self.control_of(item).unwrap_or_else(|| {
            let control = FormControl::of(self, item);
            self.controls.borrow_mut().insert(item.address(), control.clone());
            control
        });
        // A designer shows the timers as well.
        let is_shown = |own: &FormItem| own.is_shown_in_place() || (self.is_design() && own.role() == "Timer");
        let is_control = |own: &&FormItem| own.role() != "Tab" && is_shown(own);
        let mut children: Vec<FormItem> = item.children().iter().filter(is_control).cloned().collect();
        children.sort_by_key(|own| !own.is_on_surface());
        let controls: Vec<Ref<FormControl>> = children.iter().map(|child| self.build(child)).collect();
        control.set_controls(&controls);
        control
    }

    /// Lets go of the controls that are not there any more.
    fn forget(&self) {
        let form = self.form.clone();
        let is_there = |control: &Ref<FormControl>| control.item().is_some_and(|item| item == form || item.is_in(&form));
        self.controls.borrow_mut().retain(|_, control| is_there(control));
    }

    fn all(&self) -> Vec<Ref<FormControl>> {
        self.controls.borrow().values().cloned().collect()
    }

    fn refresh_all(&self) {
        for control in self.all() {
            control.refresh("");
        }
    }

    /// Pixels of a unit of a control: those around it can be zoomed.
    pub fn scale_of(&self, item: &FormItem) -> f64 {
        let zoom = |own: &FormItem| {
            if own.class().property("Zoom").is_some() {
                f64::from(own.whole("Zoom").clamp(10, 400))
            } else {
                100.0
            }
        };
        std::iter::successors(item.parent(), FormItem::parent).fold(PIXELS, |scale, own| scale * zoom(&own) / 100.0)
    }

    /// Whether the user can use a control.
    fn is_enabled(&self, item: &FormItem) -> bool {
        let is = |own: &FormItem| own.class().property("Enabled").is_none() || own.flag("Enabled");
        self.is_design() || std::iter::successors(Some(item.clone()), FormItem::parent).all(|own| is(&own))
    }

    /// Whether a control has the focus of the form.
    fn is_focused(&self, item: &FormItem) -> bool {
        self.form.active().as_ref() == Some(item)
    }

    /// The button that Enter presses. A button with the focus is pressed itself.
    fn default_button(&self) -> Option<FormItem> {
        if self.form.active().is_some_and(|own| own.role() == "CommandButton") {
            return None;
        }
        let is_it = |own: &FormItem| own.role() == "CommandButton" && own.flag("Default") && own.can_take_focus();
        self.form.controls().into_iter().find(is_it)
    }

    /// The control that gets the keys.
    fn focused_control(&self) -> Option<Ref<FormControl>> {
        self.form.active().and_then(|own| self.control_of(&own)).or_else(|| self.root())
    }

    fn program(&self) -> Option<(Rc<MacroRunner>, Rc<Macros>)> {
        let (runner, macros) = self.program.as_ref()?;
        Some((runner.upgrade()?, macros.upgrade()?))
    }

    /// Whether the program has a procedure for an event.
    fn raises(&self, item: &FormItem, event: &str) -> bool {
        let Some((_, macros)) = self.program().filter(|_| item.class().has_event(event)) else { return false };
        // The form can get the keys of its controls first.
        let is_previewed = event.starts_with("Key") && self.form.is_classic() && self.form.flag("KeyPreview");
        let has = |machine: &mut Machine| {
            !item.handlers(machine, event, &[]).is_empty()
                || (is_previewed && !self.form.handlers(machine, event, &[]).is_empty())
        };
        macros.with_machine(has).unwrap_or(false)
    }

    /// Lets the machine do something, now or when the program lets it.
    fn act(&self, work: impl FnOnce(&mut Machine) -> Outcome + 'static) {
        self.act_then(work, |_| {});
    }

    /// The same, and does something with the value, or with nothing if there is none.
    fn act_then(&self, work: impl FnOnce(&mut Machine) -> Outcome + 'static, done: impl FnOnce(Option<Value>) + 'static) {
        if let Some((runner, macros)) = self.program().filter(|_| self.form.stage() == Stage::Shown) {
            runner.act(&macros, None, work, done);
        }
    }

    /// Lets the machine do something that only counts once if it has to wait, such as a move of the
    /// pointer.
    fn act_last(&self, name: &'static str, work: impl FnOnce(&mut Machine) -> Outcome + 'static) {
        if let Some((runner, macros)) = self.program().filter(|_| self.form.stage() == Stage::Shown) {
            runner.act(&macros, Some((self.form.address(), name)), work, |_| {});
        }
    }

    /// The user stops the program.
    fn interrupt(&self) {
        if let Some((runner, _)) = self.program() {
            runner.interrupt();
        }
    }

    /// Gives the focus to a control, if the one that has it lets it go.
    fn focus(&self, item: &FormItem) {
        if self.is_focused(item) {
            self.show_focus();
            return;
        }
        let item = item.clone();
        self.act(move |machine| item.take_focus(machine));
    }

    /// The focus of the system came to a control.
    fn focus_came(&self, item: &FormItem) {
        if self.is_design() {
            return;
        }
        let keeps = self.keeps_focus.take();
        if self.is_focused(item) || (item.class().is_form() && self.form.active().is_none()) {
            return;
        }
        if keeps || !item.can_take_focus() || item.class().is_form() {
            self.show_focus();
        } else {
            self.focus(item);
        }
    }

    /// Gives the focus of the system to the control that has that of the form.
    fn show_focus(&self) {
        let Some(control) = self.focused_control().filter(|_| !self.is_design()) else { return };
        if !control.is_keyboard_focus_within() {
            input::give_focus(&control);
        }
    }

    /// Opens the list of a combo box, or closes it.
    fn toggle_list(self: &Rc<Self>, control: &Ref<FormControl>, item: &FormItem) {
        if self.open.borrow().is_some() {
            return self.close_list(None);
        }
        let own = item.clone();
        let weak = self.own.clone();
        let (control, item) = (control.downgrade(), item.clone());
        // The procedure for it can fill the list.
        self.act_then(
            move |machine| own.raise(machine, "DropButtonClick", Vec::new()),
            move |_| {
                if let (Some(this), Some(control)) = (weak.upgrade(), control.upgrade()) {
                    this.open_list_of(&control, &item);
                }
            },
        );
    }

    fn open_list_of(self: &Rc<Self>, control: &Ref<FormControl>, item: &FormItem) {
        if item.role() != "ComboBox" || item.flag("Locked") || self.open.borrow().is_some() {
            return;
        }
        let scale = self.scale_of(item);
        let list = FormList::of(self, item, scale, true);
        let row = FormList::row_height(item, scale);
        let shown = item.rows().len().clamp(1, item.whole("ListRows").clamp(1, 100) as usize);
        let heads = if item.flag("ColumnHeads") { row + 1.0 } else { 0.0 };
        let wanted = item.get("ListWidth").to_f64().unwrap_or_default() * scale;
        list.set_width(wanted.max(control.bounds().width - 2.0).max(8.0));
        list.set_height((shown as f64 * row + heads).ceil());
        list.set_vertical_alignment(VerticalAlignment::Top);
        let edge = Border::new();
        edge.set_border_thickness(Thickness::uniform(1.0));
        edge.set_border_brush(Some(crate::style::brush(0xFF64_6464)));
        edge.set_child(Some(list.clone().upcast::<Control>()));
        let popup = Popup::new();
        popup.set_child(Some(edge.upcast::<Control>()));
        popup.set_placement_target(Some(control.clone().upcast::<Control>()));
        popup.set_placement(PlacementMode::BottomEdgeAlignedLeft);
        popup.set_is_light_dismiss_enabled(true);
        let own = self.own.clone();
        popup
            .closed(move || {
                if let Some(this) = own.upgrade() {
                    this.open.take();
                }
            })
            .detach();
        control.hold_popup(Some(&popup));
        popup.open();
        if let Some(at) = list.marked() {
            list.show_row(at);
        }
        *self.open.borrow_mut() = Some(OpenList { popup, list, item: item.clone() });
    }

    fn open_list(&self) -> Option<Ref<FormList>> {
        self.open.borrow().as_ref().map(|open| open.list.clone())
    }

    /// Closes the list, and chooses a row of it.
    fn close_list(&self, row: Option<usize>) {
        let Some(open) = self.open.take() else { return };
        open.popup.close();
        if let Some(control) = self.control_of(&open.item) {
            control.hold_popup(None);
            control.invalidate_visual();
        }
        if let Some(row) = row {
            let item = open.item;
            self.act(move |machine| item.use_row(machine, Some(row), true));
        }
    }

    fn inside_size(&self) -> Size {
        let (width, height) = self.form.inside_size();
        Size::new((width * PIXELS).round(), (height * PIXELS).round())
    }

    /// The size of what is in the window: the form, and its menus above it.
    fn size_of_window(&self) -> Size {
        let size = self.inside_size();
        Size::new(size.width, size.height + self.menus.height(&self.form))
    }

    /// The user gives the window another size.
    fn window_resized(&self, size: Size, state: WindowState) {
        let form = self.form.clone();
        if state == WindowState::Minimized {
            return self.act(move |machine| form.use_state(machine, 1));
        }
        let (across, down) = form.edges();
        let (width, height) = (size.width / PIXELS + across, (size.height - self.menus.height(&form)) / PIXELS + down);
        self.act_last("Resize", move |machine| {
            let number = if state == WindowState::Maximized { 2 } else { 0 };
            form.use_size(machine, [width, height], number)
        });
    }

    /// Shows the form in a window on a desk, and begins with its events.
    pub fn show(self: &Rc<Self>, desk: &Ref<Desk>, is_modal: bool) {
        let Some(root) = self.root().filter(|_| !self.is_shown()) else { return };
        let form = &self.form;
        let at = |name: &str| (form.number(name) * PIXELS).round();
        let position = (form.whole("StartUpPosition") == 0).then(|| Point::new(at("Left"), at("Top")));
        let (closing, moved, resized) = (self.own.clone(), self.own.clone(), self.own.clone());
        let is_classic = form.is_classic();
        let style = form.get("BorderStyle").to_i32().unwrap_or_default();
        let has_box = !is_classic || form.flag("ControlBox");
        let has_sizes = is_classic && has_box && matches!(style, 1 | 2);
        let options = WindowOptions {
            is_modal,
            position,
            can_close: has_box,
            can_resize: is_classic && matches!(style, 2 | 5),
            can_minimize: has_sizes && form.flag("MinButton"),
            can_maximize: has_sizes && form.flag("MaxButton"),
            has_heading: !is_classic || style != 0,
            resized: Some(Rc::new(move |size, state| {
                if let Some(this) = resized.upgrade() {
                    this.window_resized(size, state);
                }
            })),
            size: Some(self.size_of_window()),
            padding: Thickness::default(),
            first: Some((&root).into_ref()),
            is_for_program: true,
            moved: Some(Rc::new(move |place: Point| {
                if let Some(this) = moved.upgrade() {
                    this.form.keep_place(place.x / PIXELS, place.y / PIXELS);
                }
            })),
            ..WindowOptions::new(&form.text("Caption"))
        };
        // The window closes when the program lets the form go.
        let options = options.closing(move || {
            if let Some(this) = closing.upgrade() {
                let form = this.form.clone();
                this.act(move |machine| form.close(machine, CloseReason::User));
            }
            false
        });
        if form.flag("RightToLeft") {
            root.set_flow_direction(ferroui_base::media::FlowDirection::RightToLeft);
        }
        self.is_modal.set(is_modal);
        let own = self.own.clone();
        let click: menu::Run = Rc::new(move |item| {
            if let Some(this) = own.upgrade() {
                this.click(item);
            }
        });
        let content = match self.menus.bar(form, click) {
            Some(bar) => menu::with_bar(bar, &root),
            None => root.into_ref(),
        };
        let window = desk.open(options, content);
        *self.window.borrow_mut() = Some(window.clone());
        self.show_state();
        let own = form.clone();
        self.act(move |machine| if own.is_classic() { own.appear(machine) } else { own.raise(machine, "Activate", Vec::new()) });
        if form.active().is_none() {
            let weak = self.own.clone();
            // The procedures can change which one is the first.
            self.act_then(
                |_| Ok(Value::Empty),
                move |_| {
                    if let Some(this) = weak.upgrade().filter(|this| this.form.active().is_none()) {
                        this.move_focus(true);
                    }
                },
            );
        } else {
            self.show_focus();
        }
    }

    /// Brings the window into the state that the form has.
    fn show_state(&self) {
        if let Some(window) = self.window.borrow().clone().filter(|_| self.form.is_classic()) {
            window.set_state(match self.form.whole("WindowState") {
                1 => WindowState::Minimized,
                2 => WindowState::Maximized,
                _ => WindowState::Normal,
            });
        }
    }

    /// Opens a menu that the program asks for, and tells which entry the user chose.
    pub fn open_menu(self: &Rc<Self>, request: &MenuRequest, done: impl FnOnce(Option<FormItem>) + 'static) {
        match self.root().filter(|_| self.is_shown()) {
            Some(root) => menu::pop_up(self, &root.into_ref(), request, done),
            None => done(None),
        }
    }

    pub fn is_shown(&self) -> bool {
        self.window.borrow().is_some()
    }

    /// Takes the window away. The form can be shown again.
    fn hide(&self) {
        self.close_list(None);
        if let Some(window) = self.window.take() {
            window.close();
        }
    }

    fn do_task(self: &Rc<Self>, item: &FormItem, task: Task) {
        let Some(control) = self.control_of(item) else { return };
        let input = control.input();
        match (task, input) {
            (Task::Copy, Some(input)) => input.copy(),
            (Task::Cut, Some(input)) => input.cut(),
            (Task::Paste, Some(input)) => input.paste(),
            (Task::Undo, Some(input)) => input.undo(),
            (Task::Redo, Some(input)) => input.redo(),
            (Task::DropDown, _) => {
                let (weak, item) = (self.own.clone(), item.clone());
                // After the program has done what it does now.
                let open = move || {
                    if let Some((this, control)) = weak.upgrade().and_then(|this| Some((this.clone(), this.control_of(&item)?))) {
                        this.open_list_of(&control, &item);
                    }
                };
                DispatcherTimer::run_once(open, Duration::from_millis(1), DispatcherPriority::INPUT).detach();
            }
            (Task::Repaint, _) => self.all().iter().for_each(|own| own.invalidate_visual()),
            (Task::Scroll(x, y), _) => control.scroll_by(x, y),
            _ => {}
        }
    }
}

impl FormView for FormHost {
    fn changed(&self, item: &FormItem, change: Change) {
        let Some(this) = self.own.upgrade() else { return };
        match change {
            Change::Property(name) => this.property_changed(item, name),
            Change::Marks => {
                if let Some(control) = this.control_of(item) {
                    control.invalidate_visual();
                }
            }
            Change::Children => {
                if this.form.is_classic() {
                    this.menus.changed(&this.form, item, true);
                }
                if !item.is_shown_in_place() {
                    return;
                }
                this.build(item);
                this.forget();
                for control in this.all() {
                    if control.item().is_some_and(|own| own == *item || own.is_in(item)) {
                        control.refresh("");
                    }
                }
            }
            Change::Rows => {
                if let Some(control) = this.control_of(item) {
                    if let Some(list) = control.list() {
                        list.invalidate_visual();
                    }
                    control.invalidate_visual();
                }
                if let Some(list) = this.open_list() {
                    list.invalidate_visual();
                }
            }
            Change::Stage(Stage::Shown) => {
                if let Some(window) = &*this.window.borrow() {
                    window.bring_to_front();
                }
            }
            Change::Stage(stage) => {
                this.is_gone.set(this.is_gone.get() || stage == Stage::Unloaded);
                this.hide();
            }
            Change::Focus => {
                this.show_focus();
                for control in this.all() {
                    control.invalidate_visual();
                    control.invalidate_arrange();
                }
            }
            Change::Task(task) => this.do_task(item, task),
        }
    }

    fn answer(&self, item: &FormItem, question: Question) -> Option<[f64; 4]> {
        let control = self.control_of(item)?;
        let one = |value: f64| Some([value, 0.0, 0.0, 0.0]);
        let flag = |value: bool| one(f64::from(u8::from(value)));
        match question {
            Question::ContentSize => control.content_size().map(|size| [size.width, size.height, 0.0, 0.0]),
            Question::ClientArea => control.client_area(),
            Question::LineCount => one(f64::from(control.input()?.get_line_count().max(1))),
            Question::CurrentLine => {
                let input = control.input()?;
                let text: Vec<u16> = input.text().unwrap_or_default().encode_utf16().collect();
                let caret = (input.caret_index().max(0) as usize).min(text.len());
                one(text[..caret].iter().filter(|unit| **unit == 10).count() as f64)
            }
            Question::CaretX => one(0.0),
            Question::CanUndo => flag(control.input()?.can_undo()),
            Question::CanRedo => flag(control.input()?.can_redo()),
            Question::CanPaste => flag(control.input()?.can_paste()),
        }
    }

    fn measure(&self, item: &FormItem, text: &str) -> Option<[f64; 2]> {
        let plain = look::Writing { color: 0, align: 1, wraps: false, width: 0.0 };
        let layout = look::lettering(item, 1.0).lay_out(text, plain);
        Some([layout.width_including_trailing_whitespace() / PIXELS, layout.height() / PIXELS])
    }
}

impl FormHost {
    fn property_changed(self: &Rc<Self>, item: &FormItem, name: &'static str) {
        if item.role() == "Menu" {
            self.menus.changed(&self.form, item, false);
            if let Some(window) = self.window.borrow().as_ref().filter(|own| own.state() == WindowState::Normal) {
                window.set_size(self.size_of_window());
            }
            return;
        }
        let Some(control) = self.control_of(item) else {
            // A tab is drawn by what it is in.
            if let Some(control) = item.parent().and_then(|own| self.control_of(&own)) {
                control.refresh(name);
            }
            return;
        };
        if item.class().is_form() {
            if let Some(window) = &*self.window.borrow() {
                match name {
                    "Caption" => window.set_title(&item.text("Caption")),
                    "Width" | "Height" if window.state() == WindowState::Normal => window.set_size(self.size_of_window()),
                    "WindowState" => self.show_state(),
                    "Left" | "Top" => {
                        window.place(Point::new(item.number("Left") * PIXELS, item.number("Top") * PIXELS));
                    }
                    _ => {}
                }
            }
        }
        match name {
            // Those in it change with it.
            "Zoom" | "Enabled" if item.class().is_container() || item.role() == "MultiPage" => {
                for own in self.all() {
                    if own.item().is_some_and(|own| own == *item || own.is_in(item)) {
                        own.refresh("");
                    }
                }
            }
            "Default" | "Cancel" => self.all().iter().for_each(|own| own.invalidate_visual()),
            "TabIndex" | "TabStop" | "Tag" | "Name" | "GroupName" => return,
            _ => control.refresh(name),
        }
        if matches!(name, "Left" | "Top" | "Width" | "Height") {
            control.invalidate_measure();
            control.refresh("Width");
        }
        if matches!(name, "Left" | "Top" | "Width" | "Height" | "Visible" | "Enabled" | "Caption" | "Accelerator") {
            if let Some(around) = item.parent().and_then(|own| self.control_of(&own)) {
                around.place_controls();
                around.invalidate_visual();
            }
        }
        if let Some(list) = control.list() {
            list.invalidate_visual();
        }
    }
}

/// A timer of a program that runs as long as this is there.
struct RunningTimer {
    item: FormItem,
    time: u32,
    _ticks: Subscription,
}

/// The shortest time between two events of a timer, in milliseconds.
const SHORTEST: u32 = 10;

/// The forms that a runner has shown, and the timers of those that are loaded.
#[derive(Default)]
pub(crate) struct Forms {
    hosts: RefCell<Vec<Rc<FormHost>>>,
    timers: RefCell<Vec<RunningTimer>>,
}

impl Forms {
    pub fn find(&self, form: &FormItem) -> Option<Rc<FormHost>> {
        self.hosts.borrow().iter().find(|own| own.form == *form && !own.is_gone.get()).cloned()
    }

    /// Lets these timers run and no others. Those that do already are not disturbed.
    pub fn follow_timers(&self, runner: &Weak<MacroRunner>, wanted: Vec<(&Rc<Macros>, FormItem, u32)>) {
        let mut timers = self.timers.borrow_mut();
        timers.retain(|own| wanted.iter().any(|(_, item, time)| own.item == *item && own.time == *time));
        for (macros, item, time) in wanted {
            if timers.iter().any(|own| own.item == item) {
                continue;
            }
            let (runner, macros, own) = (runner.clone(), Rc::downgrade(macros), item.clone());
            let tick = move || {
                let (Some(runner), Some(macros)) = (runner.upgrade(), macros.upgrade()) else { return false };
                let item = own.clone();
                let kind = Some((own.address(), "Timer"));
                runner.act(&macros, kind, move |machine| item.raise(machine, "Timer", Vec::new()), |_| {});
                true
            };
            let every = Duration::from_millis(time.max(SHORTEST).into());
            let ticks = DispatcherTimer::run(tick, every, DispatcherPriority::BACKGROUND);
            timers.push(RunningTimer { item, time, _ticks: ticks });
        }
    }

    /// The form in a window, which is made if there is none.
    pub fn of(&self, form: &FormItem, runner: &Weak<MacroRunner>, macros: &Rc<Macros>) -> Rc<FormHost> {
        self.hosts.borrow_mut().retain(|own| own.form.stage() != Stage::Unloaded && !own.is_gone.get());
        self.find(form).unwrap_or_else(|| {
            let host = FormHost::new(form, Some((runner.clone(), Rc::downgrade(macros))));
            self.hosts.borrow_mut().push(host.clone());
            host
        })
    }

    /// Fills the controls again that are bound to something that changed.
    pub fn read_data(&self) {
        self.shown().iter().for_each(FormItem::read_data);
    }

    pub fn shown(&self) -> Vec<FormItem> {
        self.hosts.borrow().iter().filter(|own| own.is_shown()).map(|own| own.form.clone()).collect()
    }
}
