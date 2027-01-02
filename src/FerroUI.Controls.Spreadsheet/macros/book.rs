//! An open workbook as its macros see it.

use super::SpreadsheetMacros;
use crate::session::{SessionChange, SpreadsheetSession};
use crate::snapshots::{PictureFormat, Snapshot};
use crate::SpreadsheetPrintOptions;
use ferroui_base::reactive::Subscription;
use ferroui_drawingml::theme::Theme;
use ferroui_openxml::Package;
use ferroui_openxml_charts::{ChartDrawing, Part};
use ferroui_spreadsheet_automation::{Book, Mark, Printed, Registration, SaveRequest};
use ferroui_spreadsheet_core::worksheet::SheetView;
use ferroui_spreadsheet_core::{CellRef, DigitWidth, Document, RangeRef, SheetId, Workbook};
use ferroui_spreadsheet_rendering::PrintedSheet;
use ferroui_spreadsheet_xlsx::{csv, theme_of, FileFormat, Source};
use ferroui_visualbasic_host::{Macros, PackageOwner, PackageProperties, PropertyStore};
use ferroui_visualbasic_project::VisualBasicProject;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

/// What the controls were told of a workbook last.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Shown {
    revision: u64,
    sheet: ShownSheet,
    view: SheetView,
    is_modified: bool,
}

/// The worksheet that is shown, where there is one.
type ShownSheet = Option<SheetId>;

/// A session of the editor with its macros.
pub(super) struct SessionBook {
    id: u64,
    pub session: Rc<SpreadsheetSession>,
    pub macros: Rc<Macros>,
    home: Weak<SpreadsheetMacros>,
    /// Lets formulas call the functions of the macros.
    registration: RefCell<Option<Registration>>,
    /// The number of the project that the file has.
    saved: Cell<u64>,
    shown: RefCell<Shown>,
    /// The workbook as its macros know it, for the events of what the user does.
    pub known: RefCell<Workbook>,
    pub is_read_only: Cell<bool>,
    /// The macros run only when the user says so.
    pub is_blocked: Cell<bool>,
    /// Why the macros of the file cannot be read.
    pub problem: RefCell<Option<String>>,
    /// What the user did will be looked at, for the events of it.
    pub is_compared: Cell<bool>,
    /// Follows the session.
    pub changes: RefCell<Option<Subscription>>,
}

/// The package of a session, for its properties.
struct SessionPackage(Rc<SpreadsheetSession>);

impl PackageOwner for SessionPackage {
    fn read(&self, read: &mut dyn FnMut(&Package)) {
        read(self.0.source().package());
    }

    fn change(&self, change: &mut dyn FnMut(&mut Package)) {
        self.0.change_package(|package| change(package));
    }
}

fn shown(session: &SpreadsheetSession) -> Shown {
    session.read(|document| {
        let sheet = document.workbook().active();
        Shown {
            revision: document.revision(),
            sheet: sheet.map(|sheet| sheet.id),
            view: sheet.map(|sheet| sheet.view.clone()).unwrap_or_default(),
            is_modified: document.is_modified(),
        }
    })
}

/// The kind of file that a number of `XlFileFormat` or a name means.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Workbook(FileFormat),
    Text(char),
}

fn kind_of(format: Option<i32>, path: &Path) -> Result<Kind, String> {
    Ok(match format {
        Some(51) => Kind::Workbook(FileFormat::Workbook),
        Some(52) => Kind::Workbook(FileFormat::MacroWorkbook),
        Some(53) => Kind::Workbook(FileFormat::MacroTemplate),
        Some(54) => Kind::Workbook(FileFormat::Template),
        Some(55) => Kind::Workbook(FileFormat::AddIn),
        Some(6 | 22 | 23 | 24 | 62) => Kind::Text(','),
        Some(-4158 | 19 | 20 | 21 | 42) => Kind::Text('\t'),
        Some(_) => return Err("The workbook can't be saved in this format.".into()),
        None => {
            let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default();
            match &*extension {
                "csv" => Kind::Text(','),
                "txt" | "tsv" => Kind::Text('\t'),
                other => Kind::Workbook(FileFormat::from_extension(other).unwrap_or(FileFormat::Workbook)),
            }
        }
    })
}

impl SessionBook {
    pub fn new(home: &Weak<SpreadsheetMacros>, id: u64, macros: Rc<Macros>, session: Rc<SpreadsheetSession>) -> Rc<Self> {
        let (now, workbook) = (shown(&session), session.workbook());
        let this = Rc::new(Self {
            id,
            macros,
            home: home.clone(),
            registration: RefCell::default(),
            saved: Cell::new(0),
            shown: RefCell::new(now),
            known: RefCell::new(workbook),
            is_read_only: Cell::new(false),
            is_blocked: Cell::new(false),
            problem: RefCell::default(),
            is_compared: Cell::new(false),
            changes: RefCell::default(),
            session,
        });
        let weak = Rc::downgrade(&this);
        this.session.set_completion(move |_, source: &mut Source, format| {
            if let Some(this) = weak.upgrade() {
                this.complete(source, format);
            }
        });
        this
    }

    /// Takes the macros of the file that the session has now. Says whether it has some that could
    /// be read.
    pub fn load(&self) -> Result<(), String> {
        let (project, result) = match self.session.source().macros() {
            Some(bytes) => match VisualBasicProject::from_binary(&bytes) {
                Ok(project) => (Some(project), Ok(())),
                // The file keeps what cannot be read here.
                Err(error) => (None, Err(error.to_string())),
            },
            None => (None, Ok(())),
        };
        self.macros.set_enabled(false);
        self.macros.set_project(project);
        self.saved.set(self.macros.revision());
        *self.known.borrow_mut() = self.session.workbook();
        result
    }

    /// Gives a file the macros as they are now. Those that nobody changed stay as they were, with
    /// their signature.
    fn complete(&self, source: &mut Source, format: FileFormat) {
        if !format.has_macros() || self.macros.revision() == self.saved.get() {
            return;
        }
        match self.macros.project().as_ref().map(|project| project.to_binary()).transpose() {
            Ok(project) => source.set_macros(project.map(Into::into)),
            // The file keeps the macros that it had.
            Err(error) => *self.problem.borrow_mut() = Some(error.to_string()),
        }
    }

    /// Lets the formulas of the workbook call the functions that the macros have now.
    pub fn register_functions(self: &Rc<Self>, home: &SpreadsheetMacros) {
        let has_any = self.macros.is_enabled() && !self.macros.functions().is_empty();
        if !has_any && self.registration.borrow().is_none() {
            return;
        }
        let book: Rc<dyn Book> = self.clone();
        let registration = has_any.then(|| home.excel().register_functions(&book, &self.macros));
        let functions = registration.as_ref().map(Registration::functions).unwrap_or_default();
        let is_done = self.session.with_document(|document| document.set_functions(functions)).is_some();
        if is_done {
            *self.registration.borrow_mut() = registration;
            self.announce(false);
        }
    }

    /// Tells the controls what is different since the last time.
    pub fn announce(&self, is_quiet: bool) {
        let (now, before) = (shown(&self.session), self.shown.borrow().clone());
        if now == before {
            return;
        }
        let change = SessionChange {
            workbook: now.revision != before.revision,
            view: now.view != before.view || now.sheet != before.sheet,
            sheet: now.sheet != before.sheet,
            options: now.revision != before.revision || now.is_modified != before.is_modified,
            reset: false,
        };
        *self.shown.borrow_mut() = now;
        if !is_quiet {
            self.session.announce(change);
        }
    }

    /// The macros know the workbook as it is now: nothing that was done before is an event.
    pub fn take_as_known(&self) {
        *self.known.borrow_mut() = self.session.workbook();
    }

    /// Whether the editor shows this workbook.
    fn is_shown(&self) -> bool {
        let editor = self.home.upgrade().and_then(|home| home.editor());
        editor.and_then(|editor| editor.session()).is_some_and(|session| Rc::ptr_eq(&session, &self.session))
    }

    fn with_editor<T>(&self, work: impl FnOnce(&crate::SpreadsheetEditor) -> T) -> Option<T> {
        let editor = self.home.upgrade()?.editor()?;
        self.is_shown().then(|| work(&editor))
    }

    fn write(&self, path: &Path, data: &[u8]) -> Result<(), String> {
        let home = self.home.upgrade().ok_or("The application is closed.")?;
        let files = home.environment().files().ok_or("Macros can't write files here.")?;
        files.write(&path.to_string_lossy(), data).map_err(|fault| text_of(&fault))
    }

    /// The whole path of a file that a macro names.
    fn path_of(&self, name: &str) -> PathBuf {
        let folder = self.home.upgrade().and_then(|home| home.environment().files()).map(|files| files.current_folder());
        folder.map_or_else(|| PathBuf::from(name), |folder| Path::new(&folder).join(name))
    }

    fn print_options(&self, what: &Printed) -> SpreadsheetPrintOptions {
        let sheets = what.sheets.iter().map(|sheet| match what.cells.is_empty() {
            true => PrintedSheet::new(*sheet),
            false => PrintedSheet { sheet: *sheet, ranges: what.cells.clone() },
        });
        let first = what.first_page.map_or(0, |page| page as usize - 1);
        let last = what.last_page.map_or(usize::MAX, |page| page as usize);
        let pages = if first > 0 || last < usize::MAX { std::iter::once(first..last).collect() } else { Vec::new() };
        SpreadsheetPrintOptions {
            sheets: sheets.collect(),
            ignores_print_area: what.ignores_areas,
            pages,
            ..SpreadsheetPrintOptions::default()
        }
    }
}

/// What a fault says.
pub(super) fn text_of(fault: &ferroui_visualbasic_runtime::Fault) -> String {
    fault.as_error().map(|error| error.description.to_str()).unwrap_or_default()
}

impl Book for SessionBook {
    fn id(&self) -> u64 {
        self.id
    }

    fn name(&self) -> String {
        self.session.title()
    }

    fn folder(&self) -> String {
        let path = self.session.path();
        path.as_deref().and_then(Path::parent).map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default()
    }

    fn is_read_only(&self) -> bool {
        self.is_read_only.get()
    }

    fn with(&self, work: &mut dyn FnMut(&mut Document)) {
        self.session.with_document(|document| work(document));
    }

    fn end_step(&self) {
        self.session.end_step();
    }

    fn macros(&self) -> Option<Rc<Macros>> {
        Some(self.macros.clone())
    }

    fn save(&self, request: &SaveRequest) -> Result<(), String> {
        let own = self.session.path().filter(|path| path.parent().is_some_and(|folder| !folder.as_os_str().is_empty()));
        let path = match &request.path {
            Some(path) => self.path_of(path),
            None if self.is_read_only.get() => return Err("The workbook is read-only.".into()),
            None => own.clone().unwrap_or_else(|| {
                let has_macros = self.macros.has_code();
                self.path_of(&self.session.title()).with_extension(if has_macros { "xlsm" } else { "xlsx" })
            }),
        };
        let format = request.format.or_else(|| {
            // Another name does not make another kind of file.
            let has_extension = path.extension().is_some();
            (!has_extension).then(|| self.file_format())
        });
        let kind = kind_of(format, &path)?;
        let path = if path.extension().is_some() {
            path
        } else {
            path.with_extension(match kind {
                Kind::Workbook(format) => format.extension(),
                Kind::Text(',') => "csv",
                Kind::Text(_) => "txt",
            })
        };
        if let Some(password) = &request.password {
            self.session.set_password(password);
        }
        let data = match kind {
            Kind::Workbook(format) => self.session.to_bytes(format).map_err(|error| error.to_string())?,
            Kind::Text(separator) => {
                let text = self.session.read_workbook(|workbook| Some(csv::write_csv(workbook, workbook.active()?, separator)));
                format!("\u{FEFF}{}", text.unwrap_or_default()).into_bytes()
            }
        };
        self.write(&path, &data)?;
        if !request.is_copy {
            if matches!(kind, Kind::Workbook(format) if format.has_macros()) {
                self.saved_as_it_is();
            }
            self.session.saved_to(Some(&path));
        }
        Ok(())
    }

    fn close(&self) -> Result<(), String> {
        let home = self.home.upgrade().ok_or("The application is closed.")?;
        home.close_book(self.id);
        Ok(())
    }

    fn fit(&self, sheet: SheetId, range: RangeRef, is_columns: bool) {
        self.session.with_document(|document| {
            let environment = document.environment.clone();
            let (fitter, workbook) = (self.session.fitter(), document.workbook_mut());
            let (rows, columns) = (range.start.row..=range.end.row, range.start.column..=range.end.column);
            if is_columns {
                fitter.auto_fit_columns(workbook, &environment, sheet, columns, rows);
            } else {
                fitter.auto_fit_rows(workbook, sheet, rows);
            }
        });
    }

    fn digit_width(&self) -> DigitWidth {
        DigitWidth(self.session.scale().digit_width)
    }

    fn properties(&self, is_custom: bool) -> Option<Rc<dyn PropertyStore>> {
        Some(Rc::new(PackageProperties::new(SessionPackage(self.session.clone()), is_custom)))
    }

    fn theme(&self) -> Option<Rc<Theme>> {
        let source = self.session.source();
        Some(Rc::new(self.session.read_workbook(|workbook| theme_of(source.theme(), workbook))))
    }

    fn selected_drawings(&self) -> Vec<u32> {
        self.with_editor(|editor| editor.grid().selected_drawings()).unwrap_or_default()
    }

    fn select_drawings(&self, ids: &[u32]) {
        self.with_editor(|editor| editor.grid().select_drawings(ids));
    }

    fn selected_part(&self) -> Option<Part> {
        self.with_editor(|editor| editor.grid().chart_part()).flatten()
    }

    fn select_part(&self, part: Part) {
        self.with_editor(|editor| {
            // The chart can be one that the macro just made.
            self.announce(false);
            editor.grid().select_chart_part(Some(part));
        });
    }

    fn chart_drawing(&self, sheet: SheetId, drawing: u32) -> Option<Rc<ChartDrawing>> {
        Snapshot::of_drawing(&self.session, sheet, drawing)?.chart().map(Rc::new)
    }

    fn export_chart(&self, path: &str, sheet: SheetId, drawing: u32) -> Result<(), String> {
        let path = self.path_of(path);
        let picture = Snapshot::of_drawing(&self.session, sheet, drawing).ok_or("There is no such chart.")?;
        let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default();
        let format = match &*extension {
            "png" => PictureFormat::Png,
            "jpg" | "jpeg" => PictureFormat::Jpeg,
            _ => return Err("Charts can be written as PNG and JPEG files.".into()),
        };
        let data = picture.encoded(format, 1.0).ok_or("The chart can't be written as a picture.")?;
        self.write(&path, &data)
    }

    fn export(&self, path: &str, what: &Printed) -> Result<(), String> {
        let data = self.session.pdf(&self.print_options(what)).map_err(|error| error.to_string())?;
        self.write(&self.path_of(path), &data)
    }

    fn visible_cells(&self) -> Option<RangeRef> {
        self.with_editor(|editor| editor.grid().visible_cells()).flatten()
    }

    fn reveal(&self, cell: CellRef) {
        self.with_editor(|editor| {
            self.announce(false);
            editor.grid().show_range(RangeRef::cell(cell));
        });
    }

    fn window_size(&self) -> (f64, f64) {
        let size = self.with_editor(|editor| editor.grid().bounds().size()).unwrap_or_default();
        if size.width <= 0.0 {
            return (960.0, 540.0);
        }
        (size.width * 0.75, size.height * 0.75)
    }

    fn follow(&self, address: &str) -> Result<(), String> {
        let home = self.home.upgrade().ok_or("The application is closed.")?;
        let is_done = home.editor().is_some_and(|editor| crate::util::open_address(&editor, address));
        is_done.then_some(()).ok_or_else(|| "Cannot open the specified file.".to_owned())
    }

    fn file_format(&self) -> i32 {
        match self.session.path().map(|path| kind_of(None, &path)) {
            Some(Ok(Kind::Text(','))) => 6,
            Some(Ok(Kind::Text(_))) => -4158,
            _ => match self.session.source().format() {
                FileFormat::Workbook => 51,
                FileFormat::MacroWorkbook => 52,
                FileFormat::MacroTemplate => 53,
                FileFormat::Template => 54,
                FileFormat::AddIn => 55,
            },
        }
    }

    fn print(&self, what: &Printed, _is_preview: bool) -> Result<(), String> {
        let options = self.print_options(what);
        let home = self.home.upgrade().ok_or("The application is closed.")?;
        home.print_later(&self.session, options, what.copies);
        Ok(())
    }

    fn mark(&self, sheet: SheetId, what: Mark) {
        if self.session.active_sheet() != sheet {
            return;
        }
        self.with_editor(|editor| {
            let grid = editor.grid();
            self.announce(false);
            match what {
                Mark::Precedents { cell, is_removed: false } => grid.trace_from(cell, true),
                Mark::Precedents { cell, .. } => grid.untrace_from(cell, true),
                Mark::Dependents { cell, is_removed: false } => grid.trace_from(cell, false),
                Mark::Dependents { cell, .. } => grid.untrace_from(cell, false),
                Mark::Error(cell) => grid.trace_error_of(cell),
                Mark::NoArrows => grid.clear_traces(),
                Mark::InvalidCells => grid.circle_invalid_cells(),
                Mark::NoCircles => grid.clear_circles(),
                _ => false,
            }
        });
    }

    fn copy_picture(&self, sheet: SheetId, cells: RangeRef) -> Result<(), String> {
        let home = self.home.upgrade().ok_or("The application is closed.")?;
        let editor = home.editor().ok_or("The application is closed.")?;
        let picture = Snapshot::of_cells(&self.session, sheet, cells).ok_or("The cells are too large for a picture.")?;
        editor.grid().put_picture(&picture).then_some(()).ok_or_else(|| "There is no clipboard here.".to_owned())
    }
}

impl SessionBook {
    /// The file has the macros as they are now.
    pub fn saved_as_it_is(&self) {
        self.saved.set(self.macros.revision());
    }

    /// Macros that the file does not have are a change of the workbook.
    pub fn note_unsaved(&self) {
        let is_modified = self.session.read(|document| document.is_modified());
        if !is_modified && self.macros.revision() != self.saved.get() {
            self.session.mark_changed();
        }
    }

    /// Whether there are macros that a file without them would lose.
    pub fn has_macros(&self) -> bool {
        self.macros.has_code() || self.macros.project().is_none() && self.session.source().macros().is_some()
    }
}
