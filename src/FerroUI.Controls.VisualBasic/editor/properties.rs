//! The window with the properties of what is selected: a module, a project, or the controls of a form.
//!
//! The rows are texts. Only the one that is selected has a control to change its value.

use super::designer::{colors, swatch, FormWindow};
use super::host::EditorProperty;
use super::layout;
use super::VisualBasicEditor;
use crate::forms::color_of;
use crate::style::{brush, frame, label, themed, Role};
use ferroui_base::input::{InputElement, Key, KeyEventArgs, KeyModifiers, PointerPressedEventArgs};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{FontWeight, TextTrimming, TextWrapping};
use ferroui_base::{AnyValue, IntoRef, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::{Popup, TabStrip};
use ferroui_controls::{
    Border, Button, ComboBox, Control, Dock, DockPanel, Grid, PlacementMode, ScrollViewer, StackPanel, TextBlock, TextBox,
};
use ferroui_visualbasic_forms::{FormItem, Kind};
use ferroui_visualbasic_project::{ModuleKind, ProjectKind};
use ferroui_visualbasic_syntax::Literal;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// Changes a property, and says why it cannot.
type Change = Rc<dyn Fn(&str, &str) -> Result<(), String>>;
/// Asks for the value of a property in a dialog.
type Choose = Rc<dyn Fn(&str)>;

const COLUMNS: &str = "2* 3*";
const FONT_SIZE: f64 = 12.5;
const HEIGHT: f64 = 25.0;
/// What has no category stands first.
const NAME: &str = "(Name)";

/// What the user has to change a value, beside a field for its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Way {
    #[default]
    Text,
    /// A list of colors.
    Color,
    /// A dialog.
    Dialog,
}

/// A property with its value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Row {
    own: EditorProperty,
    way: Way,
    category: &'static str,
}

impl From<EditorProperty> for Row {
    fn from(own: EditorProperty) -> Self {
        Self { own, way: Way::Text, category: "Misc" }
    }
}

/// What a line of the window shows.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Shown {
    Heading(&'static str),
    Property(Row),
}

/// The controls of a line.
#[derive(Clone)]
struct Line {
    border: Ref<Border>,
    name: Ref<TextBlock>,
    cell: Ref<DockPanel>,
    swatch: Ref<Border>,
    value: Ref<TextBlock>,
}

/// What changes the value of the selected line.
struct Active {
    line: usize,
    row: Row,
    field: Field,
    button: Option<Ref<Button>>,
}

#[derive(Clone)]
enum Field {
    Text(Ref<TextBox>),
    List(Ref<ComboBox>),
}

impl Field {
    fn control(&self) -> Ref<Control> {
        match self {
            Self::Text(own) => own.into_ref(),
            Self::List(own) => own.into_ref(),
        }
    }
}

/// The window with the properties.
pub(super) struct PropertyList {
    own: Weak<Self>,
    owner: Weak<VisualBasicEditor>,
    view: Ref<DockPanel>,
    heading: Ref<TextBlock>,
    /// The objects of a form, and the two orders of their properties.
    objects: Ref<ComboBox>,
    names: RefCell<Vec<String>>,
    order: Ref<TabStrip>,
    rows: Ref<StackPanel>,
    lines: RefCell<Vec<Line>>,
    shown: RefCell<Vec<Shown>>,
    active: RefCell<Option<Active>>,
    /// The name of the property that is selected, also for the next object.
    selected: RefCell<String>,
    change: RefCell<Option<Change>>,
    choose: RefCell<Option<Choose>>,
    popup: RefCell<Option<Ref<Popup>>>,
    is_filling: Cell<bool>,
}

/// The values of `Instancing`, for macros and for programs.
const INSTANCING: [&str; 2] = ["1 - Private", "2 - PublicNotCreatable"];

fn cell_text(text: &str) -> Ref<TextBlock> {
    let block = label(text);
    block.set_font_size(FONT_SIZE);
    block.set_text_wrapping(TextWrapping::NoWrap);
    block.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    block
}

impl PropertyList {
    pub fn new(owner: &Rc<VisualBasicEditor>) -> Rc<Self> {
        let heading = label("");
        heading.set_font_weight(FontWeight::SemiBold);
        heading.set_margin(Thickness::new(8.0, 4.0, 8.0, 4.0));
        heading.set_text_wrapping(TextWrapping::NoWrap);
        heading.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        DockPanel::set_dock(&heading, Dock::Top);
        let objects = ComboBox::new();
        objects.set_horizontal_alignment(HorizontalAlignment::Stretch);
        objects.set_padding(Thickness::new(8.0, 2.0, 4.0, 2.0));
        objects.set_min_height(26.0);
        objects.set_font_size(FONT_SIZE);
        objects.set_margin(Thickness::uniform(4.0));
        AutomationProperties::set_name(&objects, Some("Objects of the form"));
        DockPanel::set_dock(&objects, Dock::Top);
        let order = layout::strip("Order of the properties");
        for name in ["Alphabetic", "Categorized"] {
            order.items().add(Some(Rc::new(layout::tab(None, name, None))));
        }
        order.set_selected_index(0);
        DockPanel::set_dock(&order, Dock::Top);
        let rows = StackPanel::new();
        let scroll = ScrollViewer::new();
        scroll.set_content(Some(Rc::new((&rows).into_ref() as Ref<Control>)));
        AutomationProperties::set_name(&scroll, Some("Properties"));
        let view = DockPanel::new();
        view.children().add(heading.clone());
        view.children().add(objects.clone());
        view.children().add(order.clone());
        view.children().add(scroll);
        let this = Rc::new_cyclic(|own| Self {
            own: own.clone(),
            owner: Rc::downgrade(owner),
            view,
            heading,
            objects,
            names: RefCell::default(),
            order,
            rows,
            lines: RefCell::default(),
            shown: RefCell::default(),
            active: RefCell::default(),
            selected: RefCell::default(),
            change: RefCell::default(),
            choose: RefCell::default(),
            popup: RefCell::default(),
            is_filling: Cell::new(false),
        });
        this.listen();
        this
    }

    fn listen(self: &Rc<Self>) {
        let own = self.own.clone();
        self.objects.selection_changed(move |_, _| {
            let Some(this) = own.upgrade().filter(|this| !this.is_filling.get()) else { return };
            let window = this.owner.upgrade().and_then(|editor| editor.form_window());
            if let (Some(window), Ok(at)) = (window, usize::try_from(this.objects.selected_index())) {
                if let Some(item) = super::designer::objects_of(&window.form()).get(at) {
                    window.select(vec![item.clone()]);
                }
            }
        });
        let own = self.own.clone();
        self.order.selection_changed(move |_, _| {
            let editor = own.upgrade().and_then(|this| Some((this.owner.upgrade()?, this)));
            if let Some((editor, this)) = editor {
                this.fill(&editor);
            }
        });
        let own = self.own.clone();
        self.rows.add_handler_with(
            InputElement::key_down_event(),
            move |_, e: &KeyEventArgs| {
                if own.upgrade().is_some_and(|this| this.take_key(e)) {
                    e.set_handled(true);
                }
            },
            RoutingStrategies::TUNNEL,
            false,
        );
    }

    pub fn control(&self) -> Ref<Control> {
        (&self.view).into_ref()
    }

    /// Gives the value of the selected property the focus.
    pub fn focus(&self) {
        let field = self.active.borrow().as_ref().map(|own| own.field.clone());
        match field {
            Some(Field::Text(input)) => {
                input.focus();
                input.select_all();
            }
            Some(Field::List(list)) => _ = list.focus(),
            None => {}
        }
    }

    /// Writes into the selected property what the user typed somewhere else. Says whether it can be
    /// written.
    pub fn write(&self, text: &str) -> bool {
        let field = self.active.borrow().as_ref().map(|own| own.field.clone());
        let Some(Field::Text(input)) = field.filter(|_| self.view.is_effectively_visible()) else { return false };
        if input.is_read_only() {
            return false;
        }
        input.focus();
        input.set_text(Some(text));
        input.set_caret_index(text.encode_utf16().count() as i32);
        true
    }

    /// Shows the properties of the selected module, or those of its project.
    pub fn fill(self: &Rc<Self>, editor: &Rc<VisualBasicEditor>) {
        let selected = editor.tree.borrow().as_ref().and_then(|tree| tree.selected_module());
        let weak = Rc::downgrade(editor);
        if let Some((project, name)) = selected {
            let form = editor
                .form_window()
                .filter(|window| window.file.name() == name && Rc::ptr_eq(&window.file.macros, &project.macros));
            if let Some(window) = form {
                return self.fill_form(&window);
            }
            let (kind, instancing) = {
                let own = project.macros.project();
                let Some(module) = own.as_ref().and_then(|own| own.module(&name)) else { return };
                let is = |attribute: &str| matches!(module.attribute(attribute), Some(Literal::Boolean(true)));
                (module.kind, usize::from(is("VB_Exposed")))
            };
            let mut list = vec![EditorProperty::new(NAME, &*name)];
            if kind == ModuleKind::Class {
                list.push(EditorProperty::with_choices("Instancing", INSTANCING[instancing], &INSTANCING));
            }
            list.extend(editor.host().properties_of(&project.macros, &name));
            let title = match kind {
                ModuleKind::Document => format!("{name} Document"),
                ModuleKind::Class => format!("{name} ClassModule"),
                ModuleKind::Form => format!("{name} Form"),
                _ => format!("{name} Module"),
            };
            let change = move |property: &str, value: &str| {
                let Some(editor) = weak.upgrade() else { return Ok(()) };
                match property {
                    NAME => editor.rename_module(&project, &name, value),
                    "Instancing" => {
                        let is_exposed = value == INSTANCING[1];
                        editor.apply();
                        project.macros.change_project(|own| {
                            if let Some(module) = own.module_mut(&name) {
                                module.set_attribute(None, "VB_Exposed", Some(Literal::Boolean(is_exposed)));
                            }
                        });
                        Ok(())
                    }
                    _ => editor.host().set_property(&project.macros, &name, property, value),
                }
            };
            return self.show_plain(&title, list, Rc::new(change));
        }
        let Some(project) = editor.current_project().filter(|own| !own.is_locked()) else {
            return self.show_plain("", Vec::new(), Rc::new(|_, _| Ok(())));
        };
        let list = vec![EditorProperty::new(NAME, project.name())];
        let change = move |_: &str, value: &str| match weak.upgrade() {
            Some(editor) => editor.rename_project(&project, value),
            None => Ok(()),
        };
        self.show_plain(&format!("{} Project", list[0].value), list, Rc::new(change));
    }

    /// Shows the properties of a module or a project, with what changes them.
    fn show_plain(&self, title: &str, list: Vec<EditorProperty>, change: Change) {
        *self.change.borrow_mut() = Some(change);
        *self.choose.borrow_mut() = None;
        self.heading.set_text(Some(title));
        self.heading.set_is_visible(true);
        self.objects.set_is_visible(false);
        self.order.set_is_visible(false);
        self.show(list.into_iter().map(|own| Shown::Property(own.into())).collect());
    }

    /// Shows what the selected controls of a form have in common.
    fn fill_form(&self, window: &Rc<FormWindow>) {
        let weak = Rc::downgrade(window);
        *self.change.borrow_mut() = Some(Rc::new(move |name, text| match weak.upgrade() {
            Some(window) => window.set_property(name, text),
            None => Ok(()),
        }));
        let weak = Rc::downgrade(window);
        *self.choose.borrow_mut() = Some(Rc::new(move |name| {
            if let Some(window) = weak.upgrade() {
                window.choose_value(name);
            }
        }));
        let (names, chosen) = window.names();
        let was_filling = self.is_filling.replace(true);
        if *self.names.borrow() != names {
            self.objects.items().clear();
            for name in &names {
                self.objects.items().add(Some(Rc::new(name.clone()) as Rc<dyn AnyValue>));
            }
            *self.names.borrow_mut() = names;
        }
        self.objects.set_selected_index(chosen.map_or(-1, |at| at as i32));
        self.is_filling.set(was_filling);
        self.heading.set_is_visible(false);
        self.objects.set_is_visible(true);
        self.order.set_is_visible(true);
        let mut rows = rows_of(&window.selection(), window.is_locked());
        let list = if self.order.selected_index() == 1 {
            rows.sort_by_key(|own| own.category);
            let mut list = Vec::new();
            for row in rows {
                let is_new = !matches!(list.last(), Some(Shown::Property(Row { category, .. })) if *category == row.category);
                if is_new {
                    list.push(Shown::Heading(row.category));
                }
                list.push(Shown::Property(row));
            }
            list
        } else {
            rows.into_iter().map(Shown::Property).collect()
        };
        self.show(list);
    }

    // ----- The lines -----

    fn show(&self, list: Vec<Shown>) {
        if *self.shown.borrow() == list {
            return;
        }
        while self.lines.borrow().len() < list.len() {
            let line = self.line(self.lines.borrow().len());
            self.rows.children().add(line.border.clone());
            self.lines.borrow_mut().push(line);
        }
        let lines = self.lines.borrow().clone();
        let before = self.shown.replace(list);
        let shown = self.shown.borrow().clone();
        for (at, line) in lines.iter().enumerate() {
            let own = shown.get(at);
            if own != before.get(at) {
                line.show(own);
            }
        }
        let at = {
            let selected = self.selected.borrow();
            let place = |name: &str| shown.iter().position(|own| matches!(own, Shown::Property(row) if row.own.name == name));
            place(&selected).or_else(|| place("Caption")).or_else(|| place(NAME))
        };
        match at {
            Some(at) => self.place_field(at),
            None => self.take_field_away(),
        }
    }

    fn line(&self, at: usize) -> Line {
        let (name, value) = (cell_text(""), cell_text(""));
        name.set_margin(Thickness::new(8.0, 0.0, 6.0, 0.0));
        value.set_margin(Thickness::new(6.0, 0.0, 4.0, 0.0));
        let swatch = swatch(0, 12.0);
        swatch.set_margin(Thickness::new(6.0, 0.0, 0.0, 0.0));
        DockPanel::set_dock(&swatch, Dock::Left);
        let cell = DockPanel::new();
        cell.children().add(swatch.clone());
        cell.children().add(value.clone());
        let grid = Grid::new();
        grid.set_column_definitions(COLUMNS.parse().unwrap_or_default());
        Grid::set_column(&cell, 1);
        grid.children().add(name.clone());
        grid.children().add(cell.clone());
        let border = Border::new();
        border.set_min_height(HEIGHT);
        border.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));
        border.set_background(Some(brush(0)));
        border.set_child(Some(grid.into_ref()));
        themed(&border, |border| border.set_border_brush(Some(Role::Edge.of(border))));
        let own = self.own.clone();
        border.add_handler(InputElement::pointer_pressed_event(), move |_, e: &PointerPressedEventArgs| {
            if let Some(this) = own.upgrade() {
                this.line_pressed(at, e.click_count());
                e.set_handled(true);
            }
        });
        Line { border, name, cell, swatch, value }
    }

    fn line_pressed(&self, at: usize, clicks: i32) {
        if clicks == 2 {
            return self.choose_next();
        }
        self.activate(at);
        self.focus();
    }

    /// Selects a line.
    fn activate(&self, at: usize) {
        self.commit();
        let name = match self.shown.borrow().get(at) {
            Some(Shown::Property(row)) => row.own.name.clone(),
            _ => return,
        };
        let is_chosen = self.active.borrow().as_ref().is_some_and(|own| own.line == at);
        *self.selected.borrow_mut() = name;
        if !is_chosen {
            self.place_field(at);
        }
        if let Some(line) = self.lines.borrow().get(at) {
            line.border.bring_into_view();
        }
    }

    /// Puts the control for a value into a line, or gives the one that is there the new value.
    fn place_field(&self, at: usize) {
        let Some(Shown::Property(row)) = self.shown.borrow().get(at).cloned() else { return };
        let kept = {
            let mut active = self.active.borrow_mut();
            let same = active.as_mut().filter(|own| {
                let (old, new) = (&own.row, &row);
                own.line == at && old.own.name == new.own.name && old.way == new.way && old.own.choices == new.own.choices
            });
            same.map(|own| (std::mem::replace(&mut own.row, row.clone()), own.field.clone()))
        };
        if let Some((old, field)) = kept {
            if old.own != row.own {
                self.show_value(&field, &row);
            }
            if let Some(line) = self.lines.borrow().get(at) {
                line.value.set_is_visible(false);
            }
            return;
        }
        self.take_field_away();
        let Some(line) = self.lines.borrow().get(at).cloned() else { return };
        line.value.set_is_visible(false);
        line.border.set_background(Some(brush(0x2800_78D7)));
        let button = (!row.own.is_read_only && row.way != Way::Text).then(|| self.button_of(&row));
        if let Some(button) = &button {
            DockPanel::set_dock(button, Dock::Right);
            let place = line.cell.children().index_of(&(&line.value).into_ref());
            line.cell.children().insert(place.unwrap_or(1), button.clone());
        }
        let field = if row.own.choices.is_empty() { Field::Text(self.text_field()) } else { Field::List(self.list_field(&row)) };
        let control = field.control();
        control.set_vertical_alignment(VerticalAlignment::Center);
        control.set_horizontal_alignment(HorizontalAlignment::Stretch);
        AutomationProperties::set_name(&control, Some(&row.own.name));
        self.show_value(&field, &row);
        *self.active.borrow_mut() = Some(Active { line: at, row, field, button });
        line.cell.children().add(control);
    }

    /// Takes the control for a value out of its line.
    fn take_field_away(&self) {
        self.close_colors();
        let Some(active) = self.active.take() else { return };
        let Some(line) = self.lines.borrow().get(active.line).cloned() else { return };
        line.cell.children().remove(active.field.control());
        if let Some(button) = active.button {
            line.cell.children().remove(button.upcast::<Control>());
        }
        line.value.set_is_visible(true);
        line.border.set_background(Some(brush(0)));
    }

    fn show_value(&self, field: &Field, row: &Row) {
        let was_filling = self.is_filling.replace(true);
        match field {
            Field::Text(input) => {
                input.set_text(Some(&row.own.value));
                input.set_is_read_only(row.own.is_read_only);
            }
            Field::List(list) => {
                let at = row.own.choices.iter().position(|choice| *choice == row.own.value);
                list.set_selected_index(at.map_or(-1, |at| at as i32));
                list.set_is_enabled(!row.own.is_read_only);
            }
        }
        self.is_filling.set(was_filling);
    }

    fn text_field(&self) -> Ref<TextBox> {
        let input = TextBox::new();
        input.set_border_thickness(Thickness::uniform(0.0));
        input.set_padding(Thickness::new(6.0, 2.0, 4.0, 2.0));
        input.set_min_height(HEIGHT - 1.0);
        input.set_vertical_content_alignment(VerticalAlignment::Center);
        input.set_font_size(FONT_SIZE);
        let own = self.own.clone();
        input.add_handler(InputElement::lost_focus_event(), move |_, _| {
            if let Some(this) = own.upgrade() {
                this.commit();
            }
        });
        input
    }

    fn list_field(&self, row: &Row) -> Ref<ComboBox> {
        let list = ComboBox::new();
        list.set_border_thickness(Thickness::uniform(0.0));
        list.set_padding(Thickness::new(6.0, 1.0, 2.0, 1.0));
        list.set_min_height(HEIGHT - 1.0);
        list.set_font_size(FONT_SIZE);
        for choice in &row.own.choices {
            list.items().add(Some(Rc::new(choice.clone()) as Rc<dyn AnyValue>));
        }
        let (own, name, choices) = (self.own.clone(), row.own.name.clone(), row.own.choices.clone());
        let weak = list.downgrade();
        list.selection_changed(move |_, _| {
            let Some(this) = own.upgrade().filter(|this| !this.is_filling.get()) else { return };
            let at = weak.upgrade().and_then(|list| usize::try_from(list.selected_index()).ok());
            if let Some(choice) = at.and_then(|at| choices.get(at)) {
                this.set(&name, choice);
            }
        });
        list
    }

    /// The button that opens the list of colors, or a dialog.
    fn button_of(&self, row: &Row) -> Ref<Button> {
        let is_color = row.way == Way::Color;
        let (own, name) = (self.own.clone(), row.own.name.clone());
        let button = layout::icon_button(if is_color { "DropDown" } else { "More" }, &format!("Choose {name}"), move || {
            let Some(this) = own.upgrade() else { return };
            this.commit();
            if is_color {
                return this.open_colors(&name);
            }
            let choose = this.choose.borrow().clone();
            if let Some(choose) = choose {
                choose(&name);
            }
        });
        button.set_padding(Thickness::uniform(3.0));
        button
    }

    fn open_colors(&self, name: &str) {
        let (now, button) = {
            let active = self.active.borrow();
            let Some(active) = active.as_ref() else { return };
            (number_of(&active.row.own.value).unwrap_or_default(), active.button.clone())
        };
        let (own, name) = (self.own.clone(), name.to_owned());
        let choose = move |color: i32| {
            if let Some(this) = own.upgrade() {
                this.close_colors();
                this.set(&name, &format!("&H{color:08X}&"));
            }
        };
        let edge = frame(Role::Background, Thickness::uniform(1.0));
        edge.set_padding(Thickness::uniform(4.0));
        edge.set_child(Some(colors(now, Rc::new(choose))));
        let popup = Popup::new();
        popup.set_child(Some(edge.into_ref()));
        popup.set_placement_target(button.map(|own| own.into_ref()));
        popup.set_placement(PlacementMode::BottomEdgeAlignedRight);
        popup.set_is_light_dismiss_enabled(true);
        self.view.children().add(popup.clone());
        popup.open();
        let before = self.popup.replace(Some(popup));
        debug_assert!(before.is_none_or(|own| !own.is_open()), "two lists of colors");
    }

    fn close_colors(&self) {
        if let Some(popup) = self.popup.take() {
            popup.close();
            self.view.children().remove(popup.upcast::<Control>());
        }
    }

    // ----- What the user does -----

    fn take_key(&self, e: &KeyEventArgs) -> bool {
        let Some((line, field)) = self.active.borrow().as_ref().map(|own| (own.line, own.field.clone())) else { return false };
        if matches!(&field, Field::List(list) if list.is_drop_down_open()) {
            return false;
        }
        if e.key_modifiers != KeyModifiers::NONE {
            return false;
        }
        match e.key {
            Key::Enter => self.commit(),
            Key::Escape => {
                let row = self.active.borrow().as_ref().map(|own| own.row.clone());
                if let (Field::Text(input), Some(row)) = (field, row) {
                    input.set_text(Some(&row.own.value));
                    input.select_all();
                }
            }
            Key::Up | Key::Down => {
                let shown = self.shown.borrow().clone();
                let is_row = |at: &usize| matches!(shown.get(*at), Some(Shown::Property(_)));
                let next = if e.key == Key::Up { (0..line).rev().find(is_row) } else { (line + 1..shown.len()).find(is_row) };
                if let Some(next) = next {
                    self.activate(next);
                    self.focus();
                }
            }
            _ => return false,
        }
        true
    }

    /// Takes the next value of a list, or opens what there is to choose with.
    fn choose_next(&self) {
        let Some((row, field)) = self.active.borrow().as_ref().map(|own| (own.row.clone(), own.field.clone())) else { return };
        if row.own.is_read_only {
            return;
        }
        match (row.way, field) {
            (Way::Color, _) => self.open_colors(&row.own.name),
            (Way::Dialog, _) => {
                let choose = self.choose.borrow().clone();
                if let Some(choose) = choose {
                    choose(&row.own.name);
                }
            }
            (Way::Text, Field::List(list)) => {
                let count = row.own.choices.len() as i32;
                list.set_selected_index((list.selected_index() + 1) % count.max(1));
            }
            _ => {}
        }
    }

    /// Gives the property what is written in its field.
    fn commit(&self) {
        let written = {
            let active = self.active.borrow();
            let Some(Active { row, field: Field::Text(input), .. }) = active.as_ref() else { return };
            let text = input.text().map(|own| own.to_string()).unwrap_or_default();
            if row.own.is_read_only || text == row.own.value {
                return;
            }
            (row.own.name.clone(), row.own.value.clone(), text, input.clone())
        };
        let (name, before, text, input) = written;
        if let Some(active) = self.active.borrow_mut().as_mut() {
            active.row.own.value.clone_from(&text);
        }
        if !self.set(&name, &text) {
            if let Some(active) = self.active.borrow_mut().as_mut().filter(|own| own.row.own.name == name) {
                active.row.own.value.clone_from(&before);
            }
            input.set_text(Some(&before));
        } else if let Some(editor) = self.owner.upgrade() {
            // The value can be another one than the text that was written.
            self.shown.borrow_mut().clear();
            self.own.upgrade().into_iter().for_each(|this| this.fill(&editor));
        }
    }

    /// Gives a property a value, and tells why it cannot have it.
    fn set(&self, name: &str, value: &str) -> bool {
        let change = self.change.borrow().clone();
        let Some(change) = change else { return false };
        let result = change(name, value);
        if let Err(reason) = &result {
            if let Some(editor) = self.owner.upgrade() {
                editor.tell(reason);
            }
        }
        result.is_ok()
    }
}

impl Line {
    fn show(&self, shown: Option<&Shown>) {
        self.border.set_is_visible(shown.is_some());
        let (name, value, color, is_heading) = match shown {
            Some(Shown::Heading(name)) => (*name, "", None, true),
            Some(Shown::Property(row)) => {
                let color = if row.way == Way::Color { number_of(&row.own.value) } else { None };
                (&*row.own.name, &*row.own.value, color, false)
            }
            None => return,
        };
        self.name.set_text(Some(name));
        self.name.set_font_weight(if is_heading { FontWeight::SemiBold } else { FontWeight::Normal });
        self.value.set_text(Some(value));
        self.swatch.set_is_visible(color.is_some());
        if let Some(color) = color {
            self.swatch.set_background(Some(brush(color_of(color))));
        }
    }
}

/// The number of a color as the window shows it.
fn number_of(text: &str) -> Option<i32> {
    let digits = text.strip_prefix("&H")?.trim_end_matches('&');
    u32::from_str_radix(digits, 16).ok().map(|number| number as i32)
}

/// What some controls have in common. A value that is not the same for all is not shown.
fn rows_of(items: &[FormItem], is_read_only: bool) -> Vec<Row> {
    let Some((first, others)) = items.split_last() else { return Vec::new() };
    let mut rows = Vec::new();
    if others.is_empty() {
        let own = EditorProperty { is_read_only, ..EditorProperty::new(NAME, &*first.name()) };
        rows.push(Row { own, way: Way::Text, category: "Misc" });
    }
    for property in first.designed() {
        let is_common = |own: &FormItem| own.class().property(property.name).is_some_and(|other| other.kind == property.kind);
        if !others.iter().all(is_common) {
            continue;
        }
        let value = first.text_of(property);
        let is_same =
            others.iter().all(|own| own.class().property(property.name).is_some_and(|other| own.text_of(other) == value));
        rows.push(Row {
            own: EditorProperty {
                name: property.name.to_owned(),
                value: if is_same { value } else { String::new() },
                choices: property.texts(),
                is_read_only,
            },
            way: match property.kind {
                Kind::Color => Way::Color,
                Kind::Font | Kind::Picture => Way::Dialog,
                _ if property.has_arguments() => Way::Dialog,
                _ => Way::Text,
            },
            category: property.category,
        });
    }
    rows
}

impl VisualBasicEditor {
    /// Gives a project another name.
    pub(super) fn rename_project(self: &Rc<Self>, project: &Rc<super::OpenProject>, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name == project.name() {
            return Ok(());
        }
        if !crate::list::is_name(name) {
            return Err(format!("'{name}' is not a legal project name."));
        }
        let is_taken = project.macros.project().as_ref().is_some_and(|own| own.module(name).is_some());
        if is_taken {
            return Err(format!("Name conflicts with existing module, project, or object library: '{name}'."));
        }
        self.apply();
        project.macros.change_project(|own| name.clone_into(&mut own.name));
        self.refresh();
        Ok(())
    }

    /// Whether the project is one of Visual Basic itself, which becomes a program.
    pub(super) fn is_program(&self, project: &super::OpenProject) -> bool {
        project.macros.project().as_ref().is_some_and(|own| own.kind != ProjectKind::Macros)
    }
}
