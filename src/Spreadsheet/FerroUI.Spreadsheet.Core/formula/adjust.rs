//! Keeps references pointing at the right cells when a formula is copied and when rows and columns
//! are inserted or deleted.

use super::expression::{Area, CellPart, Expression, Reference, LIMITS};
use crate::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::value::ErrorKind;

/// Rows or columns that are inserted or deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureChange {
    /// `count` rows are inserted above the row `at`.
    InsertRows { at: u32, count: u32 },
    DeleteRows { at: u32, count: u32 },
    InsertColumns { at: u32, count: u32 },
    DeleteColumns { at: u32, count: u32 },
}

/// A part moved with its formula: it wraps around the edge of the worksheet, as in Excel.
fn moved(part: CellPart, by: i64, limit: u32) -> CellPart {
    if part.is_absolute {
        return part;
    }
    CellPart { index: (i64::from(part.index) + by).rem_euclid(i64::from(limit)) as u32, ..part }
}

/// The first and last of a span after cells were inserted; `None` where it leaves the worksheet.
fn after_insert(first: u32, last: u32, at: u32, count: u32, limit: u32) -> Option<(u32, u32)> {
    // A span over the whole length stays as it is.
    if first == 0 && last == limit - 1 {
        return Some((first, last));
    }
    let shifted = |index: u32| if index >= at { index.saturating_add(count) } else { index };
    let first = shifted(first);
    (first < limit).then(|| (first, shifted(last).min(limit - 1)))
}

/// The first and last of a span after cells were deleted; `None` where nothing is left of it.
fn after_delete(first: u32, last: u32, at: u32, count: u32, limit: u32) -> Option<(u32, u32)> {
    if first == 0 && last == limit - 1 {
        return Some((first, last));
    }
    let end = at.saturating_add(count);
    if first >= at && last < end {
        return None;
    }
    let new_first = if first < at { first } else if first < end { at } else { first - count };
    let new_last = if last < at { last } else if last < end { at - 1 } else { last - count };
    Some((new_first, new_last))
}

/// Applies a change of a span to two parts, whichever of them comes first.
fn change_parts(a: CellPart, b: CellPart, change: impl FnOnce(u32, u32) -> Option<(u32, u32)>) -> Option<(CellPart, CellPart)> {
    let (first, last) = change(a.index.min(b.index), a.index.max(b.index))?;
    let (new_a, new_b) = if a.index <= b.index { (first, last) } else { (last, first) };
    Some((CellPart { index: new_a, ..a }, CellPart { index: new_b, ..b }))
}

impl StructureChange {
    /// Where a range is after the change; `None` where all of it was deleted or pushed out.
    pub fn apply_to_range(self, range: RangeRef) -> Option<RangeRef> {
        let (mut rows, mut columns) = ((range.start.row, range.end.row), (range.start.column, range.end.column));
        match self {
            Self::InsertRows { at, count } => rows = after_insert(rows.0, rows.1, at, count, MAX_ROWS)?,
            Self::DeleteRows { at, count } => rows = after_delete(rows.0, rows.1, at, count, MAX_ROWS)?,
            Self::InsertColumns { at, count } => columns = after_insert(columns.0, columns.1, at, count, MAX_COLUMNS)?,
            Self::DeleteColumns { at, count } => columns = after_delete(columns.0, columns.1, at, count, MAX_COLUMNS)?,
        }
        Some(RangeRef::new(CellRef::new(rows.0, columns.0), CellRef::new(rows.1, columns.1)))
    }

    /// Changes ranges; `false` where none is left.
    pub(crate) fn apply_to_ranges(self, ranges: &mut Vec<RangeRef>) -> bool {
        ranges.retain_mut(|range| self.apply_to_range(*range).map(|moved| *range = moved).is_some());
        !ranges.is_empty()
    }

    /// The rows after the change, and the columns.
    fn apply(self, area: Area) -> Option<Area> {
        let rows = |a, b| match self {
            Self::InsertRows { at, count } => change_parts(a, b, |a, b| after_insert(a, b, at, count, MAX_ROWS)),
            Self::DeleteRows { at, count } => change_parts(a, b, |a, b| after_delete(a, b, at, count, MAX_ROWS)),
            _ => Some((a, b)),
        };
        let columns = |a, b| match self {
            Self::InsertColumns { at, count } => change_parts(a, b, |a, b| after_insert(a, b, at, count, MAX_COLUMNS)),
            Self::DeleteColumns { at, count } => change_parts(a, b, |a, b| after_delete(a, b, at, count, MAX_COLUMNS)),
            _ => Some((a, b)),
        };
        Some(match area {
            Area::Cell { row, column } => Area::Cell { row: rows(row, row)?.0, column: columns(column, column)?.0 },
            Area::Range { first, last } => {
                let (first_row, last_row) = rows(first.0, last.0)?;
                let (first_column, last_column) = columns(first.1, last.1)?;
                Area::Range { first: (first_row, first_column), last: (last_row, last_column) }
            }
            Area::Rows(first, last) => rows(first, last).map(|(first, last)| Area::Rows(first, last))?,
            Area::Columns(first, last) => columns(first, last).map(|(first, last)| Area::Columns(first, last))?,
        })
    }
}

/// An area moved with its formula.
fn moved_area(area: &Area, rows: i64, columns: i64) -> Area {
    let (row_limit, column_limit) = LIMITS;
    let row = |part| moved(part, rows, row_limit);
    let column = |part| moved(part, columns, column_limit);
    match *area {
        Area::Cell { row: r, column: c } => Area::Cell { row: row(r), column: column(c) },
        Area::Range { first, last } => {
            Area::Range { first: (row(first.0), column(first.1)), last: (row(last.0), column(last.1)) }
        }
        Area::Rows(first, last) => Area::Rows(row(first), row(last)),
        Area::Columns(first, last) => Area::Columns(column(first), column(last)),
    }
}

impl Expression {
    /// Whether this is what `source` reads `rows` below and `columns` right of its own cell. It
    /// tells without a copy of the formula.
    pub fn is_copy_of(&self, source: &Self, rows: i64, columns: i64) -> bool {
        let both = |a: &[Self], b: &[Self]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.is_copy_of(b, rows, columns));
        match (self, source) {
            (Self::Reference(a), Self::Reference(b)) => a.area == moved_area(&b.area, rows, columns) && a.sheet == b.sheet,
            (Self::Binary(a, a_left, a_right), Self::Binary(b, b_left, b_right)) => {
                a == b && a_left.is_copy_of(b_left, rows, columns) && a_right.is_copy_of(b_right, rows, columns)
            }
            (Self::Unary(a, a_inner), Self::Unary(b, b_inner)) => a == b && a_inner.is_copy_of(b_inner, rows, columns),
            (Self::Spill(a), Self::Spill(b))
            | (Self::Percent(a), Self::Percent(b))
            | (Self::Parentheses(a), Self::Parentheses(b)) => a.is_copy_of(b, rows, columns),
            (Self::Call { name: a, arguments: a_list }, Self::Call { name: b, arguments: b_list }) => a == b && both(a_list, b_list),
            (Self::Invoke { function: a, arguments: a_list }, Self::Invoke { function: b, arguments: b_list }) => {
                a.is_copy_of(b, rows, columns) && both(a_list, b_list)
            }
            (a, b) => a == b,
        }
    }

    /// The formula as it reads in a cell that is `rows` below and `columns` right of its own, where
    /// it was copied to.
    pub fn copied_by(&self, rows: i64, columns: i64) -> Self {
        self.map_references(&mut |reference| {
            Self::Reference(Reference { sheet: reference.sheet.clone(), area: moved_area(&reference.area, rows, columns) })
        })
    }

    /// The formula after a change of a worksheet. `is_changed` says whether a reference is to that
    /// worksheet. A reference to deleted cells becomes `#REF!`.
    pub fn after_change(&self, change: StructureChange, mut is_changed: impl FnMut(&Reference) -> bool) -> Self {
        self.map_references(&mut |reference| {
            if !is_changed(reference) {
                return Self::Reference(reference.clone());
            }
            match change.apply(reference.area) {
                Some(area) => Self::Reference(Reference { sheet: reference.sheet.clone(), area }),
                None => Self::Error(ErrorKind::Reference),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse_formula;
    use super::*;

    #[test]
    fn a_copy_moves_relative_parts() {
        let copied = |formula: &str, rows, columns| parse_formula(formula).unwrap().copied_by(rows, columns).to_string();
        assert_eq!(copied("A1+$A1+A$1+$A$1", 2, 1), "B3+$A3+B$1+$A$1");
        assert_eq!(copied("SUM(A1:$B$9)", 1, 1), "SUM(B2:$B$9)");
        assert_eq!(copied("A:B", 5, 1), "B:C");
        assert_eq!(copied("2:$3", 5, 1), "7:$3");
        assert_eq!(copied("A1", -1, 0), "A1048576");
        assert_eq!(copied("Other!A1", 1, 0), "Other!A2");
    }

    #[test]
    fn references_follow_inserted_and_deleted_cells() {
        let after = |formula: &str, change| parse_formula(formula).unwrap().after_change(change, |_| true).to_string();
        let insert = StructureChange::InsertRows { at: 2, count: 2 };
        assert_eq!(after("A2+A3+$A$3", insert), "A2+A5+$A$5");
        assert_eq!(after("SUM(A1:A5)", insert), "SUM(A1:A7)");
        assert_eq!(after("SUM(A3:A5)", insert), "SUM(A5:A7)");
        assert_eq!(after("SUM(A5:A1)", insert), "SUM(A7:A1)");
        assert_eq!(after("A:A", insert), "A:A");
        assert_eq!(after("A1048576", insert), "#REF!");
        let delete = StructureChange::DeleteRows { at: 2, count: 2 };
        assert_eq!(after("A2+A3+A5", delete), "A2+#REF!+A3");
        assert_eq!(after("SUM(A1:A5)", delete), "SUM(A1:A3)");
        assert_eq!(after("SUM(A3:A5)", delete), "SUM(A3:A3)");
        assert_eq!(after("SUM(A1:A4)", delete), "SUM(A1:A2)");
        assert_eq!(after("SUM(A3:A4)", delete), "SUM(#REF!)");
        assert_eq!(after("3:4", delete), "#REF!");
        let columns = StructureChange::DeleteColumns { at: 0, count: 1 };
        assert_eq!(after("A1+B1", columns), "#REF!+A1");
        assert_eq!(after("SUM(A1:C1)", columns), "SUM(A1:B1)");
        assert_eq!(after("5:5", columns), "5:5");
        assert_eq!(after("B:C", StructureChange::InsertColumns { at: 2, count: 1 }), "B:D");
    }

    #[test]
    fn only_references_to_the_changed_sheet_follow() {
        let formula = parse_formula("A5+Other!A5").unwrap();
        let change = StructureChange::InsertRows { at: 0, count: 1 };
        assert_eq!(formula.after_change(change, |reference| reference.sheet.is_none()).to_string(), "A6+Other!A5");
    }
}
