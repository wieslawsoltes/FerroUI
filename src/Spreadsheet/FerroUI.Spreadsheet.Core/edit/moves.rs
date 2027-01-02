//! Cells that go to another place with everything on them: cut and paste, and cells that make room
//! for others.

use super::ranged::{add, cut_out, part_of, Ranged};
use super::{EditError, Result};
use crate::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::drawing::Anchor;
use crate::filter::Table;
use crate::formula::{band, shifted_range, Relocation, StructureChange};
use crate::store::StyleId;
use crate::workbook::{Workbook, WorkbookError};
use crate::worksheet::{Comment, Hyperlink, SheetId, Worksheet};
use std::sync::Arc;

/// Where other cells go when cells are inserted, or come from when they are deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    /// The cells below move.
    Vertical,
    /// The cells to the right move.
    Horizontal,
    /// The whole rows.
    Rows,
    /// The whole columns.
    Columns,
}

impl Workbook {
    /// Inserts cells at a range. They look like those above them or to their left.
    pub fn insert_cells(&mut self, sheet: SheetId, range: RangeRef, shift: Shift) -> Result {
        let (range, relocation) = self.relocation(sheet, range, shift, true)?;
        self.shift_cells(sheet, range, relocation)
    }

    /// Deletes the cells of a range. Others take their place.
    pub fn delete_cells(&mut self, sheet: SheetId, range: RangeRef, shift: Shift) -> Result {
        let (range, relocation) = self.relocation(sheet, range, shift, false)?;
        self.shift_cells(sheet, range, relocation)
    }

    fn relocation(
        &self,
        sheet: SheetId,
        mut range: RangeRef,
        shift: Shift,
        is_insertion: bool,
    ) -> Result<(RangeRef, Relocation)> {
        let is_rows = match shift {
            Shift::Rows => true,
            Shift::Vertical => !range.is_whole_columns(),
            Shift::Horizontal => range.is_whole_rows(),
            Shift::Columns => false,
        };
        let (at, count) = if is_rows { (range.start.row, range.row_count()) } else { (range.start.column, range.column_count()) };
        let change = match (is_rows, is_insertion) {
            (true, true) => StructureChange::InsertRows { at, count },
            (true, false) => StructureChange::DeleteRows { at, count },
            (false, true) => StructureChange::InsertColumns { at, count },
            (false, false) => StructureChange::DeleteColumns { at, count },
        };
        let is_whole = matches!(shift, Shift::Rows | Shift::Columns)
            || if is_rows { range.is_whole_rows() } else { range.is_whole_columns() };
        let worksheet = self.allowed(sheet, |protection| match change {
            StructureChange::InsertRows { .. } => is_whole && protection.insert_rows,
            StructureChange::DeleteRows { .. } => is_whole && protection.delete_rows,
            StructureChange::InsertColumns { .. } => is_whole && protection.insert_columns,
            StructureChange::DeleteColumns { .. } => is_whole && protection.delete_columns,
        })?;
        if is_whole {
            let whole = if is_rows { RangeRef::rows(at, range.end.row) } else { RangeRef::columns(at, range.end.column) };
            return Ok((whole, Relocation::Structure(change)));
        }
        // Inside of a table, all its columns or rows make room.
        if let Some(table) = worksheet.tables.iter().find(|table| table.range.contains_range(&range)) {
            if is_rows {
                (range.start.column, range.end.column) = (table.range.start.column, table.range.end.column);
            } else {
                (range.start.row, range.end.row) = (table.range.start.row, table.range.end.row);
            }
        }
        let (first, last) = if is_rows { (range.start.column, range.end.column) } else { (range.start.row, range.end.row) };
        Ok((range, Relocation::Band { change, first, last }))
    }

    fn shift_cells(&mut self, id: SheetId, range: RangeRef, relocation: Relocation) -> Result {
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        let (change, lane) = match relocation {
            Relocation::Structure(change) => (change, RangeRef::ALL),
            Relocation::Band { change, first, last } => (change, band(change, first, last)),
            Relocation::Block { .. } => return Err(EditError::NoData),
        };
        // A table cannot lose its headers alone.
        if let StructureChange::DeleteRows { .. } = change {
            let loses_header = |table: &Table| {
                table.has_header
                    && range.contains(table.range.start)
                    && range.end.row < table.range.end.row
                    && range.intersection(&table.range).is_some()
            };
            if sheet.tables.iter().any(loses_header) {
                return Err(EditError::Invalid("This would delete the header row of a table, which is not allowed."));
            }
        }
        let Relocation::Band { .. } = relocation else {
            self.change_structure(id, change)?;
            self.name_new_columns(id);
            return Ok(());
        };
        let moves = |other: &RangeRef| change.apply_to_range(*other) != Some(*other);
        let is_torn = |other: &RangeRef| other.intersection(&lane).is_some_and(|common| common != *other && moves(&common));
        if sheet.merges.iter().any(is_torn) {
            return Err(EditError::Merged);
        }
        let filter = sheet.auto_filter.iter().map(|filter| filter.range);
        if sheet.tables.iter().map(|table| table.range).chain(filter).any(|range| is_torn(&range)) {
            return Err(EditError::Invalid("This would shift cells in a table on your worksheet, which is not allowed."));
        }
        self.check_relocation(id, relocation)?;
        self.follow(id, id, relocation);
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        // Arrays that move are made anew at their place.
        for spill in sheet.spills.values().copied().collect::<Vec<_>>() {
            if spill.intersection(&lane).is_some_and(|common| moves(&common)) {
                clear_spill(sheet, spill);
            }
        }
        let (rest, rows, columns) = match change {
            StructureChange::InsertRows { at, count } => (RangeRef::rows(at, MAX_ROWS - 1), i64::from(count), 0),
            StructureChange::InsertColumns { at, count } => (RangeRef::columns(at, MAX_COLUMNS - 1), 0, i64::from(count)),
            StructureChange::DeleteRows { at, count } => {
                (RangeRef::rows((at + count).min(MAX_ROWS - 1), MAX_ROWS - 1), -i64::from(count), 0)
            }
            StructureChange::DeleteColumns { at, count } => {
                (RangeRef::columns((at + count).min(MAX_COLUMNS - 1), MAX_COLUMNS - 1), 0, -i64::from(count))
            }
        };
        let is_deletion = matches!(change, StructureChange::DeleteRows { .. } | StructureChange::DeleteColumns { .. });
        if is_deletion {
            sheet.cells.clear(range);
        }
        if let Some(rest) = rest.intersection(&lane) {
            sheet.cells.move_range(rest, rows, columns);
        }
        let inside = |range: &RangeRef| lane.contains_range(range);
        if !sheet.pivots.is_empty() {
            Arc::make_mut(&mut sheet.pivots).retain_mut(|table| !inside(&table.whole_range()) || table.change_structure(change));
        }
        for merge in std::mem::take(Arc::make_mut(&mut sheet.merges)) {
            let moved = if inside(&merge) { change.apply_to_range(merge) } else { Some(merge) };
            Arc::make_mut(&mut sheet.merges).extend(moved.filter(|merge| !merge.is_single_cell()));
        }
        shift_ranged(&mut sheet.validations, change, lane);
        shift_ranged(&mut sheet.conditional_formats, change, lane);
        shift_ranged(&mut sheet.ignored_problems, change, lane);
        Arc::make_mut(&mut sheet.hyperlinks).retain_mut(|link| {
            !inside(&link.range) || change.apply_to_range(link.range).map(|range| link.range = range).is_some()
        });
        Arc::make_mut(&mut sheet.sparklines).retain_mut(|line| {
            let at = RangeRef::cell(line.cell);
            !inside(&at) || change.apply_to_range(at).map(|range| line.cell = range.start).is_some()
        });
        Arc::make_mut(&mut sheet.tables).retain_mut(|table| !inside(&table.range) || table.change_structure(change));
        if let Some(filter) = sheet.auto_filter.as_mut().filter(|filter| inside(&filter.range)) {
            match change.apply_to_range(filter.range) {
                Some(range) => Arc::make_mut(filter).change_range(range, change),
                None => sheet.auto_filter = None,
            }
        }
        if let Some(list) = sheet.filtered_list.filter(inside) {
            sheet.filtered_list = change.apply_to_range(list);
        }
        let comments = std::mem::take(Arc::make_mut(&mut sheet.comments));
        let place = |cell: CellRef| {
            let at = RangeRef::cell(cell);
            if inside(&at) {
                change.apply_to_range(at).map(|range| range.start)
            } else {
                Some(cell)
            }
        };
        sheet.comments = Arc::new(comments.into_iter().filter_map(|(cell, comment)| Some((place(cell)?, comment))).collect());
        if !is_deletion {
            copy_formats(sheet, range, rows != 0);
        }
        self.name_new_columns(id);
        Ok(())
    }

    /// Moves cells to another place: cut and paste. References to them follow.
    pub fn move_cells(&mut self, source: SheetId, range: RangeRef, target: SheetId, at: CellRef) -> Result<RangeRef> {
        let rows = i64::from(at.row) - i64::from(range.start.row);
        let columns = i64::from(at.column) - i64::from(range.start.column);
        let is_other_sheet = source != target;
        let Some(goal) = shifted_range(range, rows, columns) else { return Err(EditError::OutOfSpace) };
        if !is_other_sheet && rows == 0 && columns == 0 {
            return Ok(goal);
        }
        self.editable(source, range)?;
        if is_other_sheet || goal.intersection(&range).is_none() {
            self.editable(target, goal)?;
        }
        let sheet = self.sheet(source).ok_or(WorkbookError::UnknownSheet)?;
        let is_torn = |other: RangeRef, by: RangeRef| other.intersection(&by).is_some_and(|common| common != other);
        if sheet.merges.iter().any(|merge| is_torn(*merge, range)) {
            return Err(EditError::Merged);
        }
        let moved_tables: Vec<Table> = sheet.tables.iter().filter(|table| range.contains_range(&table.range)).cloned().collect();
        let goal_sheet = self.sheet(target).ok_or(WorkbookError::UnknownSheet)?;
        for merge in goal_sheet.merges.iter() {
            if is_torn(*merge, goal) && (is_other_sheet || !range.contains_range(merge)) {
                return Err(EditError::Merged);
            }
        }
        for table in goal_sheet.tables.iter() {
            let is_moved = !is_other_sheet && moved_tables.iter().any(|moved| moved.id == table.id);
            let is_hit = moved_tables.iter().filter_map(|table| shifted_range(table.range, rows, columns));
            if !is_moved && is_hit.into_iter().any(|range| range.intersection(&table.range).is_some()) {
                return Err(EditError::Overlap);
            }
        }
        let relocation = Relocation::Block { from: range, rows, columns, is_other_sheet };
        self.check_relocation(source, relocation)?;
        self.follow(source, target, relocation);

        // Everything is taken from the source first, as both may be in the same cells.
        let sheet = self.sheet_mut(source).ok_or(WorkbookError::UnknownSheet)?;
        for (anchor, spill) in sheet.spills.iter().map(|(anchor, spill)| (*anchor, *spill)).collect::<Vec<_>>() {
            if range.contains(anchor) {
                clear_spill(sheet, spill);
            }
        }
        let mut cells = Vec::new();
        sheet.cells.for_each_cell(range, |cell, content| cells.push((cell, content)));
        let parts = Attached::take(sheet, range);
        sheet.cells.clear(range);

        let sheet = self.sheet_mut(target).ok_or(WorkbookError::UnknownSheet)?;
        for spill in sheet.spills.values().copied().collect::<Vec<_>>() {
            if spill.intersection(&goal).is_some() && !goal.contains_range(&spill) {
                clear_spill(sheet, spill);
            }
        }
        sheet.cells.clear(goal);
        Attached::take(sheet, goal);
        for (cell, content) in cells {
            if let Some(cell) = cell.offset(rows, columns) {
                sheet.cells.set_cell(cell, content);
            }
        }
        parts.put(sheet, rows, columns);
        self.name_new_columns(source);
        self.name_new_columns(target);
        Ok(goal)
    }

    /// Gives the headers of tables that have none the names of their columns.
    fn name_new_columns(&mut self, id: SheetId) {
        let Some(sheet) = self.sheet_mut(id) else { return };
        let tables = sheet.tables.clone();
        for table in tables.iter().filter(|table| table.has_header) {
            for (column, cell) in table.columns.iter().zip(table.range.start.column..) {
                let cell = CellRef::new(table.range.start.row, cell);
                if matches!(sheet.cells.value(cell), crate::CellValue::Empty) {
                    sheet.cells.set_value(cell, &crate::CellValue::text(column.name.clone()));
                }
            }
        }
    }
}

/// Empties the cells that an array fills. The next calculation fills them again.
fn clear_spill(sheet: &mut Worksheet, spill: RangeRef) {
    for cell in spill.cells().skip(1) {
        sheet.cells.set_value(cell, &crate::CellValue::Empty);
    }
    // A formula that is another object counts as new.
    if let Some(formula) = sheet.cells.formula(spill.start).cloned() {
        sheet.cells.set_formula(spill.start, Some(Arc::new(crate::Formula::clone(&formula))));
    }
    Arc::make_mut(&mut sheet.spills).retain(|_, known| *known != spill);
}

/// Changes the ranges in a lane. Those that are only partly in it are split.
fn shift_ranged<T: Ranged>(list: &mut Arc<Vec<T>>, change: StructureChange, lane: RangeRef) {
    let moved = |item: &T| {
        let mut ranges = Vec::new();
        for range in item.ranges() {
            let inside = range.intersection(&lane);
            let after = inside.map(|inside| change.apply_to_range(inside));
            if after == Some(inside) || inside.is_none() {
                ranges.push(*range);
                continue;
            }
            ranges.extend(super::ranged::subtract(*range, lane));
            ranges.extend(after.flatten());
        }
        let mut item = item.clone();
        // The formulas have followed the cells they read; they belong to the cell of the origin.
        let origin = item.origin();
        let new_origin = RangeRef::cell(origin);
        let followed = if lane.contains(origin) { change.apply_to_range(new_origin) } else { Some(new_origin) };
        *item.ranges_mut() = ranges;
        if item.ranges().is_empty() {
            return None;
        }
        item.rebase(followed.map_or(origin, |range| range.start));
        Some(item)
    };
    if !list.is_empty() {
        *list = Arc::new(list.iter().filter_map(moved).collect());
    }
}

/// Gives inserted cells the formats of those above them or to their left.
fn copy_formats(sheet: &mut Worksheet, range: RangeRef, is_rows: bool) {
    let source = if is_rows {
        range
            .start
            .row
            .checked_sub(1)
            .map(|row| RangeRef::new(CellRef::new(row, range.start.column), CellRef::new(row, range.end.column)))
    } else {
        range
            .start
            .column
            .checked_sub(1)
            .map(|column| RangeRef::new(CellRef::new(range.start.row, column), CellRef::new(range.end.row, column)))
    };
    let Some(source) = source else { return };
    let mut styles = Vec::new();
    sheet.cells.for_each_cell(source, |cell, content| {
        if content.style != StyleId::default() {
            styles.push((cell, content.style));
        }
    });
    for (cell, style) in styles {
        let count = if is_rows { range.row_count() } else { range.column_count() };
        for step in 1..=i64::from(count) {
            let target = if is_rows { cell.offset(step, 0) } else { cell.offset(0, step) };
            if let Some(target) = target {
                sheet.cells.set_style(target, style);
            }
        }
    }
}

/// What is on the cells of a range, beside their contents.
struct Attached {
    merges: Vec<RangeRef>,
    hyperlinks: Vec<Hyperlink>,
    comments: Vec<(CellRef, Comment)>,
    validations: Vec<crate::validation::DataValidation>,
    formats: Vec<crate::conditional::ConditionalFormat>,
    tables: Vec<Table>,
    pivots: Vec<crate::pivot::PivotTable>,
    sparklines: Vec<crate::drawing::Sparkline>,
    drawings: Vec<crate::drawing::Drawing>,
}

fn take_from<T: Clone>(list: &mut Arc<Vec<T>>, is_taken: impl Fn(&T) -> bool) -> Vec<T> {
    if !list.iter().any(&is_taken) {
        return Vec::new();
    }
    let (taken, kept) = std::mem::take(Arc::make_mut(list)).into_iter().partition(|item| is_taken(item));
    *list = Arc::new(kept);
    taken
}

impl Attached {
    /// Takes what is wholly in the range from the worksheet.
    fn take(sheet: &mut Worksheet, range: RangeRef) -> Self {
        let validations = part_of(&sheet.validations, range);
        cut_out(&mut sheet.validations, range);
        let formats = part_of(&sheet.conditional_formats, range);
        cut_out(&mut sheet.conditional_formats, range);
        let mut comments = Vec::new();
        if sheet.comments.keys().any(|cell| range.contains(*cell)) {
            Arc::make_mut(&mut sheet.comments).retain(|cell, comment| {
                let is_in = range.contains(*cell);
                if is_in {
                    comments.push((*cell, std::mem::take(comment)));
                }
                !is_in
            });
        }
        let is_on = |anchor: &Anchor| match anchor {
            Anchor::TwoCells { from, to, .. } => range.contains(from.cell) && range.contains(to.cell),
            Anchor::OneCell { from, .. } => range.contains(from.cell) && !range.is_single_cell(),
            Anchor::Absolute { .. } => false,
        };
        Self {
            merges: take_from(&mut sheet.merges, |merge| range.contains_range(merge)),
            hyperlinks: take_from(&mut sheet.hyperlinks, |link| range.contains_range(&link.range)),
            comments,
            validations,
            formats,
            tables: take_from(&mut sheet.tables, |table| range.contains_range(&table.range)),
            pivots: take_from(&mut sheet.pivots, |table| range.contains_range(&table.whole_range())),
            sparklines: take_from(&mut sheet.sparklines, |line| range.contains(line.cell)),
            drawings: take_from(&mut sheet.drawings, |drawing| is_on(&drawing.anchor)),
        }
    }

    fn put(self, sheet: &mut Worksheet, rows: i64, columns: i64) {
        let shifted = |range: RangeRef| shifted_range(range, rows, columns).unwrap_or(range);
        let moved = |cell: CellRef| cell.offset(rows, columns).unwrap_or(cell);
        Arc::make_mut(&mut sheet.merges).extend(self.merges.into_iter().map(shifted));
        Arc::make_mut(&mut sheet.hyperlinks)
            .extend(self.hyperlinks.into_iter().map(|link| Hyperlink { range: shifted(link.range), ..link }));
        Arc::make_mut(&mut sheet.comments).extend(self.comments.into_iter().map(|(cell, comment)| (moved(cell), comment)));
        // The formulas were changed already: they are for the cell of the new place.
        for mut item in self.validations {
            item.ranges.iter_mut().for_each(|range| *range = shifted(*range));
            add(&mut sheet.validations, item, false);
        }
        for mut item in self.formats {
            item.ranges.iter_mut().for_each(|range| *range = shifted(*range));
            add(&mut sheet.conditional_formats, item, false);
        }
        if !self.pivots.is_empty() {
            Arc::make_mut(&mut sheet.pivots).extend(self.pivots.into_iter().map(|mut table| {
                table.range = shifted(table.range);
                table
            }));
        }
        Arc::make_mut(&mut sheet.tables).extend(self.tables.into_iter().map(|mut table| {
            table.range = shifted(table.range);
            if let Some(filter) = &mut table.filter {
                filter.range = shifted(filter.range);
                if let Some(sort) = &mut filter.sort {
                    sort.range = shifted(sort.range);
                    sort.keys.iter_mut().for_each(|key| key.range = shifted(key.range));
                }
            }
            table
        }));
        Arc::make_mut(&mut sheet.sparklines).extend(self.sparklines.into_iter().map(|mut line| {
            line.cell = moved(line.cell);
            line
        }));
        let mut number = sheet.drawings.iter().map(|drawing| drawing.id).max().unwrap_or(0);
        Arc::make_mut(&mut sheet.drawings).extend(self.drawings.into_iter().map(|mut drawing| {
            match &mut drawing.anchor {
                Anchor::TwoCells { from, to, .. } => {
                    from.cell = moved(from.cell);
                    to.cell = moved(to.cell);
                }
                Anchor::OneCell { from, .. } => from.cell = moved(from.cell),
                Anchor::Absolute { .. } => {}
            }
            number += 1;
            drawing.id = number;
            drawing
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    fn formulas(document: &super::super::Document, cells: &[&str]) -> Vec<String> {
        cells.iter().map(|at| typed(document, at)).collect()
    }

    #[test]
    fn references_follow_moved_cells() {
        let mut document = document(&[
            ("A1", "1"),
            ("A2", "2"),
            ("A3", "3"),
            ("C1", "=A1"),
            ("C2", "=SUM(A1:A3)"),
            ("C3", "=$A$3+E5"),
            ("C4", "=SUM(A1:B2)"),
        ]);
        let sheet = document.workbook().active_sheet;
        document.edit("", |workbook| workbook.move_cells(sheet, range("A3"), sheet, cell("A5"))).unwrap();
        assert_eq!(formulas(&document, &["A3", "A5", "C2", "C3"]), ["", "3", "=SUM(A1:A5)", "=$A$5+E5"]);
        document.edit("", |workbook| workbook.move_cells(sheet, range("A1:A5"), sheet, cell("E1"))).unwrap();
        assert_eq!(formulas(&document, &["C1", "C2", "C3", "C4"]), ["=E1", "=SUM(E1:E5)", "=$E$5+#REF!", "=SUM(A1:B2)"],);
        // A formula that moves reads the same cells as before.
        document.edit("", |workbook| workbook.move_cells(sheet, range("C1"), sheet, cell("G9"))).unwrap();
        assert_eq!(formulas(&document, &["G9"]), ["=E1"]);
        assert_eq!(shown(&document, "G9"), "1");
    }

    #[test]
    fn cells_move_to_another_sheet() {
        let mut document = document(&[("A1", "1"), ("A2", "=A1+B1"), ("B1", "10"), ("C1", "=A2")]);
        let sheet = document.workbook().active_sheet;
        let other = document
            .edit("", |workbook| {
                let other = workbook.push_sheet("Other one")?;
                workbook.move_cells(sheet, range("A1:A2"), other, cell("B2"))?;
                Ok(other)
            })
            .unwrap();
        assert_eq!(typed(&document, "C1"), "='Other one'!B3");
        assert_eq!(shown(&document, "C1"), "11");
        assert_eq!(document.workbook().input_text(other, cell("B3")), "=B2+Sheet1!B1");
    }

    #[test]
    fn cells_make_room() {
        let mut document = document(&[
            ("A1", "1"),
            ("A2", "2"),
            ("B1", "10"),
            ("B2", "20"),
            ("D1", "=A2"),
            ("D2", "=B2"),
            ("D3", "=SUM(A1:A2)"),
            ("D4", "=SUM(A1:B2)"),
        ]);
        let sheet = document.workbook().active_sheet;
        document.edit("", |workbook| workbook.insert_cells(sheet, range("A2"), Shift::Vertical)).unwrap();
        assert_eq!(shown_all(&document, "A1:B3"), ["1", "10", "", "20", "2", ""]);
        assert_eq!(formulas(&document, &["D1", "D2", "D3", "D4"]), ["=A3", "=B2", "=SUM(A1:A3)", "=SUM(A1:B2)"]);
        document.edit("", |workbook| workbook.delete_cells(sheet, range("A1"), Shift::Vertical)).unwrap();
        assert_eq!(shown_all(&document, "A1:A3"), ["", "2", ""]);
        assert_eq!(formulas(&document, &["D1", "D3"]), ["=A2", "=SUM(A1:A2)"]);
        document.edit("", |workbook| workbook.insert_cells(sheet, range("A1:A4"), Shift::Horizontal)).unwrap();
        assert_eq!(formulas(&document, &["E1", "E2"]), ["=B2", "=C2"]);
        document.edit("", |workbook| workbook.insert_cells(sheet, range("A1"), Shift::Rows)).unwrap();
        assert_eq!(formulas(&document, &["E2"]), ["=B3"]);
    }

    #[test]
    fn formulas_on_other_sheets_follow_one_by_one() {
        let mut document = document(&[("A1", "1"), ("A5", "5")]);
        let sheet = document.workbook().active_sheet;
        let other = document
            .edit("", |workbook| {
                let other = workbook.push_sheet("Other")?;
                // Five cells share one formula.
                let entry = super::super::Entry { text: "=Sheet1!A1", now: 0.0 };
                workbook.enter(other, &[range("B1:B5")], cell("B1"), entry)?;
                workbook.insert_cells(sheet, range("A3"), Shift::Rows)?;
                Ok(other)
            })
            .unwrap();
        let texts: Vec<_> = range("B1:B5").cells().map(|cell| document.workbook().input_text(other, cell)).collect();
        assert_eq!(texts, ["=Sheet1!A1", "=Sheet1!A2", "=Sheet1!A4", "=Sheet1!A5", "=Sheet1!A6"]);
    }

    #[test]
    fn rules_follow_their_cells_once() {
        let mut document = document(&[("A1", "1")]);
        let sheet = document.workbook().active_sheet;
        let rule = crate::validation::DataValidation {
            ranges: vec![range("B5:C9")],
            kind: crate::validation::ValidationKind::Custom,
            formula1: Some(Arc::new(crate::parse_formula("A5>1").unwrap())),
            ..Default::default()
        };
        let get = |document: &super::super::Document| {
            let list = &document.workbook().sheet(sheet).unwrap().validations;
            list.iter().map(|item| (item.ranges.clone(), item.formula1.as_ref().unwrap().to_string())).collect::<Vec<_>>()
        };
        document
            .edit("", |workbook| {
                Arc::make_mut(&mut workbook.sheet_mut(sheet).unwrap().validations).push(rule);
                workbook.insert_cells(sheet, range("A2"), Shift::Rows)
            })
            .unwrap();
        assert_eq!(get(&document), [(vec![range("B6:C10")], "A6>1".to_owned())]);
        document.edit("", |workbook| workbook.move_cells(sheet, range("B6:B7"), sheet, cell("F6"))).unwrap();
        let list = get(&document);
        assert_eq!(list[1], (vec![range("F6:F7")], "A6>1".to_owned()));
        assert_eq!(list[0].1, "B6>1");
    }

    #[test]
    fn arrays_are_made_anew_where_they_go() {
        let mut document = document(&[("A1", "1"), ("A2", "2"), ("C1", "=A1:A2*2")]);
        let sheet = document.workbook().active_sheet;
        assert_eq!(shown_all(&document, "C1:C2"), ["2", "4"]);
        document.edit("", |workbook| workbook.move_cells(sheet, range("C1"), sheet, cell("E4"))).unwrap();
        assert_eq!(shown_all(&document, "C1:C2"), ["", ""]);
        assert_eq!(shown_all(&document, "E4:E5"), ["2", "4"]);
        document.edit("", |workbook| workbook.insert_cells(sheet, range("E5"), Shift::Vertical)).unwrap();
        assert_eq!(shown_all(&document, "E4:E6"), ["2", "4", ""]);
    }
}
