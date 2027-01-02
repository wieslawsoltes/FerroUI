//! Advanced filters: lists whose rows are chosen by a range of criteria, in place or as a copy.

use super::{EditError, Result};
use crate::address::{CellRef, RangeRef};
use crate::calc::{fitting_rows, AreaRef, CalculationEnvironment, Key};
use crate::store::Cell;
use crate::workbook::{Workbook, WorkbookError, FILTER_CRITERIA, FILTER_TARGET};
use crate::worksheet::SheetId;
use rustc_hash::FxHashSet;

/// What an advanced filter does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdvancedFilter {
    /// With the row of the headers.
    pub list: AreaRef,
    /// Headers with conditions below them. Those in a row all have to be met, and one row is enough.
    /// Without criteria every row fits.
    pub criteria: Option<AreaRef>,
    /// Where the rows that fit are copied to. Headers in the first row choose the columns; an empty
    /// cell gets all of them. `None` hides the other rows of the list.
    pub target: Option<RangeRef>,
    /// Of rows that are the same only the first one is kept.
    pub only_unique: bool,
}

impl Workbook {
    /// Filters a list on a worksheet by a range of criteria. Returns the cells that were written, or
    /// the list when it was filtered in place.
    pub fn advanced_filter(
        &mut self,
        id: SheetId,
        filter: &AdvancedFilter,
        environment: &CalculationEnvironment,
    ) -> Result<RangeRef> {
        let source = self.sheet(filter.list.sheet).ok_or(WorkbookError::UnknownSheet)?;
        let used = source.cells.used_range_in(filter.list.range).ok_or(EditError::NoData)?;
        let list = RangeRef { end: CellRef::new(used.end.row, filter.list.range.end.column), ..filter.list.range };
        if list.row_count() < 2 {
            return Err(EditError::NoData);
        }
        let area = AreaRef { sheet: filter.list.sheet, range: list };
        let mut rows = match filter.criteria {
            Some(criteria) => fitting_rows(self, environment, area, criteria)
                .map_err(|_| EditError::Invalid("The criteria range is not valid."))?,
            None => (1..list.row_count()).collect(),
        };
        match filter.target {
            None if filter.list.sheet != id => {
                Err(EditError::Invalid("You can only filter a list in place on the active sheet."))
            }
            None => {
                self.allowed(id, |protection| protection.auto_filter)?;
                if filter.only_unique {
                    self.keep_unique(area, &mut rows, &(0..list.column_count()).collect::<Vec<_>>());
                }
                // The buttons of another filter would say something else.
                if self.sheet(id).is_some_and(|sheet| sheet.auto_filter.is_some()) {
                    self.toggle_filter(id, list)?;
                }
                self.clear_advanced_filter(id)?;
                let mut is_shown = vec![false; list.row_count() as usize - 1];
                rows.iter().for_each(|row| is_shown[*row as usize - 1] = true);
                self.show_rows(id, list.start.row + 1, &is_shown)?;
                if let Some(sheet) = self.sheet_mut(id) {
                    sheet.filtered_list = Some(list);
                }
                self.name_filter(id, filter)?;
                Ok(list)
            }
            Some(target) => {
                let written = self.copy_rows(id, area, target, &mut rows, filter.only_unique)?;
                self.name_filter(id, filter)?;
                Ok(written)
            }
        }
    }

    /// Keeps the criteria and the target for the next time, where the file has them, too.
    fn name_filter(&mut self, id: SheetId, filter: &AdvancedFilter) -> Result {
        if let Some(criteria) = filter.criteria.filter(|criteria| criteria.sheet == id) {
            self.set_sheet_name(id, FILTER_CRITERIA, &[criteria.range])?;
        }
        if let Some(target) = filter.target {
            self.set_sheet_name(
                id,
                FILTER_TARGET,
                &[RangeRef { end: CellRef::new(target.start.row, target.end.column), ..target }],
            )?;
        }
        Ok(())
    }

    fn keep_unique(&self, list: AreaRef, rows: &mut Vec<u32>, columns: &[u32]) {
        let Some(sheet) = self.sheet(list.sheet) else { return };
        let mut known = FxHashSet::default();
        rows.retain(|row| {
            let at = |column: &u32| CellRef::new(list.range.start.row + row, list.range.start.column + column);
            known.insert(columns.iter().map(|column| Key::from(&sheet.cells.value(at(column)))).collect::<Vec<Key>>())
        });
    }

    fn copy_rows(
        &mut self,
        id: SheetId,
        list: AreaRef,
        target: RangeRef,
        rows: &mut Vec<u32>,
        only_unique: bool,
    ) -> Result<RangeRef> {
        let header = |workbook: &Self, sheet: SheetId, cell: CellRef| {
            let text = workbook.sheet(sheet).map(|_| workbook.shown_text(sheet, cell)).unwrap_or_default();
            text.trim().to_lowercase()
        };
        let all = (list.range.start.column..=list.range.end.column)
            .map(|column| header(self, list.sheet, CellRef::new(list.range.start.row, column)));
        let all: Vec<String> = all.collect();
        let first = target.start;
        let wanted: Vec<String> =
            (target.start.column..=target.end.column).map(|column| header(self, id, CellRef::new(first.row, column))).collect();
        let is_empty = wanted.iter().all(String::is_empty);
        let columns: Vec<u32> = if is_empty {
            (0..list.range.column_count()).collect()
        } else {
            let find = |name: &String| all.iter().position(|known| known == name).map(|at| at as u32);
            wanted.iter().map(find).collect::<Option<_>>().ok_or(EditError::Invalid(
                "The copy to range has a missing or invalid field name. Its first row has to be empty or to have names of the list.",
            ))?
        };
        if only_unique {
            self.keep_unique(list, rows, &columns);
        }
        super::check_count(rows.len() as u64 * columns.len() as u64)?;
        // The results of an earlier time go as far as there is something.
        let width = columns.len() as u32;
        let mut end = first.offset(rows.len() as i64, i64::from(width) - 1).ok_or(EditError::OutOfSpace)?;
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        let below =
            RangeRef::new(CellRef::new(first.row + 1, first.column), CellRef::new(end.row.max(first.row + 1), end.column));
        let old = (first.row + 1..crate::address::MAX_ROWS)
            .take_while(|row| {
                sheet
                    .cells
                    .used_range_in(RangeRef::new(CellRef::new(*row, first.column), CellRef::new(*row, end.column)))
                    .is_some()
            })
            .last();
        end.row = end.row.max(old.unwrap_or(0));
        let written = RangeRef::new(first, CellRef::new(first.row + rows.len() as u32, end.column));
        let cleared = RangeRef { end: CellRef::new(end.row.max(below.start.row), end.column), ..below };
        let source = AreaRef { sheet: id, range: RangeRef::new(first, end) };
        if source.sheet == list.sheet && source.range.intersection(&list.range).is_some() {
            return Err(EditError::Overlap);
        }
        // Values are copied with their formats, and the formulas stay where they are.
        let from = self.sheet(list.sheet).ok_or(WorkbookError::UnknownSheet)?;
        let read = |row: u32, column: u32| {
            let cell = from.cells.cell(CellRef::new(list.range.start.row + row, list.range.start.column + column));
            Cell { formula: None, ..cell }
        };
        let headers = if is_empty { vec![0] } else { Vec::new() };
        let copied: Vec<(u32, Vec<Cell>)> = headers
            .iter()
            .map(|row| (first.row, *row))
            .chain((first.row + 1..).zip(rows.iter().copied()))
            .map(|(row, source)| (row, columns.iter().map(|column| read(source, *column)).collect()))
            .collect();
        let sheet = self.editable(id, RangeRef::new(first, end))?;
        if sheet.merges.iter().any(|merge| merge.intersection(&RangeRef::new(first, end)).is_some()) {
            return Err(EditError::Merged);
        }
        sheet.cells.clear(cleared);
        for (row, cells) in copied {
            for (column, cell) in (first.column..).zip(cells) {
                sheet.cells.set_cell(CellRef::new(row, column), cell);
            }
        }
        Ok(written)
    }

    /// Shows the rows that an advanced filter hides.
    pub fn clear_advanced_filter(&mut self, id: SheetId) -> Result {
        let Some(list) = self.sheet(id).and_then(|sheet| sheet.filtered_list) else {
            return Ok(());
        };
        self.show_rows(id, list.start.row + 1, &vec![true; list.row_count().saturating_sub(1) as usize])?;
        if let Some(sheet) = self.sheet_mut(id) {
            sheet.filtered_list = None;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{document, range, shown_all};
    use super::*;
    use crate::edit::Document;

    const CELLS: [(&str, &str); 24] = [
        ("A1", "Name"),
        ("B1", "City"),
        ("C1", "Pay"),
        ("A2", "Ann"),
        ("B2", "Rome"),
        ("C2", "10"),
        ("A3", "Bob"),
        ("B3", "Oslo"),
        ("C3", "20"),
        ("A4", "Anton"),
        ("B4", "Oslo"),
        ("C4", "=C3+10"),
        ("A5", "Ann"),
        ("B5", "Rome"),
        ("C5", "10"),
        ("E1", "Name"),
        ("F1", "Pay"),
        ("E2", "an"),
        ("F2", ">5"),
        ("E3", "bob"),
        // A condition of its own, for the first row of the list.
        ("H1", "Big"),
        ("H2", "=C2>AVERAGE($C$2:$C$5)"),
        ("J1", "Pay"),
        ("K1", "name"),
    ];

    fn hidden(document: &Document) -> Vec<u32> {
        let sheet = document.workbook().active().unwrap();
        (0..8).filter(|row| sheet.rows.get(*row).is_hidden).collect()
    }

    #[test]
    fn a_list_is_filtered_in_place() {
        let mut document = document(&CELLS);
        let sheet = document.workbook().active_sheet;
        let environment = document.environment.clone();
        let area = |text: &str| AreaRef { sheet, range: range(text) };
        let mut filter = AdvancedFilter { list: area("A1:C9"), criteria: Some(area("E1:F2")), target: None, only_unique: false };
        document.edit("", |book| book.advanced_filter(sheet, &filter, &environment)).unwrap();
        assert_eq!(hidden(&document), [2]);
        assert_eq!(document.workbook().active().unwrap().filtered_list, Some(range("A1:C5")));
        // Any row of criteria is enough, and the same rows are there once.
        (filter.criteria, filter.only_unique) = (Some(area("E1:F3")), true);
        document.edit("", |book| book.advanced_filter(sheet, &filter, &environment)).unwrap();
        assert_eq!(hidden(&document), [4]);
        filter.criteria = Some(area("H1:H2"));
        document.edit("", |book| book.advanced_filter(sheet, &filter, &environment)).unwrap();
        assert_eq!(hidden(&document), [1, 4]);
        document.edit("", |book| book.clear_filter(sheet, None, &environment)).unwrap();
        assert!(hidden(&document).is_empty() && document.workbook().active().unwrap().filtered_list.is_none());
    }

    #[test]
    fn rows_are_copied_to_another_place() {
        let mut document = document(&CELLS);
        let sheet = document.workbook().active_sheet;
        let environment = document.environment.clone();
        let area = |text: &str| AreaRef { sheet, range: range(text) };
        let mut filter = AdvancedFilter {
            list: area("A1:C5"),
            criteria: Some(area("E1:E2")),
            target: Some(range("J1:K1")),
            only_unique: false,
        };
        let written = document.edit("", |book| book.advanced_filter(sheet, &filter, &environment)).unwrap();
        assert_eq!(written, range("J1:K4"));
        assert_eq!(shown_all(&document, "J1:K5"), ["Pay", "name", "10", "Ann", "30", "Anton", "10", "Ann", "", ""]);
        // The next time there are less of them.
        filter.only_unique = true;
        document.edit("", |book| book.advanced_filter(sheet, &filter, &environment)).unwrap();
        assert_eq!(shown_all(&document, "J2:K4"), ["10", "Ann", "30", "Anton", "", ""]);
        // An empty place gets everything, with the headers.
        (filter.criteria, filter.target) = (None, Some(range("M1")));
        let written = document.edit("", |book| book.advanced_filter(sheet, &filter, &environment)).unwrap();
        assert_eq!(written, range("M1:O4"));
        assert_eq!(shown_all(&document, "M1:O2"), ["Name", "City", "Pay", "Ann", "Rome", "10"]);
        filter.target = Some(range("B3"));
        assert!(document.edit("", |book| book.advanced_filter(sheet, &filter, &environment)).is_err());
        filter.target = Some(range("E1:F1"));
        filter.list = area("B1:C5");
        assert!(document.edit("", |book| book.advanced_filter(sheet, &filter, &environment)).is_err(), "a name is not there");
    }
}
