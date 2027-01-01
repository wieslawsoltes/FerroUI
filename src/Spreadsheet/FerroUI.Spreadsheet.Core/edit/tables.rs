//! Tables: making them, letting them grow, and their built-in looks.

use super::{EditError, Result, Shift};
use crate::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::calc::table_area;
use crate::filter::{AutoFilter, Table, TableColumn, TableStyle, TableStyleElement, TotalsFunction};
use crate::formula::{Area, CellPart, Expression, Formula, FormulaKind, Reference, SheetPrefix, TableReference, TableRows};
use crate::store::{Cell, StyleId};
use crate::style::{Border, BorderStyle, CellStyle, Color, Exact, Fill, StyleChange};
use crate::value::CellValue;
use crate::workbook::{Workbook, WorkbookError};
use crate::worksheet::{SheetId, Worksheet};
use std::sync::Arc;

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// A name for a column that no other has: with a number behind it where it is taken.
fn unique_name(columns: &[TableColumn], own: usize, name: &str) -> Arc<str> {
    let is_taken = |name: &str| columns.iter().enumerate().any(|(at, column)| at != own && same(&column.name, name));
    if !name.is_empty() && !is_taken(name) {
        return name.into();
    }
    let stem = if name.is_empty() { "Column" } else { name };
    let first = if name.is_empty() { 1 } else { 2 };
    (first..).map(|number| format!("{stem}{number}")).find(|name| !is_taken(name)).unwrap_or_default().into()
}

impl Workbook {
    fn table(&self, id: SheetId, number: u32) -> Result<&Table> {
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        sheet.tables.iter().find(|table| table.id == number).ok_or(EditError::NoData)
    }

    fn table_mut(&mut self, id: SheetId, number: u32) -> Result<&mut Table> {
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        Arc::make_mut(&mut sheet.tables).iter_mut().find(|table| table.id == number).ok_or(EditError::NoData)
    }

    /// Makes a table of a range. Without headers it gets a row of them above its cells.
    pub fn create_table(&mut self, id: SheetId, mut range: RangeRef, has_header: bool, style: Option<Arc<str>>) -> Result<u32> {
        let sheet = self.allowed(id, |_| false)?;
        let overlaps = |range: &RangeRef, sheet: &Worksheet| sheet.tables.iter().any(|table| table.range.intersection(range).is_some());
        if overlaps(&range, sheet) {
            return Err(EditError::Overlap);
        }
        let mut has_array = false;
        sheet.cells.for_each_formula(range, |cell, formula| {
            has_array |= formula.fixed_range(cell).is_some_and(|array| !array.is_single_cell());
        });
        if has_array || sheet.spills.values().any(|spill| !spill.is_single_cell() && spill.intersection(&range).is_some()) {
            return Err(EditError::PartOfArray);
        }
        if !has_header {
            let first = RangeRef { end: CellRef::new(range.start.row, range.end.column), ..range };
            self.insert_cells(id, first, Shift::Vertical)?;
            range.end.row += 1;
        } else if range.row_count() == 1 {
            range.end.row = (range.end.row + 1).min(MAX_ROWS - 1);
        }
        let number = self.sheets().flat_map(|sheet| sheet.tables.iter()).map(|table| table.id).max().unwrap_or(0) + 1;
        let name = self.free_table_name("Table");
        let default_style = self.default_table_style.clone();
        let count = range.column_count() as usize;
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        Arc::make_mut(&mut sheet.merges).retain(|merge| merge.intersection(&range).is_none());
        if sheet.auto_filter.as_ref().is_some_and(|filter| filter.range.intersection(&range).is_some()) {
            sheet.auto_filter = None;
        }
        let mut table = Table {
            id: number,
            name: name.into(),
            comment: None,
            range,
            has_header: true,
            has_totals: false,
            columns: (1..=count as u32).map(|id| TableColumn { id, ..Default::default() }).collect(),
            filter: Some(AutoFilter::new(range)),
            style: crate::filter::TableStyleInfo { name: Some(style.unwrap_or(default_style)), ..Default::default() },
        };
        Arc::make_mut(&mut sheet.tables).push(table.clone());
        // Headers are texts.
        for at in 0..count {
            let text = self.shown_text(id, CellRef::new(range.start.row, range.start.column + at as u32));
            table.columns[at].name = unique_name(&table.columns, at, &text);
        }
        self.table_mut(id, number)?.columns.clone_from(&table.columns);
        self.write_headers(id, number)?;
        Ok(number)
    }

    fn write_headers(&mut self, id: SheetId, number: u32) -> Result {
        let table = self.table(id, number)?.clone();
        if !table.has_header {
            return Ok(());
        }
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        for (column, at) in table.columns.iter().zip(table.range.start.column..) {
            let cell = CellRef::new(table.range.start.row, at);
            if sheet.cells.value(cell).as_text() != Some(&*column.name) || sheet.cells.formula(cell).is_some() {
                let style = sheet.cells.style(cell);
                sheet.cells.set_cell(cell, Cell { value: CellValue::text(column.name.clone()), style, ..Cell::default() });
            }
        }
        Ok(())
    }

    /// Makes cells of a table that are as before, and look the same. Formulas get addresses in the
    /// place of the names of its columns.
    pub fn convert_to_range(&mut self, id: SheetId, number: u32) -> Result {
        self.allowed(id, |_| false)?;
        let table = self.table(id, number)?.clone();
        let sheet_name = self.sheet(id).map(|sheet| sheet.name.clone()).unwrap_or_default();
        let before = self.clone();
        let is_own = |reference: &TableReference, sheet: SheetId, cell: CellRef| match &reference.table {
            Some(name) => same(name, &table.name),
            None => sheet == id && table.range.contains(cell),
        };
        let with_addresses = |expression: &Expression, sheet: SheetId, cell: CellRef| {
            let mut is_changed = false;
            let new = expression.map(&mut |part| {
                let Expression::Table(reference) = part else { return None };
                if !is_own(reference, sheet, cell) {
                    return None;
                }
                is_changed = true;
                let Ok(area) = table_area(&before, reference, sheet, cell) else {
                    return Some(Expression::Error(crate::ErrorKind::Reference));
                };
                let mut new = Area::absolute(area.range);
                if reference.rows == TableRows::ThisRow {
                    let relative = |(row, column): (CellPart, CellPart)| (CellPart { is_absolute: false, ..row }, column);
                    new = match new {
                        Area::Cell { row, column } => {
                            let (row, column) = relative((row, column));
                            Area::Cell { row, column }
                        }
                        Area::Range { first, last } => Area::Range { first: relative(first), last: relative(last) },
                        other => other,
                    };
                }
                let prefix = SheetPrefix { workbook: None, first: sheet_name.clone(), last: None };
                Some(Expression::Reference(Reference { sheet: (sheet != id).then_some(prefix), area: new }))
            });
            is_changed.then_some(new)
        };
        let count = self.sheets().len();
        for position in 0..count {
            let Some(own) = self.sheet_at(position).map(|sheet| sheet.id) else { continue };
            self.map_cell_formulas(position, |cell, formula| {
                let expression = with_addresses(&formula.at(cell), own, cell)?;
                Some(Arc::new(Formula::new(expression, cell, formula.kind)))
            });
        }
        self.map_formulas(|expression, sheet| with_addresses(expression, sheet, CellRef::default()));
        // The look of the table becomes that of its cells.
        for cell in table.range.cells().take(4_000_000) {
            let change = before.table_look(&table, cell);
            if change.is_empty() {
                continue;
            }
            let old = self.style_id(id, cell);
            let style = under(self.styles.get(old), &change);
            let new = Arc::make_mut(&mut self.styles).add(style);
            if let Some(sheet) = self.sheet_mut(id).filter(|_| new != old) {
                sheet.cells.set_style(cell, new);
            }
        }
        self.clear_filter(id, Some(number), &Default::default())?;
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        Arc::make_mut(&mut sheet.tables).retain(|table| table.id != number);
        Ok(())
    }

    /// Gives a table other rows and columns. Its headers stay in the same row.
    pub fn resize_table(&mut self, id: SheetId, number: u32, range: RangeRef) -> Result {
        let sheet = self.allowed(id, |_| false)?;
        let table = self.table(id, number)?.clone();
        let keeps_place = range.start.row == table.range.start.row && range.intersection(&table.range).is_some();
        if !keeps_place || range.row_count() < 1 + u32::from(table.has_header) {
            return Err(EditError::Invalid("The headers must stay in the same row, and the new range must overlap the old one."));
        }
        if sheet.tables.iter().any(|other| other.id != number && other.range.intersection(&range).is_some()) {
            return Err(EditError::Overlap);
        }
        if sheet.merges.iter().any(|merge| merge.intersection(&range).is_some()) {
            return Err(EditError::Merged);
        }
        let old = table.range;
        let mut columns = Vec::new();
        let mut next = table.columns.iter().map(|column| column.id).max().unwrap_or(0) + 1;
        for at in range.start.column..=range.end.column {
            let known = at.checked_sub(old.start.column).and_then(|at| table.columns.get(at as usize));
            columns.push(known.cloned().unwrap_or_else(|| {
                next += 1;
                TableColumn { id: next - 1, ..Default::default() }
            }));
        }
        for at in 0..columns.len() {
            if columns[at].name.is_empty() {
                let cell = CellRef::new(range.start.row, range.start.column + at as u32);
                let text = if table.has_header { self.shown_text(id, cell) } else { String::new() };
                columns[at].name = unique_name(&columns, at, &text);
            }
        }
        let target = self.table_mut(id, number)?;
        target.range = range;
        target.columns = columns;
        if let Some(filter) = &mut target.filter {
            let moved = i64::from(old.start.column) - i64::from(range.start.column);
            filter.range = RangeRef { end: CellRef::new(range.end.row - u32::from(table.has_totals), range.end.column), ..range };
            filter.columns.retain_mut(|column| {
                let at = i64::from(column.column) + moved;
                column.column = at.max(0) as u32;
                (0..i64::from(range.column_count())).contains(&at)
            });
        }
        self.write_headers(id, number)?;
        self.fill_calculated_columns(id, number, old)
    }

    /// Writes the formulas of calculated columns into the rows that are new in a table.
    fn fill_calculated_columns(&mut self, id: SheetId, number: u32, old: RangeRef) -> Result {
        let table = self.table(id, number)?.clone();
        let Some(data) = table.data_range() else { return Ok(()) };
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        for (column, at) in table.columns.iter().zip(table.range.start.column..) {
            let top = CellRef::new(data.start.row, at);
            let model = sheet.cells.style(top);
            let formula = column.formula.as_ref().map(|expression| {
                // The formula is written for the first row with one.
                let known = (data.start.row..=data.end.row).map(|row| CellRef::new(row, at)).find_map(|cell| {
                    sheet.cells.formula(cell).filter(|_| old.contains(cell)).cloned()
                });
                known.unwrap_or_else(|| Arc::new(Formula::new(Expression::clone(expression), top, FormulaKind::Dynamic)))
            });
            for row in data.start.row..=data.end.row {
                let cell = CellRef::new(row, at);
                if old.contains(cell) {
                    continue;
                }
                if sheet.cells.style(cell) == StyleId::default() {
                    sheet.cells.set_style(cell, model);
                }
                let is_free = matches!(sheet.cells.value(cell), CellValue::Empty) && sheet.cells.formula(cell).is_none();
                if let Some(formula) = formula.as_ref().filter(|_| is_free) {
                    sheet.cells.set_formula(cell, Some(formula.clone()));
                }
            }
        }
        Ok(())
    }

    /// Shows or hides the row of totals. It begins with the sum, or the count, of the last column.
    pub fn set_table_totals(&mut self, id: SheetId, number: u32, has_totals: bool) -> Result {
        self.allowed(id, |_| false)?;
        let table = self.table(id, number)?.clone();
        if table.has_totals == has_totals {
            return Ok(());
        }
        let range = table.range;
        if !has_totals {
            let last = RangeRef { start: CellRef::new(range.end.row, range.start.column), ..range };
            let target = self.table_mut(id, number)?;
            target.has_totals = false;
            target.range.end.row -= 1;
            let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
            sheet.cells.clear(last);
            return Ok(());
        }
        if range.end.row + 1 >= MAX_ROWS {
            return Err(EditError::OutOfSpace);
        }
        let next = RangeRef {
            start: CellRef::new(range.end.row + 1, range.start.column),
            end: CellRef::new(range.end.row + 1, range.end.column),
        };
        if self.sheet(id).is_some_and(|sheet| sheet.cells.used_range_in(next).is_some()) {
            self.insert_cells(id, next, Shift::Vertical)?;
        }
        let last = CellRef::new(range.end.row, range.end.column);
        let is_number = self.sheet(id).is_some_and(|sheet| matches!(sheet.cells.value(last), CellValue::Number(_)));
        let target = self.table_mut(id, number)?;
        target.has_totals = true;
        target.range.end.row += 1;
        let has_any = target.columns.iter().any(|column| column.totals_function != TotalsFunction::None || column.totals_label.is_some());
        if !has_any {
            if target.columns.len() > 1 {
                target.columns[0].totals_label = Some("Total".into());
            }
            if let Some(column) = target.columns.last_mut() {
                column.totals_function = if is_number { TotalsFunction::Sum } else { TotalsFunction::Count };
            }
        }
        for column in 0..table.columns.len() {
            self.write_total(id, number, column)?;
        }
        Ok(())
    }

    /// Changes what the row of totals shows in a column.
    pub fn set_totals_function(&mut self, id: SheetId, number: u32, column: usize, function: TotalsFunction) -> Result {
        self.allowed(id, |_| false)?;
        let target = self.table_mut(id, number)?.columns.get_mut(column).ok_or(EditError::NoData)?;
        target.totals_function = function;
        target.totals_label = None;
        self.write_total(id, number, column)
    }

    fn write_total(&mut self, id: SheetId, number: u32, column: usize) -> Result {
        let table = self.table(id, number)?.clone();
        let (Some(known), true) = (table.columns.get(column), table.has_totals) else { return Ok(()) };
        let function = match &known.totals_function {
            TotalsFunction::None | TotalsFunction::Custom(_) => None,
            TotalsFunction::Average => Some(101.0),
            TotalsFunction::CountNumbers => Some(102.0),
            TotalsFunction::Count => Some(103.0),
            TotalsFunction::Maximum => Some(104.0),
            TotalsFunction::Minimum => Some(105.0),
            TotalsFunction::StandardDeviation => Some(107.0),
            TotalsFunction::Sum => Some(109.0),
            TotalsFunction::Variance => Some(110.0),
        };
        let expression = match (&known.totals_function, function) {
            (TotalsFunction::Custom(expression), _) => Some(Expression::clone(expression)),
            (_, Some(number)) => {
                let column = TableReference {
                    table: Some(table.name.clone()),
                    rows: TableRows::Data,
                    columns: Some((known.name.clone(), None)),
                };
                Some(Expression::Call {
                    name: "SUBTOTAL".into(),
                    arguments: vec![Expression::Number(number), Expression::Table(column)],
                })
            }
            _ => None,
        };
        let cell = CellRef::new(table.range.end.row, table.range.start.column + column as u32);
        let model = table.data_range().map(|data| CellRef::new(data.start.row, cell.column));
        let format = model.map(|model| self.styles.get(self.style_id(id, model)).number_format.clone());
        let style = self.style_id(id, cell);
        let keeps = matches!(known.totals_function, TotalsFunction::Count | TotalsFunction::CountNumbers);
        let change = StyleChange { number_format: format.filter(|_| expression.is_some() && !keeps), ..Default::default() };
        let style = Arc::make_mut(&mut self.styles).changed(style, &change);
        let value = known.totals_label.as_ref().map_or(CellValue::Empty, |label| CellValue::text(label.clone()));
        let formula = expression.map(|expression| Arc::new(Formula::new(expression, cell, FormulaKind::Dynamic)));
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        let value = if formula.is_some() { CellValue::Empty } else { value };
        sheet.cells.set_cell(cell, Cell { value, formula, style, runs: None });
        Ok(())
    }

    /// Shows or hides the row of headers.
    pub fn set_table_header(&mut self, id: SheetId, number: u32, has_header: bool) -> Result {
        self.allowed(id, |_| false)?;
        let table = self.table(id, number)?.clone();
        if table.has_header == has_header {
            return Ok(());
        }
        let row = |row: u32| {
            RangeRef::new(CellRef::new(row, table.range.start.column), CellRef::new(row, table.range.end.column))
        };
        if !has_header {
            self.clear_filter(id, Some(number), &Default::default())?;
            let target = self.table_mut(id, number)?;
            target.has_header = false;
            target.filter = None;
            target.range.start.row += 1;
            let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
            sheet.cells.clear_contents(row(table.range.start.row));
            return Ok(());
        }
        let above = table.range.start.row.checked_sub(1).map(row);
        let is_free = above.is_some_and(|above| self.sheet(id).is_some_and(|sheet| sheet.cells.used_range_in(above).is_none()));
        if !is_free {
            // The rows below make room, and the table with them.
            self.insert_cells(id, row(table.range.start.row), Shift::Vertical)?;
        }
        let target = self.table_mut(id, number)?;
        target.has_header = true;
        target.range.start.row -= 1;
        target.filter = Some(AutoFilter::new(RangeRef {
            end: CellRef::new(target.range.end.row - u32::from(target.has_totals), target.range.end.column),
            ..target.range
        }));
        self.write_headers(id, number)
    }

    /// Changes the options of the look of a table.
    pub fn set_table_style(&mut self, id: SheetId, number: u32, style: crate::filter::TableStyleInfo) -> Result {
        self.allowed(id, |_| false)?;
        self.table_mut(id, number)?.style = style;
        Ok(())
    }

    pub fn rename_table(&mut self, id: SheetId, number: u32, name: &str) -> Result {
        let old = self.table(id, number)?.name.clone();
        if *old == *name {
            return Ok(());
        }
        if !Self::is_valid_name(name) {
            return Err(WorkbookError::InvalidName.into());
        }
        if !same(&old, name) && (self.table_named(name).is_some() || self.name_at(name, None).is_some()) {
            return Err(EditError::Invalid("A table or a name with this name exists already."));
        }
        let name: Arc<str> = name.into();
        self.table_mut(id, number)?.name = name.clone();
        self.map_table_references(|reference, _| {
            let is_own = reference.table.as_ref().is_some_and(|table| same(table, &old));
            is_own.then(|| TableReference { table: Some(name.clone()), ..reference.clone() })
        });
        Ok(())
    }

    fn map_table_references(&mut self, map: impl Fn(&TableReference, SheetId) -> Option<TableReference>) {
        self.map_formulas(|expression, sheet| {
            let mut is_changed = false;
            let new = expression.map(&mut |part| {
                let Expression::Table(reference) = part else { return None };
                let new = map(reference, sheet)?;
                is_changed = true;
                Some(Expression::Table(new))
            });
            is_changed.then_some(new)
        });
    }

    fn rename_column(&mut self, id: SheetId, number: u32, column: usize, name: Arc<str>) -> Result {
        let table = self.table(id, number)?;
        let (old, table_name) = (table.columns[column].name.clone(), table.name.clone());
        if old == name {
            return Ok(());
        }
        self.table_mut(id, number)?.columns[column].name = name.clone();
        self.map_table_references(|reference, sheet| {
            // Without a name it is the table of the formula, which is on its worksheet.
            let is_own = reference.table.as_ref().map_or(sheet == id, |table| same(table, &table_name));
            let (first, last) = reference.columns.as_ref().filter(|_| is_own)?;
            let new = |column: &Arc<str>| if same(column, &old) { name.clone() } else { column.clone() };
            let has_old = same(first, &old) || last.as_ref().is_some_and(|last| same(last, &old));
            let columns = Some((new(first), last.as_ref().map(new)));
            has_old.then(|| TableReference { columns, ..reference.clone() })
        });
        Ok(())
    }

    /// Lets tables follow what was typed into `range`: headers name their columns, cells next to a
    /// table become a part of it, and a formula fills its column.
    pub(crate) fn complete_tables(&mut self, id: SheetId, range: RangeRef, is_formula: bool) -> Result {
        let Some(sheet) = self.sheet(id).filter(|sheet| !sheet.tables.is_empty()) else { return Ok(()) };
        for table in sheet.tables.clone().iter() {
            let header = RangeRef { end: CellRef::new(table.range.start.row, table.range.end.column), ..table.range };
            if let Some(common) = header.intersection(&range).filter(|_| table.has_header) {
                for at in common.start.column..=common.end.column {
                    let column = (at - table.range.start.column) as usize;
                    let text = self.shown_text(id, CellRef::new(header.start.row, at));
                    let columns = self.table(id, table.id)?.columns.clone();
                    self.rename_column(id, table.id, column, unique_name(&columns, column, &text))?;
                }
                self.write_headers(id, table.id)?;
            }
            let (start, end) = (table.range.start, table.range.end);
            let has_content = self.sheet(id).is_some_and(|sheet| sheet.cells.used_range_in(range).is_some());
            let is_below = range.start.row == end.row + 1
                && !table.has_totals
                && range.start.column >= start.column
                && range.end.column <= end.column;
            let is_beside = range.start.column == end.column + 1
                && range.start.row >= start.row
                && range.end.row <= end.row
                && range.end.column < MAX_COLUMNS;
            if has_content && (is_below || is_beside) {
                let grown = table.range.union(&range);
                let is_free = self.sheet(id).is_some_and(|sheet| {
                    let is_hit = |other: &RangeRef| other.intersection(&grown).is_some();
                    // Cells that were there before are not taken in.
                    let added = super::ranged::subtract(grown, table.range);
                    let others = added.iter().flat_map(|part| super::ranged::subtract(*part, range));
                    !sheet.tables.iter().any(|other| other.id != table.id && is_hit(&other.range))
                        && !sheet.merges.iter().any(is_hit)
                        && others.into_iter().all(|part| sheet.cells.used_range_in(part).is_none())
                });
                if is_free {
                    self.resize_table(id, table.id, grown)?;
                }
            }
            if is_formula && range.is_single_cell() {
                self.fill_column_of(id, table.id, range.start)?;
            }
        }
        Ok(())
    }

    /// Makes a formula that was typed into an empty column of a table the formula of the column.
    fn fill_column_of(&mut self, id: SheetId, number: u32, cell: CellRef) -> Result {
        let table = self.table(id, number)?.clone();
        let Some(data) = table.data_range().filter(|data| data.contains(cell)) else { return Ok(()) };
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        let Some(formula) = sheet.cells.formula(cell).cloned() else { return Ok(()) };
        let column = RangeRef::new(CellRef::new(data.start.row, cell.column), CellRef::new(data.end.row, cell.column));
        let is_alone = column.cells().filter(|other| *other != cell).all(|other| {
            matches!(sheet.cells.value(other), CellValue::Empty) && sheet.cells.formula(other).is_none()
        });
        if !is_alone {
            return Ok(());
        }
        for other in column.cells() {
            sheet.cells.set_formula(other, Some(formula.clone()));
        }
        let expression = Arc::new(formula.at(column.start));
        let at = (cell.column - table.range.start.column) as usize;
        self.table_mut(id, number)?.columns[at].formula = Some(expression);
        Ok(())
    }

    /// The style a table has: one of the workbook, or a built-in one.
    pub fn table_style(&self, name: &str) -> Option<TableStyle> {
        self.table_styles.iter().find(|style| &*style.name == name).cloned().or_else(|| built_in_table_style(name))
    }

    /// How the style of a table formats one of its cells, beneath the format of the cell itself.
    pub fn table_look(&self, table: &Table, cell: CellRef) -> StyleChange {
        match table.style.name.as_ref().and_then(|name| self.table_style(name)) {
            Some(style) => style_of_cell(&style, table, cell),
            None => StyleChange::default(),
        }
    }
}

/// A format with a change beneath it: what the format says itself stays.
fn under(style: &CellStyle, change: &StyleChange) -> CellStyle {
    let mut new = style.clone();
    let default = CellStyle::default();
    if style.fill.is_none() {
        if let Some(fill) = &change.fill {
            new.fill = fill.clone();
        }
    }
    if style.font.color == default.font.color || style.font.color == Color::Automatic {
        new.font.color = change.font_color.unwrap_or(style.font.color);
    }
    new.font.bold |= change.bold == Some(true);
    new.font.italic |= change.italic == Some(true);
    let borders = &mut new.borders;
    for (own, other) in [
        (&mut borders.left, change.left),
        (&mut borders.right, change.right),
        (&mut borders.top, change.top),
        (&mut borders.bottom, change.bottom),
    ] {
        if own.is_none() {
            *own = other.unwrap_or_default();
        }
    }
    new
}

/// What a table style makes of a cell of a table.
pub fn style_of_cell(style: &TableStyle, table: &Table, cell: CellRef) -> StyleChange {
    let range = table.range;
    if !range.contains(cell) {
        return StyleChange::default();
    }
    let (row, column) = (cell.row - range.start.row, cell.column - range.start.column);
    let (last_row, last_column) = (range.row_count() - 1, range.column_count() - 1);
    let is_header = table.has_header && row == 0;
    let is_total = table.has_totals && row == last_row;
    let data_row = row - u32::from(table.has_header && row > 0);
    let size = |element: TableStyleElement| {
        style.elements.iter().find(|(known, ..)| *known == element).map_or(1, |(_, size, _)| (*size).max(1))
    };
    // Whether a stripe is the first or the second, and where the cell is in it.
    let stripe = |at: u32, first: TableStyleElement, second: TableStyleElement| {
        let (a, b) = (size(first), size(second));
        let place = at % (a + b);
        if place < a { (true, place, a) } else { (false, place - a, b) }
    };
    let data_rows = last_row + 1 - u32::from(table.has_header) - u32::from(table.has_totals);
    let mut result = StyleChange::default();
    for (element, _, change) in &style.elements {
        // The part of the table the change is for, as the edges of it that the cell is at.
        let edges = |left: bool, right: bool, top: bool, bottom: bool| StyleChange {
            left: if left { change.left } else { change.inner_vertical },
            right: if right { change.right } else { change.inner_vertical },
            top: if top { change.top } else { change.inner_horizontal },
            bottom: if bottom { change.bottom } else { change.inner_horizontal },
            inner_horizontal: None,
            inner_vertical: None,
            ..change.clone()
        };
        let (is_left, is_right) = (column == 0, column == last_column);
        let (is_top, is_bottom) = (row == 0, row == last_row);
        let new = match element {
            TableStyleElement::WholeTable => edges(is_left, is_right, is_top, is_bottom),
            TableStyleElement::HeaderRow if is_header => edges(is_left, is_right, true, true),
            TableStyleElement::TotalRow if is_total => edges(is_left, is_right, true, true),
            TableStyleElement::FirstColumn if table.style.first_column && is_left => edges(true, true, is_top, is_bottom),
            TableStyleElement::LastColumn if table.style.last_column && is_right => edges(true, true, is_top, is_bottom),
            TableStyleElement::FirstRowStripe | TableStyleElement::SecondRowStripe
                if table.style.row_stripes && !is_header && !is_total =>
            {
                let (is_first, place, size) =
                    stripe(data_row, TableStyleElement::FirstRowStripe, TableStyleElement::SecondRowStripe);
                if is_first != (*element == TableStyleElement::FirstRowStripe) {
                    continue;
                }
                edges(is_left, is_right, place == 0, place == size - 1 || data_row + 1 == data_rows)
            }
            TableStyleElement::FirstColumnStripe | TableStyleElement::SecondColumnStripe
                if table.style.column_stripes && !is_header && !is_total =>
            {
                let (is_first, place, size) =
                    stripe(column, TableStyleElement::FirstColumnStripe, TableStyleElement::SecondColumnStripe);
                if is_first != (*element == TableStyleElement::FirstColumnStripe) {
                    continue;
                }
                edges(place == 0, place == size - 1 || is_right, data_row == 0, data_row + 1 == data_rows)
            }
            TableStyleElement::FirstHeaderCell if is_header && is_left && table.style.first_column => change.clone(),
            TableStyleElement::LastHeaderCell if is_header && is_right && table.style.last_column => change.clone(),
            TableStyleElement::FirstTotalCell if is_total && is_left && table.style.first_column => change.clone(),
            TableStyleElement::LastTotalCell if is_total && is_right && table.style.last_column => change.clone(),
            _ => continue,
        };
        // A later part covers an earlier one.
        result = new.or(&result);
    }
    result
}

/// One of the styles that Excel has for tables: `TableStyleLight1` to 21, `Medium1` to 28 and
/// `Dark1` to 11.
pub fn built_in_table_style(name: &str) -> Option<TableStyle> {
    use TableStyleElement as Part;
    let rest = name.strip_prefix("TableStyle")?;
    let digits = rest.find(|c: char| c.is_ascii_digit())?;
    let (family, number) = (&rest[..digits], rest[digits..].parse::<u32>().ok()?);
    let limit = match family {
        "Light" => 21,
        "Medium" => 28,
        "Dark" => 11,
        _ => return None,
    };
    if !(1..=limit).contains(&number) {
        return None;
    }
    // In each family the first of seven styles is black and white, and the others have the accents.
    let (group, accent) = ((number - 1) / 7, (number - 1) % 7);
    let is_plain = accent == 0;
    let base = if is_plain { 1 } else { accent as u8 + 3 };
    let color = |tint: f64| Color::theme(base, tint);
    // The plain styles are gray where the others have a lighter accent.
    let light = |accent_tint: f64, gray_tint: f64| if is_plain { Color::theme(0, gray_tint) } else { color(accent_tint) };
    let (tint_80, tint_60) = (0.799_981_688_894_314_4, 0.599_993_896_298_104_8);
    let (pale, paler) = (light(tint_60, -0.249_977_111_117_893), light(tint_80, -0.149_998_474_074_526_2));
    let line = |style: BorderStyle, color: Color| Some(Border::new(style, color));
    let thin = |color: Color| line(BorderStyle::Thin, color);
    let white = Color::theme(0, 0.0);
    let black = Color::theme(1, 0.0);
    let solid = |color: Color| Some(Fill::solid(color));
    let bold = StyleChange { bold: Some(true), ..Default::default() };
    let text = |color: Color| StyleChange { font_color: Some(color), ..Default::default() };
    let filled = |fill: Color, font: Color| StyleChange { bold: Some(true), fill: solid(fill), font_color: Some(font), ..Default::default() };
    let outline = |border: Option<Border>| StyleChange { left: border, right: border, top: border, bottom: border, ..Default::default() };
    let stripe = |fill: Color| StyleChange { fill: solid(fill), ..Default::default() };
    let mut elements: Vec<(Part, StyleChange)> = Vec::new();
    match (family, group) {
        ("Light", 0) => {
            let own = if is_plain { black } else { color(-0.249_977_111_117_893) };
            elements.push((Part::WholeTable, StyleChange { top: thin(color(0.0)), bottom: thin(color(0.0)), ..text(own) }));
            elements.push((Part::FirstRowStripe, stripe(paler)));
            elements.push((Part::FirstColumnStripe, stripe(paler)));
            elements.push((Part::HeaderRow, StyleChange { bottom: thin(color(0.0)), ..bold.clone().or(&text(own)) }));
            elements.push((Part::TotalRow, StyleChange { top: thin(color(0.0)), ..bold.clone() }));
            elements.push((Part::FirstColumn, bold.clone()));
            elements.push((Part::LastColumn, bold.clone()));
        }
        ("Light", 1) => {
            elements.push((Part::WholeTable, outline(thin(color(0.0))).or(&text(black))));
            elements.push((Part::FirstRowStripe, StyleChange { top: thin(color(0.0)), bottom: thin(color(0.0)), ..Default::default() }));
            elements.push((Part::FirstColumnStripe, StyleChange { left: thin(color(0.0)), right: thin(color(0.0)), ..Default::default() }));
            elements.push((Part::HeaderRow, filled(color(0.0), white)));
            elements.push((Part::TotalRow, StyleChange { top: line(BorderStyle::Double, color(0.0)), ..bold.clone() }));
            elements.push((Part::FirstColumn, bold.clone()));
            elements.push((Part::LastColumn, bold.clone()));
        }
        ("Light", _) => {
            let inner = StyleChange { inner_horizontal: thin(color(0.0)), inner_vertical: thin(color(0.0)), ..outline(thin(color(0.0))) };
            elements.push((Part::WholeTable, inner.or(&text(black))));
            elements.push((Part::FirstRowStripe, stripe(paler)));
            elements.push((Part::FirstColumnStripe, stripe(paler)));
            elements.push((Part::HeaderRow, StyleChange { bottom: line(BorderStyle::Medium, color(0.0)), ..bold.clone() }));
            elements.push((Part::TotalRow, StyleChange { top: line(BorderStyle::Double, color(0.0)), ..bold.clone() }));
            elements.push((Part::FirstColumn, bold.clone()));
            elements.push((Part::LastColumn, bold.clone()));
        }
        ("Medium", 0) => {
            let border = thin(light(0.399_975_585_192_419, 0.0)).map(|border| if is_plain { Border::new(border.style, black) } else { border });
            elements.push((Part::WholeTable, StyleChange { inner_horizontal: border, ..outline(border) }.or(&text(black))));
            elements.push((Part::FirstRowStripe, stripe(paler)));
            elements.push((Part::FirstColumnStripe, stripe(paler)));
            elements.push((Part::HeaderRow, filled(color(0.0), white)));
            elements.push((Part::TotalRow, StyleChange { top: line(BorderStyle::Double, color(0.0)), ..bold.clone() }));
            elements.push((Part::FirstColumn, bold.clone()));
            elements.push((Part::LastColumn, bold.clone()));
        }
        ("Medium", 1) => {
            let whole = StyleChange { inner_horizontal: thin(white), inner_vertical: thin(white), fill: solid(paler), ..text(black) };
            elements.push((Part::WholeTable, whole));
            elements.push((Part::FirstRowStripe, stripe(pale)));
            elements.push((Part::FirstColumnStripe, stripe(pale)));
            elements.push((Part::LastColumn, filled(color(0.0), white)));
            elements.push((Part::FirstColumn, filled(color(0.0), white)));
            elements.push((Part::HeaderRow, StyleChange { bottom: line(BorderStyle::Thick, white), ..filled(color(0.0), white) }));
            elements.push((Part::TotalRow, StyleChange { top: line(BorderStyle::Thick, white), ..filled(color(0.0), white) }));
        }
        ("Medium", 2) => {
            let medium = line(BorderStyle::Medium, black);
            let whole = StyleChange { top: medium, bottom: medium, ..text(black) };
            let gray = Color::theme(0, -0.149_998_474_074_526_2);
            elements.push((Part::WholeTable, whole));
            elements.push((Part::FirstRowStripe, stripe(gray)));
            elements.push((Part::FirstColumnStripe, stripe(gray)));
            elements.push((Part::LastColumn, filled(color(0.0), white)));
            elements.push((Part::FirstColumn, filled(color(0.0), white)));
            elements.push((Part::HeaderRow, StyleChange { top: medium, bottom: medium, ..filled(color(0.0), white) }));
            elements.push((Part::TotalRow, StyleChange { top: line(BorderStyle::Double, black), ..Default::default() }));
        }
        ("Medium", _) => {
            let border = thin(if is_plain { black } else { color(0.399_975_585_192_419) });
            let whole = StyleChange { inner_horizontal: border, inner_vertical: border, fill: solid(paler), ..outline(border) };
            elements.push((Part::WholeTable, whole.or(&text(black))));
            elements.push((Part::FirstRowStripe, stripe(pale)));
            elements.push((Part::FirstColumnStripe, stripe(pale)));
            elements.push((Part::HeaderRow, bold.clone()));
            elements.push((Part::TotalRow, StyleChange { top: line(BorderStyle::Medium, color(0.0)), ..bold.clone() }));
            elements.push((Part::FirstColumn, bold.clone()));
            elements.push((Part::LastColumn, bold.clone()));
        }
        (_, 0) => {
            let (own, darker, darkest) = if is_plain {
                (Color::theme(1, 0.449_995_422_223_578_6), Color::theme(1, 0.249_977_111_117_893), Color::theme(1, 0.149_998_474_074_526_2))
            } else {
                (color(0.0), color(-0.249_977_111_117_893), color(-0.499_984_740_745_262))
            };
            elements.push((Part::WholeTable, StyleChange { fill: solid(own), ..text(white) }));
            elements.push((Part::FirstRowStripe, stripe(darker)));
            elements.push((Part::FirstColumnStripe, stripe(darker)));
            elements.push((Part::LastColumn, StyleChange { left: line(BorderStyle::Medium, white), ..filled(darker, white) }));
            elements.push((Part::FirstColumn, StyleChange { right: line(BorderStyle::Medium, white), ..filled(darker, white) }));
            elements.push((Part::HeaderRow, StyleChange { bottom: line(BorderStyle::Medium, white), ..filled(black, white) }));
            elements.push((Part::TotalRow, StyleChange { top: line(BorderStyle::Medium, white), ..filled(darkest, white) }));
        }
        _ => {
            // Dark 8 to 11: two colors, of which the second is that of the headers.
            let (cells, header) = match number {
                8 => (None, black),
                9 => (Some(4), Color::theme(5, 0.0)),
                10 => (Some(6), Color::theme(7, 0.0)),
                _ => (Some(8), Color::theme(9, 0.0)),
            };
            let shade = |tint: f64, gray: f64| cells.map_or(Color::theme(0, gray), |index| Color::theme(index, tint));
            let (pale, paler) = (shade(tint_60, -0.349_986_266_670_735_8), shade(tint_80, -0.149_998_474_074_526_2));
            elements.push((Part::WholeTable, StyleChange { fill: solid(paler), ..text(black) }));
            elements.push((Part::FirstRowStripe, stripe(pale)));
            elements.push((Part::FirstColumnStripe, stripe(pale)));
            elements.push((Part::HeaderRow, StyleChange { bold: None, ..filled(header, white) }));
            elements.push((Part::TotalRow, StyleChange { top: line(BorderStyle::Double, black), ..bold.clone() }));
            elements.push((Part::FirstColumn, bold.clone()));
            elements.push((Part::LastColumn, bold));
        }
    }
    elements.sort_by_key(|(part, _)| *part);
    debug_assert!(elements.iter().all(|(_, change)| change.font_size != Some(Exact(0.0))));
    Some(TableStyle {
        name: name.into(),
        for_tables: true,
        for_pivot_tables: false,
        elements: elements.into_iter().map(|(part, change)| (part, 1, change)).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::super::Document;
    use super::*;

    fn with_table() -> (Document, SheetId, u32) {
        let mut document = document(&[("A1", "Item"), ("B1", "Price"), ("A2", "x"), ("B2", "2"), ("A3", "y"), ("B3", "3")]);
        let sheet = document.workbook().active_sheet;
        let table = document.edit("", |workbook| workbook.create_table(sheet, range("A1:B3"), true, None)).unwrap();
        (document, sheet, table)
    }

    fn table(document: &Document) -> Table {
        document.workbook().active().unwrap().tables[0].clone()
    }

    #[test]
    fn a_table_grows_with_what_is_typed_next_to_it() {
        let (mut document, _, _) = with_table();
        type_in(&mut document, "B4", "4").unwrap();
        assert_eq!(table(&document).range, range("A1:B4"));
        type_in(&mut document, "C1", "Double").unwrap();
        assert_eq!((table(&document).range, &*table(&document).columns[2].name), (range("A1:C4"), "Double"));
        type_in(&mut document, "C3", "=[@Price]*2").unwrap();
        assert_eq!(shown_all(&document, "C2:C4"), ["4", "6", "8"]);
        type_in(&mut document, "B5", "5").unwrap();
        assert_eq!(shown(&document, "C5"), "10");
        // Far away nothing happens.
        type_in(&mut document, "A9", "z").unwrap();
        assert_eq!(table(&document).range, range("A1:C5"));
    }

    #[test]
    fn formulas_follow_the_names_of_columns() {
        let (mut document, sheet, number) = with_table();
        type_in(&mut document, "E1", "=SUM(Table1[Price])").unwrap();
        assert_eq!(shown(&document, "E1"), "5");
        type_in(&mut document, "B1", "Cost").unwrap();
        assert_eq!((typed(&document, "E1"), shown(&document, "E1")), ("=SUM(Table1[Cost])".into(), "5".into()));
        type_in(&mut document, "B1", "Item").unwrap();
        assert_eq!((shown(&document, "B1"), typed(&document, "E1")), ("Item2".into(), "=SUM(Table1[Item2])".into()));
        document.edit("", |workbook| workbook.rename_table(sheet, number, "Sales")).unwrap();
        assert_eq!(typed(&document, "E1"), "=SUM(Sales[Item2])");
        document.edit("", |workbook| workbook.convert_to_range(sheet, number)).unwrap();
        assert_eq!((typed(&document, "E1"), shown(&document, "E1")), ("=SUM($B$2:$B$3)".into(), "5".into()));
        let style = document.workbook().style_id(sheet, cell("A1"));
        assert_eq!(document.workbook().styles.get(style).fill, Fill::solid(Color::theme(4, 0.0)));
    }

    #[test]
    fn totals_and_headers_come_and_go() {
        let (mut document, sheet, number) = with_table();
        type_in(&mut document, "B4", "9").unwrap();
        document.undo();
        type_in(&mut document, "A5", "below").unwrap();
        document.edit("", |workbook| workbook.set_table_totals(sheet, number, true)).unwrap();
        assert_eq!((shown_all(&document, "A4:B4"), typed(&document, "B4")), (vec!["Total".into(), "5".into()], "=SUBTOTAL(109,Table1[Price])".into()));
        document.edit("", |workbook| workbook.set_totals_function(sheet, number, 1, TotalsFunction::Maximum)).unwrap();
        assert_eq!(shown(&document, "B4"), "3");
        document.edit("", |workbook| workbook.set_table_totals(sheet, number, false)).unwrap();
        assert_eq!((shown(&document, "B4"), table(&document).range), (String::new(), range("A1:B3")));
        document.edit("", |workbook| workbook.set_table_header(sheet, number, false)).unwrap();
        assert_eq!((shown(&document, "A1"), table(&document).range), (String::new(), range("A2:B3")));
        document.edit("", |workbook| workbook.set_table_header(sheet, number, true)).unwrap();
        assert_eq!((shown(&document, "A1"), table(&document).range), ("Item".into(), range("A1:B3")));
    }

    #[test]
    fn a_table_without_headers_gets_some() {
        let mut document = document(&[("A1", "1"), ("A2", "2"), ("A3", "=SUM(A1:A2)")]);
        let sheet = document.workbook().active_sheet;
        document.edit("", |workbook| workbook.create_table(sheet, range("A1:A2"), false, None)).unwrap();
        assert_eq!(shown_all(&document, "A1:A4"), ["Column1", "1", "2", "3"]);
        assert_eq!(typed(&document, "A4"), "=SUM(A2:A3)");
    }

    #[test]
    fn rows_in_a_table_take_all_its_columns() {
        let (mut document, sheet, _) = with_table();
        type_in(&mut document, "D3", "beside").unwrap();
        document.edit("", |workbook| workbook.insert_cells(sheet, range("A3"), Shift::Vertical)).unwrap();
        assert_eq!(shown_all(&document, "A2:B4"), ["x", "2", "", "", "y", "3"]);
        assert_eq!((table(&document).range, shown(&document, "D3")), (range("A1:B4"), "beside".into()));
        let error = document.edit("", |workbook| workbook.delete_cells(sheet, range("A1"), Shift::Vertical));
        assert!(matches!(error, Err(EditError::Invalid(_))));
    }

    #[test]
    fn all_built_in_styles_exist() {
        for (family, count) in [("Light", 21), ("Medium", 28), ("Dark", 11)] {
            for number in 1..=count {
                let style = built_in_table_style(&format!("TableStyle{family}{number}")).unwrap();
                assert!(style.elements.len() >= 7);
            }
            assert!(built_in_table_style(&format!("TableStyle{family}{}", count + 1)).is_none());
        }
        let (document, _, _) = with_table();
        let look = |at: &str| document.workbook().table_look(&table(&document), cell(at));
        assert_eq!((look("A1").bold, look("A1").fill), (Some(true), Some(Fill::solid(Color::theme(4, 0.0)))));
        assert_ne!(look("A2").fill, look("A3").fill);
        assert!(look("C1").is_empty());
    }
}
