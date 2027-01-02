//! Opening and saving, and pictures from files.

use crate::commands::WordCommand;
use crate::dialogs::password::Unlocked;
use crate::mailing;
use crate::session::WordSession;
use crate::word_editor::WordEditor;
use ferroui_base::platform::storage::{
    FilePickerFileType, FilePickerOpenOptions, FilePickerSaveOptions, IStorageFile, IStorageItem,
    IStorageProvider,
};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{Ref, Visual};
use ferroui_controls::TopLevel;
use ferroui_openxml::Error;
use ferroui_openxml_encryption::embedded::EmbeddedFile;
use ferroui_openxml_encryption::{decrypt, encrypt, is_encrypted, EncryptionError};
use ferroui_printing::{
    PrintDialogOptions, PrintJob, PrintJobResult, PrintSettings, PrintTicket,
    TopLevelPrintExtensions,
};
use ferroui_word_model::files::{self, FileFormat};
use ferroui_word_model::merge::MergeData;
use ferroui_word_model::Document;
use std::cell::Cell;
use std::ffi::OsStr;
use std::future::Future;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

fn kind(name: &str, patterns: &[&str], types: &[&str]) -> Rc<FilePickerFileType> {
    let kind = FilePickerFileType::new(Some(name));
    let strings = |list: &[&str]| Some(list.iter().map(|one| (*one).to_owned()).collect());
    kind.set_patterns(strings(patterns));
    kind.set_mime_types(strings(types));
    kind
}

fn kind_of(format: FileFormat) -> Rc<FilePickerFileType> {
    let extensions = format.extensions().iter();
    let patterns: Vec<String> = extensions.map(|one| format!("*.{one}")).collect();
    let patterns: Vec<&str> = patterns.iter().map(String::as_str).collect();
    kind(format.name(), &patterns, &[format.media_type()])
}

/// What can be opened: first all of it, then each kind.
fn documents() -> Vec<Rc<FilePickerFileType>> {
    let all = FileFormat::ALL.into_iter();
    let extensions = all.clone().flat_map(|format| format.extensions());
    let patterns = extensions.map(|one| format!("*.{one}")).collect();
    let any = FilePickerFileType::new(Some("All Documents"));
    any.set_patterns(Some(patterns));
    let types = all.clone().map(|format| format.media_type().to_owned());
    any.set_mime_types(Some(types.collect()));
    std::iter::once(any).chain(all.map(kind_of)).collect()
}

fn pictures() -> Rc<FilePickerFileType> {
    let patterns = [
        "*.png", "*.jpg", "*.jpeg", "*.gif", "*.bmp", "*.svg", "*.webp", "*.tif", "*.tiff",
        "*.emf", "*.wmf",
    ];
    kind("Pictures", &patterns, &["image/*"])
}

fn comma_lists() -> Rc<FilePickerFileType> {
    kind("Text with Commas", &["*.csv"], &["text/csv"])
}

/// What can have a list of people.
fn lists() -> Vec<Rc<FilePickerFileType>> {
    let all = [
        "*.csv", "*.tsv", "*.tab", "*.txt", "*.xlsx", "*.xlsm", "*.docx", "*.docm", "*.rtf",
        "*.html", "*.htm",
    ];
    let any = kind("All Lists", &all, &["text/csv", "text/plain"]);
    let books = kind("Workbooks", &["*.xlsx", "*.xlsm"], &[]);
    let texts = kind(
        "Texts",
        &["*.csv", "*.tsv", "*.tab", "*.txt"],
        &["text/csv"],
    );
    let documents = kind("Documents", &["*.docx", "*.docm", "*.rtf", "*.html"], &[]);
    vec![any, books, texts, documents]
}

async fn read(file: &Rc<dyn IStorageFile>) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    let stream = file.open_read_async().await;
    stream
        .and_then(|mut stream| stream.read_to_end(&mut data))
        .map_err(|error| error.to_string())?;
    Ok(data)
}

async fn write(file: &Rc<dyn IStorageFile>, data: &[u8]) -> Result<(), String> {
    let stream = file.open_write_async().await;
    stream
        .and_then(|mut stream| stream.write_all(data).and_then(|()| stream.flush()))
        .map_err(|error| error.to_string())
}

/// The path of a file on this computer; absent for one of another kind, such as in a browser.
fn path_of(file: &Rc<dyn IStorageFile>) -> Option<PathBuf> {
    let item: Rc<dyn IStorageItem> = Rc::clone(file) as _;
    item.try_get_local_path().map(PathBuf::from)
}

fn stem_of(file: &Rc<dyn IStorageFile>) -> String {
    let name = file.name();
    let stem = Path::new(&name).file_stem();
    stem.map_or(String::new(), |stem| stem.to_string_lossy().into_owned())
}

/// Writes a file so that the old one stays when something fails.
fn write_path(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".new");
    let new = path.with_file_name(name);
    let written = std::fs::write(&new, data).and_then(|()| std::fs::rename(&new, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    written
}

/// Text as the name of a file, without the signs that are no part of one.
fn file_name(text: &str) -> String {
    let allowed = |char: &char| !char.is_control() && !r#"\/:*?"<>|"#.contains(*char);
    let name: String = text.chars().filter(allowed).take(60).collect();
    match name.trim().trim_matches('.') {
        "" => "Document".to_owned(),
        name => name.to_owned(),
    }
}

/// Opens an address of the web or of mail in the program for it. Other kinds of addresses are
/// not followed: a document can come from anyone.
pub(crate) fn open_address(visual: &Visual, address: &str) -> bool {
    let scheme = address.split_once(':').map(|(scheme, _)| scheme);
    let scheme = scheme.map(str::to_ascii_lowercase);
    if !matches!(scheme.as_deref(), Some("http" | "https" | "mailto")) {
        return false;
    }
    let (Ok(url), Some(top_level)) = (address.parse(), TopLevel::get_top_level(Some(visual)))
    else {
        return false;
    };
    let launcher = top_level.launcher();
    Dispatcher::ui_thread().spawn_local(async move {
        launcher.launch_uri_async(&url).await;
    });
    true
}

/// A document from the data of a file.
fn read_document(data: &[u8], path: Option<&Path>) -> Result<Document, String> {
    files::read(data, path).map_err(|error| match error {
        Error::CompoundFile => "The file is from a version of Word before 2007, which cannot \
                                be opened."
            .to_owned(),
        error => error.to_string(),
    })
}

/// Whether files of a kind can be encrypted.
fn can_be_encrypted(format: FileFormat) -> bool {
    matches!(format, FileFormat::Word(_) | FileFormat::Strict)
}

impl WordSession {
    /// The data of a file for the document, encrypted when it has a password and the kind of file
    /// can be.
    ///
    /// # Errors
    ///
    /// Says what is wrong with a document that cannot be written.
    pub fn file_data(&self, format: FileFormat) -> Result<Vec<u8>, String> {
        let mut document = self.document_for_file();
        self.depict(&mut document, format);
        let data = format.write(&document);
        let data = data.map_err(|error| error.to_string())?;
        match self.password().filter(|_| can_be_encrypted(format)) {
            Some(password) => encrypt(&data, &password).map_err(|error| error.to_string()),
            None => Ok(data),
        }
    }
}

impl WordEditor {
    /// Goes on with the document in the data of a file. When it is encrypted, the password is
    /// asked for.
    fn read_then(
        &self,
        title: &'static str,
        name: &str,
        data: Vec<u8>,
        path: PathBuf,
        then: impl FnOnce(&WordEditor, Document, Option<Rc<str>>) + 'static,
    ) -> Result<(), String> {
        if !is_encrypted(&data) {
            then(self, read_document(&data, Some(&path))?, None);
            return Ok(());
        }
        let then = Cell::new(Some(then));
        self.ask_password(title, name, move |this, password| {
            let archive = match decrypt(&data, password) {
                Ok(archive) => archive,
                Err(EncryptionError::WrongPassword) => return Unlocked::Wrong,
                Err(error) => return Unlocked::Failed(error.to_string()),
            };
            match read_document(&archive, Some(&path)) {
                Ok(document) => {
                    if let Some(then) = then.take() {
                        then(this, document, Some(password.into()));
                    }
                    Unlocked::Open
                }
                Err(error) => Unlocked::Failed(error),
            }
        });
        Ok(())
    }

    /// Runs something that waits for files, and says it when it fails.
    fn run_files<T, F>(&self, title: &'static str, run: T) -> bool
    where
        T: FnOnce(Rc<WordSession>, Rc<dyn IStorageProvider>) -> F,
        F: Future<Output = Result<(), String>> + 'static,
    {
        let storage = TopLevel::get_top_level(Some(self)).map(|top| top.storage_provider());
        let (Some(storage), Some(session)) = (storage, self.session()) else {
            return false;
        };
        let this: Ref<Self> = self.to_ref();
        let future = run(session, storage);
        Dispatcher::ui_thread().spawn_local(async move {
            if let Err(error) = future.await {
                this.tell(title, &error);
            }
            if !this.has_dialog() {
                this.canvas().focus();
            }
        });
        true
    }

    pub(crate) fn new_document(&self) -> bool {
        self.leave(|this| {
            if let Some(session) = this.session() {
                session.open(Document::blank(), None);
            }
        })
    }

    pub(crate) fn open_file(&self) -> bool {
        self.leave(|this| {
            let own = this.to_ref();
            this.run_files("Open", |session, storage| async move {
                let options = FilePickerOpenOptions::new().with_file_type_filter(documents());
                let files = storage.open_file_picker_async(options).await;
                let files = files.map_err(|error| error.to_string())?;
                let Some(file) = files.first() else {
                    return Ok(());
                };
                let (name, place) = (file.name(), path_of(file));
                let path = place.clone().unwrap_or_else(|| name.clone().into());
                let data = read(file).await?;
                own.read_then(
                    "Open",
                    &name,
                    data,
                    path,
                    move |this, document, password| {
                        session.open(document, place.as_deref());
                        session.keep_password(password);
                        this.restore_zoom();
                    },
                )
            });
        })
    }

    /// Asks for a file and reads its document, which does not replace the one that is open.
    pub(crate) fn choose_document(
        &self,
        then: impl FnOnce(&WordEditor, String, Document) + 'static,
    ) -> bool {
        let this: Ref<Self> = self.to_ref();
        self.run_files("Open", |_, storage| async move {
            let options = FilePickerOpenOptions::new().with_file_type_filter(documents());
            let files = storage.open_file_picker_async(options).await;
            let files = files.map_err(|error| error.to_string())?;
            let Some(file) = files.first() else {
                return Ok(());
            };
            let name = file.name();
            let path = path_of(file).unwrap_or_else(|| name.clone().into());
            let (data, own) = (read(file).await?, name.clone());
            this.read_then("Open", &name, data, path, move |this, document, _| {
                then(this, own, document);
            })
        })
    }

    /// Opens a file of this computer. What was changed in the other one is asked for first.
    pub fn open_path(&self, path: &Path) -> bool {
        let path = path.to_owned();
        self.leave(move |this| {
            let data = std::fs::read(&path).map_err(|error| error.to_string());
            let (name, place) = (path.file_name().unwrap_or_default(), path.clone());
            let opened = data.and_then(|data| {
                let name = name.to_string_lossy();
                this.read_then(
                    "Open",
                    &name,
                    data,
                    path.clone(),
                    move |this, document, password| {
                        if let Some(session) = this.session() {
                            session.open(document, Some(&place));
                            session.keep_password(password);
                            this.restore_zoom();
                        }
                    },
                )
            });
            if let Err(error) = opened {
                this.tell("Open", &format!("{}: {error}", path.display()));
            }
        })
    }

    /// Saves to the file that the document is from, or to another one.
    pub(crate) fn save_file(&self, elsewhere: bool) -> bool {
        self.save_and(elsewhere, |_| {})
    }

    /// Saves, and goes on when that was done.
    pub(crate) fn save_and(
        &self,
        elsewhere: bool,
        then: impl FnOnce(&WordEditor) + 'static,
    ) -> bool {
        let this: Ref<Self> = self.to_ref();
        self.run_files("Save", move |session, storage| async move {
            let path = session.path();
            let format = path.as_deref().and_then(FileFormat::of_path);
            let usual = FileFormat::default();
            let strict = session.ask(|editor| editor.document().strict);
            let format = match format {
                Some(format) if strict && format == usual => Some(FileFormat::Strict),
                format => format,
            };
            // A file with a password has to be of a kind that can have one.
            let format =
                format.filter(|format| session.password().is_none() || can_be_encrypted(*format));
            if let (Some(path), Some(format), false) = (&path, format, elsewhere) {
                let data = session.file_data(format)?;
                write_path(path, &data).map_err(|error| error.to_string())?;
                session.saved_to(Some(path));
                then(&this);
                return Ok(());
            }
            // The kind it has now is offered first.
            let format = format.unwrap_or_default();
            let others = FileFormat::ALL.into_iter().filter(|other| *other != format);
            let kinds: Vec<_> = std::iter::once(format).chain(others).collect();
            let choices: Vec<_> = kinds.iter().copied().map(kind_of).collect();
            let extension = format.extensions()[0];
            let name = Self::document_name(&session);
            let mut options = FilePickerSaveOptions::new()
                .with_default_extension(extension)
                .with_file_type_choices(choices.clone());
            options.set_suggested_file_name(Some(format!("{name}.{extension}")));
            let picked = storage.save_file_picker_with_result_async(options).await;
            let picked = picked.map_err(|error| error.to_string())?;
            let Some(file) = picked.file else {
                return Ok(());
            };
            // Two kinds have names that end in the same way.
            let chosen = picked.selected_file_type.and_then(|chosen| {
                let same = |kind: &Rc<FilePickerFileType>| kind.name() == chosen.name();
                Some(kinds[choices.iter().position(same)?])
            });
            let format = match FileFormat::of_path(Path::new(&file.name())) {
                Some(named) if named != usual => named,
                Some(_) if chosen.unwrap_or(format) == FileFormat::Strict => FileFormat::Strict,
                Some(named) => named,
                None => chosen.unwrap_or(format),
            };
            session.ask(|editor| editor.set_strict(format == FileFormat::Strict));
            if session.password().is_none() || can_be_encrypted(format) {
                write(&file, &session.file_data(format)?).await?;
                session.saved_to(path_of(&file).as_deref());
                then(&this);
                return Ok(());
            }
            let question = format!(
                "A file of the kind {} has no password. Everybody can open the new file.",
                format.name()
            );
            this.confirm("Save", &question, "Save Without Password", move |this| {
                let own: Ref<Self> = this.to_ref();
                this.run_files("Save", |session, _| async move {
                    write(&file, &session.file_data(format)?).await?;
                    session.keep_password(None);
                    session.saved_to(path_of(&file).as_deref());
                    then(&own);
                    Ok(())
                });
            });
            Ok(())
        })
    }

    /// A name for the document: that of its file, its title or what it begins with.
    fn document_name(session: &WordSession) -> String {
        let path = session.path();
        if let Some(stem) = path.as_ref().and_then(|path| path.file_stem()) {
            return stem.to_string_lossy().into_owned();
        }
        let document = session.document();
        let title = document.core.title.clone();
        let title = title.filter(|title| !title.trim().is_empty());
        file_name(&title.unwrap_or_else(|| first_line(&document)))
    }

    /// Writes the document into a PDF document.
    pub(crate) fn export_pdf(&self) -> bool {
        let print = self.print_options();
        self.run_files("Export", move |session, storage| async move {
            let kind = kind("PDF Document", &["*.pdf"], &["application/pdf"]);
            let mut options = FilePickerSaveOptions::new()
                .with_default_extension("pdf")
                .with_file_type_choices(vec![kind]);
            let name = Self::document_name(&session);
            options.set_suggested_file_name(Some(format!("{name}.pdf")));
            let file = storage.save_file_picker_async(options).await;
            let Some(file) = file.map_err(|error| error.to_string())? else {
                return Ok(());
            };
            let data = session.pdf(&print).map_err(|error| error.to_string())?;
            write(&file, &data).await
        })
    }

    /// Asks for a printer and its settings, with a preview of the pages, and prints. `ticket` is
    /// the paper that is offered first, without one it is that of the document.
    pub fn print(&self, ticket: Option<PrintTicket>) -> bool {
        self.session()
            .is_some_and(|session| self.print_session(&session, ticket))
    }

    /// Prints the document of a session, which can be another one than the one that is shown.
    pub(crate) fn print_session(
        &self,
        session: &Rc<WordSession>,
        ticket: Option<PrintTicket>,
    ) -> bool {
        let Some(top_level) = TopLevel::get_top_level(Some(self)) else {
            return false;
        };
        let (options, this) = (self.print_options(), self.to_ref());
        let provider = top_level.print_provider();
        let name = Self::document_name(session);
        let ticket = ticket.unwrap_or_else(|| options.ticket(session));
        let pages = session.print_pages(options);
        Dispatcher::ui_thread().spawn_local(async move {
            let mut dialog = PrintDialogOptions::new()
                .with_job_name(name.clone())
                .with_initial_settings(PrintSettings::new(None, ticket.clone()))
                .with_document(Rc::clone(&pages));
            dialog.page_count = Some(pages.paginate(&ticket).count());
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

    /// Writes the selected object into a picture file.
    pub(crate) fn save_picture(&self) -> bool {
        self.run_files(
            WordCommand::SaveAsPicture.name(),
            |session, storage| async move {
                let kinds = session.object_pictures();
                let Some((_, first)) = kinds.first() else {
                    return Ok(());
                };
                let mut options = FilePickerSaveOptions::new()
                    .with_default_extension(*first)
                    .with_file_type_choices(
                        kinds
                            .iter()
                            .map(|(name, extension)| {
                                kind(name, &[&format!("*.{extension}")], &["image/*"])
                            })
                            .collect(),
                    );
                options.set_suggested_file_name(Some(format!("Picture.{first}")));
                let file = storage.save_file_picker_async(options).await;
                let Some(file) = file.map_err(|error| error.to_string())? else {
                    return Ok(());
                };
                let name = file.name();
                let extension = Path::new(&name).extension().and_then(OsStr::to_str);
                let data = session.object_picture(extension.unwrap_or(first));
                let data = data.ok_or("The picture cannot be made.")?;
                write(&file, &data).await
            },
        )
    }

    /// Asks for a file of any kind, and embeds it at the caret or puts it into the selected object.
    pub(crate) fn choose_object(&self, command: WordCommand) -> bool {
        self.run_files(command.name(), move |session, storage| async move {
            let files = storage.open_file_picker_async(FilePickerOpenOptions::new());
            let files = files.await.map_err(|error| error.to_string())?;
            let Some(file) = files.first() else {
                return Ok(());
            };
            let object = EmbeddedFile::new(&file.name(), read(file).await?);
            let is_done = match command {
                WordCommand::ReplaceObject => session.replace_object(&object),
                _ => session.insert_object(&object),
            };
            match is_done {
                true => Ok(()),
                false => Err(format!("{} cannot be embedded.", object.name)),
            }
        })
    }

    /// Saves the file that is in the selected object.
    pub(crate) fn save_object(&self) -> bool {
        self.run_files(
            WordCommand::SaveObject.name(),
            |session, storage| async move {
                let Some(object) = session.read(|editor| editor.selected_file()) else {
                    return Err("The file of this object is not in the document.".to_owned());
                };
                let extension = object.extension();
                let mut options = FilePickerSaveOptions::new();
                if !extension.is_empty() {
                    options = options.with_default_extension(extension.as_str());
                }
                options.set_suggested_file_name(Some(object.name.clone()));
                let file = storage.save_file_picker_async(options).await;
                match file.map_err(|error| error.to_string())? {
                    Some(file) => write(&file, &object.data).await,
                    None => Ok(()),
                }
            },
        )
    }

    /// Asks for a picture and puts it at the caret, or into the selected one.
    pub(crate) fn choose_picture(&self, command: WordCommand) -> bool {
        let is_change = command == WordCommand::ChangePicture;
        let is_node = command == WordCommand::NodePicture;
        let title = command.name();
        self.run_files(title, move |session, storage| async move {
            let options = FilePickerOpenOptions::new()
                .with_allow_multiple(!is_change && !is_node)
                .with_file_type_filter(vec![pictures()]);
            let files = storage.open_file_picker_async(options).await;
            for file in &files.map_err(|error| error.to_string())? {
                let data: Arc<[u8]> = read(file).await?.into();
                let is_known = match command {
                    WordCommand::ChangePicture => session.replace_picture(data),
                    WordCommand::NodePicture => session.set_node_picture(data),
                    _ => session.insert_picture(data, &stem_of(file)),
                };
                if !is_known {
                    let name = file.name();
                    return Err(format!("{name} is not a picture that can be shown."));
                }
            }
            Ok(())
        })
    }
}

impl WordEditor {
    /// Asks for a picture and fills the selected shape or the selected part of a chart with it.
    pub(crate) fn choose_fill_picture(&self) -> bool {
        self.pick_picture("Picture Fill", |session, data, _| {
            session.fill_with_picture(data)
        })
    }

    /// Asks for a picture. `take` gets its data and its name, and says whether it is one.
    pub(crate) fn pick_picture(
        &self,
        title: &'static str,
        take: impl FnOnce(&Rc<WordSession>, Arc<[u8]>, &str) -> bool + 'static,
    ) -> bool {
        self.run_files(title, |session, storage| async move {
            let options = FilePickerOpenOptions::new().with_file_type_filter(vec![pictures()]);
            let files = storage.open_file_picker_async(options).await;
            let files = files.map_err(|error| error.to_string())?;
            let Some(file) = files.first() else {
                return Ok(());
            };
            let data: Arc<[u8]> = read(file).await?.into();
            if take(&session, data, &stem_of(file)) {
                return Ok(());
            }
            let name = file.name();
            Err(format!("{name} is not a picture that can be shown."))
        })
    }
}

impl WordEditor {
    /// Asks for a file with a list of people and takes it for the merge.
    pub(crate) fn choose_recipients(&self) -> bool {
        let this: Ref<Self> = self.to_ref();
        self.run_files("Select Recipients", |_, storage| async move {
            let options = FilePickerOpenOptions::new().with_file_type_filter(lists());
            let files = storage.open_file_picker_async(options).await;
            let files = files.map_err(|error| error.to_string())?;
            if let Some(file) = files.first() {
                let found = mailing::lists_in(&read(file).await?, &file.name())?;
                this.take_recipients(found, path_of(file));
            }
            Ok(())
        })
    }

    /// Adds the data of an XML file to the document.
    pub(crate) fn add_data_from_file(&self) -> bool {
        self.run_files("Add XML Part", |session, storage| async move {
            let kind = kind("XML Files", &["*.xml"], &["application/xml", "text/xml"]);
            let options = FilePickerOpenOptions::new().with_file_type_filter(vec![kind]);
            let files = storage.open_file_picker_async(options).await;
            let files = files.map_err(|error| error.to_string())?;
            if let Some(file) = files.first() {
                let data = read(file).await?;
                let element = ferroui_openxml::Element::parse_bytes(&data);
                let element = element.map_err(|error| error.to_string())?;
                session.edit(|editor| editor.add_data(element));
            }
            Ok(())
        })
    }

    /// Reads the list that the document names, which the user has asked for.
    pub(crate) fn use_recipients_of_document(&self) -> bool {
        let path = self.session().and_then(|session| session.recipients_path());
        let Some(path) = path else { return false };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let data = std::fs::read(&path).map_err(|error| error.to_string());
        match data.and_then(|data| mailing::lists_in(&data, &name)) {
            Ok(found) => self.take_recipients(found, Some(path)),
            Err(error) => {
                let text = format!("{}: {error}", path.display());
                self.tell("Select Recipients", &text);
            }
        }
        true
    }

    /// Takes the list of a file, or asks which one when there are several.
    fn take_recipients(&self, mut found: Vec<(String, MergeData)>, path: Option<PathBuf>) {
        if found.len() > 1 {
            self.choose_list(found, path);
        } else if let (Some((_, list)), Some(session)) = (found.pop(), self.session()) {
            session.set_recipients(list, path.as_deref());
        }
    }

    /// Writes the list of the merge into a file, which the document remembers.
    pub(crate) fn save_recipients(&self) -> bool {
        self.run_files("Save List", |session, storage| async move {
            let Some(merge) = session.recipients() else {
                return Ok(());
            };
            let mut options = FilePickerSaveOptions::new()
                .with_default_extension("csv")
                .with_file_type_choices(vec![comma_lists()]);
            options.set_suggested_file_name(Some("Recipients.csv".to_owned()));
            let file = storage.save_file_picker_async(options).await;
            let Some(file) = file.map_err(|error| error.to_string())? else {
                return Ok(());
            };
            // Programs for tables take the mark at the start as a sign for the encoding.
            let text = format!("\u{FEFF}{}", merge.data.to_csv());
            write(&file, text.as_bytes()).await?;
            let path = path_of(&file);
            let path = path.as_ref().map(|path| path.to_string_lossy());
            session.update_recipients((*merge).clone(), path.as_deref());
            Ok(())
        })
    }

    /// Writes letters that were merged into a PDF document.
    pub(crate) fn export_merged(&self, result: Document) -> bool {
        let print = self.print_options();
        self.run_files("Export", move |_, storage| async move {
            let kind = kind("PDF Document", &["*.pdf"], &["application/pdf"]);
            let mut options = FilePickerSaveOptions::new()
                .with_default_extension("pdf")
                .with_file_type_choices(vec![kind]);
            options.set_suggested_file_name(Some("Letters.pdf".to_owned()));
            let file = storage.save_file_picker_async(options).await;
            let Some(file) = file.map_err(|error| error.to_string())? else {
                return Ok(());
            };
            let data = WordSession::new(result).pdf(&print);
            write(&file, &data.map_err(|error| error.to_string())?).await
        })
    }

    /// Prints letters that were merged.
    pub(crate) fn print_merged(&self, result: Document) -> bool {
        self.print_session(&WordSession::new(result), None)
    }
}

/// The text a document begins with, as a name for its file.
pub(crate) fn first_line(document: &Document) -> String {
    let body = document.body();
    let mut paragraphs = body.blocks.iter().filter_map(|block| block.paragraph());
    let text = paragraphs.find_map(|paragraph| {
        let text = paragraph.plain_text();
        (!text.trim().is_empty()).then(|| text.trim().to_owned())
    });
    text.unwrap_or_default()
}
