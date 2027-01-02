//! The editor as the application of its macros.

use super::book::{text_of, SessionBook};
use super::{dialogs, SpreadsheetMacros};
use crate::editor::EditorChrome;
use crate::forms::Picker;
use crate::session::{this_year, SpreadsheetSession, WorkbookFileError};
use ferroui_base::input::{Cursor, StandardCursorType};
use ferroui_base::platform::spell_checker;
use ferroui_base::Ref;
use ferroui_controls::TextBox;
use ferroui_controls_visualbasic::{MacroRunner, MacroSurface};
use ferroui_spreadsheet_automation::{Appearance, Book, DialogRequest, Host, OpenRequest};
use ferroui_spreadsheet_core::edit::Clip;
use ferroui_spreadsheet_core::worksheet::PasswordHash;
use ferroui_spreadsheet_xlsx::{csv, is_password, password_hash, Source};
use ferroui_visualbasic_host::Macros;
use ferroui_visualbasic_runtime::{Environment, NoEnvironment};
use std::any::Any;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

/// The editor for the object model.
pub(super) struct EditorHost(pub Weak<SpreadsheetMacros>);

const CLOSED: &str = "The application is closed.";

impl EditorHost {
    fn home(&self) -> Result<Rc<SpreadsheetMacros>, String> {
        self.0.upgrade().ok_or_else(|| CLOSED.to_owned())
    }
}

/// Whether two paths are of one file, as far as their texts say it.
pub(super) fn is_same_path(a: &Path, b: &Path) -> bool {
    a == b || a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase() && cfg!(windows)
}

/// Reads a file into a new session.
fn open(data: Vec<u8>, path: &Path, request: &OpenRequest) -> Result<Rc<SpreadsheetSession>, String> {
    let session = SpreadsheetSession::new();
    if let Some(separator) = request.delimiter {
        let options = csv::CsvOptions { separator, this_year: this_year(), ..csv::CsvOptions::default() };
        let name = path.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        session.open(csv::read_csv(&data, &name, options), Source::default(), Some(path));
        return Ok(session);
    }
    let encrypted = data.clone();
    match (session.open_bytes(data, Some(path)), &request.password) {
        (Ok(()), _) => Ok(session),
        (Err(WorkbookFileError::NeedsPassword), Some(password)) => {
            session.open_protected(&encrypted, Some(path), password).map_err(|error| error.to_string())?;
            Ok(session)
        }
        (Err(error), _) => Err(error.to_string()),
    }
}

impl Host for EditorHost {
    fn books(&self) -> Vec<Rc<dyn Book>> {
        let Some(home) = self.0.upgrade() else { return Vec::new() };
        let books = home.books.borrow();
        let mut all: Vec<Rc<dyn Book>> = Vec::new();
        for book in books.iter() {
            all.push(book.clone());
        }
        all
    }

    fn active_book(&self) -> Option<Rc<dyn Book>> {
        let book: Rc<dyn Book> = self.0.upgrade()?.active_book()?;
        Some(book)
    }

    fn activate(&self, book: &dyn Book) {
        let Some(home) = self.0.upgrade() else { return };
        if let (Some(book), Some(editor)) = (home.book_with(book.id()), home.editor()) {
            if !editor.shows(&book.session) {
                editor.set_session(Some(&book.session));
            }
        }
    }

    fn create_book(&self) -> Result<Rc<dyn Book>, String> {
        let home = self.home()?;
        let session = home.add_workbook().ok_or(CLOSED)?;
        let book: Rc<SessionBook> = home.book_of(&session).ok_or(CLOSED)?;
        Ok(book)
    }

    fn open_book(&self, request: &OpenRequest) -> Result<Rc<dyn Book>, String> {
        let home = self.home()?;
        let editor = home.editor().ok_or(CLOSED)?;
        let files = home.environment.files().ok_or("Macros can't open files here.")?;
        let path: PathBuf = Path::new(&files.current_folder()).join(&request.path);
        let known = home.session_of_path(&path).and_then(|session| home.book_of(&session));
        if let Some(book) = known.filter(|_| !request.is_template) {
            editor.set_session(Some(&book.session));
            return Ok(book);
        }
        let data = files.read(&path.to_string_lossy()).map_err(|fault| text_of(&fault))?;
        let session = open(data, &path, request)?;
        if request.is_template {
            let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
            session.saved_to(None);
            session.set_title(&home.free_title(&stem));
        }
        let book = home.add(&session);
        book.is_read_only.set(request.is_read_only);
        editor.set_session(Some(&session));
        Ok(book)
    }

    fn environment(&self) -> Rc<dyn Environment> {
        self.0.upgrade().map_or_else(|| Rc::new(NoEnvironment) as Rc<dyn Environment>, |home| home.environment())
    }

    fn changed(&self, what: &Appearance) {
        let (Some(home), Some(editor)) = (self.0.upgrade(), self.0.upgrade().and_then(|home| home.editor())) else { return };
        let before = home.appearance.replace(what.clone());
        if (before.shows_formula_bar, before.shows_status_bar) != (what.shows_formula_bar, what.shows_status_bar) {
            let chrome =
                EditorChrome { formula_bar: what.shows_formula_bar, status_bar: what.shows_status_bar, ..editor.chrome() };
            editor.set_chrome(chrome);
        }
        if before.cursor != what.cursor {
            let cursor = match what.cursor {
                1 => Some(StandardCursorType::Arrow),
                2 => Some(StandardCursorType::Wait),
                3 => Some(StandardCursorType::Ibeam),
                _ => None,
            };
            home.desk.set_cursor(cursor.map(Cursor::new));
        }
        if before.status != what.status {
            editor.post_bar();
        }
        home.raise();
    }

    fn macros_changed(&self, book: u64) {
        if let Some(home) = self.0.upgrade() {
            home.later(move |this| {
                if let Some(book) = this.book_with(book) {
                    book.register_functions(this);
                    book.note_unsaved();
                }
            });
        }
    }

    fn copied(&self, clip: Option<&Rc<Clip>>) {
        let Some(editor) = self.0.upgrade().and_then(|home| home.editor()) else { return };
        match clip {
            Some(clip) => editor.grid().keep_clip(clip),
            None => editor.grid().forget_clip(),
        }
    }

    fn user_name(&self) -> String {
        let session = self.0.upgrade().and_then(|home| home.editor()).and_then(|editor| editor.session());
        session.map(|session| session.author().to_string()).filter(|name| !name.is_empty()).unwrap_or_else(|| "User".into())
    }

    fn password_hash(&self, password: &str) -> Option<PasswordHash> {
        Some(password_hash(password))
    }

    fn is_password(&self, known: &PasswordHash, password: &str) -> bool {
        is_password(known, password)
    }

    fn is_spelled(&self, word: &str) -> bool {
        let Some(checker) = spell_checker() else { return true };
        let is_spelled = Rc::new(Cell::new(true));
        let found = is_spelled.clone();
        // A checker that answers later knows nothing for a macro.
        let word: Rc<[u16]> = word.encode_utf16().collect();
        checker.check_spelling(word, None, Box::new(move |mistakes| found.set(mistakes.is_empty())));
        is_spelled.get()
    }

    fn quit(&self) {
        let Some(home) = self.0.upgrade() else { return };
        let Some(quit) = home.options.borrow().quit.clone() else { return };
        home.later(move |this| this.leave_all(move || quit()));
    }
}

/// What the runner of macros asks the editor for.
pub(super) struct Surface(pub Weak<SpreadsheetMacros>);

/// The cells that the user selects go to a text box as long as it is kept.
struct Picking(Rc<Picker>);

impl Drop for Picking {
    fn drop(&mut self) {
        self.0.end();
    }
}

impl MacroSurface for Surface {
    fn title(&self) -> String {
        self.0.upgrade().map(|home| home.title()).unwrap_or_default()
    }

    fn began(&self) {
        let Some(home) = self.0.upgrade() else { return };
        let Some(chrome) = home.editor().map(|editor| editor.chrome()) else { return };
        home.excel.follow_chrome(chrome.formula_bar, chrome.status_bar);
        *home.appearance.borrow_mut() = home.excel.appearance();
    }

    fn paused(&self, _macros: &Rc<Macros>) {
        let Some(home) = self.0.upgrade().filter(|home| home.appearance.borrow().screen_updating) else { return };
        home.excel.settle();
        let books = home.books.borrow().clone();
        books.iter().for_each(|book| book.announce(false));
    }

    fn finished(&self) {
        let Some(home) = self.0.upgrade() else { return };
        home.excel.finish();
        home.record_after_macros();
        let books = home.books.borrow().clone();
        for book in &books {
            book.announce(false);
            let as_book: Rc<dyn Book> = book.clone();
            home.excel.follow_sheets(&as_book, false);
            book.take_as_known();
        }
        home.set_timer();
        home.post_later();
        if let Some(editor) = home.editor() {
            editor.post_status();
        }
    }

    fn ask(&self, runner: &Rc<MacroRunner>, _macros: &Rc<Macros>, request: &Rc<dyn Any>) -> bool {
        let Some(editor) = self.0.upgrade().and_then(|home| home.editor()) else { return false };
        request.downcast_ref::<DialogRequest>().is_some_and(|request| dialogs::show(&editor, runner, request))
    }

    fn pick_place(&self, input: &Ref<TextBox>) -> Option<Box<dyn Any>> {
        let editor = self.0.upgrade()?.editor()?;
        let picker = Picker::new(&editor.session()?, editor.grid());
        picker.follow(input);
        Some(Box::new(Picking(picker)))
    }
}
