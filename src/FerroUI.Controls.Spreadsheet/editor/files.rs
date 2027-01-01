//! Opening and saving, and pictures from files.

use super::SpreadsheetEditor;
use crate::session::SpreadsheetSession;
use ferroui_base::platform::storage::{
    FilePickerFileType, FilePickerOpenOptions, FilePickerSaveOptions, IStorageFile, IStorageItem, IStorageProvider,
};
use ferroui_base::threading::Dispatcher;
use ferroui_base::Ref;
use ferroui_controls::TopLevel;
use ferroui_spreadsheet_core::Workbook;
use ferroui_spreadsheet_xlsx::csv;
use ferroui_spreadsheet_xlsx::{FileFormat, Source};
use std::future::Future;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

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

    /// Runs something that throws the workbook away, after a question when it has changes.
    fn leave(&self, run: impl Fn() + 'static) -> bool {
        let is_modified = self.session().is_some_and(|session| session.read(|document| document.is_modified()));
        if is_modified {
            self.confirm("Unsaved Changes", "The workbook has changes that are not saved. They will be lost.", "Don't Save", run);
        } else {
            run();
        }
        true
    }

    pub(super) fn new_workbook(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        self.leave(move || session.open(Workbook::default(), Source::default(), None))
    }

    pub(super) fn open_file(&self) -> bool {
        let weak = self.to_ref().downgrade();
        self.leave(move || {
            let Some(this) = weak.upgrade() else { return };
            this.run_files("Open", |this, session, storage| async move {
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
        session.open_bytes(data, Some(path)).map_err(|error| error.to_string())?;
        self.focus_cells();
        Ok(())
    }

    /// Saves to the file the workbook is from, or to another one.
    pub(super) fn save_file(&self, elsewhere: bool) -> bool {
        self.run_files("Save", move |_, session, storage| async move {
            let path = session.path();
            let known = path.as_ref().and_then(|path| format_of(&path.to_string_lossy()));
            // A template stays one: what was made from it is saved as a workbook.
            let is_kept =
                matches!(known, Some(Format::Text(_) | Format::Excel(FileFormat::Workbook | FileFormat::MacroWorkbook)));
            let has_place = path.as_ref().is_some_and(|path| path.parent().is_some_and(|folder| !folder.as_os_str().is_empty()));
            if let (Some(path), Some(format), true) = (path.clone(), known, is_kept && has_place && !elsewhere) {
                write_path(&path, &contents(&session, format)?).map_err(|error| error.to_string())?;
                session.saved_to(Some(&path));
                return Ok(());
            }
            let has_macros = session.source().format().has_macros();
            let (extension, pattern) = if has_macros { ("xlsm", "*.xlsm") } else { ("xlsx", "*.xlsx") };
            let stem = path
                .as_ref()
                .and_then(|path| path.file_stem())
                .map_or_else(|| "Book1".to_owned(), |name| name.to_string_lossy().into_owned());
            let mut options = FilePickerSaveOptions::new().with_default_extension(extension).with_file_type_choices(vec![
                kind(if has_macros { "Excel Macro-Enabled Workbook" } else { "Excel Workbook" }, &[pattern], &[WORKBOOK]),
                kind("Excel Template", &["*.xltx"], &[]),
                kind("CSV (Comma delimited)", &["*.csv"], &["text/csv"]),
                kind("Text (Tab delimited)", &["*.txt", "*.tsv"], &["text/plain"]),
            ]);
            options.set_suggested_file_name(Some(format!("{stem}.{extension}")));
            let file = storage.save_file_picker_async(options).await.map_err(|error| error.to_string())?;
            let Some(file) = file else { return Ok(()) };
            let format = format_of(&file.name()).unwrap_or(Format::Excel(if has_macros {
                FileFormat::MacroWorkbook
            } else {
                FileFormat::Workbook
            }));
            write(&file, contents(&session, format)?).await?;
            session.saved_to(path_of(&file).as_deref());
            Ok(())
        })
    }

    pub(super) fn insert_picture_files(&self) -> bool {
        self.run_files("Insert Picture", |this, _, storage| async move {
            let patterns = ["*.png", "*.jpg", "*.jpeg", "*.gif", "*.bmp"];
            let options = FilePickerOpenOptions::new().with_allow_multiple(true).with_file_type_filter(vec![kind(
                "Pictures",
                &patterns,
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
