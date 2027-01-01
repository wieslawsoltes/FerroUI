//! Questions about worksheets.

use super::super::SpreadsheetEditor;
use super::Question;
use crate::forms::{chosen, is_on, Form};
use ferroui_spreadsheet_core::{SheetId, Visibility};

impl SpreadsheetEditor {
    /// Asks before which worksheet the active one is put, or its copy.
    pub fn show_move_sheet(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let active = session.active_sheet();
        let (ids, mut names) = session.read_workbook(|workbook| {
            let shown = workbook.sheets().filter(|sheet| sheet.visibility == Visibility::Visible);
            shown.map(|sheet| (sheet.id, sheet.name.to_string())).unzip::<SheetId, String, Vec<_>, Vec<_>>()
        });
        names.push("(move to end)".to_owned());
        let form = Form::new();
        form.note("Before sheet:");
        let now = ids.iter().position(|id| *id == active).unwrap_or(0);
        let list = form.list(&names, Some(now), 200.0);
        let copy = form.check("Create a copy", false);
        self.ask(Question::new("Move or Copy", form).first(&list).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let before = chosen(&list).and_then(|index| ids.get(index).copied());
            let is_copy = is_on(&copy);
            let done = session.edit(if is_copy { "Copy Sheet" } else { "Move Sheet" }, None, |workbook| {
                workbook.check_sheets_change()?;
                let end = workbook.sheets().len();
                let position = before.and_then(|id| workbook.sheet_position(id)).unwrap_or(end);
                if is_copy {
                    let id = workbook.copy_sheet(active, position)?;
                    workbook.active_sheet = id;
                } else {
                    // Its own place is free while it moves.
                    let from = workbook.sheet_position(active).unwrap_or(0);
                    workbook.move_sheet(active, if position > from { position - 1 } else { position })?;
                }
                Ok(())
            });
            done.is_some()
        }))
    }

    /// Lists the hidden worksheets, and shows the ones that are chosen.
    pub fn show_unhide_sheet(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let (ids, names) = session.read_workbook(|workbook| {
            // Those that are very hidden are only for programs.
            let hidden = workbook.sheets().filter(|sheet| sheet.visibility == Visibility::Hidden);
            hidden.map(|sheet| (sheet.id, sheet.name.to_string())).unzip::<SheetId, String, Vec<_>, Vec<_>>()
        });
        if ids.is_empty() {
            return false;
        }
        let form = Form::new();
        let list = form.checks(&names, |index| index == 0, 200.0);
        self.ask(Question::new("Unhide", form).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let shown: Vec<SheetId> = list.chosen().into_iter().filter_map(|index| ids.get(index as usize).copied()).collect();
            let Some(last) = shown.last().copied() else {
                return true;
            };
            let done = session.edit("Unhide Sheet", None, |workbook| {
                workbook.check_sheets_change()?;
                for sheet in &shown {
                    workbook.set_visibility(*sheet, Visibility::Visible)?;
                }
                workbook.active_sheet = last;
                Ok(())
            });
            done.is_some()
        }))
    }
}
