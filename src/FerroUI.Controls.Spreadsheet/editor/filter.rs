//! The menu of a filter: sorting, conditions, and the list of what the column has.

use super::SpreadsheetEditor;
use crate::editor::dialogs::Question;
use crate::forms::{boxed, button, set_choices, text_of, Form, Number};
use crate::grid::{popup_with, presenter, rows_of};
use ferroui_base::input::{Key, KeyEventArgs};
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::{AnyValue, IntoRef, Rect, Ref, Thickness, WeakRef};
use ferroui_controls::primitives::{Popup, ToggleButton};
use ferroui_controls::templates::FuncDataTemplate;
use ferroui_controls::{
    Border, Button, CheckBox, ComboBox, Control, ListBox, MenuFlyout, MenuItem, PlacementMode, Separator, StackPanel, TextBox,
};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::edit::{DateItem, FilterItems};
use ferroui_spreadsheet_core::filter::{DateGroup, FilterCondition, FilterCriteria, SortBy, SortKey, SortState};
use ferroui_spreadsheet_core::validation::ComparisonOperator;
use ferroui_spreadsheet_core::{Color, SheetId};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

/// A row of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    All,
    Year(i32),
    Month(i32, u32),
    Day(DateItem),
    Value(usize),
    Blanks,
}

/// What the list of a filter has, with what is checked and open.
pub(super) struct Choices {
    items: RefCell<FilterItems>,
    /// The years and months that show what is in them.
    open: RefCell<BTreeSet<(i32, u32)>>,
    search: RefCell<String>,
    /// The checks that are in the window, for a change that is not on themselves.
    shown: RefCell<Vec<(Row, WeakRef<CheckBox>)>>,
    is_updating: Cell<bool>,
    /// A check takes the place of the one before.
    is_single: Cell<bool>,
}

const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

impl Choices {
    pub(super) fn new(items: FilterItems) -> Self {
        Self {
            items: RefCell::new(items),
            open: RefCell::default(),
            search: RefCell::default(),
            shown: RefCell::default(),
            is_updating: Cell::new(false),
            is_single: Cell::new(false),
        }
    }

    /// Lets one row be checked at a time, or several.
    pub(super) fn set_is_single(&self, value: bool) {
        self.is_single.set(value);
    }

    fn finds(&self, text: &str) -> bool {
        let search = self.search.borrow();
        search.is_empty() || text.to_lowercase().contains(&*search)
    }

    fn finds_date(&self, date: DateItem) -> bool {
        self.finds(&format!("{} {} {}", date.year, MONTHS.get(date.month as usize - 1).copied().unwrap_or_default(), date.day))
    }

    /// The rows from the first to the last.
    pub(super) fn rows(&self) -> Vec<Row> {
        let (items, open) = (self.items.borrow(), self.open.borrow());
        let is_searching = !self.search.borrow().is_empty();
        let mut rows = vec![Row::All];
        let (mut year, mut month) = (None, None);
        for (date, _) in items.dates.iter().filter(|(date, _)| self.finds_date(*date)) {
            if year != Some(date.year) {
                (year, month) = (Some(date.year), None);
                rows.push(Row::Year(date.year));
            }
            if !is_searching && !open.contains(&(date.year, 0)) {
                continue;
            }
            if month != Some(date.month) {
                month = Some(date.month);
                rows.push(Row::Month(date.year, date.month));
            }
            if is_searching || open.contains(&(date.year, date.month)) {
                rows.push(Row::Day(*date));
            }
        }
        rows.extend((0..items.values.len()).filter(|index| self.finds(&items.values[*index].0)).map(Row::Value));
        if items.blanks.is_some() && !is_searching {
            rows.push(Row::Blanks);
        }
        rows
    }

    fn name(&self, row: Row) -> String {
        match row {
            Row::All if self.search.borrow().is_empty() => "(Select All)".to_owned(),
            Row::All => "(Select All Search Results)".to_owned(),
            Row::Year(year) => year.to_string(),
            Row::Month(_, month) => MONTHS.get(month as usize - 1).copied().unwrap_or_default().to_owned(),
            Row::Day(date) => format!("{:02}", date.day),
            Row::Value(index) => self.items.borrow().values.get(index).map(|(text, _)| text.to_string()).unwrap_or_default(),
            Row::Blanks => "(Blanks)".to_owned(),
        }
    }

    /// Visits whether each item of a row is checked.
    fn visit(&self, row: Row, visit: &mut dyn FnMut(&mut bool)) {
        // What a search does not find is not in the rows.
        let found: Option<Vec<bool>> = (!self.search.borrow().is_empty()).then(|| {
            let items = self.items.borrow();
            let dates = items.dates.iter().map(|(date, _)| self.finds_date(*date));
            dates.chain(items.values.iter().map(|(text, _)| self.finds(text))).collect()
        });
        let mut items = self.items.borrow_mut();
        let count = items.dates.len();
        let is_found = |index: usize| found.as_ref().is_none_or(|found| found[index]);
        for (index, (date, is_on)) in items.dates.iter_mut().enumerate() {
            let is_in = match row {
                Row::All => true,
                Row::Year(year) => date.year == year,
                Row::Month(year, month) => (date.year, date.month) == (year, month),
                Row::Day(day) => *date == day,
                Row::Value(_) | Row::Blanks => false,
            };
            if is_in && is_found(index) {
                visit(is_on);
            }
        }
        for (index, (_, is_on)) in items.values.iter_mut().enumerate() {
            if (row == Row::All || row == Row::Value(index)) && is_found(count + index) {
                visit(is_on);
            }
        }
        if matches!(row, Row::All | Row::Blanks) && found.is_none() {
            if let Some(is_on) = &mut items.blanks {
                visit(is_on);
            }
        }
    }

    /// Whether everything or nothing in a row is checked; `None` for some of it.
    pub(super) fn state(&self, row: Row) -> Option<bool> {
        let (mut on, mut off) = (0, 0);
        self.visit(row, &mut |is_on| if *is_on { on += 1 } else { off += 1 });
        match (on, off) {
            (_, 0) => Some(true),
            (0, _) => Some(false),
            _ => None,
        }
    }

    pub(super) fn set(&self, row: Row, value: bool) {
        if self.is_single.get() && row != Row::All {
            self.visit(Row::All, &mut |is_on| *is_on = false);
        }
        // One of them is always chosen.
        self.visit(row, &mut |is_on| *is_on = value || self.is_single.get());
        self.is_updating.set(true);
        self.shown.borrow_mut().retain(|(row, check)| {
            let Some(check) = check.upgrade() else {
                return false;
            };
            check.set_is_checked(self.state(*row));
            true
        });
        self.is_updating.set(false);
    }

    pub(super) fn search(&self, text: &str) {
        *self.search.borrow_mut() = text.trim().to_lowercase();
    }

    /// Ends a search: only what was found stays, and of it what is checked.
    fn settle(&self) {
        if self.search.borrow().is_empty() {
            return;
        }
        let rows = self.rows();
        let found: BTreeSet<usize> =
            rows.iter().filter_map(|row| if let Row::Value(index) = row { Some(*index) } else { None }).collect();
        let dates: Vec<DateItem> =
            rows.iter().filter_map(|row| if let Row::Day(date) = row { Some(*date) } else { None }).collect();
        let mut items = self.items.borrow_mut();
        items.values.iter_mut().enumerate().for_each(|(index, (_, is_on))| *is_on &= found.contains(&index));
        items.dates.iter_mut().for_each(|(date, is_on)| *is_on &= dates.contains(date));
        items.blanks = items.blanks.map(|_| false);
        self.search.borrow_mut().clear();
    }

    /// Which of the values are checked, as they are after a search.
    pub(super) fn checked_values(&self) -> Vec<bool> {
        self.settle();
        self.items.borrow().values.iter().map(|(_, is_on)| *is_on).collect()
    }

    /// What the checks mean: `None` where everything stays visible.
    pub(super) fn criteria(&self) -> Option<Option<FilterCriteria>> {
        self.settle();
        match self.state(Row::All) {
            Some(true) => return Some(None),
            // Nothing would be left.
            Some(false) => return None,
            None => {}
        }
        let items = self.items.borrow();
        let values = items.values.iter().filter(|(_, is_on)| *is_on).map(|(text, _)| text.clone()).collect();
        let mut dates: Vec<DateGroup> = Vec::new();
        let years: BTreeSet<i32> = items.dates.iter().map(|(date, _)| date.year).collect();
        drop(items);
        for year in years {
            match self.state(Row::Year(year)) {
                Some(true) => dates.push(DateGroup { year, ..DateGroup::default() }),
                Some(false) => {}
                None => {
                    for month in 1..=12 {
                        let has = self.items.borrow().dates.iter().any(|(date, _)| (date.year, date.month) == (year, month));
                        match self.state(Row::Month(year, month)).filter(|_| has) {
                            Some(true) => dates.push(DateGroup { year, month: Some(month), ..DateGroup::default() }),
                            None if has => {
                                let items = self.items.borrow();
                                let days =
                                    items.dates.iter().filter(|(date, is_on)| *is_on && (date.year, date.month) == (year, month));
                                dates.extend(days.map(|(date, _)| DateGroup {
                                    year,
                                    month: Some(month),
                                    day: Some(date.day),
                                    ..DateGroup::default()
                                }));
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        let blanks = self.items.borrow().blanks.unwrap_or(false);
        Some(Some(FilterCriteria::Values { values, dates, blanks }))
    }
}

#[cfg(test)]
impl SpreadsheetEditor {
    /// Checks one of the values in the open menu.
    pub(super) fn check_filter_row(&self, index: usize, value: bool) {
        self.filter.borrow().as_ref().expect("a menu").choices.set(Row::Value(index), value);
    }
}

/// What a menu does with what is checked in it.
pub(super) type Accept = Rc<dyn Fn(&SpreadsheetEditor)>;

/// The open menu.
pub(super) struct FilterMenu {
    popup: Ref<Popup>,
    pub(super) choices: Rc<Choices>,
    list: Ref<ListBox>,
    /// Takes what is checked.
    accept: Accept,
}

/// The column that a menu is for.
#[derive(Clone, Copy, Debug)]
pub(super) struct Column {
    sheet: SheetId,
    table: Option<u32>,
    /// The whole list with its headers, and the cell with the button.
    range: RangeRef,
    cell: CellRef,
}

impl Column {
    /// Counted from the first column of the list.
    const fn index(&self) -> u32 {
        self.cell.column - self.range.start.column
    }

    /// The rows below the headers.
    const fn data(&self) -> RangeRef {
        RangeRef { start: CellRef { row: self.range.start.row + 1, column: self.range.start.column }, end: self.range.end }
    }

    fn cells(&self) -> RangeRef {
        let data = self.data();
        RangeRef::new(CellRef::new(data.start.row, self.cell.column), CellRef::new(data.end.row, self.cell.column))
    }
}

/// Conditions of a menu with the number of values that they ask for.
type Condition = (&'static str, Preset);

#[derive(Clone, Copy)]
enum Preset {
    /// Opens the conditions with a choice for each line.
    Ask(usize, Option<usize>),
    Named(&'static str),
    Top,
}

/// What a line of the conditions compares, in the order of its list.
const COMPARISONS: [(&str, ComparisonOperator, &str, &str); 12] = [
    ("equals", ComparisonOperator::Equal, "", ""),
    ("does not equal", ComparisonOperator::NotEqual, "", ""),
    ("is greater than", ComparisonOperator::GreaterThan, "", ""),
    ("is greater than or equal to", ComparisonOperator::GreaterThanOrEqual, "", ""),
    ("is less than", ComparisonOperator::LessThan, "", ""),
    ("is less than or equal to", ComparisonOperator::LessThanOrEqual, "", ""),
    ("begins with", ComparisonOperator::Equal, "", "*"),
    ("does not begin with", ComparisonOperator::NotEqual, "", "*"),
    ("ends with", ComparisonOperator::Equal, "*", ""),
    ("does not end with", ComparisonOperator::NotEqual, "*", ""),
    ("contains", ComparisonOperator::Equal, "*", "*"),
    ("does not contain", ComparisonOperator::NotEqual, "*", "*"),
];

const TEXT: &[Condition] = &[
    ("Equals…", Preset::Ask(0, None)),
    ("Does Not Equal…", Preset::Ask(1, None)),
    ("", Preset::Top),
    ("Begins With…", Preset::Ask(6, None)),
    ("Ends With…", Preset::Ask(8, None)),
    ("", Preset::Top),
    ("Contains…", Preset::Ask(10, None)),
    ("Does Not Contain…", Preset::Ask(11, None)),
];

const NUMBERS: &[Condition] = &[
    ("Equals…", Preset::Ask(0, None)),
    ("Does Not Equal…", Preset::Ask(1, None)),
    ("", Preset::Top),
    ("Greater Than…", Preset::Ask(2, None)),
    ("Greater Than Or Equal To…", Preset::Ask(3, None)),
    ("Less Than…", Preset::Ask(4, None)),
    ("Less Than Or Equal To…", Preset::Ask(5, None)),
    ("Between…", Preset::Ask(3, Some(5))),
    ("", Preset::Top),
    ("Top 10…", Preset::Top),
    ("Above Average", Preset::Named("aboveAverage")),
    ("Below Average", Preset::Named("belowAverage")),
];

const DATES: &[Condition] = &[
    ("Equals…", Preset::Ask(0, None)),
    ("Before…", Preset::Ask(4, None)),
    ("After…", Preset::Ask(2, None)),
    ("Between…", Preset::Ask(3, Some(5))),
    ("", Preset::Top),
    ("Tomorrow", Preset::Named("tomorrow")),
    ("Today", Preset::Named("today")),
    ("Yesterday", Preset::Named("yesterday")),
    ("", Preset::Top),
    ("Next Week", Preset::Named("nextWeek")),
    ("This Week", Preset::Named("thisWeek")),
    ("Last Week", Preset::Named("lastWeek")),
    ("", Preset::Top),
    ("Next Month", Preset::Named("nextMonth")),
    ("This Month", Preset::Named("thisMonth")),
    ("Last Month", Preset::Named("lastMonth")),
    ("", Preset::Top),
    ("Next Quarter", Preset::Named("nextQuarter")),
    ("This Quarter", Preset::Named("thisQuarter")),
    ("Last Quarter", Preset::Named("lastQuarter")),
    ("", Preset::Top),
    ("Next Year", Preset::Named("nextYear")),
    ("This Year", Preset::Named("thisYear")),
    ("Last Year", Preset::Named("lastYear")),
    ("Year to Date", Preset::Named("yearToDate")),
];

/// The parts of a year, for all years.
pub(super) const PERIODS: [(&str, &str); 16] = [
    ("Quarter 1", "Q1"),
    ("Quarter 2", "Q2"),
    ("Quarter 3", "Q3"),
    ("Quarter 4", "Q4"),
    ("January", "M1"),
    ("February", "M2"),
    ("March", "M3"),
    ("April", "M4"),
    ("May", "M5"),
    ("June", "M6"),
    ("July", "M7"),
    ("August", "M8"),
    ("September", "M9"),
    ("October", "M10"),
    ("November", "M11"),
    ("December", "M12"),
];

pub(super) fn flat(text: &str, run: impl Fn() + 'static) -> Ref<Button> {
    let button = button(text, run);
    button.set_background(Some(crate::util::brush(0)));
    button.set_border_thickness(Thickness::default());
    button.set_horizontal_alignment(HorizontalAlignment::Stretch);
    button.set_horizontal_content_alignment(HorizontalAlignment::Left);
    button.set_padding(Thickness::symmetric(8.0, 4.0));
    button.set_min_height(28.0);
    button
}

pub(super) fn item(name: &str, run: impl Fn() + 'static) -> Ref<MenuItem> {
    let item = MenuItem::new();
    item.set_header(Some(Rc::new(name.to_owned())));
    item.click(move |_, _| run());
    item
}

/// An item with the color that it is for.
fn color_item(color: Option<u32>, run: impl Fn() + 'static) -> Ref<MenuItem> {
    let item = MenuItem::new();
    let Some(color) = color else {
        item.set_header(Some(Rc::new("No Color".to_owned())));
        item.click(move |_, _| run());
        return item;
    };
    let swatch = Border::new();
    swatch.set_background(Some(crate::util::brush(color)));
    swatch.set_border_brush(Some(crate::util::brush(0x6080_8080)));
    swatch.set_border_thickness(Thickness::uniform(1.0));
    swatch.set_width(90.0);
    swatch.set_height(18.0);
    item.set_header(boxed(swatch));
    item.click(move |_, _| run());
    item
}

impl SpreadsheetEditor {
    pub(super) fn close_filter_menu(&self) {
        if let Some(menu) = self.filter.take() {
            menu.popup.set_is_open(false);
        }
    }

    /// Whether the menu of a filter is open.
    pub fn is_filter_open(&self) -> bool {
        self.filter.borrow().is_some()
    }

    pub(super) fn show_filter_menu(&self, cell: CellRef, place: Rect) {
        self.close_filter_menu();
        let Some(session) = self.session().filter(|_| !self.is_read_only()) else {
            return;
        };
        let sheet = session.active_sheet();
        let environment = session.environment();
        let found = session.read_workbook(|workbook| {
            let worksheet = workbook.sheet(sheet)?;
            let table = worksheet.table_at(cell).filter(|table| table.filter.is_some()).map(|table| table.id);
            let filter = workbook.filter(sheet, table)?;
            let column = Column { sheet, table, range: filter.range, cell };
            let items = workbook.filter_items(sheet, table, column.index(), &environment);
            let is_filtered = filter.columns.iter().any(|known| known.column == column.index() && known.criteria.is_some());
            let name = workbook.shown_text(sheet, cell);
            Some((column, items, is_filtered, name, workbook.colors_in(sheet, column.cells())))
        });
        let Some((column, items, is_filtered, name, colors)) = found else {
            return;
        };
        let (numbers, dates) = (items.is_mostly_numbers, items.is_mostly_dates);
        let choices = Rc::new(Choices::new(items));
        let weak = self.to_ref().downgrade();
        let with = move |run: Rc<dyn Fn(&Self)>| {
            let weak = weak.clone();
            move || {
                if let Some(this) = weak.upgrade() {
                    run(&this);
                }
            }
        };

        let panel = StackPanel::new();
        panel.set_width(270.0);
        let (up, down) = match (numbers, dates) {
            (true, _) => ("Sort Smallest to Largest", "Sort Largest to Smallest"),
            (_, true) => ("Sort Oldest to Newest", "Sort Newest to Oldest"),
            _ => ("Sort A to Z", "Sort Z to A"),
        };
        for (text, is_descending) in [(up, false), (down, true)] {
            panel
                .children()
                .add(flat(text, with(Rc::new(move |this: &Self| this.sort_list(column, SortBy::Value, is_descending)))));
        }
        let (fills, fonts) = colors;
        if fills.len() + fonts.len() > 1 {
            panel.children().add(self.color_button_row("Sort by Color", column, &fills, &fonts, true));
        }
        panel.children().add(Separator::new());
        let title: String =
            if name.is_empty() { ferroui_spreadsheet_core::column_name(cell.column) } else { name.chars().take(24).collect() };
        let clear =
            flat(&format!("Clear Filter From \"{title}\""), with(Rc::new(move |this: &Self| this.filter_by(column, None))));
        clear.set_is_enabled(is_filtered);
        panel.children().add(clear);
        if fills.len() + fonts.len() > 1 {
            panel.children().add(self.color_button_row("Filter by Color", column, &fills, &fonts, false));
        }
        let (name, conditions) = match (numbers, dates) {
            (true, _) => ("Number Filters", NUMBERS),
            (_, true) => ("Date Filters", DATES),
            _ => ("Text Filters", TEXT),
        };
        panel.children().add(self.conditions_row(name, column, conditions, dates));

        let chosen = Rc::clone(&choices);
        let accept: Accept = Rc::new(move |this: &Self| match chosen.criteria() {
            Some(criteria) => this.filter_by(column, criteria),
            None => this.close_filter_menu(),
        });
        self.open_filter_menu(place, &panel, choices, None, accept);
    }

    /// Opens a menu with a list of choices below what is in `panel`. `accept` takes what is checked.
    pub(super) fn open_filter_menu(
        &self,
        place: Rect,
        panel: &Ref<StackPanel>,
        choices: Rc<Choices>,
        below: Option<Ref<Control>>,
        accept: Accept,
    ) {
        let weak = self.to_ref().downgrade();
        let with = move |run: Rc<dyn Fn(&Self)>| {
            let weak = weak.clone();
            move || {
                if let Some(this) = weak.upgrade() {
                    run(&this);
                }
            }
        };
        let search = TextBox::new();
        search.set_placeholder_text(Some("Search"));
        search.set_margin(Thickness::new(6.0, 6.0, 6.0, 4.0));
        panel.children().add(search.clone());
        let list = ListBox::new();
        list.set_height(230.0);
        list.set_margin(Thickness::symmetric(6.0, 0.0));
        panel.children().add(list.clone());
        if let Some(below) = below {
            panel.children().add(below);
        }
        let template = self.row_template(&choices);
        list.set_item_template(Some(template));
        let weak = self.to_ref().downgrade();
        let found = Rc::clone(&choices);
        search.text_changed(move |sender, _| {
            let Some(this) = weak.upgrade() else { return };
            found.search(&sender.to_ref().cast::<TextBox>().map(|input| text_of(&input)).unwrap_or_default());
            this.fill_filter_list();
        });
        let weak = self.to_ref().downgrade();
        search.key_down(move |_, e: &KeyEventArgs| {
            let Some(this) = weak.upgrade().filter(|_| matches!(e.key, Key::Enter | Key::Escape)) else {
                return;
            };
            if e.key == Key::Enter {
                this.accept_filter();
            } else {
                this.close_filter_menu();
                this.focus_cells();
            }
            e.set_handled(true);
        });

        let buttons = StackPanel::new();
        buttons.set_orientation(Orientation::Horizontal);
        buttons.set_horizontal_alignment(HorizontalAlignment::Right);
        buttons.set_spacing(8.0);
        buttons.set_margin(Thickness::uniform(6.0));
        let first = button("OK", with(Rc::new(|this: &Self| this.accept_filter())));
        first.classes().add("accent");
        buttons.children().add(first);
        buttons.children().add(button(
            "Cancel",
            with(Rc::new(|this: &Self| {
                this.close_filter_menu();
                this.focus_cells();
            })),
        ));
        panel.children().add(buttons);

        let popup = popup_with(self.grid(), presenter(Rc::new(panel.clone().into_ref() as Ref<Control>)).upcast::<Control>());
        popup.set_is_light_dismiss_enabled(true);
        popup.set_placement(PlacementMode::BottomEdgeAlignedLeft);
        popup.set_placement_rect(Some(place));
        let weak = self.to_ref().downgrade();
        popup
            .closed(move || {
                if let Some(this) = weak.upgrade() {
                    this.filter.take();
                }
            })
            .detach();
        *self.filter.borrow_mut() = Some(FilterMenu { popup: popup.clone(), choices, list, accept });
        self.fill_filter_list();
        popup.set_is_open(true);
        search.focus();
    }

    /// Makes the rows of the list: only those that are in the window exist.
    fn row_template(&self, choices: &Rc<Choices>) -> Rc<FuncDataTemplate> {
        let (weak, choices) = (self.to_ref().downgrade(), Rc::downgrade(choices));
        let build = move |row: &Row| -> Option<Ref<Control>> {
            let choices = choices.upgrade()?;
            let row = *row;
            let line = StackPanel::new();
            line.set_orientation(Orientation::Horizontal);
            let (level, group) = match row {
                Row::Year(year) => (0.0, Some((year, 0))),
                Row::Month(year, month) => (1.0, Some((year, month))),
                Row::Day(_) => (2.0, None),
                _ => (0.0, None),
            };
            line.set_margin(Thickness::new(level * 20.0, 0.0, 0.0, 0.0));
            if let Some(group) = group {
                let is_open = choices.open.borrow().contains(&group);
                let weak = weak.clone();
                let toggle = flat(if is_open { "▾" } else { "▸" }, move || {
                    let Some(this) = weak.upgrade() else { return };
                    if let Some(menu) = this.filter.borrow().as_ref() {
                        let mut open = menu.choices.open.borrow_mut();
                        if !open.remove(&group) {
                            open.insert(group);
                        }
                    }
                    this.fill_filter_list();
                });
                toggle.set_padding(Thickness::symmetric(4.0, 0.0));
                line.children().add(toggle);
            }
            let check = CheckBox::new();
            check.set_content(Some(Rc::new(choices.name(row))));
            check.set_min_height(24.0);
            check.set_is_checked(choices.state(row));
            let owner = Rc::downgrade(&choices);
            check.is_checked_changed(move |sender, _| {
                let Some(choices) = owner.upgrade().filter(|choices| !choices.is_updating.get()) else {
                    return;
                };
                let is_on = sender.to_ref().cast::<ToggleButton>().is_some_and(|check| check.is_checked() == Some(true));
                choices.set(row, is_on);
            });
            choices.shown.borrow_mut().push((row, check.downgrade()));
            line.children().add(check);
            Some(line.into_ref())
        };
        FuncDataTemplate::for_type::<Row>(move |row, _| build(row), false)
    }

    fn fill_filter_list(&self) {
        let menu = self.filter.borrow();
        let Some(menu) = menu.as_ref() else { return };
        menu.choices.shown.borrow_mut().clear();
        let rows = menu.choices.rows().into_iter().map(|row| Rc::new(row) as Rc<dyn AnyValue>).collect::<Vec<_>>();
        menu.list.items().clear();
        for row in rows {
            menu.list.items().add(Some(row));
        }
    }

    /// Takes what is checked in the open menu.
    pub(super) fn accept_filter(&self) {
        let Some(accept) = self.filter.borrow().as_ref().map(|menu| Rc::clone(&menu.accept)) else {
            return;
        };
        accept(self);
        self.focus_cells();
    }

    fn filter_by(&self, column: Column, criteria: Option<FilterCriteria>) {
        self.close_filter_menu();
        let Some(session) = self.session() else {
            return;
        };
        let environment = session.environment();
        session.edit("Filter", None, |workbook| {
            workbook.set_filter(column.sheet, column.table, column.index(), criteria, &environment)
        });
    }

    fn sort_list(&self, column: Column, by: SortBy, is_descending: bool) {
        self.close_filter_menu();
        let Some(session) = self.session() else {
            return;
        };
        let key = SortKey { range: column.cells(), by, is_descending, custom_list: None };
        let state = SortState { range: column.data(), keys: vec![key], case_sensitive: false, by_columns: false };
        #[cfg(feature = "macros")]
        session.note(crate::session::Noted::Step(ferroui_spreadsheet_automation::StepDetails::Sort(state.clone())));
        session.edit("Sort", Some(rows_of(&[state.range])), |workbook| workbook.sort(column.sheet, &state));
    }

    /// A row that opens a menu of its own.
    pub(super) fn menu_row(&self, name: &str, fill: impl Fn(&Self, &MenuFlyout) + 'static) -> Ref<Button> {
        let weak = self.to_ref().downgrade();
        let row = flat(&format!("{name}   ▸"), || {});
        row.click(move |sender, _| {
            let (Some(this), Some(target)) = (weak.upgrade(), sender.to_ref().cast::<Control>()) else {
                return;
            };
            let flyout = MenuFlyout::new();
            flyout.set_placement(PlacementMode::RightEdgeAlignedTop);
            fill(&this, &flyout);
            flyout.show_at(&target);
        });
        row
    }

    fn color_button_row(&self, name: &str, column: Column, fills: &[Color], fonts: &[Color], is_sort: bool) -> Ref<Button> {
        let (fills, fonts) = (fills.to_vec(), fonts.to_vec());
        self.menu_row(name, move |this, flyout| {
            for (title, colors, is_font) in [("Cell Color", &fills, false), ("Font Color", &fonts, true)] {
                if colors.len() < 2 {
                    continue;
                }
                let heading = MenuItem::new();
                heading.set_header(Some(Rc::new(title.to_owned())));
                heading.set_is_enabled(false);
                flyout.items().add(Some(Rc::new(heading)));
                for color in colors.iter().copied() {
                    let shown =
                        this.session().and_then(|session| session.read_workbook(|workbook| workbook.palette.resolve(color)));
                    let weak = this.to_ref().downgrade();
                    flyout.items().add(Some(Rc::new(color_item(shown, move || {
                        let Some(this) = weak.upgrade() else { return };
                        match (is_sort, is_font) {
                            (true, true) => this.sort_list(column, SortBy::FontColor(color), false),
                            (true, false) => this.sort_list(column, SortBy::CellColor(color), false),
                            (false, _) => this.filter_by(column, Some(FilterCriteria::Color { color, is_font })),
                        }
                    }))));
                }
            }
        })
    }

    fn conditions_row(&self, name: &str, column: Column, conditions: &'static [Condition], has_periods: bool) -> Ref<Button> {
        self.menu_row(name, move |this, flyout| {
            let dynamic = |name: &'static str| {
                let weak = this.to_ref().downgrade();
                move || {
                    if let Some(this) = weak.upgrade() {
                        this.filter_by(column, Some(FilterCriteria::Dynamic { name: name.into(), value: None, maximum: None }));
                    }
                }
            };
            for (name, preset) in conditions.iter().copied() {
                if name.is_empty() {
                    flyout.items().add(Some(Rc::new(Separator::new())));
                    continue;
                }
                let weak = this.to_ref().downgrade();
                let item = match preset {
                    Preset::Named(known) => item(name, dynamic(known)),
                    Preset::Ask(first, second) => item(name, move || {
                        if let Some(this) = weak.upgrade() {
                            this.show_conditions(column, first, second);
                        }
                    }),
                    Preset::Top => item(name, move || {
                        if let Some(this) = weak.upgrade() {
                            this.show_top(column);
                        }
                    }),
                };
                flyout.items().add(Some(Rc::new(item)));
            }
            if has_periods {
                let all = MenuItem::new();
                all.set_header(Some(Rc::new("All Dates in the Period".to_owned())));
                for (name, known) in PERIODS {
                    all.items().add(Some(Rc::new(item(name, dynamic(known)))));
                }
                flyout.items().add(Some(Rc::new(all)));
            }
            flyout.items().add(Some(Rc::new(Separator::new())));
            let weak = this.to_ref().downgrade();
            flyout.items().add(Some(Rc::new(item("Custom Filter…", move || {
                if let Some(this) = weak.upgrade() {
                    this.show_conditions(column, 0, None);
                }
            }))));
        })
    }

    /// Asks for one or two conditions.
    fn show_conditions(&self, column: Column, first: usize, second: Option<usize>) {
        let Some(session) = self.session() else {
            return;
        };
        let known = session.read_workbook(|workbook| {
            let filter = workbook.filter(column.sheet, column.table)?;
            let own = filter.columns.iter().find(|known| known.column == column.index())?;
            match &own.criteria {
                Some(FilterCriteria::Custom { conditions, all }) => Some((conditions.clone(), *all)),
                _ => None,
            }
        });
        let mut lines = [(Some(first), String::new()), (second, String::new())];
        let mut is_all = true;
        // Another look at the conditions that are there.
        if let Some((conditions, all)) = known.filter(|_| first == 0 && second.is_none()) {
            is_all = all;
            for (line, condition) in lines.iter_mut().zip(&conditions) {
                *line = shown_condition(condition);
            }
        }
        let form = Form::new();
        form.note("Show rows where:");
        let name = session.read_workbook(|workbook| workbook.shown_text(column.sheet, column.cell));
        form.heading(&if name.is_empty() { ferroui_spreadsheet_core::column_name(column.cell.column) } else { name });
        let names: Vec<&str> = std::iter::once("").chain(COMPARISONS.iter().map(|(name, ..)| *name)).collect();
        let line = |(chosen, text): &(Option<usize>, String)| -> (Ref<ComboBox>, Ref<TextBox>) {
            let choice = ComboBox::new();
            set_choices(&choice, &names, chosen.map_or(0, |chosen| chosen + 1));
            choice.set_width(210.0);
            let input = TextBox::new();
            input.set_text(Some(text));
            input.set_width(200.0);
            form.line(vec![choice.clone().into_ref(), input.clone().into_ref()]);
            (choice, input)
        };
        let one = line(&lines[0]);
        let both = form.radio(&["And", "Or"], usize::from(!is_all));
        let other = line(&lines[1]);
        form.note("Use ? for a single character and * for any series of characters.");
        let first = one.1.clone();
        let question = Question::new("Custom AutoFilter", form).first(&first).answer("OK", move |this| {
            let condition = |(choice, input): &(Ref<ComboBox>, Ref<TextBox>)| {
                let (_, operator, before, after) = COMPARISONS.get(crate::forms::index_of(choice).checked_sub(1)?)?;
                Some(FilterCondition { operator: *operator, value: format!("{before}{}{after}", text_of(input)).into() })
            };
            let conditions: Vec<FilterCondition> = [&one, &other].into_iter().filter_map(condition).collect();
            let criteria = (!conditions.is_empty()).then(|| FilterCriteria::Custom { conditions, all: both.index() == 0 });
            this.filter_by(column, criteria);
            true
        });
        self.ask(question);
    }

    fn show_top(&self, column: Column) {
        let form = Form::new();
        let which = form.choice("Show", &["Top", "Bottom"], 0);
        let count = form.number("Number", Number::COUNT.from(1.0, 500.0), 10.0);
        let what = form.choice("Of", &["Items", "Percent"], 0);
        let question = Question::new("Top 10 AutoFilter", form).first(&count).answer("OK", move |this| {
            let criteria = FilterCriteria::Top {
                count: crate::forms::value_of(&count, 10.0),
                is_percent: crate::forms::index_of(&what) == 1,
                is_bottom: crate::forms::index_of(&which) == 1,
                limit: None,
            };
            this.filter_by(column, Some(criteria));
            true
        });
        self.ask(question);
    }
}

/// A condition as a line of the dialog shows it: the index of its comparison, and its text.
fn shown_condition(condition: &FilterCondition) -> (Option<usize>, String) {
    let text: &str = &condition.value;
    let inner = |before: &str, after: &str| {
        let rest = text.strip_prefix(before)?.strip_suffix(after)?;
        (!rest.contains(['*', '?'])).then(|| rest.to_owned())
    };
    // The longest marks come first.
    let order = [10, 11, 6, 7, 8, 9];
    for index in order {
        let (_, operator, before, after) = COMPARISONS[index];
        if operator == condition.operator {
            if let Some(rest) = inner(before, after) {
                return (Some(index), rest);
            }
        }
    }
    (
        COMPARISONS
            .iter()
            .position(|(_, operator, before, after)| *operator == condition.operator && before.is_empty() && after.is_empty()),
        text.to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn items() -> FilterItems {
        let day = |year, month, day| (DateItem { year, month, day }, true);
        FilterItems {
            values: ["apple", "pear", "plum"].map(|text| (Arc::from(text), true)).to_vec(),
            dates: vec![day(2024, 2, 1), day(2024, 1, 9), day(2024, 1, 3), day(2023, 5, 5)],
            blanks: Some(true),
            ..FilterItems::default()
        }
    }

    #[test]
    fn checks_become_criteria() {
        let choices = Choices::new(items());
        assert_eq!(choices.rows().len(), 1 + 2 + 3 + 1);
        assert_eq!(choices.criteria(), Some(None));
        choices.set(Row::Value(1), false);
        choices.set(Row::Day(DateItem { year: 2024, month: 1, day: 9 }), false);
        assert_eq!(choices.state(Row::All), None);
        assert_eq!(choices.state(Row::Year(2024)), None);
        assert_eq!(choices.state(Row::Month(2024, 2)), Some(true));
        let Some(Some(FilterCriteria::Values { values, dates, blanks })) = choices.criteria() else { panic!("no values") };
        assert_eq!(values.iter().map(|text| &**text).collect::<Vec<_>>(), ["apple", "plum"]);
        assert!(blanks);
        let parts: Vec<_> = dates.iter().map(|date| (date.year, date.month, date.day)).collect();
        assert_eq!(parts, [(2023, None, None), (2024, Some(1), Some(3)), (2024, Some(2), None)]);
        choices.set(Row::All, false);
        assert_eq!(choices.criteria(), None);
    }

    #[test]
    fn a_search_keeps_what_it_finds() {
        let choices = Choices::new(items());
        choices.search(" P ");
        assert_eq!(choices.rows(), [Row::All, Row::Value(0), Row::Value(1), Row::Value(2)]);
        choices.search("pl");
        choices.set(Row::Value(2), false);
        let Some(Some(FilterCriteria::Values { values, dates, blanks })) = choices.criteria() else { panic!("no values") };
        assert_eq!((values.len(), &*values[0], dates.len(), blanks), (1, "apple", 0, false));
    }

    #[test]
    fn conditions_show_as_they_were_asked_for() {
        let shown = |operator, text: &str| shown_condition(&FilterCondition { operator, value: text.into() });
        assert_eq!(shown(ComparisonOperator::Equal, "*ab*"), (Some(10), "ab".to_owned()));
        assert_eq!(shown(ComparisonOperator::NotEqual, "ab*"), (Some(7), "ab".to_owned()));
        assert_eq!(shown(ComparisonOperator::Equal, "*ab"), (Some(8), "ab".to_owned()));
        assert_eq!(shown(ComparisonOperator::GreaterThan, "4"), (Some(2), "4".to_owned()));
        assert_eq!(shown(ComparisonOperator::Equal, "a*b"), (Some(0), "a*b".to_owned()));
    }
}
