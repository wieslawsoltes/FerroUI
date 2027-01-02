//! The commands that work on data: duplicates, texts in columns, sums, validation.

use super::{check_count, EditError, Entry, Result, Shift};
use crate::address::{CellRef, RangeRef, MAX_COLUMNS};
use crate::calc::{evaluate, CalculationEnvironment, Key};
use crate::date::DateSystem;
use crate::formula::{Area, CellPart, Expression, Formula, FormulaKind, Reference, SheetPrefix};
use crate::store::Cell;
use crate::style::StyleChange;
use crate::validation::{DataValidation, ValidationKind};
use crate::value::CellValue;
use crate::workbook::{DefinedName, Workbook, WorkbookError};
use crate::worksheet::SheetId;
use std::sync::Arc;

/// What removing duplicates did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Duplicates {
    pub removed: u32,
    pub kept: u32,
}

/// What the status bar tells about the selected cells.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SelectionSummary {
    /// The cells with something in them, and those with numbers.
    pub count: u64,
    pub numbers: u64,
    pub sum: f64,
    pub minimum: f64,
    pub maximum: f64,
}

impl SelectionSummary {
    pub fn average(&self) -> Option<f64> {
        (self.numbers > 0).then_some(self.sum / self.numbers as f64)
    }
}

/// What a part of a text becomes in its column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColumnFormat {
    #[default]
    General,
    Text,
    /// A date in the order of day, month and year.
    DayMonthYear,
    YearMonthDay,
    /// The column is left out.
    Skip,
}

/// How texts are split into columns.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextColumns {
    /// The characters between the columns.
    pub delimiters: Vec<char>,
    /// Several delimiters in a row are one.
    pub merge_delimiters: bool,
    /// Delimiters between two of these characters do not count.
    pub quote: Option<char>,
    /// Where the columns begin, in characters, where they have a fixed width.
    pub breaks: Vec<usize>,
    pub formats: Vec<ColumnFormat>,
}

impl TextColumns {
    /// The columns of a text.
    pub fn split(&self, text: &str) -> Vec<String> {
        if !self.breaks.is_empty() {
            let characters: Vec<char> = text.chars().collect();
            let mut begin = 0;
            let ends = self.breaks.iter().copied().filter(|at| *at > 0).chain([characters.len()]);
            return ends
                .map(|end| {
                    let end = end.clamp(begin, characters.len());
                    let part: String = characters[begin..end].iter().collect();
                    begin = end;
                    part.trim().to_owned()
                })
                .collect();
        }
        let mut parts = vec![String::new()];
        let mut characters = text.chars().peekable();
        let mut is_quoted = false;
        while let Some(character) = characters.next() {
            let is_start = parts.last().is_some_and(String::is_empty);
            let Some(last) = parts.last_mut() else { break };
            if Some(character) == self.quote && (is_quoted || is_start) {
                if is_quoted && characters.peek() == Some(&character) {
                    characters.next();
                    last.push(character);
                } else {
                    is_quoted = !is_quoted;
                }
            } else if !is_quoted && self.delimiters.contains(&character) {
                if !(self.merge_delimiters && is_start && parts.len() > 1) {
                    parts.push(String::new());
                }
            } else {
                last.push(character);
            }
        }
        parts
    }
}

fn is_blank(cell: &Cell) -> bool {
    cell.formula.is_none() && matches!(cell.value, CellValue::Empty)
}

impl Workbook {
    /// Deletes the rows of a range that repeat an earlier one in all of `columns`, which are
    /// counted from the first of the range. What is below moves up.
    pub fn remove_duplicates(&mut self, id: SheetId, range: RangeRef, columns: &[u32], has_headers: bool) -> Result<Duplicates> {
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        let used = sheet.cells.used_range_in(range).ok_or(EditError::NoData)?;
        let table = sheet.tables.iter().find(|table| table.range.intersection(&range).is_some()).cloned();
        let mut range = RangeRef { end: CellRef::new(used.end.row, range.end.column), ..range };
        if let Some(data) = table.as_ref().and_then(|table| table.data_range()) {
            range = data;
        } else if has_headers {
            range.start.row += 1;
        }
        if range.start.row > range.end.row || columns.is_empty() {
            return Err(EditError::NoData);
        }
        self.editable(id, range)?;
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        if sheet.merges.iter().any(|merge| merge.intersection(&range).is_some()) {
            return Err(EditError::Merged);
        }
        let mut known = rustc_hash::FxHashSet::default();
        let rows = range.start.row..=range.end.row;
        let kept: Vec<u32> = rows
            .filter(|row| {
                let key: Vec<Key> = columns
                    .iter()
                    .map(|column| Key::from(&sheet.cells.value(CellRef::new(*row, range.start.column + column))))
                    .collect();
                known.insert(key)
            })
            .collect();
        let removed = range.row_count() - kept.len() as u32;
        if removed == 0 {
            return Ok(Duplicates { removed, kept: kept.len() as u32 });
        }
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        for column in range.start.column..=range.end.column {
            let cells: Vec<Cell> = kept.iter().map(|row| sheet.cells.cell(CellRef::new(*row, column))).collect();
            for (row, (old, cell)) in (range.start.row..).zip(kept.iter().zip(cells)) {
                if row != *old {
                    sheet.cells.set_cell(CellRef::new(row, column), cell);
                }
            }
        }
        let rest = RangeRef { start: CellRef::new(range.end.row + 1 - removed, range.start.column), ..range };
        if table.is_some() {
            self.delete_cells(id, rest, Shift::Vertical)?;
        } else {
            sheet.cells.clear(rest);
        }
        Ok(Duplicates { removed, kept: kept.len() as u32 })
    }

    /// Splits the texts of a column into the columns from `target` on.
    pub fn text_to_columns(&mut self, id: SheetId, range: RangeRef, target: CellRef, options: &TextColumns, now: f64) -> Result {
        if range.column_count() != 1 {
            return Err(EditError::SeveralRanges);
        }
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        let used = sheet.cells.used_range_in(range).ok_or(EditError::NoData)?;
        let mut rows = Vec::new();
        for row in used.start.row..=used.end.row {
            let text = self.shown_text(id, CellRef::new(row, range.start.column));
            rows.push((row - range.start.row, options.split(&text)));
        }
        let format = |at: usize| options.formats.get(at).copied().unwrap_or_default();
        let width = rows.iter().map(|(_, parts)| parts.len()).max().unwrap_or(0);
        if target.column as usize + width > MAX_COLUMNS as usize {
            return Err(EditError::OutOfSpace);
        }
        let height = used.end.row - range.start.row;
        let end = target.offset(i64::from(height), width.saturating_sub(1) as i64).ok_or(EditError::OutOfSpace)?;
        let goal = RangeRef { start: target, end };
        self.editable(id, goal)?;
        let as_text = StyleChange { number_format: Some("@".into()), ..Default::default() };
        for (offset, parts) in rows {
            let parts = parts.iter().enumerate().filter(|(at, _)| format(*at) != ColumnFormat::Skip);
            for (column, (at, part)) in (target.column..).zip(parts) {
                let cell = CellRef::new(target.row + offset, column);
                let text = match format(at) {
                    ColumnFormat::Text => {
                        self.format(id, &[RangeRef::cell(cell)], &as_text)?;
                        part.clone()
                    }
                    ColumnFormat::DayMonthYear => in_order(part, [1, 0, 2]),
                    ColumnFormat::YearMonthDay => in_order(part, [1, 2, 0]),
                    _ => part.clone(),
                };
                let text = if format(at) != ColumnFormat::Text && text.trim_start().starts_with(['=', '+', '@']) {
                    format!("'{text}")
                } else {
                    text
                };
                self.put(id, &[RangeRef::cell(cell)], cell, Entry { text: &text, now })?;
            }
        }
        self.complete_tables(id, goal, false)
    }

    /// Counts and sums the cells of a selection. Cells in two of the ranges count once for each.
    pub fn summary(&self, id: SheetId, ranges: &[RangeRef]) -> SelectionSummary {
        let mut summary = SelectionSummary { minimum: f64::INFINITY, maximum: f64::NEG_INFINITY, ..Default::default() };
        let Some(sheet) = self.sheet(id) else { return SelectionSummary::default() };
        let mut total = crate::calc::Sum::default();
        for range in ranges {
            sheet.cells.for_each(*range, |cell, value| {
                if sheet.is_filtered_out(cell.row) {
                    return;
                }
                summary.count += u64::from(!matches!(value, CellValue::Empty));
                if let CellValue::Number(number) = value {
                    summary.numbers += 1;
                    total.add(number);
                    summary.minimum = summary.minimum.min(number);
                    summary.maximum = summary.maximum.max(number);
                }
            });
        }
        if summary.numbers == 0 {
            (summary.minimum, summary.maximum) = (0.0, 0.0);
        }
        summary.sum = total.total();
        summary
    }

    /// The numbers that a sum in a cell would most likely be for: those above it, or else to its left.
    pub fn range_to_sum(&self, id: SheetId, cell: CellRef) -> Option<RangeRef> {
        let sheet = self.sheet(id)?;
        let is_number = |cell: CellRef| matches!(sheet.cells.value(cell), CellValue::Number(_));
        let run = |step: fn(CellRef) -> Option<CellRef>| {
            let mut at = step(cell)?;
            // Empty cells between are skipped.
            for _ in 0..1_000 {
                if !matches!(sheet.cells.value(at), CellValue::Empty) {
                    break;
                }
                at = step(at)?;
            }
            let end = at;
            if !is_number(end) {
                return None;
            }
            let mut start = end;
            while let Some(next) = step(start).filter(|next| is_number(*next)) {
                start = next;
            }
            Some(RangeRef { start, end })
        };
        let up = |cell: CellRef| cell.offset(-1, 0);
        let left = |cell: CellRef| cell.offset(0, -1);
        run(up).or_else(|| run(left))
    }

    /// Writes sums, or another function such as `AVERAGE`, next to the numbers of a range: below
    /// each column, or to the right of a single row.
    pub fn sum_range(&mut self, id: SheetId, range: RangeRef, function: &str) -> Result<RangeRef> {
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        let used = sheet.cells.used_range_in(range).ok_or(EditError::NoData)?;
        let is_row = range.row_count() == 1;
        let last = |cells: RangeRef| sheet.cells.used_range_in(cells).is_none();
        // An empty last row or column of the selection takes the sums.
        let bottom = RangeRef { start: CellRef::new(range.end.row, range.start.column), ..range };
        let right = RangeRef { start: CellRef::new(range.start.row, range.end.column), ..range };
        let call = |area: RangeRef| {
            let part = |index| CellPart { index, is_absolute: false };
            let corner = |cell: CellRef| (part(cell.row), part(cell.column));
            let area = Area::Range { first: corner(area.start), last: corner(area.end) };
            let argument = Expression::Reference(Reference { sheet: None, area });
            Expression::Call { name: function.to_uppercase().into(), arguments: vec![argument] }
        };
        let mut formulas = Vec::new();
        if is_row || (last(right) && !last(bottom)) {
            let has_room = last(right);
            let column = if has_room { range.end.column } else { range.end.column + 1 };
            let end = if has_room { range.end.column.saturating_sub(1) } else { range.end.column };
            check_count(u64::from(used.end.row - used.start.row))?;
            for row in used.start.row..=used.end.row {
                let area = RangeRef::new(CellRef::new(row, range.start.column), CellRef::new(row, end));
                formulas.push((CellRef::new(row, column), call(area)));
            }
        } else {
            let has_room = last(bottom);
            let row = match has_room {
                // Of whole columns, the sums are right below the numbers.
                true if range.is_whole_columns() => used.end.row + 1,
                true => range.end.row,
                false => range.end.row + 1,
            };
            let end = if has_room { used.end.row } else { range.end.row };
            let is_used = |column: &u32| {
                let cells = RangeRef::new(CellRef::new(range.start.row, *column), CellRef::new(end, *column));
                sheet.cells.used_range_in(cells).is_some()
            };
            for column in (used.start.column..=used.end.column).filter(is_used) {
                let area = RangeRef::new(CellRef::new(range.start.row, column), CellRef::new(end, column));
                formulas.push((CellRef::new(row, column), call(area)));
            }
        }
        let goal = formulas.iter().map(|(cell, _)| RangeRef::cell(*cell)).reduce(|a, b| a.union(&b)).ok_or(EditError::NoData)?;
        if goal.end.column >= MAX_COLUMNS || goal.end.row >= crate::MAX_ROWS {
            return Err(EditError::OutOfSpace);
        }
        let sheet = self.editable(id, goal)?;
        for (cell, expression) in formulas {
            sheet.cells.set_formula(cell, Some(Arc::new(Formula::new(expression, cell, FormulaKind::Dynamic))));
        }
        Ok(goal)
    }

    /// Makes a what-if table of a range: the formula at its corner, or those at its edges, for the
    /// inputs in its first row and column.
    pub fn create_data_table(
        &mut self,
        id: SheetId,
        range: RangeRef,
        row_input: Option<CellRef>,
        column_input: Option<CellRef>,
    ) -> Result {
        if range.row_count() < 2 || range.column_count() < 2 || (row_input.is_none() && column_input.is_none()) {
            return Err(EditError::NoData);
        }
        let inner = RangeRef { start: CellRef::new(range.start.row + 1, range.start.column + 1), ..range };
        check_count(inner.cell_count())?;
        let sheet = self.editable(id, inner)?;
        sheet.cells.clear_contents(inner);
        let kind = FormulaKind::DataTable { range: inner, row_input, column_input };
        let formula = Formula::new(Expression::Missing, inner.start, kind);
        sheet.cells.set_formula(inner.start, Some(Arc::new(formula)));
        Ok(())
    }

    /// Writes names into formulas in place of the cells that they stand for. Without `names`, all
    /// names are taken. Gives how many formulas changed.
    pub fn apply_names(&mut self, id: SheetId, areas: &[RangeRef], names: &[Arc<str>]) -> Result<usize> {
        let position = self.sheet_position(id).ok_or(WorkbookError::UnknownSheet)?;
        let is_wanted = |name: &DefinedName| {
            let is_named = names.is_empty() || names.iter().any(|own| own.eq_ignore_ascii_case(&name.name));
            is_named && name.sheet.is_none_or(|sheet| sheet == id) && !name.is_hidden && !name.is_built_in()
        };
        let known = self.names.iter().filter(|name| is_wanted(name));
        let known: Vec<((SheetId, RangeRef), Arc<str>)> =
            known.filter_map(|name| Some((self.range_of(name.expression.as_reference()?, id)?, name.name.clone()))).collect();
        let book = self.clone();
        let mut count = 0;
        self.map_cell_formulas(position, |cell, formula| {
            if !areas.iter().any(|area| area.contains(cell)) {
                return None;
            }
            let mut is_changed = false;
            let expression = formula.expression_at(cell).map_references(&mut |reference| {
                let range = book.range_of(reference, id);
                let name = range.and_then(|range| known.iter().find(|(own, _)| *own == range));
                is_changed |= name.is_some();
                name.map_or_else(
                    || Expression::Reference(reference.clone()),
                    |(_, name)| Expression::Name { sheet: None, name: name.clone() },
                )
            });
            count += usize::from(is_changed);
            is_changed.then(|| Arc::new(Formula { expression, origin: cell, ..Formula::clone(formula) }))
        });
        if count == 0 {
            return Err(EditError::NoData);
        }
        Ok(count)
    }

    /// Gives the cells of a range names from the texts in its first row and column.
    pub fn create_names(&mut self, id: SheetId, range: RangeRef, from_top: bool, from_left: bool) -> Result<usize> {
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        let prefix = SheetPrefix { workbook: None, first: sheet.name.clone(), last: None };
        let first = CellRef::new(range.start.row + u32::from(from_top), range.start.column + u32::from(from_left));
        if first.row > range.end.row || first.column > range.end.column {
            return Err(EditError::NoData);
        }
        let mut names = Vec::new();
        let mut add = |title: CellRef, cells: RangeRef| {
            let text = sheet.cells.value(title).to_string();
            let mut name: String = text
                .trim()
                .chars()
                .map(|character| if character.is_alphanumeric() || matches!(character, '_' | '.') { character } else { '_' })
                .collect();
            if name.is_empty() {
                return;
            }
            if !Self::is_valid_name(&name) {
                name.insert(0, '_');
            }
            if Self::is_valid_name(&name) {
                let area = Area::absolute(cells);
                names.push((name, Expression::Reference(Reference { sheet: Some(prefix.clone()), area })));
            }
        };
        if from_top {
            for column in first.column..=range.end.column {
                let cells = RangeRef::new(CellRef::new(first.row, column), CellRef::new(range.end.row, column));
                add(CellRef::new(range.start.row, column), cells);
            }
        }
        if from_left {
            for row in first.row..=range.end.row {
                let cells = RangeRef::new(CellRef::new(row, first.column), CellRef::new(row, range.end.column));
                add(CellRef::new(row, range.start.column), cells);
            }
        }
        let count = names.len();
        for (name, expression) in names {
            self.set_name(DefinedName {
                name: name.into(),
                sheet: None,
                expression: Arc::new(expression),
                comment: None,
                is_hidden: false,
            })?;
        }
        if count == 0 {
            Err(EditError::NoData)
        } else {
            Ok(count)
        }
    }

    /// The items of the list that a cell offers.
    pub fn list_items(&self, id: SheetId, cell: CellRef, environment: &CalculationEnvironment) -> Vec<String> {
        let Some(validation) = self.sheet(id).and_then(|sheet| sheet.validation_at(cell)) else { return Vec::new() };
        if validation.kind != ValidationKind::List {
            return Vec::new();
        }
        let origin = validation.ranges.first().map(|range| range.start).unwrap_or_default();
        match validation.formula1.as_deref() {
            Some(Expression::Text(items)) => items.split(',').map(|item| item.trim().to_owned()).collect(),
            Some(formula) => {
                let offset = (i64::from(cell.row) - i64::from(origin.row), i64::from(cell.column) - i64::from(origin.column));
                let formula = formula.copied_by(offset.0, offset.1);
                match crate::calc::evaluate_area(self, environment, &formula, id, cell) {
                    Ok(area) => {
                        let used = self.sheet(area.sheet).and_then(|sheet| sheet.cells.used_range_in(area.range));
                        let cells = used.into_iter().flat_map(RangeRef::cells).take(32_768);
                        cells.map(|cell| self.shown_text(area.sheet, cell)).filter(|text| !text.is_empty()).collect()
                    }
                    Err(values) => values.iter().map(ToString::to_string).filter(|text| !text.is_empty()).collect(),
                }
            }
            None => Vec::new(),
        }
    }

    /// The validation that the value of a cell breaks.
    pub fn broken_validation(&self, id: SheetId, cell: CellRef, environment: &CalculationEnvironment) -> Option<&DataValidation> {
        let sheet = self.sheet(id)?;
        let validation = sheet.validation_at(cell)?;
        (!self.is_valid(id, cell, validation, environment)).then_some(validation)
    }

    fn is_valid(&self, id: SheetId, cell: CellRef, validation: &DataValidation, environment: &CalculationEnvironment) -> bool {
        let Some(sheet) = self.sheet(id) else { return true };
        let value = match sheet.cells.formula(cell) {
            Some(formula) => evaluate(self, environment, &formula.expression, id, cell, formula.origin),
            None => sheet.cells.value(cell),
        };
        if validation.kind == ValidationKind::Any {
            return true;
        }
        if matches!(value, CellValue::Empty) {
            return validation.allow_blank;
        }
        let origin = validation.ranges.first().map(|range| range.start).unwrap_or_default();
        let limit = |formula: &Option<Arc<Expression>>| {
            let formula = formula.as_deref()?;
            match evaluate(self, environment, formula, id, cell, origin) {
                CellValue::Number(number) => Some(number),
                CellValue::Boolean(value) => Some(f64::from(u8::from(value))),
                CellValue::Empty => Some(0.0),
                _ => None,
            }
        };
        let number = match &value {
            CellValue::Number(number) => Some(*number),
            _ => None,
        };
        let compared = match validation.kind {
            ValidationKind::List => {
                let shown = self.shown_text(id, cell);
                let is_literal = matches!(validation.formula1.as_deref(), Some(Expression::Text(_)));
                let text = value.to_string();
                return self.list_items(id, cell, environment).iter().any(|item| {
                    let is = |text: &str| if is_literal { *item == text } else { item.to_lowercase() == text.to_lowercase() };
                    is(&shown) || is(&text)
                });
            }
            ValidationKind::Custom => {
                return limit(&validation.formula1).is_some_and(|number| number != 0.0);
            }
            ValidationKind::TextLength => Some(value.to_string().encode_utf16().count() as f64),
            ValidationKind::WholeNumber => number.filter(|number| number.fract() == 0.0),
            _ => number,
        };
        let Some(number) = compared else { return false };
        // A rule whose limits are errors lets everything pass.
        let Some(first) = limit(&validation.formula1) else { return true };
        validation.operator.compare(number, first, limit(&validation.formula2).unwrap_or(first))
    }

    /// The cells whose values break their validation, at most `limit` of them.
    pub fn invalid_cells(&self, id: SheetId, environment: &CalculationEnvironment, limit: usize) -> Vec<CellRef> {
        let Some(sheet) = self.sheet(id) else { return Vec::new() };
        let mut cells = Vec::new();
        for validation in sheet.validations.iter() {
            for range in &validation.ranges {
                sheet.cells.for_each(*range, |cell, _| {
                    if cells.len() < limit && !self.is_valid(id, cell, validation, environment) {
                        cells.push(cell);
                    }
                });
            }
        }
        cells.sort_unstable();
        cells.dedup();
        cells
    }

    /// Inserts a row with a function such as `SUM` below each group of equal values of a column, and
    /// one for all below the last. The rows of each group are in an outline.
    pub fn insert_subtotals(&mut self, id: SheetId, range: RangeRef, by: u32, function: u32, columns: &[u32]) -> Result {
        let sheet = self.allowed(id, |protection| protection.insert_rows && protection.format_rows)?;
        if sheet.tables.iter().any(|table| table.range.intersection(&range).is_some()) || columns.is_empty() {
            return Err(EditError::Overlap);
        }
        let used = sheet.cells.used_range_in(range).ok_or(EditError::NoData)?;
        let (first, last) = (range.start.row + 1, used.end.row);
        if first > last {
            return Err(EditError::NoData);
        }
        let label = |row: u32| self.shown_text(id, CellRef::new(row, range.start.column + by));
        let mut groups: Vec<(u32, u32, String)> = Vec::new();
        for row in first..=last {
            let text = label(row);
            match groups.last_mut() {
                Some((_, end, known)) if *known == text => *end = row,
                _ => groups.push((row, row, text)),
            }
        }
        let name = match function {
            1 => "Average",
            2 | 3 => "Count",
            4 => "Max",
            5 => "Min",
            6 => "Product",
            7 | 8 => "StdDev",
            10 | 11 => "Var",
            _ => "Total",
        };
        let bold = StyleChange { bold: Some(true), ..Default::default() };
        let write = |workbook: &mut Self, row: u32, text: String, top: u32, bottom: u32| -> Result {
            let title = CellRef::new(row, range.start.column + by);
            workbook.format(id, &[RangeRef::cell(title)], &bold)?;
            let sheet = workbook.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
            sheet.cells.set_value(title, &CellValue::text(text));
            for column in columns {
                let part = |index| CellPart { index, is_absolute: false };
                let at = range.start.column + column;
                let area = Area::Range { first: (part(top), part(at)), last: (part(bottom), part(at)) };
                let arguments =
                    vec![Expression::Number(f64::from(function)), Expression::Reference(Reference { sheet: None, area })];
                let call = Expression::Call { name: "SUBTOTAL".into(), arguments };
                let cell = CellRef::new(row, at);
                sheet.cells.set_formula(cell, Some(Arc::new(Formula::new(call, cell, FormulaKind::Dynamic))));
            }
            Ok(())
        };
        // From the last on, so that the rows before keep their place.
        for (top, bottom, text) in groups.iter().rev() {
            self.insert_cells(id, RangeRef::rows(bottom + 1, bottom + 1), Shift::Rows)?;
            write(self, bottom + 1, format!("{text} {name}"), *top, *bottom)?;
        }
        let end = last + groups.len() as u32;
        self.insert_cells(id, RangeRef::rows(end + 1, end + 1), Shift::Rows)?;
        write(self, end + 1, format!("Grand {name}"), first, end)?;
        self.group(id, true, first, end, true)?;
        for (at, (top, bottom, _)) in groups.iter().enumerate() {
            self.group(id, true, top + at as u32, bottom + at as u32, true)?;
        }
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        // The rows that were inserted after a group took its level over.
        let rows = Arc::make_mut(&mut sheet.rows);
        rows.change(end + 1, end + 1, |entry| entry.outline_level = 0);
        sheet.summary_below = true;
        Ok(())
    }

    /// Writes values and formulas for a range that other ranges have at the same place, with a
    /// function such as `SUM` between them.
    pub fn consolidate(
        &mut self,
        id: SheetId,
        target: CellRef,
        sources: &[(SheetId, RangeRef)],
        function: &str,
    ) -> Result<RangeRef> {
        let rows = sources.iter().map(|(_, range)| range.row_count()).max().ok_or(EditError::NoData)?;
        let columns = sources.iter().map(|(_, range)| range.column_count()).max().ok_or(EditError::NoData)?;
        let end = target.offset(i64::from(rows) - 1, i64::from(columns) - 1).ok_or(EditError::OutOfSpace)?;
        let goal = RangeRef { start: target, end };
        check_count(goal.cell_count())?;
        self.editable(id, goal)?;
        let mut values = Vec::new();
        for cell in goal.cells() {
            let offset = (cell.row - target.row, cell.column - target.column);
            let mut arguments = Vec::new();
            for (sheet, range) in sources {
                if offset.0 < range.row_count() && offset.1 < range.column_count() {
                    let at = CellRef::new(range.start.row + offset.0, range.start.column + offset.1);
                    if let Some(CellValue::Number(number)) = self.sheet(*sheet).map(|sheet| sheet.cells.value(at)) {
                        arguments.push(Expression::Number(number));
                    }
                }
            }
            if !arguments.is_empty() {
                let call = Expression::Call { name: function.to_uppercase().into(), arguments };
                values.push((cell, evaluate(self, &CalculationEnvironment::default(), &call, id, cell, cell)));
            }
        }
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        for (cell, value) in values {
            sheet.cells.set_formula(cell, None);
            sheet.cells.set_value(cell, &value);
        }
        Ok(goal)
    }

    /// Whether all cells of a range are empty.
    pub fn is_empty_range(&self, id: SheetId, range: RangeRef) -> bool {
        self.sheet(id).is_none_or(|sheet| {
            let mut is_empty = true;
            sheet.cells.for_each_cell(range, |_, cell| is_empty &= is_blank(&cell));
            is_empty
        })
    }
}

/// A date whose parts are in another order than month, day and year.
fn in_order(text: &str, order: [usize; 3]) -> String {
    let parts: Vec<&str> = text.split(['/', '-', '.', ' ']).filter(|part| !part.is_empty()).collect();
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    let pieces: Vec<&str> = match parts.as_slice() {
        [a, b, c] => vec![a, b, c],
        // `20260131` or `31012026`.
        [_] if digits.len() == 8 && order[2] == 0 => vec![&digits[..4], &digits[4..6], &digits[6..]],
        [_] if digits.len() == 8 => vec![&digits[..2], &digits[2..4], &digits[4..]],
        _ => return text.to_owned(),
    };
    let result = format!("{}/{}/{}", pieces[order[0]], pieces[order[1]], pieces[order[2]]);
    let is_date = crate::input::parse_number(&result, DateSystem::Date1900, 2000).is_some();
    if is_date {
        result
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;
    use crate::validation::ComparisonOperator;

    #[test]
    fn repeated_rows_go() {
        let mut document = document(&[
            ("A1", "Name"),
            ("B1", "N"),
            ("A2", "a"),
            ("B2", "1"),
            ("A3", "A"),
            ("B3", "1"),
            ("A4", "a"),
            ("B4", "2"),
            ("A5", "b"),
        ]);
        let sheet = document.workbook().active_sheet;
        let result = document.edit("", |workbook| workbook.remove_duplicates(sheet, range("A1:B5"), &[0, 1], true)).unwrap();
        assert_eq!(result, Duplicates { removed: 1, kept: 3 });
        assert_eq!(shown_all(&document, "A2:B5"), ["a", "1", "a", "2", "b", "", "", ""]);
    }

    #[test]
    fn texts_are_split() {
        let options = TextColumns { delimiters: vec![',', ' '], merge_delimiters: true, quote: Some('"'), ..Default::default() };
        assert_eq!(options.split("a, b,\"c, d\""), ["a", "b", "c, d"]);
        let fixed = TextColumns { breaks: vec![2, 5], ..Default::default() };
        assert_eq!(fixed.split("ab123xyz"), ["ab", "123", "xyz"]);
        let mut document = document(&[("A1", "'1;31/12/2025;007"), ("A2", "'2")]);
        let sheet = document.workbook().active_sheet;
        let options = TextColumns {
            delimiters: vec![';'],
            formats: vec![ColumnFormat::General, ColumnFormat::DayMonthYear, ColumnFormat::Text],
            ..Default::default()
        };
        document.edit("", |workbook| workbook.text_to_columns(sheet, range("A1:A9"), cell("B1"), &options, 0.0)).unwrap();
        assert_eq!(shown_all(&document, "B1:D2"), ["1", "12/31/2025", "007", "2", "", ""]);
    }

    #[test]
    fn sums_go_next_to_the_numbers() {
        let mut document = document(&[("A1", "1"), ("A2", "2"), ("B1", "3"), ("B2", "4"), ("D1", "text")]);
        let sheet = document.workbook().active_sheet;
        let workbook = document.workbook();
        assert_eq!(workbook.range_to_sum(sheet, cell("A3")), Some(range("A1:A2")));
        assert_eq!(workbook.range_to_sum(sheet, cell("C2")), Some(range("A2:B2")));
        assert_eq!(workbook.range_to_sum(sheet, cell("D1")), Some(range("A1:B1")));
        assert_eq!(workbook.range_to_sum(sheet, cell("E1")), None);
        let summary = workbook.summary(sheet, &[range("A1:D2")]);
        assert_eq!(
            (summary.count, summary.numbers, summary.sum, summary.average(), summary.maximum),
            (5, 4, 10.0, Some(2.5), 4.0)
        );
        let goal = document.edit("", |workbook| workbook.sum_range(sheet, range("A1:B3"), "SUM")).unwrap();
        assert_eq!((goal, shown_all(&document, "A3:B3")), (range("A3:B3"), vec!["3".into(), "7".into()]));
        document.edit("", |workbook| workbook.sum_range(sheet, range("A1:B1"), "max")).unwrap();
        assert_eq!(typed(&document, "C1"), "=MAX(A1:B1)");
    }

    #[test]
    fn groups_get_their_sums() {
        let mut document =
            document(&[("A1", "Who"), ("B1", "N"), ("A2", "a"), ("B2", "1"), ("A3", "a"), ("B3", "2"), ("A4", "b"), ("B4", "3")]);
        let sheet = document.workbook().active_sheet;
        document.edit("", |workbook| workbook.insert_subtotals(sheet, range("A1:B4"), 0, 9, &[1])).unwrap();
        assert_eq!(
            shown_all(&document, "A2:B7"),
            ["a", "1", "a", "2", "a Total", "3", "b", "3", "b Total", "3", "Grand Total", "6"],
        );
        let rows = &document.workbook().sheet(sheet).unwrap().rows;
        assert_eq!((1..8).map(|row| rows.get(row).outline_level).collect::<Vec<_>>(), [2, 2, 1, 2, 1, 0, 0]);
    }

    #[test]
    fn values_are_checked() {
        let mut document = document(&[("A1", "5"), ("A2", "x"), ("E1", "Yes"), ("E2", "No")]);
        let sheet = document.workbook().active_sheet;
        let formula = |text: &str| Some(Arc::new(crate::parse_formula(text).unwrap()));
        let environment = CalculationEnvironment::default();
        let mut check = |validation: DataValidation| {
            document
                .edit("", |workbook| {
                    let validation = DataValidation { ranges: vec![range("A1:A3")], ..validation };
                    workbook.sheet_mut(sheet).unwrap().validations = Arc::new(vec![validation]);
                    Ok(())
                })
                .unwrap();
            let cells = document.workbook().invalid_cells(sheet, &environment, 100);
            cells.iter().map(ToString::to_string).collect::<Vec<_>>()
        };
        let whole = DataValidation {
            kind: ValidationKind::WholeNumber,
            formula1: formula("1"),
            formula2: formula("10"),
            ..Default::default()
        };
        assert_eq!(check(whole.clone()), ["A2"]);
        assert_eq!(
            check(DataValidation { operator: ComparisonOperator::GreaterThan, formula1: formula("7"), ..whole }),
            ["A1", "A2"]
        );
        let custom = DataValidation { kind: ValidationKind::Custom, formula1: formula("ISTEXT(A1)"), ..Default::default() };
        assert_eq!(check(custom), ["A1"]);
        let list = DataValidation { kind: ValidationKind::List, formula1: formula("$E$1:$E$3"), ..Default::default() };
        assert_eq!(check(list), ["A1", "A2"]);
        assert_eq!(document.workbook().list_items(sheet, cell("A3"), &environment), ["Yes", "No"]);
        type_in(&mut document, "A3", "yes").unwrap();
        assert!(document.workbook().broken_validation(sheet, cell("A3"), &environment).is_none());
        assert!(document.workbook().broken_validation(sheet, cell("A1"), &environment).is_some());
    }

    #[test]
    fn names_come_from_titles() {
        let mut document = document(&[("A2", "Net price"), ("B1", "2025"), ("B2", "4"), ("C2", "5")]);
        let sheet = document.workbook().active_sheet;
        document.edit("", |workbook| workbook.create_names(sheet, range("A1:C2"), true, true)).unwrap();
        type_in(&mut document, "E1", "=SUM(Net_price)+_2025").unwrap();
        assert_eq!(shown(&document, "E1"), "13");
    }

    #[test]
    fn a_what_if_table_has_all_results() {
        let mut document =
            document(&[("A1", "2"), ("B1", "3"), ("D1", "=A1*B1"), ("E1", "10"), ("F1", "20"), ("D2", "1"), ("D3", "2")]);
        let sheet = document.workbook().active_sheet;
        document
            .edit("", |workbook| workbook.create_data_table(sheet, range("D1:F3"), Some(cell("A1")), Some(cell("B1"))))
            .unwrap();
        assert_eq!(shown_all(&document, "E2:F3"), ["10", "20", "20", "40"]);
    }

    #[test]
    fn ranges_are_consolidated() {
        let mut document = document(&[("A1", "1"), ("A2", "2"), ("C1", "10"), ("C2", "20"), ("C3", "30")]);
        let sheet = document.workbook().active_sheet;
        let sources = [(sheet, range("A1:A2")), (sheet, range("C1:C3"))];
        document.edit("", |workbook| workbook.consolidate(sheet, cell("E1"), &sources, "sum")).unwrap();
        assert_eq!(shown_all(&document, "E1:E3"), ["11", "22", "30"]);
    }
}
