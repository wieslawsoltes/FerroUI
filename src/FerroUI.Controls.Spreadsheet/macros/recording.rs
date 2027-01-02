//! Records what the user does in the editor as a macro.

use super::book::SessionBook;
use super::SpreadsheetMacros;
use crate::session::{Noted, SpreadsheetSession};
use ferroui_controls_visualbasic::{NameCheck, NewMacro, RecordOptions};
use ferroui_spreadsheet_automation::{Book, MacroDescription, RecordedStep, Recorder, StepDetails};
use ferroui_spreadsheet_core::worksheet::DigitWidth;
use ferroui_spreadsheet_core::Workbook;
use ferroui_spreadsheet_xlsx::FileFormat;
use ferroui_visualbasic_host::Macros;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::Path;
use std::rc::Rc;

/// The state of a workbook.
struct State {
    book: u64,
    workbook: Workbook,
    revision: u64,
}

/// Something for the recorder, which gets it when no macro runs.
enum Waiting {
    Step {
        state: State,
        name: String,
        details: Option<StepDetails>,
        /// Only the view is another one.
        is_view: bool,
    },
    Copy(Option<bool>),
    Note(String),
    /// The workbook is another one, and the macro has to do nothing for it.
    Skip(State),
    Relative(bool),
}

/// A macro that is recorded.
pub(super) struct Recording {
    recorder: RefCell<Recorder>,
    /// The workbook that gets the macro, or a new one.
    place: Option<u64>,
    waiting: RefCell<VecDeque<Waiting>>,
    /// What the user gave for the next step.
    details: RefCell<Option<StepDetails>>,
    /// The number of the state that was seen last.
    revision: Cell<u64>,
    /// The workbooks that the macro knows.
    books: RefCell<Vec<u64>>,
}

/// Closes the workbook that is shown. Another one is shown then without a statement.
const CLOSE: &str = "ActiveWindow.Close";

impl State {
    fn of(book: &SessionBook) -> Self {
        let (workbook, revision) = book.session.read(|document| (document.workbook().clone(), document.revision()));
        Self { book: book.id(), workbook, revision }
    }
}

/// The undo step that the details belong to.
fn name_of(details: &StepDetails) -> &'static str {
    match details {
        StepDetails::Sort(_) => "Sort",
        StepDetails::Paste(_) => "Paste",
        StepDetails::Replace { .. } => "Replace",
        StepDetails::GoalSeek { .. } => "Goal Seek",
    }
}

/// A text in quotes.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// The name that Excel has for a kind of file.
fn format_name(format: FileFormat) -> &'static str {
    match format {
        FileFormat::Workbook => "xlOpenXMLWorkbook",
        FileFormat::MacroWorkbook => "xlOpenXMLWorkbookMacroEnabled",
        FileFormat::Template => "xlOpenXMLTemplate",
        FileFormat::MacroTemplate => "xlOpenXMLTemplateMacroEnabled",
        FileFormat::AddIn => "xlOpenXMLAddIn",
    }
}

impl Recording {
    fn push(&self, next: Waiting) {
        self.waiting.borrow_mut().push_back(next);
    }

    fn step(&self, book: &SessionBook) {
        let (name, has_preview) =
            book.session.read(|document| (document.undo_names().next().unwrap_or_default().to_owned(), document.has_preview()));
        if has_preview {
            return;
        }
        let state = State::of(book);
        let is_view = self.revision.replace(state.revision) == state.revision;
        let details = if is_view { None } else { self.details.take().filter(|details| name_of(details) == name) };
        let mut waiting = self.waiting.borrow_mut();
        // Of many views in a row the last one is enough.
        if let Some(Waiting::Step { is_view: true, state: last, .. }) = waiting.back_mut().filter(|_| is_view) {
            *last = state;
            return;
        }
        waiting.push_back(Waiting::Step { state, name, details, is_view });
    }

    fn skip_to(&self, book: &SessionBook) {
        let state = State::of(book);
        self.revision.set(state.revision);
        self.push(Waiting::Skip(state));
    }

    /// Gives the recorder what waits for it.
    fn take(&self) {
        let mut recorder = self.recorder.borrow_mut();
        loop {
            let next = self.waiting.borrow_mut().pop_front();
            match next {
                Some(Waiting::Step { state, name, details, .. }) => {
                    let step = RecordedStep { name: &name, revision: state.revision, details: details.as_ref() };
                    recorder.record(&state.workbook, step);
                }
                Some(Waiting::Copy(is_cut)) => recorder.record_copy(is_cut),
                Some(Waiting::Note(line)) => recorder.note(&line),
                Some(Waiting::Skip(state)) => recorder.skip(state.book, &state.workbook, state.revision),
                Some(Waiting::Relative(is_relative)) => recorder.set_relative(is_relative),
                None => return,
            }
        }
    }
}

/// Writes a macro into a project, in the place of one with the same name.
fn store(macros: &Macros, description: &MacroDescription, code: &str) {
    macros.change_project(|project| {
        if let Some(module) = project.module_with(&description.name).map(|module| module.name.clone()) {
            if let Some(module) = project.module_mut(&module) {
                module.remove_procedure(&description.name);
            }
        }
        let module = project.add_macro_text(code);
        if let Some(module) = project.module_mut(&module) {
            module.set_macro_options(&description.name, &description.description, description.key);
        }
    });
}

impl SpreadsheetMacros {
    fn recording(&self) -> Option<Rc<Recording>> {
        self.recording.borrow().clone()
    }

    /// Whether what the user does is recorded as a macro.
    pub fn is_recording(&self) -> bool {
        self.recording.borrow().is_some()
    }

    /// Whether a macro that is recorded has cells by their distance from the active one.
    pub fn uses_relative_references(&self) -> bool {
        self.is_relative.get()
    }

    pub fn set_relative_references(&self, is_relative: bool) {
        self.is_relative.set(is_relative);
        if let Some(recording) = self.recording() {
            recording.push(Waiting::Relative(is_relative));
            self.take_later(&recording);
        }
        self.raise();
    }

    /// Why no macro can be stored in a workbook.
    fn refusal(book: &SessionBook) -> Option<String> {
        if book.problem.borrow().is_some() {
            return Some("The macros of this workbook can't be read, so no macro can be added to them.".to_owned());
        }
        if book.is_blocked.get() {
            return Some("The macros of this workbook are disabled. Enable them to record a macro in it.".to_owned());
        }
        let is_locked = book.macros.project().as_ref().is_some_and(|project| project.protection.is_locked());
        is_locked.then(|| "The project of this workbook is locked. Unlock it to record a macro in it.".to_owned())
    }

    /// Asks for the name of a macro, and records what the user does then.
    pub fn show_record_macro(&self) -> bool {
        let Some(book) = self.active_book().filter(|_| !self.is_recording() && !self.runner.is_running()) else { return false };
        let name = book.macros.project().as_ref().map_or_else(|| "Macro1".to_owned(), |project| project.free_macro_name());
        let own = book.clone();
        let check = move |made: &NewMacro| {
            if !Workbook::is_valid_name(&made.name) {
                let why = "The name that you entered is not valid. It must not look like the reference of a cell.";
                return NameCheck::Refused(why.to_owned());
            }
            if made.place != 0 {
                return NameCheck::Free;
            }
            if let Some(why) = Self::refusal(&own) {
                return NameCheck::Refused(why);
            }
            let is_taken = own.macros.project().as_ref().is_some_and(|project| project.module_with(&made.name).is_some());
            if is_taken {
                NameCheck::Taken
            } else {
                NameCheck::Free
            }
        };
        let places = vec!["This Workbook".to_owned(), "New Workbook".to_owned()];
        let weak = self.own.clone();
        RecordOptions { name, places, has_key: true, check: Rc::new(check) }.ask(&self.desk, move |made| {
            if let Some(this) = weak.upgrade() {
                let NewMacro { name, description, key, place } = made;
                this.start_recording(MacroDescription { name, description, key }, place != 0);
            }
        });
        true
    }

    /// Records what the user does from now on as a macro. The workbook that is shown gets it, or a
    /// new one.
    pub fn start_recording(&self, description: MacroDescription, is_for_new_workbook: bool) -> bool {
        let is_ready = !self.is_recording() && self.editor().is_some_and(|editor| editor.grid().finish_edit());
        let Some(book) = self.active_book().filter(|_| is_ready) else { return false };
        if !is_for_new_workbook && Self::refusal(&book).is_some() {
            return false;
        }
        let State { workbook, revision, .. } = State::of(&book);
        let mut recorder = Recorder::new(description, book.id(), &workbook, revision);
        recorder.set_digit_width(DigitWidth(book.session.scale().digit_width));
        recorder.set_relative(self.is_relative.get());
        *self.recording.borrow_mut() = Some(Rc::new(Recording {
            recorder: RefCell::new(recorder),
            place: (!is_for_new_workbook).then(|| book.id()),
            waiting: RefCell::default(),
            details: RefCell::default(),
            revision: Cell::new(revision),
            books: RefCell::new(self.books.borrow().iter().map(|book| book.id()).collect()),
        }));
        self.raise();
        true
    }

    /// Ends the macro that is recorded and stores it. Gives back its name.
    pub fn stop_recording(&self) -> Option<String> {
        if self.is_recording() && !self.editor()?.grid().finish_edit() {
            return None;
        }
        let recording = self.recording.take()?;
        recording.take();
        let recorder = recording.recorder.borrow();
        let description = recorder.description();
        // A workbook that is closed by now cannot have it.
        let book = match recording.place.and_then(|id| self.book_with(id)) {
            Some(book) => book,
            None => self.add(&self.new_session()),
        };
        let as_book: Rc<dyn Book> = book.clone();
        self.excel.follow_sheets(&as_book, true);
        store(&book.macros, description, &recorder.code());
        self.raise();
        Some(description.name.clone())
    }

    /// Lets the recorder take what waits for it, when nothing else runs.
    fn take_later(&self, recording: &Rc<Recording>) {
        if recording.waiting.borrow().len() == 1 {
            let recording = recording.clone();
            self.later(move |_| recording.take());
        }
    }

    /// The user changed the workbook that is shown, or its view.
    pub(super) fn record_change(&self, book: &SessionBook) {
        if let Some(recording) = self.recording().filter(|_| self.shown.get() == Some(book.id())) {
            recording.step(book);
            self.take_later(&recording);
        }
    }

    /// What a session tells for the macro.
    pub(super) fn record_noted(&self, noted: Noted) {
        let Some(recording) = self.recording().filter(|_| !self.runner.is_running()) else { return };
        match noted {
            Noted::Step(details) => *recording.details.borrow_mut() = Some(details),
            Noted::Copy(is_cut) => {
                recording.push(Waiting::Copy(is_cut));
                self.take_later(&recording);
            }
        }
    }

    /// The user did something that has a statement of its own.
    pub(crate) fn record_line(&self, line: impl FnOnce() -> String) {
        if let Some(recording) = self.recording().filter(|_| !self.runner.is_running()) {
            recording.push(Waiting::Note(line()));
            self.take_later(&recording);
        }
    }

    /// The user runs a macro: what it does needs only the statement that runs it.
    pub(super) fn record_run(&self, book: &SessionBook, name: &str) {
        self.record_line(|| format!("Application.Run {}", quoted(&format!("{}!{name}", reference_to(&book.session)))));
    }

    /// Macros ran. The one that is recorded goes on with what they left.
    pub(super) fn record_after_macros(&self) {
        if let (Some(recording), Some(book)) = (self.recording(), self.active_book()) {
            recording.skip_to(&book);
            self.take_later(&recording);
        }
    }

    /// Another workbook is shown.
    pub(super) fn record_shown(&self, book: &SessionBook) {
        let Some(recording) = self.recording() else { return };
        let is_known = recording.books.borrow().contains(&book.id());
        if !is_known {
            recording.books.borrow_mut().push(book.id());
        }
        let line = match book.session.path() {
            _ if is_known => format!("Windows({}).Activate", quoted(&book.session.title())),
            Some(path) => format!("Workbooks.Open Filename:={}", quoted(&path.to_string_lossy())),
            None => "Workbooks.Add".to_owned(),
        };
        let is_closing = matches!(recording.waiting.borrow().back(), Some(Waiting::Note(last)) if last == CLOSE);
        if !is_closing {
            self.record_line(|| line);
        }
        recording.skip_to(book);
        self.take_later(&recording);
    }

    /// A workbook is closed by the user.
    pub(super) fn record_closing(&self, book: &SessionBook) {
        let is_shown = self.shown.get() == Some(book.id());
        self.record_line(|| match is_shown {
            true => CLOSE.to_owned(),
            false => format!("Workbooks({}).Close", quoted(&book.session.title())),
        });
    }

    /// The workbook that is shown was written into a file.
    pub(crate) fn record_saved(&self, before: Option<&Path>, path: Option<&Path>, format: Option<FileFormat>) {
        self.record_line(|| match path {
            Some(path) if before != Some(path) => {
                let format = format.map_or_else(
                    || if path.extension().is_some_and(|extension| extension == "csv") { "xlCSV" } else { "xlText" },
                    format_name,
                );
                let path = quoted(&path.to_string_lossy());
                format!("ActiveWorkbook.SaveAs Filename:={path}, FileFormat:={format}, CreateBackup:=False")
            }
            _ => "ActiveWorkbook.Save".to_owned(),
        });
    }
}

/// How a macro names a workbook: `Book1.xlsm` or `'Book 1.xlsm'`.
fn reference_to(session: &SpreadsheetSession) -> String {
    let title = session.title();
    let is_plain = title.chars().all(|sign| sign.is_alphanumeric() || matches!(sign, '_' | '.'));
    if is_plain {
        title
    } else {
        format!("'{}'", title.replace('\'', "''"))
    }
}
