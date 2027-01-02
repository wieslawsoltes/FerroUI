//! The menus of the buttons in a pivot table: sorting, filters, and the list of the items.

use super::ActivePivot;
use crate::editor::dialogs::Question;
use crate::editor::filter::{flat, item, Choices, PERIODS};
use crate::editor::SpreadsheetEditor;
use crate::forms::{index_of, label, set_choices, text_of, value_of, Form, Number};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{IntoRef, Rect, Ref, Thickness};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{CheckBox, ComboBox, Control, MenuFlyout, MenuItem, Separator, StackPanel};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::edit::FilterItems;
use ferroui_spreadsheet_core::input::parse_number;
use ferroui_spreadsheet_core::pivot::{PivotButton, PivotCondition, PivotSort, PivotValue};
use ferroui_spreadsheet_core::validation::ComparisonOperator as Operator;
use std::rc::Rc;
use std::sync::Arc;

/// What a label is compared with: the name in the menu, the operator, and what is before and after
/// the text. An empty name is a line.
const LABELS: [(&str, Operator, &str, &str); 14] = [
    ("equals", Operator::Equal, "", ""),
    ("does not equal", Operator::NotEqual, "", ""),
    ("begins with", Operator::Equal, "", "*"),
    ("does not begin with", Operator::NotEqual, "", "*"),
    ("ends with", Operator::Equal, "*", ""),
    ("does not end with", Operator::NotEqual, "*", ""),
    ("contains", Operator::Equal, "*", "*"),
    ("does not contain", Operator::NotEqual, "*", "*"),
    ("is greater than", Operator::GreaterThan, "", ""),
    ("is greater than or equal to", Operator::GreaterThanOrEqual, "", ""),
    ("is less than", Operator::LessThan, "", ""),
    ("is less than or equal to", Operator::LessThanOrEqual, "", ""),
    ("is between", Operator::Between, "", ""),
    ("is not between", Operator::NotBetween, "", ""),
];

const VALUES: [(&str, Operator); 8] = [
    ("equals", Operator::Equal),
    ("does not equal", Operator::NotEqual),
    ("is greater than", Operator::GreaterThan),
    ("is greater than or equal to", Operator::GreaterThanOrEqual),
    ("is less than", Operator::LessThan),
    ("is less than or equal to", Operator::LessThanOrEqual),
    ("is between", Operator::Between),
    ("is not between", Operator::NotBetween),
];

const DATES: [(&str, Operator); 8] = [
    ("equals", Operator::Equal),
    ("does not equal", Operator::NotEqual),
    ("is before", Operator::LessThan),
    ("is before or equal to", Operator::LessThanOrEqual),
    ("is after", Operator::GreaterThan),
    ("is after or equal to", Operator::GreaterThanOrEqual),
    ("is between", Operator::Between),
    ("is not between", Operator::NotBetween),
];

/// Periods that depend on the day; an empty name is a line.
const DYNAMIC: [(&str, &str); 19] = [
    ("Tomorrow", "tomorrow"),
    ("Today", "today"),
    ("Yesterday", "yesterday"),
    ("", ""),
    ("Next Week", "nextWeek"),
    ("This Week", "thisWeek"),
    ("Last Week", "lastWeek"),
    ("", ""),
    ("Next Month", "nextMonth"),
    ("This Month", "thisMonth"),
    ("Last Month", "lastMonth"),
    ("", ""),
    ("Next Quarter", "nextQuarter"),
    ("This Quarter", "thisQuarter"),
    ("Last Quarter", "lastQuarter"),
    ("", ""),
    ("Next Year", "nextYear"),
    ("This Year", "thisYear"),
    ("Last Year", "lastYear"),
];

/// `is greater than` as the item of a menu has it: `Greater Than…`.
fn in_menu(name: &str) -> String {
    let words = name.strip_prefix("is ").unwrap_or(name).split(' ');
    let words: Vec<String> = words
        .map(|word| {
            let mut letters = word.chars();
            letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
        })
        .collect();
    format!("{}…", words.join(" "))
}

fn is_range(operator: Operator) -> bool {
    matches!(operator, Operator::Between | Operator::NotBetween)
}

/// Whether the items of a field are dates, which have conditions of their own.
fn has_dates(pivot: &ActivePivot, field: u32) -> bool {
    let source = &pivot.cache.fields[field as usize];
    source.group.is_none()
        && source.values.iter().any(|value| matches!(value, PivotValue::Date(_)))
        && source.values.iter().all(|value| matches!(value, PivotValue::Date(_) | PivotValue::Blank))
}

fn is_numeric(pivot: &ActivePivot, field: u32) -> bool {
    let source = &pivot.cache.fields[field as usize];
    source.group.is_none()
        && !source.values.is_empty()
        && source.values.iter().all(|value| matches!(value, PivotValue::Number(_)))
}

impl SpreadsheetEditor {
    /// Opens the menu of a button in a pivot table.
    pub(in crate::editor) fn show_pivot_filter(&self, cell: CellRef, place: Rect) {
        self.close_filter_menu();
        let Some(session) = self.session() else { return };
        session.select(&[RangeRef::cell(cell)], cell);
        let Some(pivot) = self.active_pivot() else { return };
        let Some(button) = pivot.table().button_at(cell) else { return };
        let fields = pivot.table().button_fields(button);
        self.open_pivot_filter(&fields, 0, matches!(button, PivotButton::Page(_)), place);
    }

    /// Opens the menu of a field on the chart of a pivot table.
    pub(in crate::editor) fn show_chart_filter(&self, field: u32, place: Rect) {
        let Some(pivot) = self.active_pivot() else { return };
        let is_page = pivot.table().pages.iter().any(|page| page.field == field);
        self.open_pivot_filter(&[field], 0, is_page, place);
    }

    /// Opens the menu for one of the fields of a button.
    pub(super) fn open_pivot_filter(&self, fields: &[u32], chosen: usize, is_page: bool, place: Rect) {
        self.close_filter_menu();
        let Some((session, pivot)) = self.session().zip(self.active_pivot()) else { return };
        let Some(field) = fields.get(chosen).copied() else { return };
        let table = pivot.table();
        let dates = session.read_workbook(|workbook| workbook.dates);
        let known = &table.fields[field as usize];
        let page = table.pages.iter().find(|page| page.field == field);
        let only = page.and_then(|page| page.item);
        let values = known.items.iter().zip(0..).map(|(item, at)| {
            let text: Arc<str> = table.item_text(&pivot.cache, field, item, dates).into();
            (text, only.map_or(!item.is_hidden, |only| only == at))
        });
        let choices = Rc::new(Choices::new(FilterItems { values: values.collect(), ..FilterItems::default() }));
        let before = choices.checked_values();

        let panel = StackPanel::new();
        panel.set_width(270.0);
        if fields.len() > 1 {
            let heading = label("Select field:");
            heading.set_margin(Thickness::new(8.0, 4.0, 8.0, 2.0));
            panel.children().add(heading);
            let names: Vec<Arc<str>> = fields.iter().map(|field| table.field_name(&pivot.cache, *field).clone()).collect();
            let choice = ComboBox::new();
            set_choices(&choice, &names, chosen);
            choice.set_margin(Thickness::new(6.0, 0.0, 6.0, 6.0));
            choice.set_width(256.0);
            let (weak, fields, known) = (self.to_ref().downgrade(), fields.to_vec(), choice.downgrade());
            choice.selection_changed(move |_, _| {
                let index = known.upgrade().map_or(0, |choice| index_of(&choice));
                let (weak, fields) = (weak.clone(), fields.clone());
                // The list of the choice closes before the menu does.
                let open = move || {
                    if let Some(this) = weak.upgrade() {
                        this.open_pivot_filter(&fields, index, is_page, place);
                    }
                };
                if index != chosen {
                    Dispatcher::ui_thread().post_local(open, DispatcherPriority::INPUT);
                }
            });
            panel.children().add(choice);
        }
        let is_multiple = CheckBox::new();
        if is_page {
            is_multiple.set_content(Some(Rc::new("Select Multiple Items".to_owned())));
            is_multiple.set_margin(Thickness::new(10.0, 4.0, 6.0, 0.0));
            is_multiple.set_is_checked(Some(known.has_several_items));
            choices.set_is_single(!known.has_several_items);
            let changed = Rc::clone(&choices);
            is_multiple.is_checked_changed(move |sender, _| {
                let is_on = sender.to_ref().cast::<ToggleButton>().is_some_and(|check| check.is_checked() == Some(true));
                changed.set_is_single(!is_on);
            });
        } else {
            self.add_pivot_rows(&panel, &pivot, field);
        }
        let (found, several) = (Rc::clone(&choices), is_multiple.downgrade());
        let accept = Rc::new(move |this: &Self| {
            let checked = found.checked_values();
            this.close_filter_menu();
            if checked == before && !is_page || checked.iter().all(|is_on| !is_on) {
                return;
            }
            let is_several = several.upgrade().is_some_and(|check| check.is_checked() == Some(true));
            this.change_pivot("Filter", move |table, _| {
                let is_all = checked.iter().all(|is_on| *is_on);
                let chosen = checked.iter().position(|is_on| *is_on).filter(|_| is_page && !is_several && !is_all);
                let known = &mut table.fields[field as usize];
                known.has_several_items = is_page && is_several;
                for (item, is_on) in known.items.iter_mut().zip(&checked) {
                    item.is_hidden = !is_on && chosen.is_none();
                }
                for page in table.pages.iter_mut().filter(|page| page.field == field) {
                    page.item = chosen.map(|at| at as u32);
                }
                table.set_filter(field, None);
                Ok(())
            });
        });
        let below = is_page.then(|| is_multiple.clone().into_ref() as Ref<Control>);
        self.open_filter_menu(place, &panel, choices, below, accept);
    }

    /// The rows above the list: sorting and conditions.
    fn add_pivot_rows(&self, panel: &StackPanel, pivot: &ActivePivot, field: u32) {
        let table = pivot.table();
        let (are_dates, are_numbers) = (has_dates(pivot, field), is_numeric(pivot, field));
        let run = |run: Rc<dyn Fn(&Self)>| {
            let weak = self.to_ref().downgrade();
            move || {
                if let Some(this) = weak.upgrade() {
                    this.close_filter_menu();
                    run(&this);
                }
            }
        };
        let (up, down) = match (are_numbers, are_dates) {
            (true, _) => ("Sort Smallest to Largest", "Sort Largest to Smallest"),
            (_, true) => ("Sort Oldest to Newest", "Sort Newest to Oldest"),
            _ => ("Sort A to Z", "Sort Z to A"),
        };
        for (text, sort) in [(up, PivotSort::Ascending), (down, PivotSort::Descending)] {
            let row = flat(
                text,
                run(Rc::new(move |this: &Self| {
                    this.change_pivot("Sort", move |table, _| {
                        let field = &mut table.fields[field as usize];
                        (field.sort, field.sort_by) = (sort, None);
                        Ok(())
                    });
                })),
            );
            panel.children().add(row);
        }
        panel.children().add(flat(
            "More Sort Options…",
            run(Rc::new(move |this: &Self| {
                this.show_pivot_sort(field);
            })),
        ));
        panel.children().add(Separator::new());
        let name: String = table.field_name(&pivot.cache, field).chars().take(24).collect();
        let clear = flat(
            &format!("Clear Filter From \"{name}\""),
            run(Rc::new(move |this: &Self| {
                this.clear_field_filter(field);
            })),
        );
        let has_filter =
            table.filters.iter().any(|filter| filter.field == field) || table.fields[field as usize].has_hidden_items();
        clear.set_is_enabled(has_filter);
        panel.children().add(clear);
        panel.children().add(self.menu_row(if are_dates { "Date Filters" } else { "Label Filters" }, move |this, flyout| {
            if are_dates {
                this.add_date_filters(flyout, field);
            } else {
                let names = LABELS.iter().map(|(name, ..)| *name);
                this.add_conditions(flyout, names, move |this, index| this.show_label_filter(field, index));
            }
        }));
        if !table.values.is_empty() {
            panel.children().add(self.menu_row("Value Filters", move |this, flyout| {
                let names = VALUES.iter().map(|(name, _)| *name);
                this.add_conditions(flyout, names, move |this, index| this.show_value_filter(field, index));
                flyout.items().add(Some(Rc::new(Separator::new())));
                let weak = this.to_ref().downgrade();
                flyout.items().add(Some(Rc::new(item("Top 10…", move || {
                    if let Some(this) = weak.upgrade() {
                        this.show_pivot_top(field);
                    }
                }))));
            }));
        }
    }

    fn add_conditions<'a>(
        &self,
        flyout: &MenuFlyout,
        names: impl Iterator<Item = &'a str>,
        run: impl Fn(&Self, usize) -> bool + Copy + 'static,
    ) {
        for (index, name) in names.enumerate() {
            if index > 0 && index % 2 == 0 {
                flyout.items().add(Some(Rc::new(Separator::new())));
            }
            let weak = self.to_ref().downgrade();
            flyout.items().add(Some(Rc::new(item(&in_menu(name), move || {
                if let Some(this) = weak.upgrade() {
                    run(&this, index);
                }
            }))));
        }
    }

    fn add_date_filters(&self, flyout: &MenuFlyout, field: u32) {
        self.add_conditions(flyout, DATES.iter().map(|(name, _)| *name), move |this, index| this.show_date_filter(field, index));
        flyout.items().add(Some(Rc::new(Separator::new())));
        let period = |known: &'static str| {
            let weak = self.to_ref().downgrade();
            move || {
                if let Some(this) = weak.upgrade() {
                    this.close_filter_menu();
                    this.filter_pivot(field, PivotCondition::Period(known.into()));
                }
            }
        };
        for (name, known) in DYNAMIC {
            if name.is_empty() {
                flyout.items().add(Some(Rc::new(Separator::new())));
            } else {
                flyout.items().add(Some(Rc::new(item(name, period(known)))));
            }
        }
        flyout.items().add(Some(Rc::new(Separator::new())));
        let all = MenuItem::new();
        all.set_header(Some(Rc::new("All Dates in the Period".to_owned())));
        for (name, known) in PERIODS {
            all.items().add(Some(Rc::new(item(name, period(known)))));
        }
        flyout.items().add(Some(Rc::new(all)));
    }

    /// Asks for a condition for the labels of a field.
    pub(in crate::editor) fn show_label_filter(&self, field: u32, index: usize) -> bool {
        let Some(pivot) = self.active_pivot() else { return false };
        let form = Form::new();
        form.note("Show items for which the label");
        let names: Vec<&str> = LABELS.iter().map(|(name, ..)| *name).collect();
        let (mut index, mut text, mut other) = (index, String::new(), String::new());
        let known = pivot.table().filters.iter().find(|filter| filter.field == field).map(|filter| &filter.condition);
        if let Some(PivotCondition::Label { operator, text: known, other: end }) = known {
            let inner = |(_, own, before, after): &(&str, Operator, &str, &str)| {
                let rest = known.strip_prefix(before)?.strip_suffix(after)?;
                (own == operator && !rest.contains(['*', '?'])).then(|| rest.to_owned())
            };
            // The longest marks come first.
            let order = [6, 7, 2, 3, 4, 5, 0, 1, 8, 9, 10, 11, 12, 13];
            if let Some((at, rest)) = order.into_iter().find_map(|at| Some((at, inner(&LABELS[at])?))) {
                (index, text, other) = (if index == 0 { at } else { index }, rest, end.to_string());
            }
        }
        let choice = form.choice("", &names, index);
        let first = form.text("Text", &text);
        let second = form.text("and", &other);
        form.note("Use ? for a single character and * for any series of characters.");
        let row = crate::editor::dialogs::parent_row(&second);
        show_when(&choice, &row, |index| LABELS.get(index).is_some_and(|(_, operator, ..)| is_range(*operator)));
        let name = pivot.table().field_name(&pivot.cache, field).to_string();
        let title = format!("Label Filter ({name})");
        let focused = first.clone();
        self.ask(Question::new(&title, form).first(&focused).answer("OK", move |this| {
            let Some((_, operator, before, after)) = LABELS.get(index_of(&choice)) else { return false };
            let text = format!("{before}{}{after}", text_of(&first)).into();
            let condition = PivotCondition::Label { operator: *operator, text, other: text_of(&second).into() };
            this.filter_pivot(field, condition);
            true
        }))
    }

    /// Asks for a condition for the days of a field.
    pub(in crate::editor) fn show_date_filter(&self, field: u32, index: usize) -> bool {
        let Some((session, pivot)) = self.session().zip(self.active_pivot()) else { return false };
        let dates = session.read_workbook(|workbook| workbook.dates);
        let form = Form::new();
        form.note("Show items for which the date");
        let names: Vec<&str> = DATES.iter().map(|(name, _)| *name).collect();
        let choice = form.choice("", &names, index);
        let (first, second) = (form.text("Date", ""), form.text("and", ""));
        let row = crate::editor::dialogs::parent_row(&second);
        show_when(&choice, &row, |index| DATES.get(index).is_some_and(|(_, operator)| is_range(*operator)));
        let title = format!("Date Filter ({})", pivot.table().field_name(&pivot.cache, field));
        let focused = first.clone();
        self.ask(Question::new(&title, form).first(&focused).answer("OK", move |this| {
            let Some((_, operator)) = DATES.get(index_of(&choice)) else { return false };
            let day = |text: String| parse_number(text.trim(), dates, crate::session::this_year()).map(|(number, _)| number);
            let (day, other) = (day(text_of(&first)), day(text_of(&second)));
            let (Some(day), true) = (day, other.is_some() || !is_range(*operator)) else {
                this.tell("Date Filter", "The date is not valid.");
                return false;
            };
            this.filter_pivot(field, PivotCondition::Date { operator: *operator, day, other: other.unwrap_or(0.0) });
            true
        }))
    }

    /// Asks for a condition for the totals of the items of a field.
    pub(in crate::editor) fn show_value_filter(&self, field: u32, index: usize) -> bool {
        let Some(pivot) = self.active_pivot() else { return false };
        let table = pivot.table();
        let known = table.filters.iter().find(|filter| filter.field == field).map(|filter| &filter.condition);
        let (mut place, mut index, mut limits) = (pivot.value().unwrap_or(0), index, (0.0, 0.0));
        if let Some(PivotCondition::Value { value, operator, number, other }) = known {
            let own = VALUES.iter().position(|(_, known)| known == operator).unwrap_or(0);
            (place, limits) = (*value, (*number, *other));
            index = if index == 0 { own } else { index };
        }
        let form = Form::new();
        form.note("Show items for which");
        let values: Vec<Arc<str>> = table.values.iter().map(|value| value.name.clone()).collect();
        let value = form.choice("", &values, place as usize);
        let names: Vec<&str> = VALUES.iter().map(|(name, _)| *name).collect();
        let choice = form.choice("", &names, index);
        let first = form.number("Value", Number::ANY, limits.0);
        let second = form.number("and", Number::ANY, limits.1);
        let row = crate::editor::dialogs::parent_row(&second);
        show_when(&choice, &row, |index| VALUES.get(index).is_some_and(|(_, operator)| is_range(*operator)));
        let title = format!("Value Filter ({})", table.field_name(&pivot.cache, field));
        let focused = first.clone();
        self.ask(Question::new(&title, form).first(&focused).answer("OK", move |this| {
            let Some((_, operator)) = VALUES.get(index_of(&choice)) else { return false };
            let condition = PivotCondition::Value {
                value: index_of(&value) as u32,
                operator: *operator,
                number: value_of(&first, 0.0),
                other: value_of(&second, 0.0),
            };
            this.filter_pivot(field, condition);
            true
        }))
    }

    /// Asks how many of the first or the last items of a field show.
    pub(in crate::editor) fn show_pivot_top(&self, field: u32) -> bool {
        let Some(pivot) = self.active_pivot() else { return false };
        let table = pivot.table();
        let known = table.filters.iter().find(|filter| filter.field == field).map(|filter| &filter.condition);
        let (place, count, unit, is_bottom) = match known {
            Some(PivotCondition::Top { value, count, unit, is_bottom }) => (*value, *count, *unit, *is_bottom),
            _ => (pivot.value().unwrap_or(0), 10.0, super::TopUnit::Items, false),
        };
        let form = Form::new();
        let which = form.choice("Show", &["Top", "Bottom"], usize::from(is_bottom));
        let count = form.number("Number", Number::ANY.from(0.0, 1e15), count);
        let units: Vec<&str> = super::UNITS.iter().map(|(name, _)| *name).collect();
        let unit = form.choice("Of", &units, super::UNITS.iter().position(|(_, known)| *known == unit).unwrap_or(0));
        let values: Vec<Arc<str>> = table.values.iter().map(|value| value.name.clone()).collect();
        let value = form.choice("By", &values, place as usize);
        let title = format!("Top 10 Filter ({})", table.field_name(&pivot.cache, field));
        let focused = count.clone();
        self.ask(Question::new(&title, form).first(&focused).answer("OK", move |this| {
            let condition = PivotCondition::Top {
                value: index_of(&value) as u32,
                count: value_of(&count, 10.0),
                unit: super::UNITS.get(index_of(&unit)).map_or_else(Default::default, |(_, unit)| *unit),
                is_bottom: index_of(&which) == 1,
            };
            this.filter_pivot(field, condition);
            true
        }))
    }
}

/// Shows a row of a form for some of the choices.
pub(in crate::editor) fn show_when(choice: &Ref<ComboBox>, row: &Ref<Control>, is_shown: impl Fn(usize) -> bool + 'static) {
    row.set_is_visible(is_shown(index_of(choice)));
    let (known, row) = (choice.downgrade(), row.downgrade());
    choice.selection_changed(move |_, _| {
        if let (Some(choice), Some(row)) = (known.upgrade(), row.upgrade()) {
            row.set_is_visible(is_shown(index_of(&choice)));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_have_their_names_in_menus() {
        assert_eq!(in_menu("is greater than or equal to"), "Greater Than Or Equal To…");
        assert_eq!(in_menu("does not begin with"), "Does Not Begin With…");
    }
}
