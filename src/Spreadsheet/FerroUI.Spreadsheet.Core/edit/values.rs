//! Values that a program writes into cells.

use super::cells::is_covered;
use super::{check_count, Entry, Result};
use crate::address::{CellRef, RangeRef};
use crate::store::Cell;
use crate::style::StyleChange;
use crate::value::CellValue;
use crate::workbook::{Workbook, WorkbookError};
use crate::worksheet::SheetId;
use std::sync::Arc;

/// What a program writes into a cell.
#[derive(Clone, Debug, PartialEq)]
pub enum Written {
    /// A text as if it was typed: it can be a formula, a number or a date.
    Typed(Arc<str>),
    /// A value as it is.
    Value(CellValue),
    /// A number, with the number format that a cell without one gets, such as a date.
    Formatted(f64, &'static str),
}

impl Workbook {
    /// Writes a value into each cell of a range. `value` gets the row and the column in the range.
    /// Formulas are for their own cell. `now` is the time, for dates without a year.
    pub fn write_cells(&mut self, id: SheetId, range: RangeRef, now: f64, mut value: impl FnMut(u32, u32) -> Written) -> Result {
        // Whole columns are written as far as there are values only.
        check_count(range.cell_count())?;
        self.editable(id, range)?;
        self.drop_pivots(id, range);
        let mut has_formula = false;
        for row in range.start.row..=range.end.row {
            for column in range.start.column..=range.end.column {
                let cell = CellRef::new(row, column);
                let written = value(row - range.start.row, column - range.start.column);
                has_formula |= self.write_cell(id, cell, now, written)?;
            }
        }
        if self.sheet(id).is_some_and(|sheet| !sheet.tables.is_empty()) {
            self.complete_tables(id, range, has_formula)?;
        }
        Ok(())
    }

    /// Writes into a cell that may be changed. Says whether it is a formula.
    fn write_cell(&mut self, id: SheetId, cell: CellRef, now: f64, written: Written) -> Result<bool> {
        let style_id = self.style_id(id, cell);
        let style = self.styles.get(style_id);
        let (is_text, is_general, is_quoted) =
            (&*style.number_format == "@", &*style.number_format == "General", style.quote_prefix);
        let (value, format) = match written {
            Written::Typed(text) => {
                let is_plain = !is_quoted
                    && !text.is_empty()
                    && (is_text || text.starts_with(|first: char| first.is_alphabetic()) && !is_special(&text));
                if !is_plain {
                    return self.put(id, &[RangeRef::cell(cell)], cell, Entry { text: &text, now });
                }
                (CellValue::Text(text), None)
            }
            Written::Value(CellValue::Number(number)) | Written::Formatted(number, _) if is_text => {
                (CellValue::text(crate::calc::number_text(number)), None)
            }
            Written::Value(value) => (value, None),
            Written::Formatted(number, format) => (CellValue::from(number), is_general.then_some(format)),
        };
        let mut new = style_id;
        if let Some(format) = format {
            let change = StyleChange { number_format: Some(format.into()), ..Default::default() };
            new = Arc::make_mut(&mut self.styles).changed(style_id, &change);
        }
        if is_quoted {
            new = self.with_quote(new, false);
        }
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        if !is_covered(sheet, cell) {
            // A cell that only has the format of its row or column still has none of its own.
            let own = if new == style_id { sheet.cells.style(cell) } else { new };
            sheet.cells.set_cell(cell, Cell { value, style: own, ..Cell::default() });
        }
        Ok(false)
    }
}

/// Whether a text that begins with a letter can stand for something else: a value, a date, a
/// currency or a link.
fn is_special(text: &str) -> bool {
    text.len() == 4 && text.eq_ignore_ascii_case("TRUE")
        || text.len() == 5 && text.eq_ignore_ascii_case("FALSE")
        || text.bytes().any(|byte| byte.is_ascii_digit() || matches!(byte, b':' | b'@' | b'/'))
        || text.starts_with("www.")
}
