//! Macros in the editor: those of the open workbooks run here, with the events that the user causes.

mod book;
mod dialogs;
mod events;
mod host;
mod keys;
mod recording;
#[cfg(test)]
mod tests;
#[cfg(feature = "visual-basic-editor")]
mod visual_basic;

use crate::editor::SpreadsheetEditor;
use crate::session::{SessionChange, SpreadsheetSession};
use book::SessionBook;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{Ref, WeakRef};
use ferroui_controls_visualbasic::{Desk, MacroBar, MacroRunner, MacroSecurity, RunnerEnvironment};
use ferroui_spreadsheet_automation::{Appearance, Book, Excel};
use ferroui_spreadsheet_core::{SheetId, Workbook};
use ferroui_spreadsheet_xlsx::{FileFormat, Source};
use ferroui_visualbasic_host::{parse_macro_name, Macros};
use ferroui_visualbasic_runtime::{Environment, NoEnvironment, Value};
use recording::Recording;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::Path;
use std::rc::{Rc, Weak};
use std::time::Duration;

/// How macros run in an editor.
#[derive(Clone)]
#[non_exhaustive]
pub struct MacroOptions {
    /// The name of the application, which message boxes have as their title.
    pub title: String,
    /// What macros can use of the world beside the workbooks. The usual one has no files and starts
    /// no programs.
    pub environment: Rc<dyn Environment>,
    /// What happens with the macros of a file that is opened, also when a macro opens it.
    pub security: MacroSecurity,
    /// Files whose macros run without a question, such as those of a folder of the user.
    #[allow(clippy::type_complexity)]
    pub is_trusted: Option<Rc<dyn Fn(&Path) -> bool>>,
    /// Closes the application: `Application.Quit`. The workbooks were asked for already.
    pub quit: Option<Rc<dyn Fn()>>,
}

impl Default for MacroOptions {
    fn default() -> Self {
        Self {
            title: "Spreadsheet".to_owned(),
            environment: Rc::new(NoEnvironment),
            security: MacroSecurity::default(),
            is_trusted: None,
            quit: None,
        }
    }
}

/// Something to do when no macro runs.
type Later = Box<dyn FnOnce(&SpreadsheetMacros)>;

/// The macros of the workbooks that are open in an editor. Every session that the editor showed is
/// an open workbook for them, until it is closed with [`Self::close`].
pub struct SpreadsheetMacros {
    own: Weak<SpreadsheetMacros>,
    editor: WeakRef<SpreadsheetEditor>,
    environment: Rc<RunnerEnvironment>,
    excel: Excel,
    runner: Rc<MacroRunner>,
    desk: Ref<Desk>,
    bar: MacroBar,
    options: RefCell<MacroOptions>,
    books: RefCell<Vec<Rc<SessionBook>>>,
    next_id: Cell<u64>,
    /// The workbook that the editor showed last.
    shown: Cell<Option<u64>>,
    later: RefCell<VecDeque<Later>>,
    is_posted: Cell<bool>,
    /// Waits for the next macro of `Application.OnTime`.
    timer: RefCell<Option<Subscription>>,
    appearance: RefCell<Appearance>,
    recording: RefCell<Option<Rc<Recording>>>,
    /// Macros are recorded with relative references.
    is_relative: Cell<bool>,
    handlers: Rc<HandlerList<dyn Fn()>>,
    #[cfg(feature = "visual-basic-editor")]
    visual_basic: std::cell::OnceCell<Rc<ferroui_controls_visualbasic::EditorOnDemand>>,
}

/// What a dialog of the editor does when it is closed.
pub(crate) type Closed = Box<dyn FnOnce(bool)>;

impl SpreadsheetEditor {
    /// Lets the macros of the workbooks run in this editor. What they can use of the computer is in
    /// the options.
    pub fn enable_macros(&self, options: MacroOptions) -> Rc<SpreadsheetMacros> {
        let macros = SpreadsheetMacros::new(self, options);
        self.set_macros(&macros);
        #[cfg(feature = "visual-basic-editor")]
        macros.place_for_editor();
        if let Some(session) = self.session() {
            macros.follow(&session);
        }
        macros
    }
}

impl SpreadsheetMacros {
    fn new(editor: &SpreadsheetEditor, options: MacroOptions) -> Rc<Self> {
        Rc::new_cyclic(|own: &Weak<Self>| {
            let desk = Desk::new();
            let environment = RunnerEnvironment::new(options.environment.clone());
            let runner = MacroRunner::new(&desk, Rc::new(host::Surface(own.clone())));
            environment.follow(&runner);
            Self {
                own: own.clone(),
                editor: editor.to_ref().downgrade(),
                environment,
                excel: Excel::new(Rc::new(host::EditorHost(own.clone()))),
                runner,
                desk,
                bar: MacroBar::new(),
                options: RefCell::new(options),
                books: RefCell::default(),
                next_id: Cell::new(1),
                shown: Cell::default(),
                later: RefCell::default(),
                is_posted: Cell::default(),
                timer: RefCell::default(),
                appearance: RefCell::default(),
                recording: RefCell::default(),
                is_relative: Cell::default(),
                handlers: Rc::default(),
                #[cfg(feature = "visual-basic-editor")]
                visual_basic: Default::default(),
            }
        })
    }

    pub(crate) fn editor(&self) -> Option<Ref<SpreadsheetEditor>> {
        self.editor.upgrade()
    }

    /// The application as the macros see it.
    pub fn excel(&self) -> &Excel {
        &self.excel
    }

    /// Runs the macros and shows what they ask.
    pub fn runner(&self) -> &Rc<MacroRunner> {
        &self.runner
    }

    /// The layer above the editor with the windows of macros.
    pub fn desk(&self) -> &Ref<Desk> {
        &self.desk
    }

    pub(crate) fn bar(&self) -> &MacroBar {
        &self.bar
    }

    fn environment(&self) -> Rc<dyn Environment> {
        self.environment.clone()
    }

    fn title(&self) -> String {
        self.options.borrow().title.clone()
    }

    /// Calls a handler when other workbooks are open, or when macros change the title of the window
    /// and its like.
    pub fn changed(&self, handler: impl Fn() + 'static) -> Subscription {
        crate::util::subscribe(&self.handlers, Rc::new(handler))
    }

    fn raise(&self) {
        for (_, handler) in self.handlers.snapshot().iter() {
            handler();
        }
        if let Some(editor) = self.editor() {
            editor.post_status();
        }
        self.refresh_editor();
    }

    /// Lets the editor for Visual Basic follow the workbooks.
    fn refresh_editor(&self) {
        #[cfg(feature = "visual-basic-editor")]
        self.place_for_editor().refresh();
    }

    /// How macros want the window to look.
    pub fn appearance(&self) -> Appearance {
        self.appearance.borrow().clone()
    }

    /// What happens with the macros of a file that is opened.
    pub fn security(&self) -> MacroSecurity {
        self.options.borrow().security
    }

    /// Sets what happens with the macros of files that are opened from now on.
    pub fn set_security(&self, security: MacroSecurity) {
        self.options.borrow_mut().security = security;
    }

    // Workbooks

    /// The open workbooks, in the order they were opened.
    pub fn open_sessions(&self) -> Vec<Rc<SpreadsheetSession>> {
        self.books.borrow().iter().map(|book| book.session.clone()).collect()
    }

    /// The macros of an open workbook.
    pub fn macros_of(&self, session: &Rc<SpreadsheetSession>) -> Option<Rc<Macros>> {
        self.book_of(session).map(|book| book.macros.clone())
    }

    fn book_of(&self, session: &Rc<SpreadsheetSession>) -> Option<Rc<SessionBook>> {
        self.books.borrow().iter().find(|book| Rc::ptr_eq(&book.session, session)).cloned()
    }

    fn book_with(&self, id: u64) -> Option<Rc<SessionBook>> {
        self.books.borrow().iter().find(|book| book.id() == id).cloned()
    }

    /// The workbook that the editor shows.
    fn active_book(&self) -> Option<Rc<SessionBook>> {
        self.book_of(&self.editor()?.session()?)
    }

    /// The workbook with a name, which can be without its extension.
    fn book_named(&self, name: &str) -> Option<Rc<SessionBook>> {
        let name = name.rsplit(['/', '\\']).next().unwrap_or(name).to_lowercase();
        let books = self.books.borrow();
        let titled = |book: &&Rc<SessionBook>| book.session.title().to_lowercase() == name;
        let stemmed = |book: &&Rc<SessionBook>| {
            let title = book.session.title().to_lowercase();
            title.rsplit_once('.').is_some_and(|(stem, _)| stem == name)
        };
        books.iter().find(titled).or_else(|| books.iter().find(stemmed)).cloned()
    }

    fn make_book(&self, session: &Rc<SpreadsheetSession>) -> Rc<SessionBook> {
        let id = self.next_id.replace(self.next_id.get() + 1);
        let macros = Macros::new(self.excel.application_of(id));
        let book = SessionBook::new(&self.own, id, macros, session.clone());
        let weak = self.own.clone();
        let changes = session.changed(move |change| {
            if let Some(this) = weak.upgrade() {
                this.session_changed(id, change);
            }
        });
        *book.changes.borrow_mut() = Some(changes);
        let weak = self.own.clone();
        session.set_noting(move |noted| {
            if let Some(this) = weak.upgrade() {
                this.record_noted(noted);
            }
        });
        book
    }

    /// Takes a workbook among the open ones, with the macros of its file. Says whether they run.
    fn add(&self, session: &Rc<SpreadsheetSession>) -> Rc<SessionBook> {
        let book = self.make_book(session);
        self.books.borrow_mut().push(book.clone());
        self.admit(&book);
        book
    }

    /// Reads the macros of a workbook, and decides whether they run.
    fn admit(&self, book: &Rc<SessionBook>) {
        let problem = book.load().err();
        let as_book: Rc<dyn Book> = book.clone();
        self.excel.follow_sheets(&as_book, false);
        // Modules for sheets that the file has none for are no change of the user.
        book.saved_as_it_is();
        let runs = !book.macros.has_code() || {
            let options = self.options.borrow();
            let path = book.session.path();
            let is_trusted = || matches!((&options.is_trusted, &path), (Some(ask), Some(path)) if ask(path));
            options.security == MacroSecurity::Enabled || is_trusted()
        };
        book.macros.set_enabled(runs);
        book.is_blocked.set(!runs);
        *book.problem.borrow_mut() = problem;
        if runs {
            book.register_functions(self);
        }
        book.take_as_known();
    }

    /// The editor shows a workbook.
    pub(crate) fn follow(&self, session: &Rc<SpreadsheetSession>) {
        let (is_new, book) = match self.book_of(session) {
            Some(book) => (false, book),
            None => (true, self.add(session)),
        };
        let before = self.shown.replace(Some(book.id()));
        self.update_bar();
        self.raise();
        if self.runner.is_running() || before == Some(book.id()) {
            return;
        }
        self.record_shown(&book);
        if let Some(before) = before.and_then(|id| self.book_with(id)) {
            self.tell_later(&before, None, "WindowDeactivate", true);
            self.tell_later(&before, None, "Deactivate", false);
        }
        if is_new {
            self.run_open(&book);
        } else {
            self.tell_later(&book, None, "Activate", false);
            self.tell_later(&book, None, "WindowActivate", true);
        }
    }

    /// Shows an open workbook.
    pub fn show(&self, session: &Rc<SpreadsheetSession>) {
        if let Some(editor) = self.editor().filter(|editor| !editor.shows(session) && editor.grid().finish_edit()) {
            editor.set_session(Some(session));
            editor.focus_cells();
        }
    }

    /// Opens a new workbook beside the others, and shows it.
    pub fn add_workbook(&self) -> Option<Rc<SpreadsheetSession>> {
        let editor = self.editor()?;
        let session = self.new_session();
        self.add(&session);
        editor.set_session(Some(&session));
        Some(session)
    }

    /// Whether a workbook is an empty one that nobody did anything with.
    pub(crate) fn is_unused(&self, session: &Rc<SpreadsheetSession>) -> bool {
        let is_changed = session.read(|document| document.revision() != 0 || document.is_modified());
        !is_changed && session.path().is_none() && !self.has_code(session) && !self.is_recording()
    }

    /// The open workbook of a file.
    pub(crate) fn session_of_path(&self, path: &Path) -> Option<Rc<SpreadsheetSession>> {
        self.open_sessions().into_iter().find(|session| session.path().is_some_and(|own| host::is_same_path(&own, path)))
    }

    /// A session for another workbook, which is open when the editor shows it.
    pub(crate) fn new_session(&self) -> Rc<SpreadsheetSession> {
        let session = SpreadsheetSession::with(Workbook::default(), Source::default());
        session.set_title(&self.free_title("Book"));
        session
    }

    /// A name for a workbook without a file: `Book2`.
    fn free_title(&self, stem: &str) -> String {
        let is_free = |name: &String| self.book_named(name).is_none();
        (1..).map(|number| format!("{stem}{number}")).find(is_free).unwrap_or_default()
    }

    /// Takes a workbook out of the open ones, without a question about its changes. Another one is
    /// shown in its place, or a new one.
    pub fn close(&self, session: &Rc<SpreadsheetSession>) {
        if let Some(book) = self.book_of(session) {
            self.record_closing(&book);
            self.close_book(book.id());
            self.excel.forget(book.id());
        }
    }

    fn close_book(&self, id: u64) {
        let (book, next) = {
            let mut books = self.books.borrow_mut();
            let Some(at) = books.iter().position(|book| book.id() == id) else { return };
            let book = books.remove(at);
            (book, books.get(at.min(books.len().max(1) - 1)).map(|book| book.session.clone()))
        };
        book.changes.take();
        let Some(editor) = self.editor() else { return };
        if editor.shows(&book.session) {
            let next = next.unwrap_or_else(|| self.new_session());
            editor.set_session(Some(&next));
        } else {
            self.raise();
        }
    }

    /// Something in a workbook is different.
    fn session_changed(&self, id: u64, change: SessionChange) {
        if self.runner.is_running() && !change.reset {
            return;
        }
        let Some(book) = self.book_with(id) else { return };
        if change.reset {
            // Another file is in the same place: for the macros it is another workbook.
            book.changes.take();
            self.excel.forget(id);
            let new = self.make_book(&book.session);
            if let Some(own) = self.books.borrow_mut().iter_mut().find(|own| own.id() == id) {
                *own = new.clone();
            }
            if self.shown.get() == Some(id) {
                self.shown.set(Some(new.id()));
            }
            self.admit(&new);
            self.update_bar();
            self.raise();
            if self.shown.get() == Some(new.id()) {
                self.record_shown(&new);
            }
            self.run_open(&new);
        } else if change.workbook || change.view || change.sheet {
            self.record_change(&book);
            if !book.is_compared.replace(true) {
                self.later(move |this| {
                    book.is_compared.set(false);
                    events::compare(this, &book);
                    this.refresh_editor();
                });
            }
        }
    }

    /// Whether the macros of the workbook that is shown wait for the user.
    pub fn is_blocked(&self) -> bool {
        self.active_book().is_some_and(|book| book.is_blocked.get())
    }

    /// Lets the macros of the workbook that is shown run, and runs what it does when it is opened.
    pub fn enable_content(&self) -> bool {
        let Some(book) = self.active_book().filter(|book| book.is_blocked.replace(false)) else { return false };
        book.macros.set_enabled(true);
        book.register_functions(self);
        self.update_bar();
        self.raise();
        self.run_open(&book);
        true
    }

    /// Runs the procedures of a workbook for its opening.
    fn run_open(&self, book: &Rc<SessionBook>) {
        if !book.macros.is_enabled() || !book.macros.has_code() {
            return;
        }
        for (event, has_window) in [("Open", false), ("Activate", false), ("WindowActivate", true)] {
            self.tell_later(book, None, event, has_window);
        }
        let has_auto = book.macros.list().iter().any(|own| own.name.eq_ignore_ascii_case("Auto_Open"));
        if has_auto {
            let book = book.clone();
            self.later(move |this| {
                this.excel.name_step("Auto_Open");
                this.runner.run(&book.macros, "Auto_Open", Vec::new());
            });
        }
    }

    // What runs when

    /// Does something when no macro runs, after what was asked for before.
    fn later(&self, work: impl FnOnce(&Self) + 'static) {
        self.later.borrow_mut().push_back(Box::new(work));
        self.post_later();
    }

    fn post_later(&self) {
        if self.later.borrow().is_empty() || self.is_posted.replace(true) {
            return;
        }
        let weak = self.own.clone();
        let run = move || {
            if let Some(this) = weak.upgrade() {
                this.is_posted.set(false);
                this.run_later();
            }
        };
        Dispatcher::ui_thread().post_local(run, DispatcherPriority::NORMAL);
    }

    fn run_later(&self) {
        while !self.runner.is_running() {
            let Some(work) = self.later.borrow_mut().pop_front() else { return };
            work(self);
        }
    }

    /// Waits for the next macro that `Application.OnTime` wants.
    fn set_timer(&self) {
        let next = self.excel.timers().iter().map(|timer| timer.at).fold(f64::INFINITY, f64::min);
        if next == f64::INFINITY {
            self.timer.take();
            return;
        }
        // A computer can sleep in between, so the clock is looked at from time to time.
        let wait = ((next - self.environment.now()) * 86_400.0).clamp(0.0, 60.0);
        let weak = self.own.clone();
        let due = move || {
            let Some(this) = weak.upgrade() else { return };
            this.timer.take();
            for timer in this.excel.take_due(this.environment.now()) {
                this.later(move |this| {
                    this.run_from(&timer.macro_name, None, timer.book);
                });
            }
            this.set_timer();
        };
        let timer = DispatcherTimer::run_once(due, Duration::from_secs_f64(wait), DispatcherPriority::BACKGROUND);
        *self.timer.borrow_mut() = Some(timer);
    }

    /// Runs a macro by its name, which can state its workbook: `'Book 1.xlsm'!Module1.Main`.
    pub fn run(&self, name: &str) -> bool {
        self.run_from(name, None, None)
    }

    /// Runs the macro of a shape, which is `Application.Caller` then.
    pub(crate) fn run_for_drawing(&self, name: &str, drawing: u32) -> bool {
        let caller = self.editor().and_then(|editor| editor.session()).and_then(|session| {
            session.read_sheet(|_, sheet| sheet.drawings.iter().find(|own| own.id == drawing).map(|own| own.name.to_string()))?
        });
        self.run_from(name, caller.as_deref(), None)
    }

    fn run_from(&self, name: &str, caller: Option<&str>, book: Option<u64>) -> bool {
        if self.runner.is_running() {
            return false;
        }
        if self.editor().is_some_and(|editor| !editor.grid().finish_edit()) {
            return false;
        }
        let wanted = parse_macro_name(name);
        let book = match &wanted.document {
            Some(document) => self.book_named(document),
            None => book.and_then(|id| self.book_with(id)).or_else(|| self.active_book()),
        };
        let Some(book) = book.filter(|book| book.macros.is_enabled()) else {
            self.runner.tell(&format!(
                "Cannot run the macro '{}'. The macro may not be available in this workbook or all macros may be disabled.",
                name.trim_start_matches("[0]!")
            ));
            return false;
        };
        let step = wanted.name.rsplit('.').next().unwrap_or(&wanted.name).to_owned();
        self.excel.name_step(&step);
        self.excel.set_caller(caller);
        self.record_run(&book, &wanted.name);
        self.runner.run(&book.macros, &wanted.name, wanted.arguments)
    }

    // Events

    /// Loads the programs of the workbooks, so that their modules learn of events.
    fn wake(&self) {
        let books = self.books.borrow().clone();
        for book in books.iter().filter(|book| book.macros.is_enabled() && book.macros.has_code()) {
            book.macros.with_machine(|_| ());
        }
    }

    fn window_of(&self, book: &Rc<dyn Book>) -> Value {
        self.excel.window_object(book).into()
    }

    /// Lets macros know of something when nothing else runs.
    fn tell_later(&self, book: &Rc<SessionBook>, sheet: Option<SheetId>, event: &'static str, has_window: bool) {
        let book = book.clone();
        self.later(move |this| {
            this.wake();
            let book: Rc<dyn Book> = book;
            let arguments = if has_window { vec![this.window_of(&book)] } else { Vec::new() };
            let listening = this.excel.notify(&book, sheet, event, &arguments);
            this.go_on(&listening);
        });
    }

    /// Runs what macros do for events.
    fn go_on(&self, books: &[u64]) {
        for book in books.iter().filter_map(|id| self.book_with(*id)) {
            self.excel.name_step("Macro");
            self.runner.go_on(&book.macros);
        }
    }

    /// Asks the macros of the workbook that is shown whether something may be done, such as
    /// `BeforeSave`, and says whether they cancel it. A macro with an error cancels nothing.
    pub(crate) fn ask(
        &self,
        sheet: Option<SheetId>,
        event: &str,
        arguments: impl FnOnce(&Self, &Rc<dyn Book>) -> Vec<Value>,
        then: impl FnOnce(bool) + 'static,
    ) {
        let Some(own) = self.active_book().filter(|_| !self.runner.is_running()) else { return then(false) };
        self.wake();
        let book: Rc<dyn Book> = own.clone();
        let arguments = arguments(self, &book);
        if let Some(is_cancelled) = self.excel.ask(&book, sheet, event, &arguments) {
            return then(is_cancelled);
        }
        self.excel.name_step("Macro");
        let weak = self.own.clone();
        self.runner.go_on_then(&own.macros, move |result| {
            let is_cancelled = result.is_ok_and(|value| value.to_bool().unwrap_or(false));
            // The step of the macro ends before the workbook is saved or closed.
            match weak.upgrade() {
                Some(this) => this.later(move |_| then(is_cancelled)),
                None => then(is_cancelled),
            }
        });
    }

    /// The same for an event of the workbook that is shown.
    pub(crate) fn ask_or(&self, event: &str, arguments: Vec<Value>, then: impl FnOnce(bool) + 'static) {
        self.ask(None, event, |_, _| arguments, then);
    }

    /// Goes on when no macro of the workbook that is shown cancels it.
    pub(crate) fn ask_before(&self, event: &str, arguments: Vec<Value>, then: impl FnOnce() + 'static) {
        self.ask_or(event, arguments, move |is_cancelled| {
            if !is_cancelled {
                then();
            }
        });
    }

    /// Whether a workbook has macros that a file without them would lose.
    pub(crate) fn has_code(&self, session: &Rc<SpreadsheetSession>) -> bool {
        self.book_of(session).is_some_and(|book| book.has_macros())
    }

    /// A workbook was written into a file of this format.
    pub(crate) fn note_saved(&self, session: &Rc<SpreadsheetSession>, format: FileFormat) {
        if let Some(book) = self.book_of(session).filter(|_| format.has_macros()) {
            book.saved_as_it_is();
        }
    }

    /// Lets the macros of the workbook that is shown know of something, such as `AfterSave`.
    pub(crate) fn tell(&self, event: &'static str, arguments: Vec<Value>) {
        if let Some(book) = self.active_book() {
            self.later(move |this| {
                this.wake();
                let book: Rc<dyn Book> = book;
                let listening = this.excel.notify(&book, None, event, &arguments);
                this.go_on(&listening);
            });
        }
    }
}
