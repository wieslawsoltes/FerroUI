//! The workbook that is edited, shared by all controls that show a part of it.

use ferroui_base::reactive::Subscription;
use ferroui_base::utilities::HandlerList;
use ferroui_document_text::TextContext;
use ferroui_openxml::properties::CoreProperties;
use ferroui_openxml_encryption::compound::CompoundFile;
use ferroui_openxml_encryption::{decrypt, encrypt, EncryptionError, WORKBOOK_DEFAULT_PASSWORD};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::edit::{Clip, Document, Result};
use ferroui_spreadsheet_core::pivot::PivotTable;
use ferroui_spreadsheet_core::problems::ProblemSet;
use ferroui_spreadsheet_core::worksheet::SheetView;
use ferroui_spreadsheet_core::{
    CalculationEnvironment, DateSystem, EditError, SheetId, StyleId, Visibility, Workbook, Worksheet,
};
use ferroui_spreadsheet_rendering::{follow_pivot_tables, refresh_charts, Fitter, Scale};
use ferroui_spreadsheet_xlsx::{csv, FileFormat, Source};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// What is different after an edit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionChange {
    /// The workbook: what is saved and can be undone.
    pub workbook: bool,
    /// The selection, the zoom or another part of the view of a worksheet.
    pub view: bool,
    /// Another worksheet is shown.
    pub sheet: bool,
    /// An option of the session, or whether there is something to save.
    pub options: bool,
    /// The whole workbook was replaced by another one.
    pub reset: bool,
}

/// What a user is told about something that did not work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionMessage {
    pub title: Cow<'static, str>,
    pub text: String,
}

/// Cells that were copied or cut, with the frame around them.
pub struct CopiedCells {
    pub clip: Clip,
    pub sheet: SheetId,
    pub ranges: Vec<RangeRef>,
    pub is_cut: bool,
}

/// The format that the format painter carries: of the cells of a range, by row and column.
#[derive(Clone, Debug)]
pub struct CopiedFormat {
    pub sheet: SheetId,
    pub range: RangeRef,
    /// Whether it stays after the first use.
    pub stays: bool,
}

type MessageHandlers = HandlerList<dyn Fn(&SessionMessage)>;
/// Gives a file what belongs into it beside the workbook, in the format it is written in.
#[cfg(feature = "macros")]
type Completion = Rc<dyn Fn(&mut Workbook, &mut Source, FileFormat)>;

/// What a macro that is recorded has to know beside the changes of the workbook.
#[cfg(feature = "macros")]
pub(crate) enum Noted {
    /// What the user gave for the step that comes now.
    Step(ferroui_spreadsheet_automation::StepDetails),
    /// The selected cells were copied or cut; with `None` the user took the mark off.
    Copy(Option<bool>),
}

#[cfg(feature = "macros")]
type NoteHandler = Rc<dyn Fn(Noted)>;

/// Why a file cannot be opened or written.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WorkbookFileError {
    /// The file can be opened with its password only; see [`SpreadsheetSession::open_protected`].
    NeedsPassword,
    WrongPassword,
    Encryption(EncryptionError),
    File(ferroui_spreadsheet_xlsx::Error),
}

impl fmt::Display for WorkbookFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NeedsPassword => f.write_str("the workbook is protected by a password"),
            Self::WrongPassword => f.write_str("the password is not correct"),
            Self::Encryption(error) => error.fmt(f),
            Self::File(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for WorkbookFileError {}

impl From<ferroui_spreadsheet_xlsx::Error> for WorkbookFileError {
    fn from(error: ferroui_spreadsheet_xlsx::Error) -> Self {
        Self::File(error)
    }
}

impl From<EncryptionError> for WorkbookFileError {
    fn from(error: EncryptionError) -> Self {
        match error {
            EncryptionError::WrongPassword => Self::WrongPassword,
            // The older formats of Excel are in compound files too, and have no password.
            EncryptionError::NotEncrypted => Self::File(ferroui_spreadsheet_xlsx::Error::CompoundFile),
            error => Self::Encryption(error),
        }
    }
}

/// The pivot tables whose rows or columns are other ones than before.
fn changed_pivots(workbook: &Workbook, before: &Workbook) -> Vec<(SheetId, Arc<str>)> {
    let mut changed = Vec::new();
    for sheet in workbook.sheets().filter(|sheet| !sheet.pivots.is_empty()) {
        let old = before.sheet(sheet.id);
        if old.is_some_and(|old| Arc::ptr_eq(&old.pivots, &sheet.pivots)) {
            continue;
        }
        let is_same = |table: &PivotTable| {
            old.is_some_and(|old| {
                let is_own = |known: &PivotTable| {
                    Arc::ptr_eq(&known.row_lines, &table.row_lines) && Arc::ptr_eq(&known.column_lines, &table.column_lines)
                };
                old.pivots.iter().any(is_own)
            })
        };
        changed.extend(sheet.pivots.iter().filter(|table| !is_same(table)).map(|table| (sheet.id, table.name.clone())));
    }
    changed
}

/// An open workbook with what its controls share: the clipboard, the copied format and the file. All
/// controls of one window hold the same session.
pub struct SpreadsheetSession {
    document: RefCell<Document>,
    source: RefCell<Rc<Source>>,
    context: Rc<TextContext>,
    fitter: Fitter,
    handlers: Rc<HandlerList<dyn Fn(SessionChange)>>,
    messages: Rc<MessageHandlers>,
    copied: RefCell<Option<Rc<CopiedCells>>>,
    format: RefCell<Option<Rc<CopiedFormat>>>,
    path: RefCell<Option<PathBuf>>,
    /// The name of a workbook without a file.
    name: RefCell<Rc<str>>,
    author: RefCell<Rc<str>>,
    /// What the file is encrypted with.
    password: RefCell<Option<Rc<str>>>,
    /// The mistakes that cells are marked for.
    problem_rules: Cell<ProblemSet>,
    #[cfg(feature = "macros")]
    completion: RefCell<Option<Completion>>,
    #[cfg(feature = "macros")]
    noting: RefCell<Option<NoteHandler>>,
}

impl SpreadsheetSession {
    /// A session with a new workbook. It needs the services of the application: fonts, text shaping
    /// and the render interface.
    pub fn new() -> Rc<Self> {
        Self::with(Workbook::default(), Source::default())
    }

    /// A session with a workbook and what its file has beside it.
    pub fn with(mut workbook: Workbook, source: Source) -> Rc<Self> {
        let context: Rc<TextContext> = TextContext::new().into();
        let fitter = Fitter::new(ferroui_base::platform::render_interface(), Rc::clone(&context));
        fitter.fit_new_rows(&mut workbook);
        Rc::new(Self {
            document: RefCell::new(opened(workbook, None)),
            source: RefCell::new(Rc::new(source)),
            context,
            fitter,
            handlers: Rc::new(HandlerList::new()),
            messages: Rc::new(HandlerList::new()),
            copied: RefCell::default(),
            format: RefCell::default(),
            path: RefCell::default(),
            name: RefCell::new("Book1".into()),
            author: RefCell::new("Author".into()),
            password: RefCell::default(),
            problem_rules: Cell::new(ProblemSet::usual()),
            #[cfg(feature = "macros")]
            completion: RefCell::default(),
            #[cfg(feature = "macros")]
            noting: RefCell::default(),
        })
    }

    /// The fonts and the shaped texts that the controls of the session share.
    pub fn text_context(&self) -> &Rc<TextContext> {
        &self.context
    }

    /// What the file of the workbook has beside it, such as the theme and the drawings.
    pub fn source(&self) -> Rc<Source> {
        Rc::clone(&self.source.borrow())
    }

    /// Reads something of the document.
    pub fn read<T>(&self, read: impl FnOnce(&Document) -> T) -> T {
        read(&self.document.borrow())
    }

    /// Reads something of the workbook.
    pub fn read_workbook<T>(&self, read: impl FnOnce(&Workbook) -> T) -> T {
        self.read(|document| read(document.workbook()))
    }

    /// Reads something of the worksheet that is shown.
    pub fn read_sheet<T>(&self, read: impl FnOnce(&Workbook, &Worksheet) -> T) -> Option<T> {
        self.read_workbook(|workbook| workbook.active().map(|sheet| read(workbook, sheet)))
    }

    /// The workbook as it is now. A copy costs little.
    pub fn workbook(&self) -> Workbook {
        self.read_workbook(Clone::clone)
    }

    pub fn environment(&self) -> CalculationEnvironment {
        self.read(|document| document.environment.clone())
    }

    /// The worksheet that is shown.
    pub fn active_sheet(&self) -> SheetId {
        self.read_workbook(|workbook| workbook.active_sheet)
    }

    /// The cell that is typed into.
    pub fn active_cell(&self) -> CellRef {
        self.read_sheet(|_, sheet| sheet.view.active_cell).unwrap_or(CellRef::new(0, 0))
    }

    /// The selected ranges of the worksheet that is shown; at least one.
    pub fn selection(&self) -> Vec<RangeRef> {
        let selection = self.read_sheet(|_, sheet| match &sheet.view.selection {
            ranges if ranges.is_empty() => vec![RangeRef::cell(sheet.view.active_cell)],
            ranges => ranges.clone(),
        });
        selection.unwrap_or_else(|| vec![RangeRef::cell(CellRef::new(0, 0))])
    }

    /// The mistakes that cells are marked for with a corner.
    pub fn problem_rules(&self) -> ProblemSet {
        self.problem_rules.get()
    }

    pub fn set_problem_rules(&self, rules: ProblemSet) {
        if self.problem_rules.replace(rules) != rules {
            self.raise_options();
        }
    }

    /// The sizes of rows and columns at 100 %.
    pub fn scale(&self) -> Scale {
        self.read_workbook(|workbook| self.fitter.scale(workbook))
    }

    pub(crate) const fn fitter(&self) -> &Fitter {
        &self.fitter
    }

    /// Changes the workbook in a way that undo takes back in one step, and tells every control about
    /// it. An edit that is not possible changes nothing.
    pub fn try_edit<T>(
        &self,
        name: impl Into<Cow<'static, str>>,
        fitted: Option<RangeInclusive<u32>>,
        change: impl FnOnce(&mut Workbook) -> Result<T>,
    ) -> Result<T> {
        self.run_step(name.into(), fitted, None, change)
    }

    /// The same for a step that undo takes back together with those before it with the same `key`,
    /// such as a text that is typed into a drawing.
    pub(crate) fn edit_joined<T>(
        &self,
        name: &'static str,
        key: &str,
        change: impl FnOnce(&mut Workbook) -> Result<T>,
    ) -> Option<T> {
        self.run_step(name.into(), None, Some(key), change).map_err(|error| self.report(&error)).ok()
    }

    fn run_step<T>(
        &self,
        name: Cow<'static, str>,
        fitted: Option<RangeInclusive<u32>>,
        key: Option<&str>,
        change: impl FnOnce(&mut Workbook) -> Result<T>,
    ) -> Result<T> {
        let mut kinds = SessionChange { workbook: true, view: true, options: true, ..SessionChange::default() };
        let result = {
            let mut document = self.document.borrow_mut();
            document.environment.now = now();
            let (sheet, environment) = (document.workbook().active_sheet, document.environment.clone());
            let step = |workbook: &mut Workbook| {
                let before = workbook.clone();
                let result = change(workbook)?;
                if let Some(rows) = fitted {
                    for id in std::iter::once(sheet).chain(workbook.grouped_sheets().into_iter().filter(|id| *id != sheet)) {
                        if !workbook.is_same_sheet(&before, id) {
                            self.fitter.fit_rows(workbook, &before, id, rows.clone());
                        }
                    }
                }
                for (sheet, name) in changed_pivots(workbook, &before) {
                    self.fitter.fit_pivot(workbook, &environment, sheet, &name);
                }
                follow_pivot_tables(workbook, &before, &environment);
                self.fitter.keep_drawings(workbook, &before);
                self.fitter.release_diagrams(workbook, &before);
                Ok(result)
            };
            let result = match key {
                Some(key) => document.edit_joined(name, key, step),
                None => document.edit(name, step),
            };
            kinds.sheet = document.workbook().active_sheet != sheet;
            result
        };
        if result.is_ok() {
            self.raise(kinds);
        }
        result
    }

    /// Changes the workbook, and tells the user when that is not possible. `fitted` are the rows of
    /// the worksheet whose heights follow what is changed in them.
    pub fn edit<T>(
        &self,
        name: impl Into<Cow<'static, str>>,
        fitted: Option<RangeInclusive<u32>>,
        change: impl FnOnce(&mut Workbook) -> Result<T>,
    ) -> Option<T> {
        self.try_edit(name, fitted, change).map_err(|error| self.report(&error)).ok()
    }

    /// Shows what an edit would do, for a palette while the pointer is over it. `None` takes it back,
    /// and so does the next edit. It is not in the history.
    pub fn preview(&self, change: Option<&dyn Fn(&mut Workbook) -> Result>) {
        let is_changed = self.document.borrow_mut().preview(change);
        if is_changed {
            self.raise(SessionChange { workbook: true, ..SessionChange::default() });
        }
    }

    /// Changes what belongs to the view of the worksheet that is shown, which undo does not take back.
    pub fn change_view(&self, change: impl FnOnce(&mut SheetView)) {
        let is_changed = {
            let mut document = self.document.borrow_mut();
            let sheet = document.workbook().active_sheet;
            let Some(mut view) = document.workbook().sheet(sheet).map(|sheet| sheet.view.clone()) else {
                return;
            };
            let before = view.clone();
            change(&mut view);
            let is_changed = view != before;
            if is_changed {
                document.change_view(sheet, |own| *own = view);
            }
            is_changed
        };
        if is_changed {
            self.raise(SessionChange { view: true, ..SessionChange::default() });
        }
    }

    /// The same for every worksheet that is selected together with it.
    pub fn change_views(&self, change: impl Fn(&mut SheetView)) {
        {
            let mut document = self.document.borrow_mut();
            let active = document.workbook().active_sheet;
            for sheet in document.workbook().grouped_sheets().into_iter().filter(|sheet| *sheet != active) {
                document.change_view(sheet, &change);
            }
        }
        self.change_view(change);
    }

    /// The worksheets that are selected, in the order of their tabs: what is done is done to all of
    /// them.
    pub fn grouped_sheets(&self) -> Vec<SheetId> {
        self.document.borrow().workbook().grouped_sheets()
    }

    /// Selects worksheets together with the one that is shown, or only that.
    pub fn group_sheets(&self, sheets: &[SheetId]) {
        let is_changed = {
            let mut document = self.document.borrow_mut();
            let before = document.workbook().grouped_sheets();
            document.group_sheets(sheets);
            before != document.workbook().grouped_sheets()
        };
        if is_changed {
            self.raise(SessionChange { workbook: true, view: true, ..SessionChange::default() });
        }
    }

    /// Keeps the first cell that is seen, for the file. Nothing is told about it.
    pub(crate) fn keep_top_left(&self, sheet: SheetId, cell: CellRef, first: CellRef) {
        self.document.borrow_mut().change_view(sheet, |view| {
            view.top_left = cell;
            if let Some(split) = &mut view.split {
                split.top_left = first;
            }
        });
    }

    /// Selects cells of the worksheet that is shown. The active cell is in the last range.
    pub fn select(&self, ranges: &[RangeRef], active: CellRef) {
        let ranges = if ranges.is_empty() { vec![RangeRef::cell(active)] } else { ranges.to_vec() };
        self.change_view(|view| (view.selection, view.active_cell) = (ranges, active));
    }

    /// Shows another worksheet.
    pub fn activate(&self, sheet: SheetId) {
        let is_changed = {
            let mut document = self.document.borrow_mut();
            let before = document.workbook().active_sheet;
            let is_shown = document.workbook().sheet(sheet).is_some_and(|sheet| sheet.visibility == Visibility::Visible);
            if is_shown {
                document.activate(sheet);
            }
            is_shown && before != sheet
        };
        if is_changed {
            self.raise(SessionChange { view: true, sheet: true, ..SessionChange::default() });
        }
    }

    pub fn undo(&self) -> bool {
        self.step(Document::undo)
    }

    pub fn redo(&self) -> bool {
        self.step(Document::redo)
    }

    fn step(&self, step: impl FnOnce(&mut Document) -> bool) -> bool {
        let (is_done, sheet) = {
            let mut document = self.document.borrow_mut();
            let sheet = document.workbook().active_sheet;
            let is_done = step(&mut document);
            (is_done, document.workbook().active_sheet != sheet)
        };
        if is_done {
            self.raise(SessionChange { workbook: true, view: true, sheet, options: true, reset: false });
        }
        is_done
    }

    /// Calculates what is not up to date, or every formula.
    pub fn calculate(&self, all: bool) {
        {
            let mut document = self.document.borrow_mut();
            document.environment.now = now();
            if all {
                document.calculate_all();
            } else {
                document.calculate();
            }
        }
        self.raise(SessionChange { workbook: true, ..SessionChange::default() });
    }

    /// Calls a handler after every change, until the subscription is dropped.
    pub fn changed(&self, handler: impl Fn(SessionChange) + 'static) -> Subscription {
        crate::util::subscribe(&self.handlers, Rc::new(handler))
    }

    /// Calls a handler with what the user should be told, until the subscription is dropped.
    pub fn message_raised(&self, handler: impl Fn(&SessionMessage) + 'static) -> Subscription {
        crate::util::subscribe(&self.messages, Rc::new(handler))
    }

    fn raise(&self, change: SessionChange) {
        for (_, handler) in self.handlers.snapshot().iter() {
            handler(change);
        }
    }

    pub(crate) fn raise_options(&self) {
        self.raise(SessionChange { options: true, ..SessionChange::default() });
    }

    /// Tells the user that an edit is not possible.
    pub fn report(&self, error: &EditError) {
        self.tell(error.to_string());
    }

    /// Tells the user something.
    pub fn tell(&self, text: impl Into<String>) {
        let message = SessionMessage { title: "Spreadsheet".into(), text: text.into() };
        for (_, handler) in self.messages.snapshot().iter() {
            handler(&message);
        }
    }

    /// Replaces the workbook. Nothing of the one before can be undone any more.
    pub fn open(&self, mut workbook: Workbook, source: Source, path: Option<&Path>) {
        self.fitter.fit_new_rows(&mut workbook);
        self.refresh_opened(&mut workbook);
        *self.document.borrow_mut() = opened(workbook, path);
        *self.source.borrow_mut() = Rc::new(source);
        *self.path.borrow_mut() = path.map(Path::to_owned);
        *self.copied.borrow_mut() = None;
        *self.format.borrow_mut() = None;
        *self.password.borrow_mut() = None;
        self.raise(SessionChange { workbook: true, view: true, sheet: true, options: true, reset: true });
    }

    /// Reads the records of pivot tables again that want it.
    fn refresh_opened(&self, workbook: &mut Workbook) {
        if !workbook.pivot_caches.iter().any(|cache| cache.refresh_on_open) {
            return;
        }
        let (before, environment) = (workbook.clone(), self.environment());
        // What cannot be refreshed, such as a table whose source is gone, stays as it was saved.
        let _ = workbook.refresh_pivots_on_open(&environment);
        for (sheet, name) in changed_pivots(workbook, &before) {
            self.fitter.fit_pivot(workbook, &environment, sheet, &name);
        }
        follow_pivot_tables(workbook, &before, &environment);
    }

    /// Opens the contents of a file: an Excel workbook or, with the extension of one, a text with
    /// separators.
    pub fn open_bytes(&self, bytes: Vec<u8>, path: Option<&Path>) -> std::result::Result<(), WorkbookFileError> {
        if CompoundFile::is_compound(&bytes) {
            // Excel opens its own password without a question, and so without one for the next file.
            return match decrypt(&bytes, WORKBOOK_DEFAULT_PASSWORD) {
                Ok(archive) => self.open_bytes(archive, path),
                Err(EncryptionError::WrongPassword) => Err(WorkbookFileError::NeedsPassword),
                Err(error) => Err(error.into()),
            };
        }
        let extension = path.and_then(Path::extension).map(|extension| extension.to_string_lossy().to_ascii_lowercase());
        let is_text = matches!(extension.as_deref(), Some("csv" | "tsv" | "txt"));
        let (workbook, source) = if is_text {
            let separator = csv::detect_separator(&bytes);
            let options = csv::CsvOptions { separator, this_year: this_year(), ..csv::CsvOptions::default() };
            let name = path.and_then(Path::file_stem).map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            (csv::read_csv(&bytes, &name, options), Source::default())
        } else {
            ferroui_spreadsheet_xlsx::read(bytes)?
        };
        self.open(workbook, source, path);
        Ok(())
    }

    /// Opens a file with a password. It is saved with the same one.
    pub fn open_protected(
        &self,
        bytes: &[u8],
        path: Option<&Path>,
        password: &str,
    ) -> std::result::Result<(), WorkbookFileError> {
        self.open_bytes(decrypt(bytes, password)?, path)?;
        *self.password.borrow_mut() = Some(password.into());
        self.raise_options();
        Ok(())
    }

    /// Whether the file is encrypted with a password when it is saved.
    pub fn has_password(&self) -> bool {
        self.password.borrow().is_some()
    }

    /// The password to open the file from the next time on that it is saved; an empty one is none.
    pub fn set_password(&self, password: &str) {
        let password = Some(password).filter(|password| !password.is_empty());
        if self.password.borrow().as_deref() != password {
            *self.password.borrow_mut() = password.map(Into::into);
            self.document.borrow_mut().mark_changed();
            self.raise_options();
        }
    }

    /// The contents of a file with the workbook as it is now.
    pub fn to_bytes(&self, format: FileFormat) -> std::result::Result<Vec<u8>, WorkbookFileError> {
        let mut workbook = self.workbook();
        let mut source = Source::clone(&self.source());
        self.fitter.complete_diagrams(&mut workbook, source.theme());
        if self.read(Document::is_modified) {
            refresh_charts(&mut workbook, &self.environment());
        }
        let mut properties = self.properties();
        let now = ferroui_base::utilities::DateTime::utc_now();
        let (date, time) = ((now.year(), now.month(), now.day()), (now.hour(), now.minute(), now.second()));
        let now = format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", date.0, date.1, date.2, time.0, time.1, time.2);
        properties.created.get_or_insert_with(|| now.clone());
        properties.modified = Some(now);
        properties.write(source.package_mut());
        #[cfg(feature = "macros")]
        if let Some(complete) = &*self.completion.borrow() {
            complete(&mut workbook, &mut source, format);
        }
        let archive = ferroui_spreadsheet_xlsx::write_as(&workbook, &source, format)?;
        Ok(match &*self.password.borrow() {
            Some(password) => encrypt(&archive, password)?,
            None => archive,
        })
    }

    /// The title, the author and what else the file says about itself.
    pub fn properties(&self) -> CoreProperties {
        // A file with broken properties is opened as one without.
        CoreProperties::read(self.source.borrow().package()).unwrap_or_default()
    }

    /// Changes what the file says about itself. Undo does not take it back.
    pub fn set_properties(&self, properties: &CoreProperties) {
        if *properties == self.properties() {
            return;
        }
        let mut source = Source::clone(&self.source());
        properties.write(source.package_mut());
        *self.source.borrow_mut() = Rc::new(source);
        self.document.borrow_mut().mark_changed();
        self.raise_options();
    }

    /// The name of the file, or the one that a new workbook has.
    pub fn title(&self) -> String {
        let name = self.path.borrow().as_ref().and_then(|path| Some(path.file_name()?.to_string_lossy().into_owned()));
        name.unwrap_or_else(|| self.name.borrow().to_string())
    }

    /// Sets the name of a workbook that has no file yet.
    pub fn set_title(&self, name: &str) {
        *self.name.borrow_mut() = name.into();
        self.raise_options();
    }

    /// The file the workbook is from.
    pub fn path(&self) -> Option<PathBuf> {
        self.path.borrow().clone()
    }

    /// Says that the workbook was saved to a file as it is now.
    pub fn saved_to(&self, path: Option<&Path>) {
        {
            let mut document = self.document.borrow_mut();
            if let Some(path) = path {
                *self.path.borrow_mut() = Some(path.to_owned());
                document.environment.path = place_of(path);
            }
            document.mark_saved();
        }
        self.raise_options();
    }

    /// What was copied last in this application.
    pub fn copied_cells(&self) -> Option<Rc<CopiedCells>> {
        self.copied.borrow().clone()
    }

    pub fn set_copied_cells(&self, copied: Option<Rc<CopiedCells>>) {
        if self.copied.replace(copied).is_some() || self.copied.borrow().is_some() {
            self.raise_options();
        }
    }

    /// The format that was copied last with the format painter.
    pub fn copied_format(&self) -> Option<Rc<CopiedFormat>> {
        self.format.borrow().clone()
    }

    pub fn set_copied_format(&self, format: Option<Rc<CopiedFormat>>) {
        *self.format.borrow_mut() = format;
        self.raise_options();
    }

    /// The name in new comments.
    pub fn author(&self) -> Rc<str> {
        self.author.borrow().clone()
    }

    pub fn set_author(&self, name: &str) {
        *self.author.borrow_mut() = name.into();
    }

    /// The style of the active cell.
    pub fn active_style(&self) -> StyleId {
        self.read_sheet(|_, sheet| sheet.style(sheet.view.active_cell)).unwrap_or_default()
    }
}

/// What macros need.
#[cfg(feature = "macros")]
impl SpreadsheetSession {
    /// Sets what a file gets beside the workbook.
    pub(crate) fn set_completion(&self, complete: impl Fn(&mut Workbook, &mut Source, FileFormat) + 'static) {
        *self.completion.borrow_mut() = Some(Rc::new(complete));
    }

    /// Sets who is told what [`Self::note`] gets.
    pub(crate) fn set_noting(&self, handler: impl Fn(Noted) + 'static) {
        *self.noting.borrow_mut() = Some(Rc::new(handler));
    }

    /// Tells something for a macro that may be recorded.
    pub(crate) fn note(&self, what: Noted) {
        let handler = self.noting.borrow().clone();
        if let Some(handler) = handler {
            handler(what);
        }
    }

    /// Gives the document away. The controls do not learn of what is done with it until
    /// [`Self::announce`]. The result is `None` while an edit has it, such as for a function that a formula calls.
    pub(crate) fn with_document<T>(&self, work: impl FnOnce(&mut Document) -> T) -> Option<T> {
        Some(work(&mut *self.document.try_borrow_mut().ok()?))
    }

    /// Ends the step of a macro as that of an edit: rows, pivot tables and drawings follow what was
    /// changed.
    pub(crate) fn end_step(&self) {
        let mut document = self.document.borrow_mut();
        document.environment.now = now();
        document.settle();
        let Some(before) = document.state_before_step().cloned() else { return };
        let workbook = document.workbook();
        let is_other = |sheet: &&Worksheet| !workbook.is_same_sheet(&before, sheet.id);
        let changed: Vec<SheetId> = workbook.sheets().filter(is_other).map(|sheet| sheet.id).collect();
        if !changed.is_empty() {
            let environment = document.environment.clone();
            let workbook = document.workbook_mut();
            for id in changed {
                self.fitter.fit_rows(workbook, &before, id, 0..=u32::MAX);
            }
            for (sheet, name) in changed_pivots(workbook, &before) {
                self.fitter.fit_pivot(workbook, &environment, sheet, &name);
            }
            follow_pivot_tables(workbook, &before, &environment);
            // Where the macro itself put drawings they stay.
            self.fitter.keep_drawings_where(workbook, &before, |old, new| Arc::ptr_eq(&old.drawings, &new.drawings));
            self.fitter.release_diagrams(workbook, &before);
        }
        document.end_step();
    }

    /// Tells the controls about a change.
    pub(crate) fn announce(&self, change: SessionChange) {
        self.raise(change);
    }

    /// Something of the file is different that undo does not take back.
    pub(crate) fn mark_changed(&self) {
        self.document.borrow_mut().mark_changed();
        self.raise_options();
    }

    /// Changes the package of the file, such as its properties. Undo does not take it back.
    pub(crate) fn change_package(&self, change: impl FnOnce(&mut ferroui_openxml::Package)) {
        let mut source = Source::clone(&self.source());
        change(source.package_mut());
        *self.source.borrow_mut() = Rc::new(source);
        self.document.borrow_mut().mark_changed();
    }
}

/// The folder and the name of a file, for the formulas that ask for them.
fn place_of(path: &Path) -> Option<(String, String)> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let folder = path.parent().map(|parent| parent.to_string_lossy().into_owned()).unwrap_or_default();
    Some((folder, name))
}

/// A document with the formulas that a file leaves to the reader calculated.
fn opened(workbook: Workbook, path: Option<&Path>) -> Document {
    let environment = CalculationEnvironment { now: now(), path: path.and_then(place_of), ..CalculationEnvironment::default() };
    let mut document = Document::new(workbook, environment);
    if document.workbook().sheets().any(Worksheet::has_open_formulas) {
        document.calculate_all();
    } else {
        document.calculate();
    }
    document
}

pub(crate) fn this_year() -> i32 {
    ferroui_base::utilities::DateTime::now().year()
}

/// The local time as the number of a date.
pub(crate) fn now() -> f64 {
    let now = ferroui_base::utilities::DateTime::now();
    let day = DateSystem::Date1900.day(now.year(), now.month(), now.day()).unwrap_or(0);
    let seconds = now.hour() * 3600 + now.minute() * 60 + now.second();
    day as f64 + f64::from(seconds) / 86_400.0
}
