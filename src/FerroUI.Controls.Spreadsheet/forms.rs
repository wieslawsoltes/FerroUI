//! The rows of dialogs: a label and a control.

use crate::grid::SpreadsheetGrid;
use crate::session::SpreadsheetSession;
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::{FontWeight, TextWrapping};
use ferroui_base::utilities::Decimal;
use ferroui_base::{AnyValue, IntoRef, Ref, Thickness};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{
    Button, CheckBox, ComboBox, Control, Dock, DockPanel, ListBox, NumericUpDown, RadioButton, ScrollViewer, SelectionMode,
    StackPanel, TabControl, TabItem, TextBlock, TextBox,
};
use ferroui_spreadsheet_core::address::RangeRef;
use ferroui_spreadsheet_core::SheetId;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The width of the labels.
const LABEL: f64 = 130.0;

/// How a number is shown.
#[derive(Clone, Copy)]
pub(crate) struct Number {
    pub minimum: f64,
    pub maximum: f64,
    pub step: f64,
    /// A format such as `0.##`.
    pub format: &'static str,
}

impl Number {
    pub const ANY: Self = Self { minimum: -1e15, maximum: 1e15, step: 1.0, format: "0.############" };
    pub const COUNT: Self = Self { minimum: 1.0, maximum: 9_999.0, step: 1.0, format: "0" };
    pub const INCHES: Self = Self { minimum: 0.0, maximum: 48.0, step: 0.25, format: "0.##\"\\\"\"" };

    pub const fn from(self, minimum: f64, maximum: f64) -> Self {
        Self { minimum, maximum, ..self }
    }
}

pub(crate) fn label(text: &str) -> Ref<TextBlock> {
    let label = TextBlock::new();
    label.set_text(Some(text));
    label.set_vertical_alignment(VerticalAlignment::Center);
    label.set_text_wrapping(TextWrapping::Wrap);
    label
}

pub(crate) fn button(text: &str, run: impl Fn() + 'static) -> Ref<Button> {
    let button = Button::new();
    button.set_content(Some(Rc::new(text.to_owned())));
    button.click(move |_, _| run());
    button
}

pub(crate) fn check_box(name: &str, value: bool) -> Ref<CheckBox> {
    let check = CheckBox::new();
    check.set_content(Some(Rc::new(name.to_owned())));
    check.set_is_checked(Some(value));
    check.set_min_height(28.0);
    check
}

pub(crate) fn boxed(control: impl IntoRef<Control>) -> Option<Rc<dyn AnyValue>> {
    Some(Rc::new(control.into_ref()))
}

pub(crate) fn value_of(number: &NumericUpDown, usual: f64) -> f64 {
    number.value().map_or(usual, |value| value.to_f64())
}

pub(crate) fn index_of(choice: &ComboBox) -> usize {
    usize::try_from(choice.selected_index()).unwrap_or(0)
}

pub(crate) fn is_on(check: &ToggleButton) -> bool {
    check.is_checked() == Some(true)
}

pub(crate) fn text_of(input: &TextBox) -> String {
    input.text().unwrap_or_default()
}

/// Several choices of which one is taken.
#[derive(Clone)]
pub(crate) struct Radio(Rc<Vec<Ref<RadioButton>>>);

impl Radio {
    pub fn index(&self) -> usize {
        self.0.iter().position(|button| is_on(button)).unwrap_or(0)
    }

    pub fn set_index(&self, index: usize) {
        if let Some(button) = self.0.get(index) {
            button.set_is_checked(Some(true));
        }
    }

    pub fn buttons(&self) -> &[Ref<RadioButton>] {
        &self.0
    }

    pub fn changed(&self, run: impl Fn(usize) + 'static) {
        let run = Rc::new(run);
        for (index, button) in self.0.iter().enumerate() {
            let run = Rc::clone(&run);
            let weak = button.downgrade();
            button.is_checked_changed(move |_, _| {
                if weak.upgrade().is_some_and(|button| is_on(&button)) {
                    run(index);
                }
            });
        }
    }
}

/// Several items of which any number is taken.
#[derive(Clone)]
pub(crate) struct Checks(Rc<Vec<Ref<CheckBox>>>);

impl Checks {
    pub fn chosen(&self) -> Vec<u32> {
        self.0.iter().enumerate().filter(|(_, check)| is_on(check)).map(|(index, _)| index as u32).collect()
    }

    pub fn set_all(&self, value: bool) {
        self.0.iter().for_each(|check| check.set_is_checked(Some(value)));
    }

    pub fn rename(&self, name: impl Fn(usize) -> String) {
        for (index, check) in self.0.iter().enumerate() {
            check.set_content(Some(Rc::new(name(index))));
        }
    }
}

/// Lets cells be chosen in the grid while a dialog is open: the input that had the focus last gets
/// the reference of what is selected.
pub(crate) struct Picker {
    session: Weak<SpreadsheetSession>,
    grid: ferroui_base::WeakRef<SpreadsheetGrid>,
    input: RefCell<Option<ferroui_base::WeakRef<TextBox>>>,
    /// Whether the reference states its worksheet always.
    states_sheet: Cell<bool>,
    before: (SheetId, Vec<RangeRef>, ferroui_spreadsheet_core::address::CellRef),
    subscription: RefCell<Option<ferroui_base::reactive::Subscription>>,
    is_used: Cell<bool>,
}

impl Picker {
    pub fn new(session: &Rc<SpreadsheetSession>, grid: &Ref<SpreadsheetGrid>) -> Rc<Self> {
        let this = Rc::new(Self {
            session: Rc::downgrade(session),
            grid: grid.downgrade(),
            input: RefCell::default(),
            states_sheet: Cell::new(false),
            before: (session.active_sheet(), session.selection(), session.active_cell()),
            subscription: RefCell::default(),
            is_used: Cell::new(false),
        });
        let weak = Rc::downgrade(&this);
        *this.subscription.borrow_mut() = Some(session.changed(move |change| {
            if let Some(this) = weak.upgrade().filter(|_| change.view && !change.workbook) {
                this.picked();
            }
        }));
        this
    }

    fn picked(&self) {
        let Some(session) = self.session.upgrade() else {
            return;
        };
        let input = self.input.borrow().as_ref().and_then(ferroui_base::WeakRef::upgrade);
        let Some(input) = input else { return };
        self.is_used.set(true);
        let ranges = session.selection();
        let states_sheet = self.states_sheet.get();
        let home = (!states_sheet).then_some(self.before.0);
        let text: Vec<String> = ranges.iter().map(|range| session.reference_text(home, *range)).collect();
        input.set_text(Some(&format!("{}{}", if states_sheet { "=" } else { "" }, text.join(","))));
    }

    /// Lets the names of the selected cells go to a text box, with their worksheet.
    #[cfg(feature = "macros")]
    pub fn follow(&self, input: &Ref<TextBox>) {
        *self.input.borrow_mut() = Some(input.downgrade());
        self.states_sheet.set(true);
    }

    /// Lets what is selected now, and until the dialog is closed, stay selected after it.
    pub fn forget(&self) {
        *self.subscription.borrow_mut() = None;
        self.is_used.set(false);
    }

    /// Goes back to what was selected before the dialog.
    pub fn end(&self) {
        *self.subscription.borrow_mut() = None;
        if let Some(session) = self.session.upgrade().filter(|_| self.is_used.get()) {
            session.activate(self.before.0);
            session.select(&self.before.1, self.before.2);
            if let Some(grid) = self.grid.upgrade() {
                grid.show_range(RangeRef::cell(self.before.2));
            }
        }
    }
}

impl SpreadsheetSession {
    /// The absolute reference to cells of the active worksheet, with its name where it is not
    /// `home`.
    pub(crate) fn reference_text(&self, home: Option<SheetId>, range: RangeRef) -> String {
        let sheet = self.active_sheet();
        self.read_workbook(|workbook| {
            let Some(mut reference) = workbook.absolute_reference(sheet, range) else {
                return range.to_string();
            };
            if Some(sheet) == home {
                reference.sheet = None;
            }
            reference.to_string()
        })
    }

    /// The absolute reference of cells on a worksheet, with its name.
    pub(crate) fn text_of_range(&self, sheet: SheetId, range: RangeRef) -> String {
        self.read_workbook(|workbook| {
            workbook.absolute_reference(sheet, range).map_or_else(|| range.to_string(), |reference| reference.to_string())
        })
    }

    /// The cells that a text names, on its worksheet.
    pub(crate) fn range_named(&self, text: &str) -> Option<(SheetId, RangeRef)> {
        self.read(|document| document.workbook().place_named(&document.environment, text))
    }

    /// The ranges of the active worksheet that a text names, with commas between them.
    pub(crate) fn ranges_named(&self, text: &str) -> Option<Vec<RangeRef>> {
        let sheet = self.active_sheet();
        text.split(',').map(|part| self.range_named(part).filter(|(id, _)| *id == sheet).map(|(_, range)| range)).collect()
    }
}

/// The rows of a dialog.
#[derive(Clone)]
pub(crate) struct Form {
    panel: Ref<StackPanel>,
    picker: Option<Rc<Picker>>,
    label_width: f64,
}

/// Gives a row another name; without one it is hidden.
pub(crate) fn rename_row(row: &Ref<Control>, name: &str) {
    row.set_is_visible(!name.is_empty());
    let Some(panel) = row.clone().cast::<DockPanel>() else {
        return;
    };
    if let Some(label) = panel.children().to_vec().into_iter().find_map(|child| child.cast::<TextBlock>()) {
        label.set_text(Some(name));
    }
}

impl Form {
    pub fn new() -> Self {
        let panel = StackPanel::new();
        panel.set_spacing(8.0);
        Self { panel, picker: None, label_width: LABEL }
    }

    /// A form whose ranges can be chosen in the grid.
    pub fn with_picker(picker: Rc<Picker>) -> Self {
        Self { picker: Some(picker), ..Self::new() }
    }

    pub fn with_labels(self, width: f64) -> Self {
        Self { label_width: width, ..self }
    }

    /// Another column of rows, for a tab or for the other side.
    pub fn part(&self) -> Self {
        Self { picker: self.picker.clone(), label_width: self.label_width, ..Self::new() }
    }

    pub fn panel(&self) -> &Ref<StackPanel> {
        &self.panel
    }

    pub fn picker(&self) -> Option<&Rc<Picker>> {
        self.picker.as_ref()
    }

    pub fn add(&self, control: impl IntoRef<Control>) {
        self.panel.children().add(control.into_ref());
    }

    /// Parts beside each other.
    pub fn beside(&self, parts: &[&Form]) {
        let row = StackPanel::new();
        row.set_orientation(Orientation::Horizontal);
        row.set_spacing(20.0);
        for part in parts {
            row.children().add(part.panel.clone());
        }
        self.add(row);
    }

    /// Controls beside each other.
    pub fn line(&self, controls: Vec<Ref<Control>>) -> Ref<StackPanel> {
        let row = StackPanel::new();
        row.set_orientation(Orientation::Horizontal);
        row.set_spacing(8.0);
        for control in controls {
            row.children().add(control);
        }
        self.add(row.clone());
        row
    }

    pub fn tabs(&self, parts: &[(&str, &Form)]) -> Ref<TabControl> {
        let tabs = TabControl::new();
        tabs.set_padding(Thickness::uniform(0.0));
        for (name, part) in parts {
            let tab = TabItem::new();
            tab.set_header(Some(Rc::new((*name).to_owned())));
            tab.set_font_size(14.0);
            tab.set_min_height(32.0);
            part.panel.set_margin(Thickness::new(2.0, 10.0, 2.0, 2.0));
            tab.set_content(boxed(part.panel.clone()));
            tabs.items().add(boxed(tab));
        }
        self.add(tabs.clone());
        tabs
    }

    pub fn row(&self, text: &str, control: impl IntoRef<Control>) -> Ref<DockPanel> {
        let row = DockPanel::new();
        let label = label(text);
        label.set_width(self.label_width);
        DockPanel::set_dock(&label, Dock::Left);
        row.children().add(label);
        row.children().add(control.into_ref());
        self.add(row.clone());
        row
    }

    pub fn heading(&self, text: &str) {
        let heading = label(text);
        heading.set_font_weight(FontWeight::SemiBold);
        heading.set_margin(Thickness::new(0.0, 4.0, 0.0, 0.0));
        self.add(heading);
    }

    pub fn note(&self, text: &str) -> Ref<TextBlock> {
        let note = label(text);
        note.set_max_width(440.0);
        note.set_horizontal_alignment(HorizontalAlignment::Left);
        self.add(note.clone());
        note
    }

    pub fn text(&self, name: &str, value: &str) -> Ref<TextBox> {
        let input = TextBox::new();
        input.set_text(Some(value));
        if name.is_empty() {
            self.add(input.clone());
        } else {
            self.row(name, input.clone());
        }
        input
    }

    pub fn lines(&self, name: &str, value: &str, height: f64) -> Ref<TextBox> {
        let input = self.text(name, value);
        input.set_accepts_return(true);
        input.set_text_wrapping(TextWrapping::Wrap);
        input.set_height(height);
        input
    }

    pub fn password(&self, name: &str) -> Ref<TextBox> {
        let input = self.text(name, "");
        input.set_password_char('●');
        input
    }

    /// An input for a reference, which can be chosen in the grid.
    pub fn range(&self, name: &str, value: &str) -> Ref<TextBox> {
        self.picked_range(name, value, false)
    }

    /// An input for a formula whose references state their worksheets.
    pub fn full_range(&self, name: &str, value: &str) -> Ref<TextBox> {
        self.picked_range(name, value, true)
    }

    fn picked_range(&self, name: &str, value: &str, states_sheet: bool) -> Ref<TextBox> {
        let input = self.text(name, value);
        if let Some(picker) = &self.picker {
            let picker = Rc::downgrade(picker);
            let weak = input.downgrade();
            input.got_focus(move |_, _| {
                if let Some(picker) = picker.upgrade() {
                    *picker.input.borrow_mut() = Some(weak.clone());
                    picker.states_sheet.set(states_sheet);
                }
            });
        }
        input
    }

    pub fn check(&self, name: &str, value: bool) -> Ref<CheckBox> {
        self.check_or(name, Some(value))
    }

    /// A check that is between on and off where the cells differ.
    pub fn check_or(&self, name: &str, value: Option<bool>) -> Ref<CheckBox> {
        let check = check_box(name, false);
        check.set_is_checked(value);
        self.add(check.clone());
        check
    }

    pub fn choice<S: AsRef<str>>(&self, name: &str, names: &[S], value: usize) -> Ref<ComboBox> {
        let choice = ComboBox::new();
        set_choices(&choice, names, value);
        choice.set_horizontal_alignment(HorizontalAlignment::Stretch);
        if name.is_empty() {
            self.add(choice.clone());
        } else {
            self.row(name, choice.clone());
        }
        choice
    }

    /// Choices of which one is taken.
    pub fn radio(&self, names: &[&str], value: usize) -> Radio {
        ferroui_base::ferro_thread_local! {
            static NUMBER: Cell<u32> = const { Cell::new(0) };
        }
        let number = NUMBER.replace(NUMBER.get() + 1);
        let make = |(index, name): (usize, &&str)| {
            let button = RadioButton::new();
            button.set_content(Some(Rc::new((**name).to_owned())));
            button.set_group_name(Some(format!("Form{number}")));
            button.set_is_checked(Some(index == value));
            button.set_min_height(26.0);
            self.add(button.clone());
            button
        };
        Radio(Rc::new(names.iter().enumerate().map(make).collect()))
    }

    pub fn number(&self, name: &str, kind: Number, value: f64) -> Ref<NumericUpDown> {
        let number = number_input(kind, value);
        self.row(name, number.clone());
        number
    }

    /// A list of which one item is chosen.
    pub fn list<S: AsRef<str>>(&self, names: &[S], value: Option<usize>, height: f64) -> Ref<ListBox> {
        let list = ListBox::new();
        list.set_height(height);
        list.set_selection_mode(SelectionMode::SINGLE);
        set_items(&list, names, value);
        self.add(list.clone());
        list
    }

    /// A list of checks.
    pub fn checks<S: AsRef<str>>(&self, names: &[S], is_checked: impl Fn(usize) -> bool, height: f64) -> Checks {
        let panel = StackPanel::new();
        let make = |(index, name): (usize, &S)| {
            let check = CheckBox::new();
            check.set_content(Some(Rc::new(name.as_ref().to_owned())));
            check.set_is_checked(Some(is_checked(index)));
            check.set_min_height(26.0);
            panel.children().add(check.clone());
            check
        };
        let checks = names.iter().enumerate().map(make).collect();
        let viewer = ScrollViewer::new();
        viewer.set_max_height(height);
        viewer.set_content(boxed(panel.clone()));
        self.add(viewer);
        Checks(Rc::new(checks))
    }
}

pub(crate) fn number_input(kind: Number, value: f64) -> Ref<NumericUpDown> {
    let number = NumericUpDown::new();
    number.set_minimum(Decimal::from_f64(kind.minimum));
    number.set_maximum(Decimal::from_f64(kind.maximum));
    number.set_increment(Decimal::from_f64(kind.step));
    number.set_format_string(kind.format);
    number.set_numeric_value(Some(Decimal::from_f64(value)));
    number
}

pub(crate) fn set_items<S: AsRef<str>>(list: &ListBox, names: &[S], value: Option<usize>) {
    list.items().clear();
    for name in names {
        list.items().add(Some(Rc::new(name.as_ref().to_owned())));
    }
    list.set_selected_index(value.and_then(|value| i32::try_from(value).ok()).unwrap_or(-1));
}

pub(crate) fn set_choices<S: AsRef<str>>(choice: &ComboBox, names: &[S], value: usize) {
    choice.items().clear();
    for name in names {
        choice.items().add(Some(Rc::new(name.as_ref().to_owned())));
    }
    choice.set_selected_index(i32::try_from(value).unwrap_or(0));
}

/// The name of the entry of a list that is selected.
pub(crate) fn chosen_text(list: &ListBox) -> Option<String> {
    list.selected_item()?.as_any().downcast_ref::<String>().cloned()
}

pub(crate) fn chosen(list: &ListBox) -> Option<usize> {
    usize::try_from(list.selected_index()).ok()
}
