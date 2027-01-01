//! The workbook that is edited, shared by all controls that show a part of it.

use ferroui_base::reactive::Subscription;
use ferroui_base::utilities::HandlerList;
use ferroui_document_text::TextContext;
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::edit::{Clip, Document, Result};
use ferroui_spreadsheet_core::worksheet::SheetView;
use ferroui_spreadsheet_core::{DateSystem, EditError, Environment, SheetId, StyleId, Visibility, Workbook, Worksheet};
use ferroui_spreadsheet_rendering::{Fitter, Scale};
use ferroui_spreadsheet_xlsx::{csv, FileFormat, Source};
use std::borrow::Cow;
use std::cell::RefCell;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::rc::Rc;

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
    author: RefCell<Rc<str>>,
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
            author: RefCell::new("Author".into()),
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

    pub fn environment(&self) -> Environment {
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
        let mut kinds = SessionChange { workbook: true, view: true, options: true, ..SessionChange::default() };
        let result = {
            let mut document = self.document.borrow_mut();
            document.environment.now = now();
            let sheet = document.workbook().active_sheet;
            let result = document.edit(name, |workbook| {
                let before = workbook.clone();
                let result = change(workbook)?;
                if let Some(rows) = fitted {
                    self.fitter.fit_rows(workbook, &before, sheet, rows);
                }
                self.fitter.keep_drawings(workbook, &before);
                Ok(result)
            });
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

    /// Keeps the first cell that is seen, for the file. Nothing is told about it.
    pub(crate) fn keep_top_left(&self, sheet: SheetId, cell: CellRef) {
        self.document.borrow_mut().change_view(sheet, |view| view.top_left = cell);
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
        *self.document.borrow_mut() = opened(workbook, path);
        *self.source.borrow_mut() = Rc::new(source);
        *self.path.borrow_mut() = path.map(Path::to_owned);
        *self.copied.borrow_mut() = None;
        *self.format.borrow_mut() = None;
        self.raise(SessionChange { workbook: true, view: true, sheet: true, options: true, reset: true });
    }

    /// Opens the contents of a file: an Excel workbook or, with the extension of one, a text with
    /// separators.
    pub fn open_bytes(&self, bytes: Vec<u8>, path: Option<&Path>) -> std::result::Result<(), ferroui_spreadsheet_xlsx::Error> {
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

    /// The contents of a file with the workbook as it is now.
    pub fn to_bytes(&self, format: FileFormat) -> std::result::Result<Vec<u8>, ferroui_spreadsheet_xlsx::Error> {
        let workbook = self.workbook();
        ferroui_spreadsheet_xlsx::write_as(&workbook, &self.source(), format)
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

/// The folder and the name of a file, for the formulas that ask for them.
fn place_of(path: &Path) -> Option<(String, String)> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let folder = path.parent().map(|parent| parent.to_string_lossy().into_owned()).unwrap_or_default();
    Some((folder, name))
}

/// A document with the formulas that a file leaves to the reader calculated.
fn opened(workbook: Workbook, path: Option<&Path>) -> Document {
    let environment = Environment { now: now(), path: path.and_then(place_of), ..Environment::default() };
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
