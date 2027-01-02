//! The cells that the controls of forms are bound to: `ControlSource` and `RowSource`.

use crate::range::Range;
use crate::reference::cells_named;
use crate::{values, Book, Excel};
use ferroui_spreadsheet_core::{CellRef, RangeRef, SheetId};
use ferroui_visualbasic_forms::FormData;
use ferroui_visualbasic_runtime::{Fault, Machine, Value};
use std::rc::Rc;

/// The most rows that a list takes from cells.
const MOST_ROWS: u32 = 1 << 20;

/// The cells of the workbooks that are open, for the forms of one of them.
pub(crate) struct BoundCells {
    pub excel: Excel,
    pub book: u64,
}

impl BoundCells {
    /// The cells that a text names: in the active sheet, or in the workbook that has the form.
    fn find(&self, source: &str) -> Option<(Rc<dyn Book>, SheetId, RangeRef)> {
        let active = self.excel.active_book().ok();
        active.into_iter().chain(self.excel.book(self.book)).find_map(|book| {
            let sheet = self.excel.read(&book, |workbook| workbook.active_sheet).ok()?;
            let (sheet, ranges) = cells_named(&self.excel, &book, sheet, source).ok()??;
            Some((book, sheet, *ranges.first()?))
        })
    }

    fn rows(&self, book: &Rc<dyn Book>, sheet: SheetId, range: RangeRef) -> Option<Vec<Vec<Value>>> {
        let rows = self.excel.read(book, |workbook| {
            let cells = &workbook.sheet(sheet)?.cells;
            if range.is_single_cell() {
                let (view, style) = (cells.view(range.start), workbook.sheet(sheet)?.style(range.start));
                let value = values::typed_value(view.value, workbook.styles.number_format(style), workbook.dates);
                return Some(vec![vec![value]]);
            }
            // A list shows numbers and dates as the cells do.
            let range = if range.cell_count() > 100_000 { cells.used_range_in(range)? } else { range };
            let text = |row: u32, column: u32| Value::text(workbook.shown_text(sheet, CellRef::new(row, column)));
            let rows = range.start.row..=range.end.row.min(range.start.row + MOST_ROWS);
            Some(rows.map(|row| (range.start.column..=range.end.column).map(|column| text(row, column)).collect()).collect())
        });
        rows.ok()?
    }
}

impl FormData for BoundCells {
    fn read(&self, source: &str) -> Option<Vec<Vec<Value>>> {
        let (book, sheet, range) = self.find(source)?;
        self.rows(&book, sheet, range)
    }

    fn heads(&self, source: &str) -> Vec<Value> {
        let above = |(book, sheet, range): (Rc<dyn Book>, SheetId, RangeRef)| {
            let row = range.start.row.checked_sub(1)?;
            let text = |workbook: &ferroui_spreadsheet_core::Workbook| {
                let cells = (range.start.column..=range.end.column).map(|column| CellRef::new(row, column));
                cells.map(|cell| Value::text(workbook.shown_text(sheet, cell))).collect::<Vec<_>>()
            };
            self.excel.read(&book, text).ok()
        };
        self.find(source).and_then(above).unwrap_or_default()
    }

    fn write(&self, machine: &mut Machine, source: &str, value: Value) -> Result<(), Fault> {
        let (book, sheet, range) = self
            .find(source)
            .ok_or_else(|| Fault::described(380, "Could not set the ControlSource property. Invalid property value."))?;
        let cell = RangeRef::cell(range.start);
        let value = if value.is_null() { Value::Empty } else { value };
        Range::new(&self.excel, &book, sheet, vec![cell]).write(machine, &value)
    }

    fn revision(&self) -> u64 {
        let of = |book: &Rc<dyn Book>| self.excel.with(book, |document| document.revision()).unwrap_or(0);
        self.excel.host().books().iter().fold(0, |sum, book| sum.wrapping_mul(31).wrapping_add(of(book)))
    }
}
