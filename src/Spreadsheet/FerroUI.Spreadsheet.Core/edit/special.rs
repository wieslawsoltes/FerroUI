//! The cells of a kind, for Go To Special, and the value that a formula needs for a result.

use super::{Document, EditError, Entry, Result};
use crate::address::{CellRef, RangeRef};
use crate::calc::CalculationEnvironment;
use crate::store::ValueView;
use crate::value::CellValue;
use crate::workbook::Workbook;
use crate::worksheet::{SheetId, Worksheet};

/// What the values of cells are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueKinds {
    pub numbers: bool,
    pub texts: bool,
    pub booleans: bool,
    pub errors: bool,
}

impl ValueKinds {
    pub const ALL: Self = Self { numbers: true, texts: true, booleans: true, errors: true };

    const fn has(self, value: ValueView<'_>) -> bool {
        match value {
            ValueView::Empty => false,
            ValueView::Number(_) => self.numbers,
            ValueView::Text(_) => self.texts,
            ValueView::Boolean(_) => self.booleans,
            ValueView::Error(_) => self.errors,
        }
    }
}

/// The cells that Go To Special selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKind {
    Formulas(ValueKinds),
    Constants(ValueKinds),
    /// The cells without content among those that are used.
    Blanks,
    Comments,
    ConditionalFormats,
    Validations,
    /// The cells that are neither hidden nor filtered out.
    Visible,
}

/// Joins cells that are given row after row, into as few ranges as is easy.
#[derive(Default)]
struct Ranges {
    done: Vec<RangeRef>,
    /// The ranges that end in the last row.
    open: Vec<RangeRef>,
    /// The ranges of the row that is read.
    row: Vec<RangeRef>,
}

impl Ranges {
    fn add(&mut self, cell: CellRef) {
        match self.row.last_mut() {
            Some(last) if last.start.row == cell.row && last.end.column + 1 == cell.column => last.end.column = cell.column,
            Some(last) if last.start.row == cell.row => self.row.push(RangeRef::cell(cell)),
            _ => {
                self.end_row();
                self.row.push(RangeRef::cell(cell));
            }
        }
    }

    fn end_row(&mut self) {
        let open = std::mem::take(&mut self.open);
        for range in open {
            let same = |row: &RangeRef| {
                row.start.row == range.end.row + 1 && (row.start.column, row.end.column) == (range.start.column, range.end.column)
            };
            match self.row.iter().position(same) {
                Some(position) => {
                    let row = self.row.remove(position);
                    self.open.push(RangeRef { end: row.end, ..range });
                }
                None => self.done.push(range),
            }
        }
        self.open.append(&mut self.row);
    }

    fn finish(mut self) -> Vec<RangeRef> {
        self.end_row();
        self.done.append(&mut self.open);
        self.done.sort_by_key(|range| (range.start.row, range.start.column));
        self.done
    }
}

/// The lines from `first` to `last` that `is_hidden` does not hide, as pairs of a first and a last.
fn shown(first: u32, last: u32, spans: impl Iterator<Item = (u32, u32)>) -> Vec<(u32, u32)> {
    let (mut found, mut next) = (Vec::new(), first);
    for (start, end) in spans {
        if start > next {
            found.push((next, start - 1));
        }
        next = next.max(end + 1);
    }
    if next <= last {
        found.push((next, last));
    }
    found
}

fn visible(sheet: &Worksheet, range: RangeRef) -> Vec<RangeRef> {
    let hidden = |axis: &crate::worksheet::Axis, first, last| -> Vec<(u32, u32)> {
        axis.spans_in(first, last)
            .filter(|(_, _, entry)| entry.is_hidden)
            .map(|(from, to, _)| (from.max(first), to.min(last)))
            .collect()
    };
    let rows = shown(range.start.row, range.end.row, hidden(&sheet.rows, range.start.row, range.end.row).into_iter());
    let columns = hidden(&sheet.columns, range.start.column, range.end.column);
    let columns = shown(range.start.column, range.end.column, columns.into_iter());
    let pair = |&(top, bottom): &(u32, u32)| {
        let range = move |&(left, right): &(u32, u32)| RangeRef::new(CellRef::new(top, left), CellRef::new(bottom, right));
        columns.iter().map(range).collect::<Vec<_>>()
    };
    rows.iter().flat_map(pair).collect()
}

impl Workbook {
    /// The cells of a kind in some ranges, or on the whole worksheet where the selection is one
    /// cell.
    pub fn cells_like(&self, id: SheetId, selection: &[RangeRef], kind: CellKind) -> Vec<RangeRef> {
        let Some(sheet) = self.sheet(id) else {
            return Vec::new();
        };
        let used = sheet.cells.formatted_range();
        let is_all = matches!(selection, [range] if sheet.merge_at(range.start).unwrap_or(RangeRef::cell(range.start)) == *range || range.is_single_cell());
        let whole = [used.unwrap_or(RangeRef::cell(CellRef::new(0, 0)))];
        let areas = if is_all { &whole[..] } else { selection };
        let within = |ranges: &mut dyn Iterator<Item = RangeRef>| -> Vec<RangeRef> {
            if is_all {
                return ranges.collect();
            }
            ranges.flat_map(|range| areas.iter().filter_map(move |area| area.intersection(&range)).collect::<Vec<_>>()).collect()
        };
        match kind {
            CellKind::Comments => within(&mut sheet.comments.keys().map(|cell| RangeRef::cell(*cell))),
            CellKind::Validations => within(&mut sheet.validations.iter().flat_map(|rule| rule.ranges.iter().copied())),
            CellKind::ConditionalFormats => {
                let mut found = within(&mut sheet.conditional_formats.iter().flat_map(|format| format.ranges.iter().copied()));
                found.sort_by_key(|range| (range.start.row, range.start.column));
                found.dedup();
                found
            }
            CellKind::Visible => areas.iter().flat_map(|area| visible(sheet, *area)).collect(),
            CellKind::Blanks => {
                let mut found = Ranges::default();
                let Some(used) = sheet.cells.used_range() else {
                    return Vec::new();
                };
                for area in areas.iter().filter_map(|area| area.intersection(&used)) {
                    for row in area.start.row..=area.end.row {
                        for column in area.start.column..=area.end.column {
                            let cell = CellRef::new(row, column);
                            let view = sheet.cells.view(cell);
                            if view.value.is_empty() && view.formula.is_none() {
                                found.add(cell);
                            }
                        }
                    }
                }
                found.finish()
            }
            CellKind::Formulas(kinds) | CellKind::Constants(kinds) => {
                let is_formula = matches!(kind, CellKind::Formulas(_));
                let mut found = Ranges::default();
                for area in areas.iter().filter_map(|area| area.intersection(&used?)) {
                    sheet.cells.for_each_by_row(area, |cell, view| {
                        let of_formula = view.formula.is_some() || sheet.spill_at(cell).is_some();
                        if of_formula == is_formula && (kinds.has(view.value) || is_formula && kinds == ValueKinds::ALL) {
                            found.add(cell);
                        }
                    });
                }
                found.finish()
            }
        }
    }
}

/// What goal seeking found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    /// The value of the cell that was changed.
    pub value: f64,
    /// What the formula results in with it.
    pub result: f64,
    pub is_reached: bool,
}

impl Document {
    /// Looks for the number in `changing` with which the formula of `cell` results in `target`. The
    /// workbook is not changed.
    pub fn seek_goal(&self, sheet: SheetId, cell: CellRef, target: f64, changing: CellRef) -> Result<Goal> {
        /// How often the formula is calculated at most, as in Excel.
        const MOST_STEPS: u32 = 100;
        let worksheet = self.workbook().sheet(sheet).ok_or(EditError::NoData)?;
        if worksheet.cells.formula(cell).is_none() {
            return Err(EditError::Invalid("The cell must contain a formula."));
        }
        if worksheet.cells.formula(changing).is_some() {
            return Err(EditError::Invalid("The cell that changes must contain a value, not a formula."));
        }
        let begin = match worksheet.cells.value(changing) {
            CellValue::Number(number) => number,
            CellValue::Empty => 0.0,
            _ => return Err(EditError::Invalid("The cell that changes must contain a number.")),
        };
        let environment = CalculationEnvironment { now: self.environment.now, ..self.environment.clone() };
        let mut trial = Self::new(self.workbook().clone(), environment);
        trial.history_limit = 1;
        let limit = self.workbook().calculation.maximum_change.max(1e-9);
        let mut count = 0;
        let mut result_of = |value: f64| -> Option<f64> {
            count += 1;
            let text = value.to_string();
            let entry = Entry { text: &text, now: self.environment.now };
            trial.edit("Seek", |workbook| workbook.enter(sheet, &[RangeRef::cell(changing)], changing, entry)).ok()?;
            match trial.workbook().sheet(sheet)?.cells.value(cell) {
                CellValue::Number(number) => Some(number),
                _ => None,
            }
        };
        let Some(first) = result_of(begin) else {
            return Err(EditError::Invalid("The formula must result in a number."));
        };
        let mut best = Goal { value: begin, result: first, is_reached: (first - target).abs() <= limit };
        // The secant through the last two points, and a wider step where it does not help.
        let (mut older, mut newer) = ((begin, first), (begin, first));
        let mut step = if begin == 0.0 { 1.0 } else { begin.abs() * 0.01 };
        let mut bounds: Option<((f64, f64), (f64, f64))> = None;
        for _ in 1..MOST_STEPS {
            if best.is_reached {
                break;
            }
            let slope = (newer.1 - older.1) / (newer.0 - older.0);
            let mut next = newer.0 + (target - newer.1) / slope;
            if let Some((low, high)) = bounds {
                let (from, to) = (low.0.min(high.0), low.0.max(high.0));
                if !next.is_finite() || next <= from || next >= to {
                    next = from + (to - from) / 2.0;
                }
            } else if !next.is_finite() || next == newer.0 {
                next = newer.0 + step;
                step *= -1.7;
            }
            let Some(result) = result_of(next) else {
                // Back from where the formula has no number, half of the way.
                let back = f64::midpoint(newer.0, next);
                match result_of(back) {
                    Some(result) => {
                        older = newer;
                        newer = (back, result);
                        continue;
                    }
                    None => break,
                }
            };
            older = newer;
            newer = (next, result);
            if (older.1 - target).signum() != (newer.1 - target).signum() {
                bounds = Some((older, newer));
            } else if let Some((low, high)) = bounds {
                // The end on the same side moves.
                let is_low = (low.1 - target).signum() == (newer.1 - target).signum();
                bounds = Some(if is_low { (newer, high) } else { (low, newer) });
            }
            if (result - target).abs() < (best.result - target).abs() {
                best = Goal { value: next, result, is_reached: (result - target).abs() <= limit };
            }
        }
        Ok(best)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{cell, document, range};
    use super::*;

    fn found(document: &Document, selection: &str, kind: CellKind) -> Vec<String> {
        let workbook = document.workbook();
        workbook.cells_like(workbook.active_sheet, &[range(selection)], kind).iter().map(RangeRef::to_string).collect()
    }

    #[test]
    fn cells_of_a_kind_are_found() {
        let mut document =
            document(&[("A1", "1"), ("B1", "x"), ("A2", "2"), ("B2", "y"), ("A3", "=A1+A2"), ("C3", "=1/0"), ("D1", "TRUE")]);
        let numbers = ValueKinds { numbers: true, texts: false, booleans: false, errors: false };
        assert_eq!(found(&document, "A1", CellKind::Constants(ValueKinds::ALL)), ["A1:B2", "D1"]);
        assert_eq!(found(&document, "A1", CellKind::Constants(numbers)), ["A1:A2"]);
        assert_eq!(found(&document, "A1", CellKind::Formulas(ValueKinds::ALL)), ["A3", "C3"]);
        assert_eq!(found(&document, "A1", CellKind::Formulas(ValueKinds { errors: true, numbers: false, ..numbers })), ["C3"]);
        assert_eq!(found(&document, "A1:C3", CellKind::Blanks), ["C1:C2", "B3"]);
        let sheet = document.workbook().active_sheet;
        document.edit("Hide", |workbook| workbook.change_rows(sheet, 1, 1, |row| row.is_hidden = true)).unwrap();
        assert_eq!(found(&document, "A1:D3", CellKind::Visible), ["A1:D1", "A3:D3"]);
    }

    #[test]
    fn a_goal_is_found() {
        let document = document(&[("A1", "3"), ("B1", "=A1^2-A1"), ("C1", "0.01"), ("D1", "=PMT(C1/12,360,100000)")]);
        let sheet = document.workbook().active_sheet;
        let goal = document.seek_goal(sheet, cell("B1"), 20.0, cell("A1")).unwrap();
        assert!(goal.is_reached && (goal.value - 5.0).abs() < 0.001, "{goal:?}");
        let goal = document.seek_goal(sheet, cell("D1"), -600.0, cell("C1")).unwrap();
        assert!(goal.is_reached && (goal.value - 0.0600).abs() < 0.001, "{goal:?}");
        let goal = document.seek_goal(sheet, cell("B1"), -5.0, cell("A1")).unwrap();
        assert!(!goal.is_reached);
        assert!(document.seek_goal(sheet, cell("A1"), 1.0, cell("C1")).is_err());
    }
}
