//! Filling cells from their neighbours: series, copies and lists.

use super::cells::is_covered;
use super::{check_count, EditError, Result};
use crate::address::{CellRef, RangeRef};
use crate::calc::round_to_15_digits;
use crate::date::DateSystem;
use crate::store::{Cell, StyleId};
use crate::value::CellValue;
use crate::workbook::Workbook;
use crate::worksheet::{SheetId, Worksheet};
use std::sync::Arc;

/// Lists whose items follow each other, and begin again after the last.
pub const CUSTOM_LISTS: [&[&str]; 4] = [
    &["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
    &["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"],
    &["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    &["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
];

/// How cells continue those they are filled from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillMode {
    /// A series where the cells begin one, and else a copy.
    #[default]
    Auto,
    Copy,
    /// A single number counts up, too.
    Series,
    /// The formats alone.
    Formats,
    /// A series in the formats that the cells have.
    WithoutFormats,
    Days,
    Weekdays,
    Months,
    Years,
    /// Each number is the one before times a factor.
    Growth,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum DateUnit {
    Days,
    Weekdays,
    Months,
}

/// How a part of the source goes on.
#[derive(Clone, Debug)]
enum Pattern {
    Copy,
    /// A number at index 0 and the distance to the next.
    Linear {
        first: f64,
        step: f64,
    },
    Growth {
        first: f64,
        factor: f64,
    },
    Date {
        first: f64,
        step: f64,
        unit: DateUnit,
    },
    /// The text before and after a number, and how many digits it has at least.
    Numbered {
        before: Arc<str>,
        after: Arc<str>,
        digits: usize,
        first: f64,
        step: f64,
        kind: NumberedKind,
    },
    List {
        list: &'static [&'static str],
        first: i64,
        step: i64,
        case: Case,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum NumberedKind {
    Plain,
    /// `1st`, `2nd`.
    Ordinal,
    /// From 1 to 4, and then 1 again.
    Quarter,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Case {
    Title,
    Upper,
    Lower,
}

/// A part of the source whose cells are of the same kind.
#[derive(Clone, Debug)]
struct Segment {
    start: usize,
    length: usize,
    pattern: Pattern,
}

/// What a cell is for a series.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    Other,
    Number(f64),
    Date(f64),
    Time(f64),
    Numbered { before: Arc<str>, after: Arc<str>, digits: usize, number: f64, kind: NumberedKind },
    List { list: usize, at: i64, case: Case },
}

impl Item {
    fn is_like(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Numbered { before, after, kind, .. }, Self::Numbered { before: b, after: a, kind: k, .. }) => {
                before == b && after == a && kind == k
            }
            (Self::List { list, .. }, Self::List { list: other, .. }) => list == other,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }

    fn of_text(text: &str) -> Self {
        let trimmed = text.trim();
        for (list, items) in CUSTOM_LISTS.iter().enumerate() {
            if let Some(at) = items.iter().position(|item| item.eq_ignore_ascii_case(trimmed)) {
                let case = if trimmed.chars().all(char::is_uppercase) {
                    Case::Upper
                } else if trimmed.chars().all(char::is_lowercase) {
                    Case::Lower
                } else {
                    Case::Title
                };
                return Self::List { list, at: at as i64, case };
            }
        }
        // A number at the end counts, or else one at the beginning.
        let end = text.len() - text.bytes().rev().take_while(u8::is_ascii_digit).count();
        let (before, digits, after) = if end < text.len() {
            (&text[..end], &text[end..], "")
        } else {
            let begin = text.bytes().take_while(u8::is_ascii_digit).count();
            ("", &text[..begin], &text[begin..])
        };
        let Some(number) = digits.parse::<f64>().ok().filter(|_| digits.len() <= 15) else { return Self::Other };
        let is_quarter =
            matches!(before.trim().to_ascii_lowercase().as_str(), "q" | "qtr" | "quarter") && (1.0..=4.0).contains(&number);
        let is_ordinal = before.is_empty() && ordinal_suffix(number) == after.to_ascii_lowercase();
        let kind = match (is_quarter, is_ordinal) {
            (true, _) => NumberedKind::Quarter,
            (_, true) => NumberedKind::Ordinal,
            _ => NumberedKind::Plain,
        };
        let after = if is_ordinal { "" } else { after };
        // `1.5 m` has no number to count with at its beginning.
        if after.starts_with(['.', ',', ':', '/']) {
            return Self::Other;
        }
        let digits = if digits.starts_with('0') { digits.len() } else { 1 };
        Self::Numbered { before: before.into(), after: after.into(), digits, number, kind }
    }
}

fn ordinal_suffix(number: f64) -> &'static str {
    let number = number.abs() as u64;
    match (number % 10, number % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    }
}

/// The line through numbers at 0, 1, 2…: where it begins and its slope.
fn trend(numbers: &[f64]) -> (f64, f64) {
    let [first, rest @ ..] = numbers else { return (0.0, 0.0) };
    let Some(second) = rest.first() else { return (*first, 0.0) };
    let step = second - first;
    let scale = numbers.iter().fold(step.abs(), |scale, number| scale.max(number.abs()));
    if numbers.windows(2).all(|pair| ((pair[1] - pair[0]) - step).abs() <= scale * 1e-12) {
        return (*first, step);
    }
    let count = numbers.len() as f64;
    let middle = (count - 1.0) / 2.0;
    let mean = numbers.iter().sum::<f64>() / count;
    let (mut product, mut square) = (0.0, 0.0);
    for (at, number) in numbers.iter().enumerate() {
        let x = at as f64 - middle;
        product += x * (number - mean);
        square += x * x;
    }
    let slope = product / square;
    (mean - slope * middle, slope)
}

fn add_months(dates: DateSystem, day: f64, months: i64) -> Option<f64> {
    let date = dates.date(day.floor() as i64)?;
    let month = i64::from(date.month) - 1 + months;
    let year = i64::from(date.year) + month.div_euclid(12);
    let (year, month) = (i32::try_from(year).ok()?, month.rem_euclid(12) as i32 + 1);
    // The last day of a shorter month.
    let last = dates.day(year, month + 1, 1)? - dates.day(year, month, 1)?;
    let new = dates.day(year, month, (date.day as i64).min(last) as i32)?;
    Some(new as f64 + day.fract())
}

fn add_weekdays(day: f64, count: i64) -> f64 {
    let mut day = day;
    for _ in 0..count.abs() {
        day += count.signum() as f64;
        // Day 1 is a Sunday, as Excel counts.
        while matches!((day.floor() as i64).rem_euclid(7), 0 | 1) {
            day += count.signum() as f64;
        }
    }
    day
}

impl Pattern {
    fn new(items: &[Item], mode: FillMode, is_alone: bool, dates: DateSystem) -> Self {
        let numbers = || -> Vec<f64> {
            items
                .iter()
                .filter_map(|item| match item {
                    Item::Number(number) | Item::Date(number) | Item::Time(number) | Item::Numbered { number, .. } => {
                        Some(*number)
                    }
                    _ => None,
                })
                .collect()
        };
        let Some(first) = items.first() else { return Self::Copy };
        match first {
            Item::Number(number) => {
                if mode == FillMode::Growth {
                    let numbers = numbers();
                    if numbers.iter().any(|number| *number <= 0.0) {
                        return Self::Copy;
                    }
                    let (first, step) = trend(&numbers.iter().map(|number| number.ln()).collect::<Vec<_>>());
                    let ratio = numbers.get(1).map(|second| second / number);
                    let is_exact = |ratio: f64| numbers.windows(2).all(|pair| (pair[1] / pair[0] / ratio - 1.0).abs() < 1e-12);
                    return match ratio.filter(|ratio| is_exact(*ratio)) {
                        Some(factor) => Self::Growth { first: *number, factor },
                        None => Self::Growth { first: first.exp(), factor: step.exp() },
                    };
                }
                if items.len() == 1 {
                    return if is_alone && mode != FillMode::Series && mode != FillMode::Days {
                        Self::Copy
                    } else {
                        Self::Linear { first: *number, step: 1.0 }
                    };
                }
                let (first, step) = trend(&numbers());
                Self::Linear { first, step }
            }
            Item::Time(number) => {
                let (first, step) = if items.len() == 1 { (*number, 1.0 / 24.0) } else { trend(&numbers()) };
                Self::Linear { first, step }
            }
            Item::Date(number) => {
                let first = *number;
                let step = |default: f64| if items.len() == 1 { default } else { trend(&numbers()).1 };
                let months = |from: f64, to: f64| {
                    let (a, b) = (dates.date(from.floor() as i64)?, dates.date(to.floor() as i64)?);
                    let count = i64::from(b.year - a.year) * 12 + i64::from(b.month) - i64::from(a.month);
                    (count != 0 && add_months(dates, from, count) == Some(to)).then_some(count)
                };
                match mode {
                    FillMode::Weekdays => return Self::Date { first, step: 1.0, unit: DateUnit::Weekdays },
                    FillMode::Months => return Self::Date { first, step: 1.0, unit: DateUnit::Months },
                    FillMode::Years => return Self::Date { first, step: 12.0, unit: DateUnit::Months },
                    FillMode::Days => return Self::Date { first, step: step(1.0), unit: DateUnit::Days },
                    _ => {}
                }
                let numbers = numbers();
                if let Some(count) = numbers.get(1).and_then(|second| months(first, *second)) {
                    let is_steady = |(at, number): (usize, &f64)| add_months(dates, first, count * at as i64) == Some(*number);
                    if numbers.iter().enumerate().all(is_steady) {
                        return Self::Date { first, step: count as f64, unit: DateUnit::Months };
                    }
                }
                if items.len() == 1 {
                    return Self::Date { first, step: 1.0, unit: DateUnit::Days };
                }
                let (first, step) = trend(&numbers);
                Self::Date { first, step, unit: DateUnit::Days }
            }
            Item::Numbered { before, after, digits, number, kind } => {
                let (first, step) = if items.len() == 1 { (*number, 1.0) } else { trend(&numbers()) };
                Self::Numbered { before: before.clone(), after: after.clone(), digits: *digits, first, step, kind: *kind }
            }
            Item::List { list, at, case } => {
                let list = CUSTOM_LISTS[*list];
                let places: Vec<i64> =
                    items.iter().filter_map(|item| if let Item::List { at, .. } = item { Some(*at) } else { None }).collect();
                let count = list.len() as i64;
                let step = places.get(1).map_or(1, |second| (second - at).rem_euclid(count));
                let is_steady = places.windows(2).all(|pair| (pair[1] - pair[0]).rem_euclid(count) == step);
                if is_steady && step != 0 {
                    Self::List { list, first: *at, step, case: *case }
                } else {
                    Self::Copy
                }
            }
            Item::Other => Self::Copy,
        }
    }

    /// The value at an index, which is negative before the source; `None` for a copy.
    fn value(&self, index: i64, dates: DateSystem) -> Option<CellValue> {
        let at = index as f64;
        match self {
            Self::Copy => None,
            Self::Linear { first, step } => Some(CellValue::from(round_to_15_digits(first + step * at))),
            Self::Growth { first, factor } => Some(CellValue::from(round_to_15_digits(first * factor.powf(at)))),
            Self::Date { first, step, unit } => {
                let day = match unit {
                    DateUnit::Days => Some(round_to_15_digits(first + step * at)),
                    DateUnit::Weekdays => Some(add_weekdays(*first, index)),
                    DateUnit::Months => add_months(dates, *first, *step as i64 * index),
                };
                day.filter(|day| *day >= 0.0).map(CellValue::Number)
            }
            Self::Numbered { before, after, digits, first, step, kind } => {
                let number = (first + step * at).round();
                let text = match kind {
                    NumberedKind::Quarter => format!("{before}{}{after}", ((number as i64 - 1).rem_euclid(4)) + 1),
                    NumberedKind::Ordinal => format!("{}{}", number.abs(), ordinal_suffix(number)),
                    NumberedKind::Plain => format!("{before}{:0digits$}{after}", number.abs() as u64),
                };
                Some(CellValue::text(text))
            }
            Self::List { list, first, step, case } => {
                let item = list[(first + step * index).rem_euclid(list.len() as i64) as usize];
                Some(CellValue::text(match case {
                    Case::Title => item.to_owned(),
                    Case::Upper => item.to_uppercase(),
                    Case::Lower => item.to_lowercase(),
                }))
            }
        }
    }
}

impl Workbook {
    fn fill_item(&self, sheet: &Worksheet, cell: CellRef, content: &Cell) -> Item {
        if content.formula.is_some() {
            return Item::Other;
        }
        match &content.value {
            CellValue::Number(number) => {
                let format = self.styles.number_format(sheet.style(cell));
                match format.is_date() {
                    true if *number >= 1.0 => Item::Date(*number),
                    true => Item::Time(*number),
                    false => Item::Number(*number),
                }
            }
            CellValue::Text(text) => Item::of_text(text),
            _ => Item::Other,
        }
    }

    /// Fills `target`, which holds `source` at one of its edges, by going on with the cells of `source`.
    pub fn fill(&mut self, id: SheetId, source: RangeRef, target: RangeRef, mode: FillMode) -> Result {
        let is_down = target.start.column == source.start.column && target.end.column == source.end.column;
        let is_across = target.start.row == source.start.row && target.end.row == source.end.row;
        if !target.contains_range(&source) || !(is_down || is_across) {
            return Err(EditError::NoData);
        }
        for part in super::ranged::subtract(target, source) {
            self.editable(id, part)?;
        }
        let sheet = self.sheet(id).ok_or(EditError::NoData)?;
        let is_torn = |merge: &RangeRef, range: &RangeRef| merge.intersection(range).is_some_and(|common| common != *merge);
        if sheet.merges.iter().any(|merge| is_torn(merge, &source) || is_torn(merge, &target)) {
            return Err(EditError::Merged);
        }
        let dates = self.dates;
        let lanes = if is_down { source.column_count() } else { source.row_count() };
        let length = if is_down { source.row_count() } else { source.column_count() } as usize;
        let place = |lane: u32, at: i64| {
            if is_down {
                CellRef::new((i64::from(source.start.row) + at) as u32, source.start.column + lane)
            } else {
                CellRef::new(source.start.row + lane, (i64::from(source.start.column) + at) as u32)
            }
        };
        let (first, last) = if is_down {
            (i64::from(target.start.row) - i64::from(source.start.row), i64::from(target.end.row) - i64::from(source.start.row))
        } else {
            let start = i64::from(source.start.column);
            (i64::from(target.start.column) - start, i64::from(target.end.column) - start)
        };
        // A filter keeps its hidden rows as they are.
        let is_skipped = |cell: CellRef| is_down && sheet.is_filtered_out(cell.row);
        // Rows or columns without anything to fill with only lose what they have.
        let mut is_filled = vec![false; lanes as usize];
        sheet.cells.for_each_cell(source, |cell, _| {
            let lane = if is_down { cell.column - source.start.column } else { cell.row - source.start.row };
            is_filled[lane as usize] = true;
        });
        let filled = is_filled.iter().filter(|is_filled| **is_filled).count() as u64;
        check_count(filled * (last - first + 1) as u64)?;
        let mut changes: Vec<(CellRef, Option<Cell>, StyleId)> = Vec::new();
        for lane in 0..lanes {
            if !is_filled[lane as usize] {
                let whole = RangeRef { start: place(lane, first), end: place(lane, last) };
                sheet.cells.for_each_cell(whole, |cell, _| {
                    if !source.contains(cell) && !is_skipped(cell) {
                        changes.push((cell, (mode != FillMode::Formats).then(Cell::default), StyleId::default()));
                    }
                });
                continue;
            }
            let cells: Vec<Cell> = (0..length).map(|at| sheet.cells.cell(place(lane, at as i64))).collect();
            let segments = if matches!(mode, FillMode::Copy | FillMode::Formats) {
                vec![Segment { start: 0, length, pattern: Pattern::Copy }]
            } else {
                let items: Vec<Item> =
                    cells.iter().enumerate().map(|(at, cell)| self.fill_item(sheet, place(lane, at as i64), cell)).collect();
                let mut segments: Vec<Segment> = Vec::new();
                let mut start = 0;
                while start < length {
                    let same = items[start + 1..].iter().take_while(|item| item.is_like(&items[start])).count() + 1;
                    let pattern = Pattern::new(&items[start..start + same], mode, length == 1, dates);
                    segments.push(Segment { start, length: same, pattern });
                    start += same;
                }
                segments
            };
            for at in first..=last {
                if (0..length as i64).contains(&at) {
                    continue;
                }
                let cell = place(lane, at);
                if is_skipped(cell) {
                    continue;
                }
                let (cycle, offset) = (at.div_euclid(length as i64), at.rem_euclid(length as i64) as usize);
                let model = &cells[offset];
                let content = if mode == FillMode::Formats {
                    None
                } else {
                    let segment = segments.iter().rev().find(|segment| segment.start <= offset);
                    let value = segment.and_then(|segment| {
                        let index = cycle * segment.length as i64 + (offset - segment.start) as i64;
                        segment.pattern.value(index, dates)
                    });
                    Some(match value {
                        Some(value) => Cell { value, ..Cell::default() },
                        None => model.clone(),
                    })
                };
                changes.push((cell, content, model.style));
            }
        }
        let merges: Vec<RangeRef> = sheet.merges.iter().filter(|merge| source.contains_range(merge)).copied().collect();
        let sheet = self.sheet_mut(id).ok_or(EditError::NoData)?;
        for (cell, content, style) in changes {
            let style = if mode == FillMode::WithoutFormats { sheet.cells.style(cell) } else { style };
            match content {
                Some(content) => sheet.cells.set_cell(cell, Cell { style, ..content }),
                None => sheet.cells.set_style(cell, style),
            }
        }
        if mode != FillMode::WithoutFormats {
            for part in super::ranged::subtract(target, source) {
                Arc::make_mut(&mut sheet.merges).retain(|merge| !part.contains_range(merge));
            }
            for cycle in first.div_euclid(length as i64)..=last.div_euclid(length as i64) {
                let by = cycle * length as i64;
                let (rows, columns) = if is_down { (by, 0) } else { (0, by) };
                for merge in merges.iter().filter(|_| cycle != 0) {
                    let copy = crate::formula::shifted_range(*merge, rows, columns).filter(|copy| target.contains_range(copy));
                    Arc::make_mut(&mut sheet.merges).extend(copy);
                }
            }
        }
        Ok(())
    }

    /// Copies the cells at one edge of a range into the rest of it: Ctrl+D and Ctrl+R. A range of
    /// one row takes the row above it, and one of a column the column before it.
    pub fn fill_from_edge(&mut self, sheet: SheetId, range: RangeRef, direction: (i32, i32)) -> Result {
        let mut target = range;
        let source = match direction {
            (1, _) => {
                if range.row_count() == 1 {
                    target.start.row = range.start.row.checked_sub(1).ok_or(EditError::NoData)?;
                }
                RangeRef { end: CellRef::new(target.start.row, target.end.column), ..target }
            }
            (-1, _) => RangeRef { start: CellRef::new(target.end.row, target.start.column), ..target },
            (_, 1) => {
                if range.column_count() == 1 {
                    target.start.column = range.start.column.checked_sub(1).ok_or(EditError::NoData)?;
                }
                RangeRef { end: CellRef::new(target.end.row, target.start.column), ..target }
            }
            _ => RangeRef { start: CellRef::new(target.start.row, target.end.column), ..target },
        };
        self.fill(sheet, source, target, FillMode::Copy)
    }

    /// Fills each row or column of a range with a series from its first cell on, up to `stop`.
    pub fn fill_series(
        &mut self,
        id: SheetId,
        range: RangeRef,
        by_columns: bool,
        mode: FillMode,
        step: f64,
        stop: Option<f64>,
    ) -> Result {
        let dates = self.dates;
        let sheet = self.editable(id, range)?;
        let length = if by_columns { range.row_count() } else { range.column_count() };
        let mut firsts = Vec::new();
        let end = if by_columns {
            CellRef::new(range.start.row, range.end.column)
        } else {
            CellRef::new(range.end.row, range.start.column)
        };
        sheet.cells.for_each_cell(RangeRef { end, ..range }, |cell, content| {
            if matches!(content.value, CellValue::Number(_)) {
                firsts.push(if by_columns { cell.column - range.start.column } else { cell.row - range.start.row });
            }
        });
        check_count(firsts.len() as u64 * u64::from(length))?;
        for lane in firsts {
            let place = |at: u32| {
                if by_columns {
                    CellRef::new(range.start.row + at, range.start.column + lane)
                } else {
                    CellRef::new(range.start.row + lane, range.start.column + at)
                }
            };
            let CellValue::Number(first) = sheet.cells.value(place(0)) else { continue };
            let style = sheet.cells.style(place(0));
            let pattern = match mode {
                FillMode::Growth => Pattern::Growth { first, factor: step },
                FillMode::Months => Pattern::Date { first, step, unit: DateUnit::Months },
                FillMode::Years => Pattern::Date { first, step: step * 12.0, unit: DateUnit::Months },
                FillMode::Weekdays => Pattern::Date { first, step, unit: DateUnit::Weekdays },
                _ => Pattern::Linear { first, step },
            };
            for at in 1..length {
                let index = if mode == FillMode::Weekdays { i64::from(at) * step as i64 } else { i64::from(at) };
                let Some(value) = pattern.value(index, dates) else { break };
                let CellValue::Number(number) = value else { break };
                let is_past = |stop: f64| if number >= first { number > stop } else { number < stop };
                if stop.is_some_and(is_past) {
                    break;
                }
                let cell = place(at);
                if !is_covered(sheet, cell) {
                    sheet.cells.set_cell(cell, Cell { value, style, ..Cell::default() });
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    fn filled(entries: &[(&str, &str)], source: &str, target: &str, mode: FillMode) -> Vec<String> {
        let mut document = document(entries);
        let sheet = document.workbook().active_sheet;
        document.edit("", |workbook| workbook.fill(sheet, range(source), range(target), mode)).unwrap();
        shown_all(&document, target)
    }

    #[test]
    fn numbers_go_on_as_a_series() {
        assert_eq!(filled(&[("A1", "5")], "A1", "A1:A3", FillMode::Auto), ["5", "5", "5"]);
        assert_eq!(filled(&[("A1", "5")], "A1", "A1:A3", FillMode::Series), ["5", "6", "7"]);
        assert_eq!(filled(&[("A1", "0.1"), ("A2", "0.2")], "A1:A2", "A1:A4", FillMode::Auto), ["0.1", "0.2", "0.3", "0.4"]);
        assert_eq!(filled(&[("A1", "1"), ("A2", "3"), ("A3", "4")], "A1:A3", "A1:A4", FillMode::Auto)[3], "5.666666667");
        assert_eq!(filled(&[("C1", "1"), ("D1", "3")], "C1:D1", "A1:D1", FillMode::Auto), ["-3", "-1", "1", "3"]);
        assert_eq!(filled(&[("A1", "2"), ("A2", "6")], "A1:A2", "A1:A4", FillMode::Growth), ["2", "6", "18", "54"]);
        assert_eq!(filled(&[("A1", "1"), ("A2", "2")], "A1:A2", "A1:A4", FillMode::Copy), ["1", "2", "1", "2"]);
    }

    #[test]
    fn dates_go_on_by_days_months_and_years() {
        let day = |text: &str, mode| filled(&[("A1", text)], "A1", "A1:A3", mode);
        assert_eq!(day("1/30/2026", FillMode::Auto), ["1/30/2026", "1/31/2026", "2/1/2026"]);
        assert_eq!(day("1/31/2026", FillMode::Months), ["1/31/2026", "2/28/2026", "3/31/2026"]);
        assert_eq!(day("2/29/2024", FillMode::Years), ["2/29/2024", "2/28/2025", "2/28/2026"]);
        // A Friday.
        assert_eq!(day("1/2/2026", FillMode::Weekdays), ["1/2/2026", "1/5/2026", "1/6/2026"]);
        let months = filled(&[("A1", "1/31/2026"), ("A2", "2/28/2026")], "A1:A2", "A1:A4", FillMode::Auto);
        assert_eq!(months, ["1/31/2026", "2/28/2026", "3/31/2026", "4/30/2026"]);
        assert_eq!(day("9:00", FillMode::Auto), ["9:00", "10:00", "11:00"]);
    }

    #[test]
    fn texts_with_numbers_and_lists_go_on() {
        let text = |text: &str| filled(&[("A1", text)], "A1", "A1:A3", FillMode::Auto);
        assert_eq!(text("Item 9"), ["Item 9", "Item 10", "Item 11"]);
        assert_eq!(text("A007"), ["A007", "A008", "A009"]);
        assert_eq!(text("Q3"), ["Q3", "Q4", "Q1"]);
        assert_eq!(text("1st"), ["1st", "2nd", "3rd"]);
        assert_eq!(text("2 apples"), ["2 apples", "3 apples", "4 apples"]);
        assert_eq!(text("NOV"), ["NOV", "DEC", "JAN"]);
        assert_eq!(text("plain"), ["plain", "plain", "plain"]);
        let days = filled(&[("A1", "Mon"), ("A2", "Wed")], "A1:A2", "A1:A4", FillMode::Auto);
        assert_eq!(days, ["Mon", "Wed", "Fri", "Sun"]);
        let both = filled(&[("A1", "Item 1"), ("B1", "x")], "A1:B1", "A1:B2", FillMode::Auto);
        assert_eq!(both, ["Item 1", "x", "Item 2", "x"]);
    }

    #[test]
    fn formulas_and_formats_are_copied() {
        let mut document = document(&[("A1", "1"), ("A2", "2"), ("A3", "3"), ("B1", "=A1*2"), ("D1", "7%")]);
        let sheet = document.workbook().active_sheet;
        document.edit("", |workbook| workbook.fill(sheet, range("B1"), range("B1:B3"), FillMode::Auto)).unwrap();
        assert_eq!(shown_all(&document, "B1:B3"), ["2", "4", "6"]);
        document.edit("", |workbook| workbook.fill(sheet, range("D1"), range("D1:D2"), FillMode::Formats)).unwrap();
        type_in(&mut document, "D2", "9").unwrap();
        assert_eq!(shown(&document, "D2"), "9%");
        document.edit("", |workbook| workbook.fill_from_edge(sheet, range("B4"), (1, 0))).unwrap();
        assert_eq!(typed(&document, "B4"), "=A4*2");
    }

    #[test]
    fn a_series_stops_at_its_end() {
        let mut document = document(&[("A1", "1")]);
        let sheet = document.workbook().active_sheet;
        document
            .edit("", |workbook| workbook.fill_series(sheet, range("A1:A9"), true, FillMode::Growth, 2.0, Some(10.0)))
            .unwrap();
        assert_eq!(shown_all(&document, "A1:A6"), ["1", "2", "4", "8", "", ""]);
    }
}
