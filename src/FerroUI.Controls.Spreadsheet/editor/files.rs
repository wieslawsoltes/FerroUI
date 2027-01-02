//! Opening and saving, and pictures from files.

use super::dialogs::Question;
use super::SpreadsheetEditor;
use crate::forms::Form;
use crate::pictures::FoundPicture;
use crate::print::SpreadsheetPrintOptions;
use crate::session::{SpreadsheetSession, WorkbookFileError};
use crate::snapshots::{PictureFormat, Snapshot};
use ferroui_base::platform::storage::{
    FilePickerFileType, FilePickerOpenOptions, FilePickerSaveOptions, IStorageFile, IStorageItem, IStorageProvider,
};
use ferroui_base::threading::Dispatcher;
use ferroui_base::Ref;
use ferroui_controls::TopLevel;
use ferroui_openxml_encryption::compound::CompoundFile;
use ferroui_printing::{PrintDialogOptions, PrintJob, PrintJobResult, PrintSettings, PrintTicket, TopLevelPrintExtensions};
use ferroui_spreadsheet_core::Workbook;
use ferroui_spreadsheet_xlsx::csv;
use ferroui_spreadsheet_xlsx::{FileFormat, Source};
use std::cell::Cell;
use std::future::Future;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

const MACRO_WORKBOOK: &str = "application/vnd.ms-excel.sheet.macroEnabled.12";
const WORKBOOK: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

fn kind(name: &str, patterns: &[&str], types: &[&str]) -> Rc<FilePickerFileType> {
    let kind = FilePickerFileType::new(Some(name));
    let strings = |list: &[&str]| Some(list.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>());
    kind.set_patterns(strings(patterns));
    kind.set_mime_types(strings(types));
    kind
}

/// The kinds of files to open.
fn known_files() -> Vec<Rc<FilePickerFileType>> {
    let excel = ["*.xlsx", "*.xlsm", "*.xltx", "*.xltm"];
    let texts = ["*.csv", "*.tsv", "*.txt"];
    let all: Vec<&str> = excel.into_iter().chain(texts).collect();
    vec![
        kind("All Spreadsheets", &all, &[WORKBOOK, "text/csv"]),
        kind("Excel Workbooks", &excel, &[WORKBOOK]),
        kind("Text Files", &texts, &["text/csv", "text/plain"]),
    ]
}

/// What a file name ends with, and what is written into a file with it.
#[derive(Clone, Copy, PartialEq)]
enum Format {
    Excel(FileFormat),
    Text(char),
}

fn format_of(name: &str) -> Option<Format> {
    Some(match extension_of(name).as_str() {
        "xlsx" => Format::Excel(FileFormat::Workbook),
        "xlsm" => Format::Excel(FileFormat::MacroWorkbook),
        "xltx" => Format::Excel(FileFormat::Template),
        "xltm" => Format::Excel(FileFormat::MacroTemplate),
        "csv" => Format::Text(','),
        "tsv" | "txt" => Format::Text('\t'),
        _ => return None,
    })
}

async fn read(file: &Rc<dyn IStorageFile>) -> std::io::Result<Vec<u8>> {
    let mut data = Vec::new();
    file.open_read_async().await?.read_to_end(&mut data)?;
    Ok(data)
}

async fn write(file: &Rc<dyn IStorageFile>, data: Vec<u8>) -> Result<(), String> {
    let mut target = file.open_write_async().await.map_err(|error| error.to_string())?;
    target.write_all(&data).and_then(|()| target.flush()).map_err(|error| error.to_string())
}

/// The path of a file on this computer; `None` for one of another kind, such as in a browser.
fn path_of(file: &Rc<dyn IStorageFile>) -> Option<PathBuf> {
    let item: Rc<dyn IStorageItem> = Rc::clone(file) as _;
    item.try_get_local_path().map(PathBuf::from)
}

fn extension_of(name: &str) -> String {
    Path::new(name).extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Writes a file of this computer so that the old one stays when something fails.
fn write_path(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut name = path.file_name().map(|name| name.to_os_string()).unwrap_or_default();
    name.push(".new");
    let new = path.with_file_name(name);
    let written = std::fs::write(&new, data).and_then(|()| std::fs::rename(&new, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    written
}

/// What goes on when a workbook was saved, or not.
type Saved = Box<dyn FnOnce(&SpreadsheetEditor, bool)>;

/// The file that the workbook is from, where it can be written again. A template stays one: what was
/// made from it is saved as a workbook.
fn known_place(session: &SpreadsheetSession) -> Option<(PathBuf, Format)> {
    let path = session.path().filter(|path| path.parent().is_some_and(|folder| !folder.as_os_str().is_empty()))?;
    let format = format_of(&path.to_string_lossy())?;
    matches!(format, Format::Text(_) | Format::Excel(FileFormat::Workbook | FileFormat::MacroWorkbook)).then_some((path, format))
}

/// What a file of a format has.
fn contents(session: &SpreadsheetSession, format: Format) -> Result<Vec<u8>, String> {
    match format {
        Format::Excel(format) => session.to_bytes(format).map_err(|error| error.to_string()),
        Format::Text(separator) => {
            let sheet = session.active_sheet();
            let text = session.read_workbook(|workbook| Some(csv::write_csv(workbook, workbook.sheet(sheet)?, separator)));
            // The mark tells Excel and others that the text is in UTF-8.
            Ok(format!("\u{FEFF}{}", text.unwrap_or_default()).into_bytes())
        }
    }
}

/// The endings of the files of pictures that can be shown.
const PICTURES: [&str; 10] = ["*.png", "*.jpg", "*.jpeg", "*.gif", "*.bmp", "*.svg", "*.tif", "*.tiff", "*.emf", "*.wmf"];

impl SpreadsheetEditor {
    fn storage(&self) -> Option<Rc<dyn IStorageProvider>> {
        TopLevel::get_top_level(Some(self)).map(|top_level| top_level.storage_provider())
    }

    /// Runs something that waits for files, and says it when it fails.
    fn run_files<T, F>(&self, title: &'static str, run: T) -> bool
    where
        T: FnOnce(Ref<Self>, Rc<SpreadsheetSession>, Rc<dyn IStorageProvider>) -> F,
        F: Future<Output = Result<(), String>> + 'static,
    {
        let (Some(storage), Some(session)) = (self.storage(), self.session()) else {
            return false;
        };
        let this = self.to_ref();
        let future = run(this.clone(), session, storage);
        Dispatcher::ui_thread().spawn_local(async move {
            if let Err(error) = future.await {
                this.tell(title, &error);
            }
        });
        true
    }

    /// Runs something that the workbook makes way for. One with changes can be saved first, and what
    /// waits is not run when saving fails or nothing of it is wanted. Its macros can be against it.
    pub fn leave(&self, then: impl FnOnce(&Self) + 'static) -> bool {
        if !self.grid().finish_edit() {
            return false;
        }
        #[cfg(feature = "macros")]
        if let Some(macros) = self.macros() {
            let this = self.to_ref();
            macros.ask_before("BeforeClose", Vec::new(), move || {
                this.leave_now(then);
            });
            return true;
        }
        self.leave_now(then)
    }

    fn leave_now(&self, then: impl FnOnce(&Self) + 'static) -> bool {
        let is_modified = self.session().is_some_and(|session| session.read(|document| document.is_modified()));
        if !is_modified {
            then(self);
            return true;
        }
        let name = self.session().map(|session| session.title()).unwrap_or_default();
        let form = Form::new();
        form.note(&format!("Do you want to save the changes you made to {name}?"));
        let waits = Rc::new(Cell::new(Some(then)));
        let other = Rc::clone(&waits);
        let question = Question::new("Save Changes", form)
            .answer("Save", move |this| {
                let waits = Rc::clone(&waits);
                this.save_and(false, move |this, is_saved| {
                    if let Some(then) = waits.take().filter(|_| is_saved) {
                        then(this);
                    }
                });
                true
            })
            .answer("Don't Save", move |this| {
                if let Some(then) = other.take() {
                    this.close_dialog();
                    then(this);
                }
                false
            });
        self.ask(question)
    }

    pub(super) fn new_workbook(&self) -> bool {
        self.open_workbook(Workbook::default(), Source::default())
    }

    /// Opens a workbook that has no file yet, such as one made of a template. Where several can be
    /// open, it is beside the others; else the one that is shown makes way for it.
    pub fn open_workbook(&self, workbook: Workbook, source: Source) -> bool {
        self.make_room(move |this, session| {
            session.open(workbook, source, None);
            this.show_opened(session);
        })
    }

    /// Gives something a session for another workbook. The one that is shown is asked for before, or
    /// it stays open beside the new one. One that nobody did anything with makes way at once.
    fn make_room(&self, then: impl FnOnce(&Self, &Rc<SpreadsheetSession>) + 'static) -> bool {
        #[cfg(feature = "macros")]
        if let Some(macros) = self.macros() {
            if !self.grid().finish_edit() {
                return false;
            }
            let unused = self.session().filter(|session| macros.is_unused(session));
            then(self, &unused.unwrap_or_else(|| macros.new_session()));
            return true;
        }
        self.leave(|this| {
            if let Some(session) = this.session() {
                then(this, &session);
            }
        })
    }

    /// Shows the workbook that was opened into a session.
    fn show_opened(&self, session: &Rc<SpreadsheetSession>) {
        if !self.shows(session) {
            self.set_session(Some(session));
        }
        self.focus_cells();
    }

    /// Closes the workbook that is shown, when it is saved or not wanted. Another open one is shown
    /// then, or an empty one.
    pub(super) fn close_workbook(&self) -> bool {
        self.leave(|this| {
            let Some(session) = this.session() else { return };
            #[cfg(feature = "macros")]
            if let Some(macros) = this.macros() {
                return macros.close(&session);
            }
            session.open(Workbook::default(), Source::default(), None);
        })
    }

    /// Opens a file of this computer. Where only one workbook can be open, what was changed in the
    /// other one is asked for first.
    pub fn open_path(&self, path: &Path) -> bool {
        #[cfg(feature = "macros")]
        if let Some((macros, open)) = self.macros().and_then(|macros| Some((macros.clone(), macros.session_of_path(path)?))) {
            macros.show(&open);
            return true;
        }
        let path = path.to_owned();
        self.make_room(move |this, session| {
            let data = std::fs::read(&path).map_err(|error| error.to_string());
            if let Err(error) = data.and_then(|data| this.open_data(session, data, &path)) {
                this.tell("Open", &format!("{}: {error}", path.display()));
            }
        })
    }

    pub(super) fn open_file(&self) -> bool {
        self.make_room(|this, session| {
            let session = Rc::clone(session);
            this.run_files("Open", |this, _, storage| async move {
                let options = FilePickerOpenOptions::new().with_file_type_filter(known_files());
                let files = storage.open_file_picker_async(options).await.map_err(|error| error.to_string())?;
                let Some(file) = files.first() else {
                    return Ok(());
                };
                let data = read(file).await.map_err(|error| error.to_string())?;
                // In a browser there is no path, and the name tells what is in the file.
                let path = path_of(file).unwrap_or_else(|| PathBuf::from(file.name()));
                this.open_data(&session, data, &path)
            });
        })
    }

    /// Opens the contents of a file. One with a password asks for it.
    fn open_data(&self, session: &Rc<SpreadsheetSession>, data: Vec<u8>, path: &Path) -> Result<(), String> {
        let encrypted = CompoundFile::is_compound(&data).then(|| data.clone());
        match (session.open_bytes(data, Some(path)), encrypted) {
            (Ok(()), _) => self.show_opened(session),
            (Err(WorkbookFileError::NeedsPassword), Some(data)) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let (session, path) = (Rc::clone(session), path.to_owned());
                self.ask_for_password(&name, move |this, password| {
                    session.open_protected(&data, Some(&path), password)?;
                    this.show_opened(&session);
                    Ok(())
                });
            }
            (Err(error), _) => return Err(error.to_string()),
        }
        Ok(())
    }

    /// Saves to the file the workbook is from, or to another one.
    pub(super) fn save_file(&self, elsewhere: bool) -> bool {
        self.save_and(elsewhere, |_, _| {})
    }

    /// Saves, and goes on with whether that was done. The macros of the workbook can be against it.
    pub(crate) fn save_and(&self, elsewhere: bool, then: impl FnOnce(&Self, bool) + 'static) -> bool {
        #[cfg(feature = "macros")]
        if let Some(macros) = self.macros() {
            let this = self.to_ref();
            let asks = elsewhere || self.session().is_some_and(|session| known_place(&session).is_none());
            macros.ask_or("BeforeSave", vec![asks.into()], move |is_cancelled| {
                if is_cancelled {
                    return then(&this, false);
                }
                let saved = move |this: &Self, is_saved: bool| {
                    if let Some(macros) = this.macros() {
                        macros.tell("AfterSave", vec![is_saved.into()]);
                    }
                    then(this, is_saved);
                };
                this.save_now(elsewhere, Box::new(saved));
            });
            return true;
        }
        self.save_now(elsewhere, Box::new(then))
    }

    fn save_now(&self, elsewhere: bool, then: Saved) -> bool {
        let Some(session) = self.session() else { return false };
        if let Some((path, format)) = known_place(&session).filter(|_| !elsewhere) {
            self.ask_about_macros(&session, format, then, move |this, session, then| {
                let data = contents(session, format);
                let written = data.and_then(|data| write_path(&path, &data).map_err(|error| error.to_string()));
                this.end_saving(session, (Some(&path), format), written, then);
            });
            return true;
        }
        self.run_files("Save", move |this, session, storage| async move {
            let has_macros = session.source().format().has_macros() || this.has_macros(&session);
            let usual = if has_macros { FileFormat::MacroWorkbook } else { FileFormat::Workbook };
            let file = match storage.save_file_picker_async(this.save_options(&session, usual)).await {
                Ok(Some(file)) => file,
                Ok(None) => {
                    then(&this, false);
                    return Ok(());
                }
                Err(error) => {
                    then(&this, false);
                    return Err(error.to_string());
                }
            };
            let format = format_of(&file.name()).unwrap_or(Format::Excel(usual));
            this.ask_about_macros(&session, format, then, move |this, session, then| {
                let (this, session) = (this.to_ref(), Rc::clone(session));
                Dispatcher::ui_thread().spawn_local(async move {
                    let written = match contents(&session, format) {
                        Ok(data) => write(&file, data).await,
                        Err(error) => Err(error),
                    };
                    this.end_saving(&session, (path_of(&file).as_deref(), format), written, then);
                });
            });
            Ok(())
        })
    }

    /// The name and the kinds that a workbook can be saved with. The first is the usual one.
    fn save_options(&self, session: &SpreadsheetSession, usual: FileFormat) -> FilePickerSaveOptions {
        let extension = usual.extension();
        let path = session.path();
        let stem = path
            .as_ref()
            .and_then(|path| path.file_stem())
            .map_or_else(|| session.title(), |name| name.to_string_lossy().into_owned());
        let plain = kind("Excel Workbook", &["*.xlsx"], &[WORKBOOK]);
        let with_macros = kind("Excel Macro-Enabled Workbook", &["*.xlsm"], &[MACRO_WORKBOOK]);
        let mut kinds = if usual.has_macros() { vec![with_macros, plain] } else { vec![plain, with_macros] };
        kinds.extend([
            kind("Excel Template", &["*.xltx"], &[]),
            kind("Excel Macro-Enabled Template", &["*.xltm"], &[]),
            kind("CSV (Comma delimited)", &["*.csv"], &["text/csv"]),
            kind("Text (Tab delimited)", &["*.txt", "*.tsv"], &["text/plain"]),
        ]);
        let mut options = FilePickerSaveOptions::new().with_default_extension(extension).with_file_type_choices(kinds);
        options.set_suggested_file_name(Some(format!("{stem}.{extension}")));
        options
    }

    /// The workbook was written, or not.
    fn end_saving(
        &self,
        session: &Rc<SpreadsheetSession>,
        (path, format): (Option<&Path>, Format),
        written: Result<(), String>,
        then: Saved,
    ) {
        if let Err(error) = &written {
            self.tell("Save", error);
            return then(self, false);
        }
        #[cfg(feature = "macros")]
        let before = session.path();
        session.saved_to(path);
        #[cfg(feature = "macros")]
        if let Some(macros) = self.macros() {
            let format = match format {
                Format::Excel(format) => Some(format),
                Format::Text(_) => None,
            };
            if let Some(format) = format {
                macros.note_saved(session, format);
            }
            macros.record_saved(before.as_deref(), path, format);
        }
        #[cfg(not(feature = "macros"))]
        let _ = format;
        then(self, true);
    }

    /// Whether the workbook has macros that not every file keeps.
    fn has_macros(&self, session: &Rc<SpreadsheetSession>) -> bool {
        #[cfg(feature = "macros")]
        if let Some(macros) = self.macros() {
            return macros.has_code(session);
        }
        session.source().macros().is_some()
    }

    /// Writes the workbook at once, or after a question when a file of this format cannot have its
    /// macros. With another kind of file the user is asked for that again.
    fn ask_about_macros(
        &self,
        session: &Rc<SpreadsheetSession>,
        format: Format,
        then: Saved,
        write: impl FnOnce(&Self, &Rc<SpreadsheetSession>, Saved) + 'static,
    ) {
        let keeps = !matches!(format, Format::Excel(format) if !format.has_macros());
        if keeps || !self.has_macros(session) {
            return write(self, session, then);
        }
        let form = Form::new();
        form.note(
            "The macros of this workbook cannot be saved in a macro-free workbook. To save them, choose No, and then a \
             macro-enabled kind of file. To go on without them, choose Yes.",
        );
        let waits = Rc::new(Cell::new(Some((then, write))));
        let (other, cancelled, session) = (Rc::clone(&waits), Rc::clone(&waits), Rc::clone(session));
        let cancelled = move |this: &Self| {
            if let Some((then, _)) = cancelled.take() {
                then(this, false);
            }
            true
        };
        let question = Question { cancelled: Some(Rc::new(cancelled)), ..Question::new("Save Workbook", form) }
            .answer("Yes", move |this| {
                this.close_dialog();
                if let Some((then, write)) = waits.take() {
                    write(this, &session, then);
                }
                false
            })
            .answer("No", move |this| {
                this.close_dialog();
                if let Some((then, _)) = other.take() {
                    this.save_now(true, then);
                }
                false
            });
        self.ask(question);
    }

    /// Writes the selected drawing into a picture file, which is asked for.
    pub(super) fn save_as_picture(&self) -> bool {
        let Some(drawing) = self.grid().selected_drawings().first().copied() else { return false };
        self.run_files("Save as Picture", move |_, session, storage| async move {
            let sheet = session.active_sheet();
            let picture = Snapshot::of_drawing(&session, sheet, drawing).ok_or("There is nothing to draw.")?;
            let mut options = FilePickerSaveOptions::new().with_default_extension("png").with_file_type_choices(vec![
                kind("PNG Picture", &["*.png"], &["image/png"]),
                kind("JPEG Picture", &["*.jpg", "*.jpeg"], &["image/jpeg"]),
            ]);
            options.set_suggested_file_name(Some("Picture.png".to_owned()));
            let file = storage.save_file_picker_async(options).await.map_err(|error| error.to_string())?;
            let Some(file) = file else { return Ok(()) };
            let is_jpeg = matches!(&*extension_of(&file.name()), "jpg" | "jpeg");
            let format = if is_jpeg { PictureFormat::Jpeg } else { PictureFormat::Png };
            write(&file, picture.encoded(format, 2.0).ok_or("The picture can't be written.")?).await
        })
    }

    /// What is printed, and what a PDF document gets.
    pub fn print_options(&self) -> SpreadsheetPrintOptions {
        self.print_options.borrow().clone()
    }

    pub fn set_print_options(&self, options: SpreadsheetPrintOptions) {
        *self.print_options.borrow_mut() = options;
    }

    /// Writes the pages into a PDF document, which is asked for.
    pub(super) fn export_pdf(&self) -> bool {
        let print = self.print_options();
        self.run_files("Export", move |_, session, storage| async move {
            let mut options = FilePickerSaveOptions::new().with_default_extension("pdf").with_file_type_choices(vec![kind(
                "PDF Document",
                &["*.pdf"],
                &["application/pdf"],
            )]);
            let name = session.title();
            let stem = Path::new(&name).file_stem().map_or_else(|| name.clone(), |stem| stem.to_string_lossy().into_owned());
            options.set_suggested_file_name(Some(format!("{stem}.pdf")));
            let file = storage.save_file_picker_async(options).await.map_err(|error| error.to_string())?;
            let Some(file) = file else { return Ok(()) };
            let data = session.pdf(&print).map_err(|error| error.to_string())?;
            write(&file, data).await
        })
    }

    /// Asks for a printer and its settings, with a preview of the pages, and prints. `ticket` is the
    /// paper that is offered first; without one it is that of the worksheet.
    pub fn print(&self, ticket: Option<PrintTicket>) -> bool {
        let Some(session) = self.session() else { return false };
        #[cfg(feature = "macros")]
        if let Some(macros) = self.macros() {
            let this = self.to_ref();
            macros.ask_before("BeforePrint", Vec::new(), move || {
                if let Some(macros) = this.macros() {
                    macros.record_line(|| {
                        "ActiveWindow.SelectedSheets.PrintOut Copies:=1, Collate:=True, IgnorePrintAreas:=False".to_owned()
                    });
                }
                this.print_session(&session, this.print_options(), ticket);
            });
            return true;
        }
        self.print_session(&session, self.print_options(), ticket)
    }

    pub(crate) fn print_session(
        &self,
        session: &Rc<SpreadsheetSession>,
        options: SpreadsheetPrintOptions,
        ticket: Option<PrintTicket>,
    ) -> bool {
        let Some(top_level) = TopLevel::get_top_level(Some(self)) else { return false };
        let (this, provider, name) = (self.to_ref(), top_level.print_provider(), session.title());
        let ticket = ticket.unwrap_or_else(|| session.print_ticket());
        let pages = session.print_pages(options);
        let count = pages.paginate(&ticket).count();
        if count == 0 {
            self.tell("Print", "There is nothing to print.");
            return true;
        }
        Dispatcher::ui_thread().spawn_local(async move {
            let mut dialog = PrintDialogOptions::new()
                .with_job_name(name.clone())
                .with_initial_settings(PrintSettings::new(None, ticket))
                .with_document(Rc::clone(&pages));
            dialog.page_count = Some(count);
            let settings = match provider.show_print_dialog_async(dialog).await {
                Ok(Some(settings)) => settings,
                Ok(None) => return,
                Err(error) => return this.tell("Print", &error.to_string()),
            };
            let job = PrintJob::new(name, pages, settings);
            if let PrintJobResult::Failed(error) = provider.print_async(job).await {
                this.tell("Print", &error.to_string());
            }
        });
        true
    }

    /// Asks for the file of a picture, for `take`.
    pub(super) fn pick_picture(&self, take: impl FnOnce(&Self, Arc<[u8]>, &'static str) + 'static) -> bool {
        self.run_files("Picture", |this, _, storage| async move {
            let options = FilePickerOpenOptions::new().with_file_type_filter(vec![kind("Pictures", &PICTURES, &["image/*"])]);
            let files = storage.open_file_picker_async(options).await.map_err(|error| error.to_string())?;
            let Some(file) = files.first() else { return Ok(()) };
            let data: Arc<[u8]> = read(file).await.map_err(|error| error.to_string())?.into();
            let Some(picture) = FoundPicture::read(&data) else {
                return Err(format!("{} is not a picture that can be shown.", file.name()));
            };
            let (data, content_type) = picture.file();
            take(&this, data, content_type);
            Ok(())
        })
    }

    pub(super) fn insert_picture_files(&self) -> bool {
        self.run_files("Insert Picture", |this, _, storage| async move {
            let options = FilePickerOpenOptions::new().with_allow_multiple(true).with_file_type_filter(vec![kind(
                "Pictures",
                &PICTURES,
                &["image/*"],
            )]);
            let files = storage.open_file_picker_async(options).await.map_err(|error| error.to_string())?;
            for file in &files {
                let data: Arc<[u8]> = read(file).await.map_err(|error| error.to_string())?.into();
                if !this.grid().insert_picture(&data, "", None) {
                    return Err(format!("{} is not a picture that can be shown.", file.name()));
                }
            }
            Ok(())
        })
    }
}
