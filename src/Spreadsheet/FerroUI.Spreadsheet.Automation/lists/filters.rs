//! `AutoFilter` and advanced filters.

use super::sorting::{color_of, sort_object, SortOf};
use crate::excel::failed;
use crate::range::{range_argument, Range};
use crate::sheets::{SheetObject, SheetPlace};
use crate::{listed, place_of};
use ferroui_spreadsheet_core::calc::AreaRef;
use ferroui_spreadsheet_core::edit::{AdvancedFilter, EditError};
use ferroui_spreadsheet_core::filter::{AutoFilter, DateGroup, FilterCondition, FilterCriteria};
use ferroui_spreadsheet_core::validation::ComparisonOperator;
use ferroui_spreadsheet_core::DateSystem;
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::sync::Arc;

const AND: i32 = 1;
const OR: i32 = 2;
const TOP_ITEMS: i32 = 3;
const BOTTOM_ITEMS: i32 = 4;
const TOP_PERCENT: i32 = 5;
const BOTTOM_PERCENT: i32 = 6;
const VALUES: i32 = 7;
const CELL_COLOR: i32 = 8;
const FONT_COLOR: i32 = 9;
const ICON: i32 = 10;
const DYNAMIC: i32 = 11;

/// The conditions that depend on the values or on the day, by their number from 1 on.
pub(crate) const DYNAMIC_NAMES: [&str; 34] = [
    "today",
    "yesterday",
    "tomorrow",
    "thisWeek",
    "lastWeek",
    "nextWeek",
    "thisMonth",
    "lastMonth",
    "nextMonth",
    "thisQuarter",
    "lastQuarter",
    "nextQuarter",
    "thisYear",
    "lastYear",
    "nextYear",
    "yearToDate",
    "Q1",
    "Q2",
    "Q3",
    "Q4",
    "M1",
    "M2",
    "M3",
    "M4",
    "M5",
    "M6",
    "M7",
    "M8",
    "M9",
    "M10",
    "M11",
    "M12",
    "aboveAverage",
    "belowAverage",
];

/// How conditions begin; the longer ones first.
const OPERATORS: [(&str, ComparisonOperator); 6] = [
    ("<>", ComparisonOperator::NotEqual),
    (">=", ComparisonOperator::GreaterThanOrEqual),
    ("<=", ComparisonOperator::LessThanOrEqual),
    ("=", ComparisonOperator::Equal),
    (">", ComparisonOperator::GreaterThan),
    ("<", ComparisonOperator::LessThan),
];

fn condition_of(value: &Value) -> Outcome<FilterCondition> {
    let text = value.to_str()?;
    let found = OPERATORS.iter().find_map(|(sign, operator)| Some((text.strip_prefix(sign)?, *operator)));
    let (value, operator) = found.unwrap_or((&*text, ComparisonOperator::Equal));
    Ok(FilterCondition { operator, value: value.into() })
}

pub(crate) fn text_of_condition(condition: &FilterCondition) -> String {
    let sign = OPERATORS.iter().find(|(_, operator)| *operator == condition.operator).map_or("=", |(sign, _)| sign);
    format!("{sign}{}", condition.value)
}

/// `Array(level, "date", level, "date")`: a year, a month, a day, an hour, a minute or a second.
fn date_groups(value: &Value, year: i32) -> Outcome<Vec<DateGroup>> {
    const SECONDS: f64 = 86_400.0;
    let Value::Array(list) = value else { return Ok(Vec::new()) };
    let mut groups = Vec::new();
    for [level, day] in list.to_vec().as_chunks().0 {
        let (level, day) = (level.to_i32()?, day.to_date(year)?);
        let date = DateSystem::Date1900.date(day.floor() as i64).ok_or_else(Fault::argument)?;
        let seconds = ((day - day.floor()) * SECONDS).round() as u32;
        let up_to = |own: i32, part: u32| (level >= own).then_some(part);
        groups.push(DateGroup {
            year: date.year,
            month: up_to(1, date.month),
            day: up_to(2, date.day),
            hour: up_to(3, seconds / 3600),
            minute: up_to(4, seconds / 60 % 60),
            second: up_to(5, seconds % 60),
        });
    }
    Ok(groups)
}

/// The arguments `Criteria1`, `Operator` and `Criteria2` of `AutoFilter`.
fn criteria_of(call: &mut Call<'_>) -> Outcome<Option<FilterCriteria>> {
    let operator = call.long_or(2, AND)?;
    let first = match call.argument(1).clone() {
        Value::Object(Some(object)) if operator == ICON => {
            let icon = object.downcast::<crate::rules::Icon>().ok_or_else(|| Fault::error(13))?;
            return Ok(Some(FilterCriteria::Icon(icon.icon())));
        }
        Value::Object(_) => call.plain(1)?,
        other => other,
    };
    let top = |is_percent, is_bottom| -> Outcome<_> {
        let count = if first.is_missing() { 10.0 } else { first.to_f64()? };
        Ok(Some(FilterCriteria::Top { count, is_percent, is_bottom, limit: None }))
    };
    match operator {
        TOP_ITEMS => return top(false, false),
        BOTTOM_ITEMS => return top(false, true),
        TOP_PERCENT => return top(true, false),
        BOTTOM_PERCENT => return top(true, true),
        CELL_COLOR | FONT_COLOR => {
            return Ok(Some(FilterCriteria::Color { color: color_of(&first)?, is_font: operator == FONT_COLOR }));
        }
        DYNAMIC => {
            let name = usize::try_from(first.to_i32()? - 1).ok().and_then(|at| DYNAMIC_NAMES.get(at));
            let name = Arc::from(*name.ok_or_else(Fault::argument)?);
            return Ok(Some(FilterCriteria::Dynamic { name, value: None, maximum: None }));
        }
        _ => {}
    }
    let year = call.machine.year();
    if operator == VALUES || first.is_array() {
        let dates = date_groups(&call.plain(3)?, year)?;
        let (mut values, mut blanks) = (Vec::new(), false);
        let list = match &first {
            Value::Array(list) => list.to_vec(),
            Value::Missing => Vec::new(),
            other => vec![other.clone()],
        };
        for value in list {
            let text = value.to_str()?;
            let text = text.strip_prefix('=').unwrap_or(&text);
            blanks |= text.is_empty();
            if !text.is_empty() {
                values.push(text.into());
            }
        }
        return Ok(Some(FilterCriteria::Values { values, dates, blanks }));
    }
    if first.is_missing() {
        return Ok(None);
    }
    let mut conditions = vec![condition_of(&first)?];
    if call.has(3) {
        conditions.push(condition_of(&call.plain(3)?)?);
    }
    Ok(Some(FilterCriteria::Custom { conditions, all: operator != OR }))
}

/// `AutoFilter`: the filter of a worksheet or of a table.
#[derive(Clone)]
pub(super) struct Filtered {
    pub place: SheetPlace,
    pub table: Option<u32>,
}

impl HostObject for Filtered {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "AutoFilter")
    }
}

impl Filtered {
    fn read<T>(&self, read: impl FnOnce(&AutoFilter) -> T) -> Outcome<T> {
        let (sheet, table) = (self.place.id, self.table);
        let found = self.place.excel.read(&self.place.book, |workbook| workbook.filter(sheet, table).map(read))?;
        found.ok_or_else(|| Fault::error(424))
    }

    /// Whether there is a filter at all.
    fn is_there(&self) -> Outcome<bool> {
        let (sheet, table) = (self.place.id, self.table);
        self.place.excel.read(&self.place.book, |workbook| workbook.filter(sheet, table).is_some())
    }

    fn is_filtering(&self) -> Outcome<bool> {
        self.read(|filter| filter.columns.iter().any(|column| column.criteria.is_some()))
    }

    fn show_all(&self, call: &mut Call<'_>) -> Outcome<()> {
        let environment = crate::reference::environment_of(&self.place.excel, &self.place.book)?;
        let (sheet, table) = (self.place.id, self.table);
        self.place.excel.settled(call.machine, &self.place.book, |_| ())?;
        self.place.excel.change(&self.place.book, |workbook| workbook.clear_filter(sheet, table, &environment))
    }
}

/// `AutoFilter.Filters`
struct Filters(Filtered);

impl HostObject for Filters {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Filters")
    }
}

/// `Filter`: that of a column.
struct Filter {
    of: Filtered,
    column: u32,
}

impl HostObject for Filter {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Filter")
    }
}

impl Filter {
    fn criteria(&self) -> Outcome<Option<FilterCriteria>> {
        self.of.read(|filter| filter.columns.iter().find(|own| own.column == self.column)?.criteria.clone())
    }

    /// The first or the second criterion as the argument of `AutoFilter` that makes it.
    fn criterion(&self, at: usize) -> Outcome {
        let none = || failed("Application-defined or object-defined error");
        let criteria = self.criteria()?.ok_or_else(none)?;
        Ok(match (&criteria, at) {
            (FilterCriteria::Values { values, blanks, .. }, 0) => {
                let list = values.iter().map(|text| format!("={text}")).chain(blanks.then(|| "=".to_owned()));
                let list: Vec<Value> = list.map(Value::text).collect();
                if list.len() == 1 {
                    list[0].clone()
                } else {
                    crate::values::list_from_1(list)
                }
            }
            (FilterCriteria::Custom { conditions, .. }, at) => {
                Value::text(text_of_condition(conditions.get(at).ok_or_else(none)?))
            }
            (FilterCriteria::Top { count, .. }, 0) => Value::text(count.to_string()),
            (FilterCriteria::Dynamic { name, .. }, 0) => {
                let at = DYNAMIC_NAMES.iter().position(|own| own.eq_ignore_ascii_case(name)).ok_or_else(none)?;
                Value::Long(at as i32 + 1)
            }
            (FilterCriteria::Color { color, .. }, 0) => {
                let argb = self.of.place.read(|workbook, _| workbook.palette.resolve(*color))?;
                Value::Double(f64::from(argb.map_or(0, crate::format::color_number)))
            }
            _ => return Err(none()),
        })
    }

    fn operator(&self) -> Outcome<i32> {
        Ok(match self.criteria()? {
            None => 0,
            Some(FilterCriteria::Values { .. }) => VALUES,
            Some(FilterCriteria::Custom { conditions, all }) => match (conditions.len(), all) {
                (..=1, _) => 0,
                (_, true) => AND,
                (_, false) => OR,
            },
            Some(FilterCriteria::Top { is_percent, is_bottom, .. }) => {
                TOP_ITEMS + i32::from(is_bottom) + 2 * i32::from(is_percent)
            }
            Some(FilterCriteria::Dynamic { .. }) => DYNAMIC,
            Some(FilterCriteria::Color { is_font: false, .. }) => CELL_COLOR,
            Some(FilterCriteria::Color { .. }) => FONT_COLOR,
            Some(FilterCriteria::Icon(_)) => ICON,
        })
    }
}

const AUTO_FILTER: &str = "AutoFilter([Field], [Criteria1], [Operator As XlAutoFilterOperator], [Criteria2], \
                           [VisibleDropDown], [SubField]) As Variant";

impl Range {
    fn filter(&self, call: &mut Call<'_>) -> Outcome<()> {
        let (range, sheet) = (self.only()?, self.sheet);
        let table = self.read_sheet(|_, own| own.table_at(range.start).map(|table| table.id))?;
        let place = SheetPlace { excel: self.excel.clone(), book: self.book.clone(), id: sheet };
        let filtered = Filtered { place, table };
        let needs_toggle = !call.has(0) || !filtered.is_there()?;
        self.excel.settled(call.machine, &self.book, |_| ())?;
        if needs_toggle {
            self.excel.change(&self.book, |workbook| workbook.toggle_filter(sheet, range))?;
        }
        if !call.has(0) {
            return Ok(());
        }
        let column = u32::try_from(call.long(0)? - 1).map_err(|_| failed("AutoFilter method of Range class failed"))?;
        // The field is counted from the first column of the list.
        if column >= filtered.read(|filter| filter.range.column_count())? {
            return Err(failed("AutoFilter method of Range class failed"));
        }
        let criteria = criteria_of(call)?;
        let shows_button = call.flag_or(4, true)?;
        let environment = crate::reference::environment_of(&self.excel, &self.book)?;
        self.excel.change(&self.book, |workbook| {
            workbook.set_filter(sheet, table, column, criteria, &environment)?;
            if shows_button {
                Ok(())
            } else {
                workbook.show_filter_button(sheet, table, column, false)
            }
        })
    }

    fn filter_by_cells(&self, call: &mut Call<'_>) -> Outcome<()> {
        let mut list = self.only()?;
        if list.is_single_cell() {
            list = self.read_sheet(|_, sheet| sheet.region_at(list.start))?;
        }
        let list = AreaRef { sheet: self.sheet, range: list };
        let criteria = if call.has(1) {
            let range = range_argument(call, 1, &self.excel)?;
            Some(AreaRef { sheet: range.sheet, range: range.only()? })
        } else {
            None
        };
        let (mut goal, mut target) = (self.sheet, None);
        if call.long(0)? == 2 {
            let range = range_argument(call, 2, &self.excel)?;
            (goal, target) = (range.sheet, Some(range.only()?));
        }
        let filter = AdvancedFilter { list, criteria, target, only_unique: call.flag_or(3, false)? };
        let environment = crate::reference::environment_of(&self.excel, &self.book)?;
        self.excel.settled(call.machine, &self.book, |_| ())?;
        self.excel.change(&self.book, |workbook| workbook.advanced_filter(goal, &filter, &environment))?;
        Ok(())
    }
}

pub(super) fn add_to_range(class: &mut ClassBuilder<'_, Range>) {
    class
        .function(AUTO_FILTER, |call, this| {
            this.filter(call)?;
            Ok(Value::TRUE)
        })
        .function(
            "AdvancedFilter(Action As XlFilterAction, [CriteriaRange], [CopyToRange], [Unique]) As Variant",
            |call, this| {
                this.filter_by_cells(call)?;
                Ok(Value::TRUE)
            },
        );
}

pub(super) fn add_to_sheet(class: &mut ClassBuilder<'_, SheetObject>) {
    fn of(this: &SheetObject) -> Filtered {
        Filtered { place: this.place.clone(), table: None }
    }
    class
        .get("AutoFilter As AutoFilter", |_, this| {
            let filtered = of(this);
            Ok(if filtered.is_there()? { Object::new(filtered).into() } else { Value::NOTHING })
        })
        .get("AutoFilterMode As Boolean", |_, this| Ok(Value::Boolean(of(this).is_there()?)))
        .set("AutoFilterMode(Value As Boolean)", |call, this| {
            let filtered = of(this);
            if call.flag(0)? || !filtered.is_there()? {
                return Ok(());
            }
            let range = filtered.read(|filter| filter.range)?;
            this.place.excel.change(&this.place.book, |workbook| workbook.toggle_filter(this.place.id, range))
        })
        .get("FilterMode As Boolean", |_, this| {
            let filtered = of(this);
            let is_listed = this.place.read(|_, sheet| sheet.filtered_list.is_some())?;
            Ok(Value::Boolean(is_listed || filtered.is_there()? && filtered.is_filtering()?))
        })
        .method("ShowAllData", |call, this| {
            let filtered = of(this);
            let is_listed = this.place.read(|_, sheet| sheet.filtered_list.is_some())?;
            if is_listed || filtered.is_there()? && filtered.is_filtering()? {
                return filtered.show_all(call);
            }
            Err(failed("ShowAllData method of Worksheet class failed"))
        });
}

pub(super) fn add(library: &mut Library) {
    library.class::<Filtered>("AutoFilter", |class| {
        crate::common(class, |this| &this.place.excel, |this| this.place.excel.sheet_object(&this.place.book, this.place.id));
        class
            .get("Range As Range", |_, this| Ok(Object::new(this.place.range(vec![this.read(|filter| filter.range)?])).into()))
            .get("Filters As Filters", |_, this| Ok(Object::new(Filters(this.clone())).into()))
            .get("FilterMode As Boolean", |_, this| Ok(Value::Boolean(this.is_filtering()?)))
            .get("Sort As Sort", |_, this| Ok(sort_object(&this.place, this.table.map_or(SortOf::Filter, SortOf::Table)).into()))
            .method("ApplyFilter", |call, this| {
                let environment = crate::reference::environment_of(&this.place.excel, &this.place.book)?;
                this.place.excel.settled(call.machine, &this.place.book, |_| ())?;
                this.place.excel.change(&this.place.book, |workbook| {
                    match workbook.apply_filter(this.place.id, this.table, &environment) {
                        Err(EditError::NoData) => Ok(()),
                        other => other,
                    }
                })
            })
            .method("ShowAllData", |call, this| this.show_all(call));
    });
    library.class::<Filters>("Filters", |class| {
        fn filter(this: &Filters, column: u32) -> Value {
            Object::new(Filter { of: this.0.clone(), column }).into()
        }
        crate::common(class, |this| &this.0.place.excel, |this| Object::new(this.0.clone()));
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.0.read(|filter| filter.range.column_count())? as i32)))
            .get("Item(Index As Long) As Filter", |call, this| {
                let count = this.0.read(|filter| filter.range.column_count())?;
                Ok(filter(this, place_of(call, 0, count as usize, |_| String::new())? as u32))
            })
            .is_default()
            .items(|_, this| {
                let count = this.0.read(|filter| filter.range.column_count())?;
                Ok(listed((0..count).map(|column| filter(this, column)).collect()))
            });
    });
    library.class::<Filter>("Filter", |class| {
        crate::common(class, |this| &this.of.place.excel, |this| Object::new(this.of.clone()));
        class
            .get("On As Boolean", |_, this| Ok(Value::Boolean(this.criteria()?.is_some())))
            .get("Operator As XlAutoFilterOperator", |_, this| Ok(Value::Long(this.operator()?)))
            .get("Criteria1 As Variant", |_, this| this.criterion(0))
            .get("Criteria2 As Variant", |_, this| this.criterion(1))
            .get("Count As Long", |_, this| {
                Ok(Value::Long(match this.criteria()? {
                    Some(FilterCriteria::Values { values, blanks, .. }) => values.len() as i32 + i32::from(blanks),
                    Some(FilterCriteria::Custom { conditions, .. }) => conditions.len() as i32,
                    Some(_) => 1,
                    None => 0,
                }))
            });
    });
}
