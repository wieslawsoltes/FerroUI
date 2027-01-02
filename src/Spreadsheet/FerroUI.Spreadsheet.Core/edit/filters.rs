//! Filters: which rows a list hides, and what its menus offer.

use super::{EditError, Result};
use crate::address::{CellRef, RangeRef};
use crate::calc::{CalculationEnvironment, Criteria, Pattern};
use crate::conditional::Looks;
use crate::date::DateSystem;
use crate::filter::{AutoFilter, DateGroup, FilterColumn, FilterCondition, FilterCriteria};
use crate::validation::ComparisonOperator;
use crate::value::CellValue;
use crate::workbook::{Workbook, WorkbookError};
use crate::worksheet::{SheetId, Worksheet};
use std::sync::Arc;

/// A date in the list of a filter: a year with its months and days.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DateItem {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

/// What the cells of a column have, for the list of its menu.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilterItems {
    /// The texts that are shown, in order, and whether they stay visible.
    pub values: Vec<(Arc<str>, bool)>,
    /// The latest first.
    pub dates: Vec<(DateItem, bool)>,
    /// Whether there are empty cells, and whether they stay visible.
    pub blanks: Option<bool>,
    /// Most cells are numbers, dates or texts: it decides which conditions the menu offers.
    pub is_mostly_numbers: bool,
    pub is_mostly_dates: bool,
}

/// The most items that a list shows, as in Excel.
const MOST_ITEMS: usize = 10_000;

/// A condition on a column that is ready to be tested.
enum Test<'a> {
    Values { values: rustc_hash::FxHashSet<String>, dates: &'a [DateGroup], blanks: bool },
    Custom { tests: Vec<CustomTest>, all: bool },
    AtLeast(f64),
    AtMost(f64),
    Above(f64),
    Below(f64),
    Between(f64, f64),
    Months { first: u32, last: u32 },
    Color { color: Option<u32>, is_font: bool },
    Icon(Option<crate::conditional::Icon>),
    Nothing,
}

enum CustomTest {
    /// A comparison of numbers, or of texts where the value is one.
    Criteria(Criteria),
    Text {
        pattern: Pattern,
        is_negated: bool,
    },
    Blank {
        is_negated: bool,
    },
}

impl CustomTest {
    fn new(condition: &FilterCondition, dates: DateSystem) -> Self {
        let text = condition.value.trim();
        let is_equality = matches!(condition.operator, ComparisonOperator::Equal | ComparisonOperator::NotEqual);
        let is_negated = condition.operator == ComparisonOperator::NotEqual;
        if is_equality && text.is_empty() {
            return Self::Blank { is_negated };
        }
        let number = crate::input::parse_number(text, dates, 2000);
        if is_equality && (number.is_none() || Pattern::has_wildcards(text)) {
            return Self::Text { pattern: Pattern::new(text), is_negated };
        }
        let sign = match condition.operator {
            ComparisonOperator::NotEqual => "<>",
            ComparisonOperator::GreaterThan => ">",
            ComparisonOperator::LessThan => "<",
            ComparisonOperator::GreaterThanOrEqual => ">=",
            ComparisonOperator::LessThanOrEqual => "<=",
            _ => "=",
        };
        Self::Criteria(Criteria::new(&CellValue::text(format!("{sign}{text}")), dates))
    }
}

impl Workbook {
    /// The filter of the worksheet or of one of its tables.
    pub fn filter(&self, id: SheetId, table: Option<u32>) -> Option<&AutoFilter> {
        let sheet = self.sheet(id)?;
        match table {
            None => sheet.auto_filter.as_deref(),
            Some(number) => sheet.tables.iter().find(|table| table.id == number)?.filter.as_ref(),
        }
    }

    fn filter_mut(&mut self, id: SheetId, table: Option<u32>) -> Option<&mut AutoFilter> {
        let sheet = self.sheet_mut(id)?;
        match table {
            None => sheet.auto_filter.as_mut().map(Arc::make_mut),
            Some(number) => Arc::make_mut(&mut sheet.tables).iter_mut().find(|table| table.id == number)?.filter.as_mut(),
        }
    }

    /// Gives a range the buttons of a filter, or takes them away where there are some. A single
    /// cell stands for the cells around it.
    pub fn toggle_filter(&mut self, id: SheetId, range: RangeRef) -> Result {
        let sheet = self.allowed(id, |protection| protection.auto_filter)?;
        if let Some(number) = sheet.table_at(range.start).map(|table| table.id) {
            let environment = CalculationEnvironment::default();
            self.clear_filter(id, Some(number), &environment)?;
            let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
            let table = Arc::make_mut(&mut sheet.tables).iter_mut().find(|table| table.id == number);
            let Some(table) = table.filter(|table| table.has_header) else {
                return Err(EditError::NoData);
            };
            table.filter = if table.filter.is_some() {
                None
            } else {
                let mut range = table.range;
                range.end.row -= u32::from(table.has_totals);
                Some(AutoFilter::new(range))
            };
            return Ok(());
        }
        if sheet.auto_filter.is_some() || sheet.filtered_list.is_some() {
            self.clear_filter(id, None, &CalculationEnvironment::default())?;
            if let Some(sheet) = self.sheet_mut(id) {
                sheet.auto_filter = None;
            }
            return Ok(());
        }
        let range = if range.is_single_cell() { sheet.region_at(range.start) } else { range };
        let used = sheet.cells.used_range_in(range).ok_or(EditError::NoData)?;
        let range = RangeRef { start: range.start, end: CellRef::new(used.end.row, range.end.column.min(used.end.column)) };
        if sheet.tables.iter().any(|table| table.range.intersection(&range).is_some()) {
            return Err(EditError::Overlap);
        }
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        sheet.auto_filter = Some(Arc::new(AutoFilter::new(range)));
        Ok(())
    }

    /// Filters a list by a column, which is counted from its first one. `None` shows all again.
    pub fn set_filter(
        &mut self,
        id: SheetId,
        table: Option<u32>,
        column: u32,
        criteria: Option<FilterCriteria>,
        environment: &CalculationEnvironment,
    ) -> Result {
        self.allowed(id, |protection| protection.auto_filter)?;
        let filter = self.filter_mut(id, table).ok_or(EditError::NoData)?;
        filter.columns.retain(|known| known.column != column || !known.show_button);
        if let Some(known) = filter.columns.iter_mut().find(|known| known.column == column) {
            known.criteria = criteria;
        } else if criteria.is_some() {
            filter.columns.push(FilterColumn { column, criteria, show_button: true });
            filter.columns.sort_by_key(|column| column.column);
        }
        self.apply_filter(id, table, environment)
    }

    /// Shows the button of a column, or takes it away while its criteria stay.
    pub fn show_filter_button(&mut self, id: SheetId, table: Option<u32>, column: u32, is_shown: bool) -> Result {
        let filter = self.filter_mut(id, table).ok_or(EditError::NoData)?;
        if let Some(known) = filter.columns.iter_mut().find(|known| known.column == column) {
            known.show_button = is_shown;
        } else if !is_shown {
            filter.columns.push(FilterColumn { column, criteria: None, show_button: false });
            filter.columns.sort_by_key(|column| column.column);
        }
        Ok(())
    }

    /// Shows all rows of a list.
    pub fn clear_filter(&mut self, id: SheetId, table: Option<u32>, environment: &CalculationEnvironment) -> Result {
        self.allowed(id, |protection| protection.auto_filter)?;
        if table.is_none() {
            self.clear_advanced_filter(id)?;
        }
        let filter = self.filter_mut(id, table).ok_or(EditError::NoData);
        let Ok(filter) = filter else { return Ok(()) };
        filter.sort = None;
        if filter.columns.iter().all(|column| column.criteria.is_none()) {
            return Ok(());
        }
        filter.columns.iter_mut().for_each(|column| column.criteria = None);
        filter.columns.retain(|column| !column.show_button);
        self.apply_filter(id, table, environment)
    }

    /// Hides the rows of a list that do not meet its conditions, and shows the others.
    pub fn apply_filter(&mut self, id: SheetId, table: Option<u32>, environment: &CalculationEnvironment) -> Result {
        let filter = self.filter(id, table).ok_or(EditError::NoData)?.clone();
        let first = filter.range.start.row + 1;
        let last = filter.range.end.row;
        if first > last {
            return Ok(());
        }
        let mut is_shown = vec![true; (last - first + 1) as usize];
        let mut limits = Vec::new();
        for column in &filter.columns {
            let Some(criteria) = &column.criteria else {
                continue;
            };
            let at = filter.range.start.column + column.column;
            let cells = RangeRef::new(CellRef::new(first, at), CellRef::new(last, at));
            let (test, limit) = self.test(id, criteria, cells, environment);
            limits.push((column.column, limit));
            self.apply_test(id, &test, cells, environment, &mut is_shown);
        }
        if let Some(filter) = self.filter_mut(id, table) {
            for (column, limit) in limits {
                let criteria = filter.columns.iter_mut().find(|known| known.column == column);
                match criteria.and_then(|column| column.criteria.as_mut()) {
                    Some(FilterCriteria::Top { limit: known, .. }) => *known = limit.map(|limit| limit.0),
                    Some(FilterCriteria::Dynamic { value, maximum, .. }) => {
                        (*value, *maximum) = (limit.map(|limit| limit.0), limit.and_then(|limit| limit.1));
                    }
                    _ => {}
                }
            }
        }
        self.show_rows(id, first, &is_shown)
    }

    /// Shows or hides rows, from `first` on.
    pub(super) fn show_rows(&mut self, id: SheetId, first: u32, is_shown: &[bool]) -> Result {
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        let rows = Arc::make_mut(&mut sheet.rows);
        let mut begin = 0;
        while begin < is_shown.len() {
            let end =
                is_shown[begin..].iter().position(|shown| *shown != is_shown[begin]).map_or(is_shown.len(), |at| begin + at);
            let is_hidden = !is_shown[begin];
            rows.change(first + begin as u32, first + end as u32 - 1, |entry| entry.is_hidden = is_hidden);
            begin = end;
        }
        Ok(())
    }

    /// Takes the rows away whose cells do not meet a condition. `rows` has one place for each cell.
    pub(super) fn leave_rows(
        &self,
        id: SheetId,
        criteria: &FilterCriteria,
        cells: RangeRef,
        environment: &CalculationEnvironment,
        rows: &mut [bool],
    ) {
        let (test, _) = self.test(id, criteria, cells, environment);
        self.apply_test(id, &test, cells, environment, rows);
    }

    fn apply_test(
        &self,
        id: SheetId,
        test: &Test<'_>,
        cells: RangeRef,
        environment: &CalculationEnvironment,
        is_shown: &mut [bool],
    ) {
        let Some(sheet) = self.sheet(id) else { return };
        let looks = matches!(test, Test::Color { .. } | Test::Icon(_)).then(|| Looks::new(self, environment, id));
        for (at, shown) in is_shown.iter_mut().enumerate() {
            if *shown {
                let cell = CellRef::new(cells.start.row + at as u32, cells.start.column);
                *shown = self.passes(sheet, id, test, cell, looks.as_ref());
            }
        }
    }

    fn passes(&self, sheet: &Worksheet, id: SheetId, test: &Test<'_>, cell: CellRef, looks: Option<&Looks<'_>>) -> bool {
        let value = sheet.cells.value(cell);
        let number = if let CellValue::Number(number) = value { Some(number) } else { None };
        let is = |check: &dyn Fn(f64) -> bool| number.is_some_and(check);
        match test {
            Test::Nothing => false,
            Test::AtLeast(limit) => is(&|number| number >= *limit),
            Test::AtMost(limit) => is(&|number| number <= *limit),
            Test::Above(limit) => is(&|number| number > *limit),
            Test::Below(limit) => is(&|number| number < *limit),
            Test::Between(first, last) => is(&|number| number >= *first && number < *last),
            Test::Months { first, last } => {
                is(&|number| self.dates.date(number.floor() as i64).is_some_and(|date| (*first..=*last).contains(&date.month)))
            }
            Test::Values { values, dates, blanks } => {
                if matches!(value, CellValue::Empty) || value.as_text().is_some_and(|text| text.trim().is_empty()) {
                    return *blanks;
                }
                if let Some(number) =
                    number.filter(|_| !dates.is_empty() && self.styles.number_format(sheet.style(cell)).is_date())
                {
                    if dates.iter().any(|group| is_in_group(number, group, self.dates)) {
                        return true;
                    }
                }
                values.contains(&self.shown_text(id, cell).trim().to_lowercase())
            }
            Test::Custom { tests, all } => {
                let passes = |test: &CustomTest| match test {
                    CustomTest::Criteria(criteria) => criteria.matches(&value),
                    CustomTest::Blank { is_negated } => {
                        let is_blank = matches!(value, CellValue::Empty) || value.as_text() == Some("");
                        is_blank != *is_negated
                    }
                    CustomTest::Text { pattern, is_negated } => pattern.matches(&self.shown_text(id, cell)) != *is_negated,
                };
                if *all {
                    tests.iter().all(passes)
                } else {
                    tests.iter().any(passes)
                }
            }
            Test::Color { color, is_font } => {
                let look = looks.map(|looks| looks.at(cell)).unwrap_or_default();
                let style = sheet.style(cell);
                let own = if *is_font {
                    self.palette.resolve(look.style.font_color.unwrap_or(self.styles.get(style).font.color))
                } else {
                    look.fill_color(&self.palette).or_else(|| self.fill_color(style))
                };
                own == *color
            }
            Test::Icon(icon) => looks.is_some_and(|looks| looks.at(cell).icon == *icon),
        }
    }

    /// The test of a condition, and the values a file keeps for it.
    fn test<'a>(
        &self,
        id: SheetId,
        criteria: &'a FilterCriteria,
        cells: RangeRef,
        environment: &CalculationEnvironment,
    ) -> (Test<'a>, Option<(f64, Option<f64>)>) {
        let numbers = || {
            let mut numbers = Vec::new();
            if let Some(sheet) = self.sheet(id) {
                let _ = sheet.cells.for_each_number(cells, |number| numbers.push(number));
            }
            numbers
        };
        match criteria {
            FilterCriteria::Values { values, dates, blanks } => {
                let values = values.iter().map(|value| value.trim().to_lowercase()).collect();
                (Test::Values { values, dates, blanks: *blanks }, None)
            }
            FilterCriteria::Custom { conditions, all } => {
                let tests = conditions.iter().map(|condition| CustomTest::new(condition, self.dates)).collect();
                (Test::Custom { tests, all: *all }, None)
            }
            FilterCriteria::Top { count, is_percent, is_bottom, .. } => {
                let mut numbers = numbers();
                numbers.sort_by(|a, b| if *is_bottom { a.total_cmp(b) } else { b.total_cmp(a) });
                let count = if *is_percent { (numbers.len() as f64 * count / 100.0).floor().max(1.0) } else { *count };
                let Some(limit) = numbers.get((count.max(1.0) as usize - 1).min(numbers.len().saturating_sub(1))) else {
                    return (Test::Nothing, None);
                };
                (if *is_bottom { Test::AtMost(*limit) } else { Test::AtLeast(*limit) }, Some((*limit, None)))
            }
            FilterCriteria::Dynamic { name, .. } => {
                if matches!(&**name, "aboveAverage" | "belowAverage") {
                    let numbers = numbers();
                    if numbers.is_empty() {
                        return (Test::Nothing, None);
                    }
                    let average = numbers.iter().sum::<f64>() / numbers.len() as f64;
                    let test = if &**name == "aboveAverage" { Test::Above(average) } else { Test::Below(average) };
                    return (test, Some((average, None)));
                }
                if let Some(quarter) = name.strip_prefix('Q').and_then(|number| number.parse::<u32>().ok()) {
                    return (Test::Months { first: quarter * 3 - 2, last: quarter * 3 }, None);
                }
                if let Some(month) = name.strip_prefix('M').and_then(|number| number.parse::<u32>().ok()) {
                    return (Test::Months { first: month, last: month }, None);
                }
                match period(name, environment.now.floor() as i64, self.dates) {
                    Some((first, last)) => {
                        let (first, last) = (first as f64, last as f64);
                        (Test::Between(first, last), Some((first, Some(last))))
                    }
                    None => (Test::Nothing, None),
                }
            }
            FilterCriteria::Color { color, is_font } => {
                (Test::Color { color: self.palette.resolve(*color), is_font: *is_font }, None)
            }
            FilterCriteria::Icon(icon) => (Test::Icon(*icon), None),
        }
    }

    /// What the list of a column offers. Rows that other columns hide are not in it.
    pub fn filter_items(
        &self,
        id: SheetId,
        table: Option<u32>,
        column: u32,
        environment: &CalculationEnvironment,
    ) -> FilterItems {
        let mut items = FilterItems::default();
        let (Some(filter), Some(sheet)) = (self.filter(id, table), self.sheet(id)) else {
            return items;
        };
        let (first, last) = (filter.range.start.row + 1, filter.range.end.row);
        if first > last {
            return items;
        }
        let mut is_shown = vec![true; (last - first + 1) as usize];
        let column_range = |column: u32| {
            let at = filter.range.start.column + column;
            RangeRef::new(CellRef::new(first, at), CellRef::new(last, at))
        };
        for other in filter.columns.iter().filter(|other| other.column != column) {
            if let Some(criteria) = &other.criteria {
                let cells = column_range(other.column);
                let (test, _) = self.test(id, criteria, cells, environment);
                self.apply_test(id, &test, cells, environment, &mut is_shown);
            }
        }
        let own = filter.columns.iter().find(|known| known.column == column).and_then(|column| column.criteria.as_ref());
        let cells = column_range(column);
        let test = own.map(|criteria| self.test(id, criteria, cells, environment).0);
        let looks = matches!(test, Some(Test::Color { .. } | Test::Icon(_))).then(|| Looks::new(self, environment, id));
        let mut values = rustc_hash::FxHashMap::<String, (Arc<str>, CellValue, bool)>::default();
        let mut dates = std::collections::BTreeMap::<DateItem, bool>::new();
        let (mut number_count, mut date_count, mut count) = (0, 0, 0);
        for (at, _) in is_shown.iter().enumerate().filter(|(_, shown)| **shown) {
            let cell = CellRef::new(first + at as u32, cells.start.column);
            let value = sheet.cells.value(cell);
            let passes = || test.as_ref().is_none_or(|test| self.passes(sheet, id, test, cell, looks.as_ref()));
            if matches!(value, CellValue::Empty) || value.as_text().is_some_and(|text| text.trim().is_empty()) {
                if items.blanks.is_none() {
                    items.blanks = Some(passes());
                }
                continue;
            }
            count += 1;
            if let CellValue::Number(number) = value {
                number_count += 1;
                let is_date = self.styles.number_format(sheet.style(cell)).is_date() && number >= 1.0;
                if let Some(date) = self.dates.date(number.floor() as i64).filter(|_| is_date) {
                    date_count += 1;
                    let item = DateItem { year: date.year, month: date.month, day: date.day };
                    dates.entry(item).or_insert_with(passes);
                    continue;
                }
            }
            let text = self.shown_text(id, cell);
            let key = text.trim().to_lowercase();
            if values.len() < MOST_ITEMS || values.contains_key(&key) {
                values.entry(key).or_insert_with(|| (text.trim().into(), value, passes()));
            }
        }
        let mut values: Vec<_> = values.into_values().collect();
        values.sort_by(|(_, a, _), (_, b, _)| crate::calc::compare(a, b));
        items.values = values.into_iter().map(|(text, _, shown)| (text, shown)).collect();
        items.dates = dates.into_iter().rev().collect();
        items.is_mostly_dates = date_count * 2 > count;
        items.is_mostly_numbers = number_count * 2 > count && !items.is_mostly_dates;
        items
    }
}

fn is_in_group(number: f64, group: &DateGroup, dates: DateSystem) -> bool {
    let Some(date) = dates.date(number.floor() as i64) else {
        return false;
    };
    let seconds = (number.fract() * 86_400.0).round() as u32;
    let is = |part: Option<u32>, own: u32| part.is_none_or(|part| part == own);
    date.year == group.year
        && is(group.month, date.month)
        && is(group.day, date.day)
        && is(group.hour, seconds / 3600)
        && is(group.minute, seconds / 60 % 60)
        && is(group.second, seconds % 60)
}

/// The first day of a period around `today`, and the day after its last.
pub(crate) fn period(name: &str, today: i64, dates: DateSystem) -> Option<(i64, i64)> {
    let date = dates.date(today)?;
    let (year, month) = (date.year, date.month as i32);
    // A week begins on Sunday; day 1 is one.
    let week = today - (today - 1).rem_euclid(7);
    let months = |first: i32, count: i32| Some((dates.day(year, first, 1)?, dates.day(year, first + count, 1)?));
    let quarter = (month - 1) / 3 * 3 + 1;
    match name {
        "today" => Some((today, today + 1)),
        "yesterday" => Some((today - 1, today)),
        "tomorrow" => Some((today + 1, today + 2)),
        "last7Days" => Some((today - 6, today + 1)),
        "thisWeek" => Some((week, week + 7)),
        "lastWeek" => Some((week - 7, week)),
        "nextWeek" => Some((week + 7, week + 14)),
        "thisMonth" => months(month, 1),
        "lastMonth" => months(month - 1, 1),
        "nextMonth" => months(month + 1, 1),
        "thisQuarter" => months(quarter, 3),
        "lastQuarter" => months(quarter - 3, 3),
        "nextQuarter" => months(quarter + 3, 3),
        "thisYear" => months(1, 12),
        "lastYear" => months(-11, 12),
        "nextYear" => months(13, 12),
        "yearToDate" => Some((dates.day(year, 1, 1)?, today + 1)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::super::Document;
    use super::*;

    fn list() -> Document {
        let mut document = document(&[
            ("A1", "Name"),
            ("B1", "Count"),
            ("C1", "Day"),
            ("A2", "Ann"),
            ("B2", "10"),
            ("C2", "1/5/2026"),
            ("A3", "Bob"),
            ("B3", "20"),
            ("C3", "2/5/2026"),
            ("A4", "ann"),
            ("B4", "30"),
            ("C4", "1/5/2025"),
            ("B5", "40"),
            ("C5", "1/1/2026"),
        ]);
        let sheet = document.workbook().active_sheet;
        document.edit("", |workbook| workbook.toggle_filter(sheet, range("B3"))).unwrap();
        document
    }

    fn rows(document: &mut Document, column: u32, criteria: Option<FilterCriteria>) -> Vec<u32> {
        let sheet = document.workbook().active_sheet;
        let environment = CalculationEnvironment { now: 46_027.5, ..Default::default() };
        document.edit("", |workbook| workbook.set_filter(sheet, None, column, criteria, &environment)).unwrap();
        let sheet = document.workbook().sheet(sheet).unwrap();
        (1..5).filter(|row| !sheet.rows.get(*row).is_hidden).map(|row| row + 1).collect()
    }

    fn condition(operator: ComparisonOperator, value: &str) -> FilterCondition {
        FilterCondition { operator, value: value.into() }
    }

    #[test]
    fn conditions_hide_rows() {
        let mut document = list();
        assert_eq!(document.workbook().active().unwrap().auto_filter.as_ref().unwrap().range, range("A1:C5"));
        let values = |values: &[&str], blanks| {
            let values = values.iter().map(|text| Arc::from(*text)).collect();
            Some(FilterCriteria::Values { values, dates: Vec::new(), blanks })
        };
        assert_eq!(rows(&mut document, 0, values(&["Ann"], false)), [2, 4]);
        assert_eq!(rows(&mut document, 0, values(&["Bob"], true)), [3, 5]);
        let custom = |conditions, all| Some(FilterCriteria::Custom { conditions, all });
        assert_eq!(rows(&mut document, 0, custom(vec![condition(ComparisonOperator::Equal, "*n*")], true)), [2, 4]);
        assert_eq!(rows(&mut document, 0, custom(vec![condition(ComparisonOperator::NotEqual, "ann")], true)), [3, 5]);
        assert_eq!(rows(&mut document, 0, None), [2, 3, 4, 5]);
        let between =
            vec![condition(ComparisonOperator::GreaterThan, "10"), condition(ComparisonOperator::LessThanOrEqual, "30")];
        assert_eq!(rows(&mut document, 1, custom(between, true)), [3, 4]);
        let top = FilterCriteria::Top { count: 1.0, is_percent: false, is_bottom: false, limit: None };
        assert_eq!(rows(&mut document, 1, Some(top)), [5]);
        let above = FilterCriteria::Dynamic { name: "belowAverage".into(), value: None, maximum: None };
        assert_eq!(rows(&mut document, 1, Some(above)), [2, 3]);
        // Both columns count.
        assert_eq!(rows(&mut document, 0, values(&["ann"], false)), [2]);
    }

    #[test]
    fn dates_are_filtered_by_periods() {
        let mut document = list();
        let dynamic = |name: &str| Some(FilterCriteria::Dynamic { name: name.into(), value: None, maximum: None });
        // Today is January 5, 2026, a Monday.
        assert_eq!(rows(&mut document, 2, dynamic("today")), [2]);
        assert_eq!(rows(&mut document, 2, dynamic("thisMonth")), [2, 5]);
        assert_eq!(rows(&mut document, 2, dynamic("nextMonth")), [3]);
        assert_eq!(rows(&mut document, 2, dynamic("lastYear")), [4]);
        assert_eq!(rows(&mut document, 2, dynamic("lastWeek")), [5]);
        assert_eq!(rows(&mut document, 2, dynamic("Q1")), [2, 3, 4, 5]);
        let january = DateGroup { year: 2026, month: Some(1), ..Default::default() };
        let dates = FilterCriteria::Values { values: Vec::new(), dates: vec![january], blanks: false };
        assert_eq!(rows(&mut document, 2, Some(dates)), [2, 5]);
    }

    #[test]
    fn a_menu_lists_what_cells_have() {
        let mut document = list();
        let sheet = document.workbook().active_sheet;
        let environment = CalculationEnvironment::default();
        let names = document.workbook().filter_items(sheet, None, 0, &environment);
        assert_eq!(names.values, [("Ann".into(), true), ("Bob".into(), true)]);
        assert_eq!(names.blanks, Some(true));
        let days = document.workbook().filter_items(sheet, None, 2, &environment);
        assert_eq!(days.dates.len(), 4);
        assert!(days.is_mostly_dates);
        rows(&mut document, 0, Some(FilterCriteria::Values { values: vec!["Bob".into()], dates: Vec::new(), blanks: false }));
        let names = document.workbook().filter_items(sheet, None, 0, &environment);
        assert_eq!((names.values, names.blanks), (vec![("Ann".into(), false), ("Bob".into(), true)], Some(false)));
        let counts = document.workbook().filter_items(sheet, None, 1, &environment);
        assert_eq!(counts.values, [("20".into(), true)]);
    }

    #[test]
    fn hidden_rows_are_left_alone() {
        let mut document = list();
        let sheet = document.workbook().active_sheet;
        rows(&mut document, 0, Some(FilterCriteria::Values { values: vec!["Ann".into()], dates: Vec::new(), blanks: false }));
        document.edit("", |workbook| workbook.fill_from_edge(sheet, range("B2:B5"), (1, 0))).unwrap();
        assert_eq!(shown_all(&document, "B2:B5"), ["10", "20", "10", "40"]);
        let clip = super::super::Clip::new(document.workbook(), sheet, &[range("A2:A5")], false).unwrap();
        assert_eq!(clip.text(), "Ann\r\nann\r\n");
        document.edit("", |workbook| workbook.paste(sheet, range("F2"), &clip, Default::default())).unwrap();
        assert_eq!(shown_all(&document, "F2:F4"), ["Ann", "ann", ""]);
    }
}
