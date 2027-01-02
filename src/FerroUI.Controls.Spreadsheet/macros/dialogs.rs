//! The bar above the cells, the list of the macros, and the dialogs of the editor that macros show.

use super::book::SessionBook;
use super::SpreadsheetMacros;
use crate::commands::EditorCommand;
use crate::editor::SpreadsheetEditor;
use crate::session::SpreadsheetSession;
use crate::SpreadsheetPrintOptions;
use ferroui_base::Ref;
use ferroui_controls_visualbasic::{MacroList, MacroListOptions, MacroRunner};
use ferroui_spreadsheet_automation::DialogRequest;
use ferroui_visualbasic_runtime::Value;
use std::rc::Rc;

/// The command of the editor that opens a dialog with a number of `XlBuiltInDialog`.
fn command_of(number: i32) -> Option<EditorCommand> {
    use EditorCommand as C;
    Some(match number {
        1 => C::Open,
        5 | 456 => C::SaveAs,
        7 => C::PageSetup,
        8 | 9 | 222 => C::Print,
        26 | 42..=46 | 84 | 150 | 381 | 476 => C::FormatCells,
        28 | 214 => C::ProtectSheet,
        39 => C::CustomSort,
        40 => C::FillSeries,
        41 => C::DataTable,
        47 => C::ColumnWidth,
        53 => C::PasteSpecial,
        54 => C::DeleteCells,
        55 => C::InsertCells,
        61 | 978 => C::DefineName,
        62 => C::CreateNames,
        63 => C::GoTo,
        64 => C::Find,
        91 | 422 => C::TextToColumns,
        94 | 384 => C::UnhideSheet,
        127 => C::RowHeight,
        130 => C::Replace,
        132 => C::GoToSpecial,
        133 => C::ApplyNames,
        142 => C::GroupCells,
        145 => C::Save,
        154 => C::EditComment,
        185 | 526 => C::ChangeChartType,
        191 => C::Consolidate,
        198 => C::GoalSeek,
        288 => C::InsertChart,
        305 | 307 | 308 | 311 => C::ScenarioManager,
        312 => C::InsertPivotTable,
        342 => C::InsertPicture,
        370 => C::AdvancedFilter,
        386 => C::RenameSheet,
        398 => C::Subtotal,
        417 => C::ProtectWorkbook,
        450 => C::InsertFunction,
        472 => C::DefaultWidth,
        474 => C::WorkbookStatistics,
        525 => C::DataValidation,
        527 => C::MoveChart,
        540 => C::SelectChartData,
        567 => C::PivotOptions,
        570 => C::CalculatedField,
        583 => C::NewFormatRule,
        596 => C::InsertLink,
        709 => C::EvaluateFormula,
        732 => C::ErrorChecking,
        977 => C::NameManager,
        1133..=1135 => C::InsertSparklines,
        1179 => C::SlicerSettings,
        1182 => C::InsertSlicer,
        _ => return None,
    })
}

/// Shows a dialog of the editor for a macro, which goes on when it is closed.
pub(super) fn show(editor: &Ref<SpreadsheetEditor>, runner: &Rc<MacroRunner>, request: &DialogRequest) -> bool {
    let Some(command) = command_of(request.number) else { return false };
    let answer = {
        let runner = runner.clone();
        move |is_accepted: bool| runner.answer(Ok(Value::Boolean(is_accepted)))
    };
    match command {
        EditorCommand::Save | EditorCommand::SaveAs => {
            editor.save_and(command == EditorCommand::SaveAs, move |_, is_saved| answer(is_saved));
        }
        _ => {
            let answer = Rc::new(answer);
            let closed = answer.clone();
            editor.when_closed(Box::new(move |is_accepted| closed(is_accepted)));
            editor.execute(command);
            // A command that needs no dialog here is done already.
            if !editor.has_dialog() && editor.forget_closed() {
                answer(true);
            }
        }
    }
    true
}

impl SpreadsheetMacros {
    /// Shows in the bar what the macros of the workbook wait for.
    pub(super) fn update_bar(&self) {
        let Some(book) = self.active_book() else { return self.bar.hide() };
        let has_notice = self.security() != ferroui_controls_visualbasic::MacroSecurity::Disabled;
        let problem = book.problem.borrow().clone();
        if let Some(problem) = problem {
            self.bar.show(
                "MACROS",
                &format!("The macros of this workbook can't be read: {problem} They stay in the file."),
                "",
                || {},
            );
        } else if book.is_blocked.get() && has_notice {
            let own = self.own.clone();
            self.bar.show("SECURITY WARNING", "Macros have been disabled.", "Enable Content", move || {
                if let Some(this) = own.upgrade() {
                    this.enable_content();
                }
            });
        } else {
            self.bar.hide();
        }
    }

    /// The workbooks with their names, and the place of the one that is shown.
    pub(super) fn documents(&self) -> (Vec<(String, Rc<ferroui_visualbasic_host::Macros>)>, usize) {
        let active = self.active_book();
        let books = self.books.borrow();
        let is_active = |book: &Rc<SessionBook>| active.as_ref().is_some_and(|active| Rc::ptr_eq(active, book));
        let current = books.iter().position(is_active).unwrap_or(0);
        (books.iter().map(|book| (book.session.title(), book.macros.clone())).collect(), current)
    }

    /// Shows the dialog with the macros of the open workbooks.
    pub fn show_list(&self) -> bool {
        let (documents, current) = self.documents();
        #[cfg(feature = "visual-basic-editor")]
        let act = Some(self.place_for_editor().actions());
        #[cfg(not(feature = "visual-basic-editor"))]
        let act = None;
        MacroList::show(&self.runner, MacroListOptions { documents, current, act, ..MacroListOptions::default() }).is_some()
    }

    /// Lets the user choose a macro for a button or a shape. `done` gets its name, which is empty
    /// for none; it is not called when the user cancels.
    pub(crate) fn choose(&self, name: &str, done: impl FnOnce(&str) + 'static) -> bool {
        let (documents, current) = self.documents();
        let assign = move |name: Option<String>| {
            if let Some(name) = name {
                done(&name);
            }
        };
        let options = MacroListOptions {
            documents,
            current,
            name: name.trim_start_matches("[0]!").to_owned(),
            assign: Some(Box::new(assign)),
            ..MacroListOptions::default()
        };
        MacroList::show(&self.runner, options).is_some()
    }

    /// Lets the user choose what happens with the macros of files.
    pub fn show_security(&self) {
        let own = self.own.clone();
        self.security().choose(&self.desk, move |security| {
            if let Some(this) = own.upgrade() {
                this.set_security(security);
                this.update_bar();
                this.raise();
            }
        });
    }

    /// Asks for all open workbooks whether they are saved, and goes on when the user did not cancel.
    pub fn leave_all(&self, then: impl FnOnce() + 'static) {
        self.leave_next(self.open_sessions(), Box::new(then));
    }

    fn leave_next(&self, mut left: Vec<Rc<SpreadsheetSession>>, then: Box<dyn FnOnce()>) {
        while let Some(session) = left.pop() {
            let is_modified = session.read(|document| document.is_modified());
            let listens = self.book_of(&session).is_some_and(|book| book.macros.is_enabled() && book.macros.has_code());
            if !is_modified && !listens {
                continue;
            }
            let Some(editor) = self.editor() else { return };
            self.show(&session);
            let own = self.own.clone();
            editor.leave(move |_| {
                if let Some(this) = own.upgrade() {
                    this.leave_next(left, then);
                }
            });
            return;
        }
        then();
    }

    /// Prints what a macro wants to print, after the macro. The user says with what.
    pub(super) fn print_later(&self, session: &Rc<SpreadsheetSession>, options: SpreadsheetPrintOptions, copies: u32) {
        let session = session.clone();
        self.later(move |this| {
            if let Some(editor) = this.editor() {
                let mut ticket = session.print_ticket();
                ticket.copy_count = copies.max(1);
                editor.print_session(&session, options, Some(ticket));
            }
        });
    }
}
