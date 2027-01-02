//! Notes, and the protection of sheets and workbooks.

use super::super::SpreadsheetEditor;
use super::Question;
use crate::forms::{is_on, text_of, Form};
use crate::session::WorkbookFileError;
use ferroui_spreadsheet_core::style::{Exact, Font};
use ferroui_spreadsheet_core::worksheet::{Comment, PasswordHash, RichText, SheetProtection, TextRun};
use ferroui_spreadsheet_xlsx::{is_password, password_hash};
use std::sync::Arc;

/// What stays possible on a protected sheet: a name, and where it is kept.
type Permission = (&'static str, fn(&mut SheetProtection) -> &mut bool);

const PERMISSIONS: [Permission; 15] = [
    ("Select locked cells", |it| &mut it.select_locked_cells),
    ("Select unlocked cells", |it| &mut it.select_unlocked_cells),
    ("Format cells", |it| &mut it.format_cells),
    ("Format columns", |it| &mut it.format_columns),
    ("Format rows", |it| &mut it.format_rows),
    ("Insert columns", |it| &mut it.insert_columns),
    ("Insert rows", |it| &mut it.insert_rows),
    ("Insert hyperlinks", |it| &mut it.insert_hyperlinks),
    ("Delete columns", |it| &mut it.delete_columns),
    ("Delete rows", |it| &mut it.delete_rows),
    ("Sort", |it| &mut it.sort),
    ("Use AutoFilter", |it| &mut it.auto_filter),
    ("Use PivotTable & PivotChart", |it| &mut it.pivot_tables),
    ("Edit objects", |it| &mut it.edit_objects),
    ("Edit scenarios", |it| &mut it.edit_scenarios),
];

/// The text of a note, in which the name of its author is bold.
fn note_text(author: &str, text: &str) -> RichText {
    let name = if author.is_empty() { 0 } else { author.len() + 1 };
    let name = if text.starts_with(author) && text[author.len()..].starts_with(':') { name } else { 0 };
    let run = |length: usize, bold: bool| TextRun {
        length: length as u32,
        font: Some(Arc::new(Font { bold, size: NOTE_SIZE, ..Font::default() })),
    };
    let runs = [run(name, true), run(text.len() - name, false)];
    RichText { text: text.into(), runs: Some(runs.into_iter().filter(|run| run.length > 0).collect()) }
}

const NOTE_SIZE: Exact = Exact(9.0);

const WRONG_PASSWORD: &str =
    "The password you supplied is not correct. Verify that the CAPS LOCK key is off and use the correct capitalization.";

impl SpreadsheetEditor {
    /// Asks for the note of the active cell.
    pub fn show_note(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let (sheet, cell) = (session.active_sheet(), session.active_cell());
        let known = session.read_sheet(|_, sheet| sheet.comments.get(&cell).cloned()).flatten();
        if known.as_ref().is_some_and(|known| !known.thread.is_empty()) {
            self.tell("Comment", "This cell has a conversation. Delete it to write a note here.");
            return true;
        }
        let author = session.author();
        let old: String = match &known {
            Some(known) => known.text.text.to_string(),
            None => format!("{author}:\n"),
        };
        let form = Form::new();
        let input = form.lines("", &old, 130.0);
        let is_shown = form.check("Show the note all the time", known.as_ref().is_some_and(|known| known.is_visible));
        let is_there = known.is_some();
        let title = if is_there { "Edit Note" } else { "New Note" };
        let first = input.clone();
        let mut question = Question::new(title, form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let text = text_of(&input).replace("\r\n", "\n");
            let author: Arc<str> = known.as_ref().map_or_else(|| (*author).into(), |known| known.author.clone());
            let comment = Comment {
                text: match &known {
                    Some(known) if text == old => known.text.clone(),
                    _ => note_text(&author, &text),
                },
                author,
                is_visible: is_on(&is_shown),
                bounds: known.as_ref().and_then(|known| known.bounds),
                thread: Vec::new(),
                is_resolved: false,
            };
            let comment = (!text.trim().is_empty()).then_some(comment);
            session.edit(title, None, |workbook| workbook.set_comment(sheet, cell, comment)).is_some()
        });
        if is_there {
            question = question.answer("Delete", move |this| {
                let Some(session) = this.session() else {
                    return true;
                };
                session.edit("Delete Note", None, |workbook| workbook.set_comment(sheet, cell, None)).is_some()
            });
        }
        self.ask(question)
    }

    /// Asks what stays possible on the sheet when it is protected, or for the password that ends
    /// its protection.
    pub fn show_protect_sheet(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let sheet = session.active_sheet();
        let Some(known) = session.read_sheet(|_, sheet| sheet.protection.clone()) else {
            return false;
        };
        let known = SheetProtection::clone(&known);
        if known.is_enabled {
            let old = known.password.clone();
            return self.unprotect("Unprotect Sheet", old, move |this| {
                let Some(session) = this.session() else {
                    return true;
                };
                let open = SheetProtection { is_enabled: false, password: None, ..known.clone() };
                session.edit("Unprotect Sheet", None, |workbook| workbook.protect_sheet(sheet, open)).is_some()
            });
        }
        let form = Form::new();
        let password = form.password("Password (optional)");
        let again = form.password("Reenter password");
        form.note("If you lose or forget the password, it cannot be recovered.");
        form.note("Allow all users of this worksheet to:");
        let mut state = known.clone();
        let values: Vec<bool> = PERMISSIONS.iter().map(|(_, at)| *at(&mut state)).collect();
        let checks = form.checks(&PERMISSIONS.map(|(name, _)| name), |index| values[index], 200.0);
        let first = password.clone();
        self.ask(Question::new("Protect Sheet", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let Some(hash) = this.new_password("Protect Sheet", &text_of(&password), &text_of(&again)) else {
                return false;
            };
            let mut protection = SheetProtection { is_enabled: true, password: hash, ..known.clone() };
            let chosen = checks.chosen();
            for (index, (_, at)) in PERMISSIONS.iter().enumerate() {
                *at(&mut protection) = chosen.contains(&(index as u32));
            }
            session.edit("Protect Sheet", None, |workbook| workbook.protect_sheet(sheet, protection)).is_some()
        }))
    }

    /// Protects the number and the order of the worksheets, or ends it.
    pub fn show_protect_workbook(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let known = session.read_workbook(|workbook| workbook.protection.clone());
        if known.structure {
            return self.unprotect("Unprotect Workbook", known.password, |this| {
                let Some(session) = this.session() else {
                    return true;
                };
                let done = session.edit("Unprotect Workbook", None, |workbook| {
                    workbook.protection = Default::default();
                    Ok(())
                });
                done.is_some()
            });
        }
        let form = Form::new();
        form.note("Worksheets can then not be added, deleted, renamed, moved or hidden.");
        let password = form.password("Password (optional)");
        let again = form.password("Reenter password");
        let first = password.clone();
        self.ask(Question::new("Protect Structure", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let Some(hash) = this.new_password("Protect Structure", &text_of(&password), &text_of(&again)) else {
                return false;
            };
            let done = session.edit("Protect Workbook", None, |workbook| {
                workbook.protection.structure = true;
                workbook.protection.password = hash;
                Ok(())
            });
            done.is_some()
        }))
    }

    /// The hash of a new password, or nothing without one. The outer `None` is for two that differ.
    fn new_password(&self, title: &str, password: &str, again: &str) -> Option<Option<PasswordHash>> {
        if password != again {
            self.tell(title, "The passwords do not match. Nothing was protected.");
            return None;
        }
        Some((!password.is_empty()).then(|| password_hash(password)))
    }

    /// Ends a protection after its password was given, if it has one.
    fn unprotect(&self, title: &'static str, known: Option<PasswordHash>, run: impl Fn(&Self) -> bool + 'static) -> bool {
        let Some(known) = known else { return run(self) };
        let form = Form::new();
        let password = form.password("Password");
        let first = password.clone();
        self.ask(Question::new(title, form).first(&first).answer("OK", move |this| {
            if is_password(&known, &text_of(&password)) {
                return run(this);
            }
            this.tell(title, WRONG_PASSWORD);
            false
        }))
    }

    /// Asks for the password that opens the file from now on.
    pub fn show_encrypt(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let form = Form::new();
        form.note("The contents of this file are encrypted. Without the password nobody can open it.");
        let password = form.password("Password");
        let again = form.password("Reenter password");
        form.note("If you lose or forget the password, it cannot be recovered.");
        if session.has_password() {
            form.note("Without a new password the file is not encrypted any more.");
        }
        let first = password.clone();
        self.ask(Question::new("Encrypt Document", form).first(&first).answer("OK", move |this| {
            if text_of(&password) != text_of(&again) {
                this.tell("Encrypt Document", "The passwords do not match.");
                return false;
            }
            if let Some(session) = this.session() {
                session.set_password(&text_of(&password));
            }
            true
        }))
    }

    /// Asks for the password of a file, and lets `open` try it. That says whether it was the right
    /// one, or what else is wrong.
    pub(crate) fn ask_for_password(
        &self,
        name: &str,
        open: impl Fn(&Self, &str) -> Result<(), WorkbookFileError> + 'static,
    ) -> bool {
        let form = Form::new();
        form.note(&format!("{name} is protected."));
        let password = form.password("Password");
        let first = password.clone();
        self.ask(Question::new("Password", form).first(&first).answer("OK", move |this| match open(this, &text_of(&password)) {
            Ok(()) => true,
            Err(WorkbookFileError::WrongPassword) => {
                this.tell("Password", WRONG_PASSWORD);
                false
            }
            Err(error) => {
                this.close_dialog();
                this.tell("Open", &error.to_string());
                false
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_author_of_a_note_is_bold() {
        let text = note_text("Ann", "Ann:\nSee page 2");
        let runs = text.runs.unwrap();
        let shown: Vec<_> = runs.iter().map(|run| (run.length, run.font.as_ref().unwrap().bold)).collect();
        assert_eq!(shown, [(4, true), (11, false)]);
        assert_eq!(note_text("Ann", "Annual").runs.unwrap().len(), 1);
        assert_eq!(note_text("", "").runs.unwrap().len(), 0);
    }
}
