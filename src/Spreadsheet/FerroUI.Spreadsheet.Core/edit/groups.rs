//! Worksheets whose tabs are selected together, and are edited at once.

use super::{Clip, EditError, PasteOptions, PasteWhat, Result};
use crate::worksheet::SheetKind;
use crate::{RangeRef, SheetId, Visibility, Workbook, Worksheet};

impl Workbook {
    /// The worksheets that are selected: the active one alone, or the group that it is in, in the
    /// order of the tabs.
    pub fn grouped_sheets(&self) -> Vec<SheetId> {
        let is_in = |sheet: &&Worksheet| sheet.view.is_grouped && sheet.visibility == Visibility::Visible;
        if !self.active().is_some_and(|sheet| is_in(&sheet)) {
            return vec![self.active_sheet];
        }
        self.sheets().filter(is_in).map(|sheet| sheet.id).collect()
    }

    pub fn is_grouped(&self) -> bool {
        self.grouped_sheets().len() > 1
    }

    /// Selects worksheets together with the active one, or that alone when nothing else is given.
    /// What is selected in the active one is selected in all of them.
    pub fn group_sheets(&mut self, sheets: &[SheetId]) {
        let Some(active) = self.active() else { return };
        let (id, selection, cell) = (active.id, active.view.selection.clone(), active.view.active_cell);
        let is_shown = |sheet: &Worksheet| sheet.visibility == Visibility::Visible;
        let group: Vec<SheetId> = self
            .sheets()
            .filter(|sheet| is_shown(sheet) && (sheet.id == id || sheets.contains(&sheet.id)))
            .map(|sheet| sheet.id)
            .collect();
        let is_group = group.len() > 1;
        let all: Vec<(SheetId, bool)> = self.sheets().map(|sheet| (sheet.id, sheet.view.is_grouped)).collect();
        for (id, was_grouped) in all {
            let is_grouped = is_group && group.contains(&id);
            // A worksheet that stays as it is does not have to be written again.
            if !is_grouped && !was_grouped {
                continue;
            }
            if let Some(sheet) = self.sheet_mut(id) {
                sheet.view.is_grouped = is_grouped;
                if is_grouped && sheet.kind == SheetKind::Worksheet {
                    (sheet.view.selection, sheet.view.active_cell) = (selection.clone(), cell);
                }
            }
        }
    }

    /// Shows a worksheet. A group stays when it is in it, as long as there are others to go to.
    pub fn activate_sheet(&mut self, id: SheetId) {
        let Some(sheet) = self.sheet(id) else { return };
        let stays = sheet.view.is_grouped && self.is_grouped();
        let shown = self.sheets().filter(|sheet| sheet.visibility == Visibility::Visible).count();
        let group = self.grouped_sheets();
        // The selection comes with it.
        if stays {
            self.group_sheets(&group);
        }
        self.active_sheet = id;
        if !stays || group.len() == shown {
            self.group_sheets(&[]);
        }
    }

    /// Ends a group that the active worksheet is not in: another one was added or went away.
    pub(crate) fn tidy_group(&mut self) {
        if !self.is_grouped() && self.sheets().any(|sheet| sheet.view.is_grouped) {
            self.group_sheets(&[]);
        }
    }

    /// Changes the active worksheet, and then the others that are selected with it in the same way.
    /// Nothing is changed where one of them cannot be, as an edit is taken back as a whole.
    pub fn for_group(&mut self, mut change: impl FnMut(&mut Self, SheetId) -> Result) -> Result {
        let (active, group) = (self.active_sheet, self.grouped_sheets());
        change(self, active)?;
        for id in group {
            if id != active && self.sheet(id).is_some_and(|sheet| sheet.kind == SheetKind::Worksheet) {
                change(self, id)?;
            }
        }
        Ok(())
    }

    /// The place before which worksheets go that are put before `before`, or at the end.
    fn sheets_place(&self, sheets: &[SheetId], before: Option<SheetId>) -> Option<SheetId> {
        let from = before.and_then(|id| self.sheet_position(id))?;
        self.sheets().skip(from).map(|sheet| sheet.id).find(|id| !sheets.contains(id))
    }

    /// Puts worksheets before another one, or at the end, in the order that they have.
    pub fn move_sheets(&mut self, sheets: &[SheetId], before: Option<SheetId>) -> Result {
        let before = self.sheets_place(sheets, before);
        let moved: Vec<SheetId> = self.sheets().map(|sheet| sheet.id).filter(|id| sheets.contains(id)).collect();
        for id in moved {
            self.move_sheet(id, usize::MAX)?;
            if let Some(position) = before.and_then(|before| self.sheet_position(before)) {
                self.move_sheet(id, position)?;
            }
        }
        Ok(())
    }

    /// Puts copies of worksheets before another one, or at the end, and selects them.
    pub fn copy_sheets(&mut self, sheets: &[SheetId], before: Option<SheetId>) -> Result<Vec<SheetId>> {
        let copied: Vec<SheetId> = self.sheets().map(|sheet| sheet.id).filter(|id| sheets.contains(id)).collect();
        let mut copies = Vec::new();
        for id in copied {
            let position = before.and_then(|before| self.sheet_position(before)).unwrap_or(usize::MAX);
            copies.push(self.copy_sheet(id, position)?);
        }
        if let Some(first) = copies.first() {
            self.active_sheet = *first;
            self.group_sheets(&copies);
        }
        Ok(copies)
    }

    /// Copies cells to the same places of the other worksheets that are selected with it.
    pub fn fill_across_sheets(&mut self, ranges: &[RangeRef], what: PasteWhat) -> Result {
        let active = self.active_sheet;
        let others: Vec<SheetId> = self.grouped_sheets().into_iter().filter(|id| *id != active).collect();
        if others.is_empty() {
            return Err(EditError::NoData);
        }
        for range in ranges {
            let clip = Clip::new(self, active, &[*range], false)?;
            for id in &others {
                self.paste(*id, *range, &clip, PasteOptions { what, ..PasteOptions::default() })?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::Entry;
    use super::*;
    use crate::{CellRef, CellValue};

    fn book() -> (Workbook, Vec<SheetId>) {
        let mut book = Workbook::default();
        for name in ["b", "c"] {
            book.push_sheet(name).unwrap();
        }
        let ids = book.sheets().map(|sheet| sheet.id).collect();
        (book, ids)
    }

    #[test]
    fn a_group_is_edited_at_once() {
        let (mut book, ids) = book();
        let cells = [RangeRef::cell(CellRef::new(1, 1))];
        book.sheet_mut(ids[0]).unwrap().view.selection = cells.to_vec();
        book.group_sheets(&[ids[2]]);
        assert_eq!(book.grouped_sheets(), [ids[0], ids[2]]);
        assert_eq!(book.sheet(ids[2]).unwrap().view.selection, cells);
        let enter = |book: &mut Workbook, sheet| book.enter(sheet, &cells, cells[0].start, Entry { text: "5", now: 0.0 });
        book.for_group(enter).unwrap();
        let value = |book: &Workbook, id| book.sheet(id).unwrap().cells.value(cells[0].start);
        assert_eq!(
            ids.iter().map(|id| value(&book, *id)).collect::<Vec<_>>(),
            [CellValue::Number(5.0), CellValue::Empty, CellValue::Number(5.0)]
        );
        // Going to one of them keeps the group, and going to another ends it.
        book.activate_sheet(ids[2]);
        assert_eq!((book.active_sheet, book.grouped_sheets().len()), (ids[2], 2));
        book.activate_sheet(ids[1]);
        assert_eq!(book.grouped_sheets(), [ids[1]]);
        assert!(book.sheets().all(|sheet| !sheet.view.is_grouped));
        // With every one in it, a group ends with the first step.
        book.group_sheets(&ids);
        assert_eq!(book.grouped_sheets(), ids);
        book.activate_sheet(ids[0]);
        assert_eq!(book.grouped_sheets(), [ids[0]]);
    }

    #[test]
    fn cells_are_filled_across_worksheets() {
        let (mut book, ids) = book();
        let range = RangeRef::new(CellRef::new(0, 0), CellRef::new(0, 1));
        for (column, text) in ["3", "=A1*2"].into_iter().enumerate() {
            let cell = CellRef::new(0, column as u32);
            book.enter(ids[0], &[RangeRef::cell(cell)], cell, Entry { text, now: 0.0 }).unwrap();
        }
        assert!(book.fill_across_sheets(&[range], PasteWhat::All).is_err());
        book.group_sheets(&ids);
        book.fill_across_sheets(&[range], PasteWhat::All).unwrap();
        for id in ids {
            let cells = &book.sheet(id).unwrap().cells;
            assert_eq!(cells.formula(CellRef::new(0, 1)).unwrap().text(CellRef::new(0, 1)), "A1*2");
        }
    }

    #[test]
    fn several_worksheets_are_moved_and_copied() {
        let (mut book, ids) = book();
        let names = |book: &Workbook| book.sheets().map(|sheet| sheet.name.to_string()).collect::<Vec<_>>().join(",");
        book.move_sheets(&ids[..2], None).unwrap();
        assert_eq!(names(&book), "c,Sheet1,b");
        // A place inside of them is the one behind them.
        book.move_sheets(&[ids[2], ids[0]], Some(ids[2])).unwrap();
        assert_eq!(names(&book), "c,Sheet1,b");
        book.move_sheets(&[ids[1]], Some(ids[2])).unwrap();
        assert_eq!(names(&book), "b,c,Sheet1");
        let copies = book.copy_sheets(&[ids[0], ids[1]], Some(ids[2])).unwrap();
        assert_eq!(names(&book), "b,b (2),Sheet1 (2),c,Sheet1");
        assert_eq!((book.active_sheet, book.grouped_sheets()), (copies[0], copies));
    }

    #[test]
    fn a_copy_is_not_in_the_group() {
        let (mut book, ids) = book();
        book.group_sheets(&ids[..2]);
        let copy = book.copy_sheet(ids[0], 1).unwrap();
        assert!(!book.sheet(copy).unwrap().view.is_grouped);
        book.active_sheet = copy;
        book.tidy_group();
        assert!(book.sheets().all(|sheet| !sheet.view.is_grouped));
    }
}
