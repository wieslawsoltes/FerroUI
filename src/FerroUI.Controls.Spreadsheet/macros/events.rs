//! The events of what the user does: the workbook as it is now is compared with the one that the
//! macros know.

use super::book::SessionBook;
use super::SpreadsheetMacros;
use ferroui_spreadsheet_automation::Book;
use ferroui_spreadsheet_core::{CellRef, RangeRef, Worksheet};
use rustc_hash::FxHashMap;
use std::rc::Rc;

/// What is different in the cells of a worksheet.
#[derive(Default)]
struct Changes {
    /// The cells that somebody wrote or emptied, in ranges.
    entered: Vec<RangeRef>,
    /// Formulas have other results.
    is_calculated: bool,
}

/// Puts cells together that come column by column, from the first row to the last.
#[derive(Default)]
struct Ranges {
    all: Vec<RangeRef>,
    /// The ranges that end at a column, by their rows.
    ending: FxHashMap<(u32, u32), usize>,
    run: Option<RangeRef>,
}

impl Ranges {
    fn add(&mut self, cell: CellRef) {
        match &mut self.run {
            Some(run) if run.start.column == cell.column && run.end.row + 1 == cell.row => run.end.row = cell.row,
            _ => {
                self.end_run();
                self.run = Some(RangeRef::cell(cell));
            }
        }
    }

    fn end_run(&mut self) {
        let Some(run) = self.run.take() else { return };
        let rows = (run.start.row, run.end.row);
        if let Some(at) = self.ending.get(&rows) {
            let before = &mut self.all[*at];
            if before.end.column + 1 == run.start.column {
                before.end.column = run.start.column;
                return;
            }
        }
        self.ending.insert(rows, self.all.len());
        self.all.push(run);
    }

    fn finish(mut self) -> Vec<RangeRef> {
        self.end_run();
        self.all
    }
}

impl Changes {
    fn of(before: &Worksheet, now: &Worksheet) -> Self {
        let (mut ranges, mut is_calculated) = (Ranges::default(), false);
        now.cells.for_each_change(&before.cells, |cell, old, new, has_new_value| {
            let is_result = match (old, new) {
                (Some(old), Some(new)) => std::sync::Arc::ptr_eq(old, new) || old == new,
                // What a formula fills beside its own cell is calculated, too.
                (None, None) => now.spill_at(cell).is_some() || before.spill_at(cell).is_some(),
                _ => false,
            };
            if is_result {
                is_calculated |= has_new_value;
            } else {
                ranges.add(cell);
            }
        });
        Self { entered: ranges.finish(), is_calculated }
    }
}

/// Lets the macros know of what the user did since the last time.
pub(super) fn compare(home: &SpreadsheetMacros, own: &Rc<SessionBook>) {
    // What only shows what an edit would do is none.
    if own.session.read(|document| document.has_preview()) {
        return;
    }
    let now = own.session.workbook();
    let before = own.known.replace(now.clone());
    let book: Rc<dyn Book> = own.clone();
    let has_other_sheets = now.sheets().map(|sheet| sheet.id).ne(before.sheets().map(|sheet| sheet.id));
    if has_other_sheets {
        home.excel().follow_sheets(&book, false);
    }
    home.wake();
    if !home.excel().has_listeners(own.id()) {
        return;
    }
    let excel = home.excel();
    let mut listening = Vec::new();
    let mut tell = |ids: Vec<u64>| {
        for id in ids {
            if !listening.contains(&id) {
                listening.push(id);
            }
        }
    };
    for sheet in now.sheets().filter(|sheet| before.sheet(sheet.id).is_none()) {
        tell(excel.notify(&book, None, "NewSheet", &[excel.sheet_object(&book, sheet.id).into()]));
    }
    // Cells that only moved are not entered: the event is for the rows or columns that are new.
    let step = own.session.read(|document| document.undo_names().next().map(str::to_owned)).unwrap_or_default();
    let has_moved = ["Insert Rows", "Insert Columns", "Insert Cells", "Delete Rows", "Delete Columns", "Delete Cells"];
    for sheet in now.sheets() {
        let Some(old) = before.sheet(sheet.id) else { continue };
        let mut changes = Changes::of(old, sheet);
        if has_moved.contains(&&*step) && !changes.entered.is_empty() {
            changes.entered = old.view.selection.to_vec();
        }
        if !changes.entered.is_empty() {
            let target = excel.range_object(&book, sheet.id, changes.entered);
            tell(excel.notify(&book, Some(sheet.id), "Change", &[target.into()]));
        }
        if changes.is_calculated {
            tell(excel.notify(&book, Some(sheet.id), "Calculate", &[]));
        }
    }
    let (Some(old), Some(new)) = (before.active(), now.active()) else { return };
    if old.id != new.id {
        if now.sheet(old.id).is_some() {
            tell(excel.notify(&book, Some(old.id), "Deactivate", &[]));
        }
        tell(excel.notify(&book, Some(new.id), "Activate", &[]));
    } else if old.view.selection != new.view.selection {
        let target = excel.range_object(&book, new.id, new.view.selection.to_vec());
        tell(excel.notify(&book, Some(new.id), "SelectionChange", &[target.into()]));
    }
    home.go_on(&listening);
}
