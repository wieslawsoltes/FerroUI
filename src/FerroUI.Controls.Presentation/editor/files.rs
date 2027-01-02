//! Opening and saving, and what comes from files and goes into them.

use super::PresentationEditor;
use crate::export::{exported_slides, ExportOptions, PictureFormat};
use crate::film::{FilmExport, FilmFormat, FilmWriter};
use crate::print::PresentationPrintOptions;
use crate::session::PresentationSession;
use crate::util::open_address;
use ferroui_base::platform::storage::{
    FilePickerFileType, FilePickerOpenOptions, FilePickerSaveOptions, IStorageFile, IStorageItem, IStorageProvider,
};
use ferroui_base::threading::Dispatcher;
use ferroui_base::Ref;
use ferroui_controls::TopLevel;
use ferroui_presentation::edit::{Editor, SoundChoice, SoundFile};
use ferroui_presentation::model::{FileKind, ObjectFile, Outline, Presentation, ThemeFile};
use ferroui_presentation::show::LinkAction;
use ferroui_printing::{
    PrintDialogOptions, PrintJob, PrintJobResult, PrintSettings, PrintTicket, TopLevelPrintExtensions as _,
};
use std::future::Future;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

const PRESENTATION: &str = "application/vnd.openxmlformats-officedocument.presentationml.presentation";
/// The one of the versions before 2007.
const OLD_PRESENTATION: &str = "application/vnd.ms-powerpoint";

fn kind(name: &str, patterns: &[&str], types: &[&str]) -> Rc<FilePickerFileType> {
    let kind = FilePickerFileType::new(Some(name));
    let strings = |list: &[&str]| Some(list.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>());
    kind.set_patterns(strings(patterns));
    kind.set_mime_types(strings(types));
    kind
}

/// The names and the extensions of what can be saved.
const SAVED_KINDS: [(&str, &str); 7] = [
    ("PowerPoint Presentation", "pptx"),
    ("PowerPoint Template", "potx"),
    ("PowerPoint Show", "ppsx"),
    STRICT_KIND,
    ("PowerPoint Macro-Enabled Presentation", "pptm"),
    ("PowerPoint Macro-Enabled Template", "potm"),
    ("PowerPoint Macro-Enabled Show", "ppsm"),
];
/// The one that has the form of the format that the standard ISO/IEC 29500 calls Strict.
const STRICT_KIND: (&str, &str) = ("Strict Open XML Presentation", "pptx");
/// How many of them keep macros, at the end.
const MACRO_KINDS: usize = 3;

fn presentations() -> Rc<FilePickerFileType> {
    let patterns = ["*.pptx", "*.pptm", "*.ppsx", "*.ppsm", "*.potx", "*.potm", "*.ppt", "*.pps", "*.pot"];
    kind("Presentations", &patterns, &[PRESENTATION, OLD_PRESENTATION])
}

/// The themes of Office and everything else that has a design.
fn themes() -> Rc<FilePickerFileType> {
    let patterns = ["*.thmx", "*.potx", "*.potm", "*.pptx", "*.pptm", "*.ppsx", "*.ppsm", "*.pot", "*.ppt", "*.pps"];
    let types = ["application/vnd.ms-officetheme", PRESENTATION, OLD_PRESENTATION];
    kind("Themes and Presentations", &patterns, &types)
}

/// Texts that slides can be made of.
fn outlines() -> Rc<FilePickerFileType> {
    let word = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
    let patterns = ["*.docx", "*.docm", "*.dotx", "*.rtf", "*.txt"];
    kind("Outlines", &patterns, &[word, "application/rtf", "text/plain"])
}

fn pictures() -> Rc<FilePickerFileType> {
    let patterns =
        ["*.png", "*.jpg", "*.jpeg", "*.gif", "*.bmp", "*.svg", "*.webp", "*.tif", "*.tiff", "*.emf", "*.wmf"];
    kind("Pictures", &patterns, &["image/*"])
}

async fn read(file: &Rc<dyn IStorageFile>) -> std::io::Result<Vec<u8>> {
    let mut data = Vec::new();
    file.open_read_async().await?.read_to_end(&mut data)?;
    Ok(data)
}

fn item_of(file: &Rc<dyn IStorageFile>) -> Rc<dyn IStorageItem> {
    Rc::clone(file) as _
}

/// The path of a file on this computer; `None` for one of another kind, such as in a browser.
fn path_of(file: &Rc<dyn IStorageFile>) -> Option<PathBuf> {
    item_of(file).try_get_local_path().map(PathBuf::from)
}

/// The name of a file without its extension.
fn stem_of(file: &Rc<dyn IStorageFile>) -> String {
    Path::new(&file.name()).file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default()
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

impl PresentationEditor {
    fn storage(&self) -> Option<Rc<dyn IStorageProvider>> {
        TopLevel::get_top_level(Some(self)).map(|top_level| top_level.storage_provider())
    }

    /// Runs something that waits for files, and says it when it fails.
    fn run_files<T, F>(&self, title: &'static str, run: T) -> bool
    where
        T: FnOnce(Ref<Self>, Rc<PresentationSession>, Rc<dyn IStorageProvider>) -> F,
        F: Future<Output = Result<(), String>> + 'static,
    {
        let (Some(storage), Some(session)) = (self.storage(), self.session()) else { return false };
        let this = self.to_ref();
        let future = run(this.clone(), session, storage);
        Dispatcher::ui_thread().spawn_local(async move {
            if let Err(error) = future.await {
                this.tell(title, &error);
            }
        });
        true
    }

    pub(super) fn new_presentation(&self) -> bool {
        let Some(session) = self.session() else { return false };
        self.leave(move || session.open(Presentation::new(), None));
        true
    }

    /// Opens a file of this computer, after the editor asked about the changes of the presentation that
    /// is open, and for the password of the file when it has one. Says when the file cannot be read, and
    /// returns whether it can be.
    pub fn open_path(&self, path: &Path) -> bool {
        let name = path.file_name().map(|name| name.to_string_lossy()).unwrap_or_default();
        let data = std::fs::read(path).map_err(|error| error.to_string());
        let opened = data.and_then(|data| self.open_data(&name, data, Some(path.to_owned())));
        if let Err(error) = &opened {
            self.tell("Open", &format!("{} cannot be opened: {error}", path.display()));
        }
        opened.is_ok()
    }

    /// Opens what is in a file.
    fn open_data(&self, name: &str, data: Vec<u8>, path: Option<PathBuf>) -> Result<(), String> {
        let session = self.session().ok_or("the editor has no place for it")?;
        self.unlock("Open", name, data, move |this, data, password| {
            let mut document = Presentation::open(data).map_err(|error| error.to_string())?;
            document.set_password(password);
            this.leave(move || session.open(document, path.as_deref()));
            Ok(())
        })
    }

    pub(super) fn open_file(&self) -> bool {
        self.run_files("Open", |this, _, storage| async move {
            let options = FilePickerOpenOptions::new().with_file_type_filter(vec![presentations()]);
            let files = storage.open_file_picker_async(options).await.map_err(|error| error.to_string())?;
            let Some(file) = files.first() else { return Ok(()) };
            let data = read(file).await.map_err(|error| error.to_string())?;
            this.open_data(&file.name(), data, path_of(file))
        })
    }

    /// Asks for a theme, a presentation or a template, and gives the presentation its design.
    pub fn browse_for_theme(&self) -> bool {
        self.run_files("Themes", |this, session, storage| async move {
            let options = FilePickerOpenOptions::new().with_file_type_filter(vec![themes(), presentations()]);
            let files = storage.open_file_picker_async(options).await.map_err(|error| error.to_string())?;
            let Some(file) = files.first() else { return Ok(()) };
            let data = read(file).await.map_err(|error| error.to_string())?;
            this.unlock("Themes", &file.name(), data, move |_, data, _| {
                let theme = ThemeFile::open(data).map_err(|error| error.to_string())?;
                session.edit(|editor| editor.apply_theme_file(&theme, false));
                Ok(())
            })
        })
    }

    /// Writes the theme of the slide with its master and its layouts into a file.
    pub(super) fn save_theme(&self) -> bool {
        let kind = kind("Office Theme", &["*.thmx"], &["application/vnd.ms-officetheme"]);
        self.export("Theme", kind, "thmx", |session| {
            let (document, master) = session.read(|editor| (editor.document().clone(), editor.master()));
            document.save_theme(master).map_err(|error| error.to_string())
        })
    }

    /// Asks for a presentation and shows its slides, to take some of them.
    pub(crate) fn browse_for_slides(&self) -> bool {
        self.with_presentation("Reuse Slides", |this, name, document| this.reuse_slides(name, document))
    }

    /// Asks for another version of the presentation, to show what it has changed.
    pub(crate) fn browse_for_version(&self) -> bool {
        self.with_presentation("Compare", |this, name, document| this.compare_with(name, document))
    }

    /// Asks for a file with an outline, and makes a slide of each title in it.
    pub(super) fn browse_for_outline(&self) -> bool {
        self.run_files("Slides from Outline", |this, _, storage| async move {
            let options = FilePickerOpenOptions::new().with_file_type_filter(vec![outlines()]);
            let files = storage.open_file_picker_async(options).await.map_err(|error| error.to_string())?;
            let Some(file) = files.first() else { return Ok(()) };
            let data = read(file).await.map_err(|error| error.to_string())?;
            this.insert_outline(&file.name(), &data)
        })
    }

    pub(super) fn insert_outline(&self, name: &str, data: &[u8]) -> Result<(), String> {
        let outline = Outline::read(data).map_err(|error| error.to_string())?;
        if outline.slides.is_empty() {
            return Err(format!("There is no text in {name}."));
        }
        if let Some(session) = self.session().filter(|_| !self.is_locked()) {
            session.edit(|editor| editor.insert_outline(&outline));
        }
        Ok(())
    }

    /// Saves the titles and the points of the slides as a text with headings.
    pub(super) fn export_outline(&self) -> bool {
        self.export("Outline", kind("Outline", &["*.rtf"], &["application/rtf", "text/rtf"]), "rtf", |session| {
            Ok(session.read(|editor| Outline::of(editor.document())).to_rtf().into_bytes())
        })
    }

    /// Asks for a presentation and does something with it.
    fn with_presentation(&self, title: &'static str, take: fn(&Self, &str, Presentation)) -> bool {
        self.run_files(title, move |this, _, storage| async move {
            let options = FilePickerOpenOptions::new().with_file_type_filter(vec![presentations()]);
            let files = storage.open_file_picker_async(options).await.map_err(|error| error.to_string())?;
            let Some(file) = files.first() else { return Ok(()) };
            let data = read(file).await.map_err(|error| error.to_string())?;
            let name = file.name();
            this.unlock(title, &file.name(), data, move |this, data, _| {
                take(this, &name, Presentation::open(data).map_err(|error| error.to_string())?);
                Ok(())
            })
        })
    }

    /// Saves to the file the presentation is from, or to another one.
    pub(super) fn save_file(&self, elsewhere: bool) -> bool {
        self.save_then(elsewhere, || {})
    }

    /// Saves, and does something when it is saved.
    pub(super) fn save_then(&self, elsewhere: bool, then: impl FnOnce() + 'static) -> bool {
        if self.storage().is_none() {
            return false;
        }
        self.ask_macros("PresentationBeforeSave", move |this| {
            this.save_now(elsewhere, then);
        });
        true
    }

    fn save_now(&self, elsewhere: bool, then: impl FnOnce() + 'static) -> bool {
        self.run_files("Save", move |this, session, storage| async move {
            let document = session.document();
            let save = |kind, has_macros, is_strict| {
                let mut document = document.clone();
                document.set_strict(is_strict);
                document.save_as(kind, has_macros).map_err(|error| error.to_string())
            };
            // A template stays one: what was made from it is saved as a presentation.
            let own = session.path().filter(|_| !elsewhere).and_then(|path| {
                let (kind, has_macros) = FileKind::of_extension(&extension_of(path.to_str()?))?;
                (kind != FileKind::Template && (has_macros || !document.has_macros()))
                    .then_some((path, kind, has_macros))
            });
            if let Some((path, kind, has_macros)) = own {
                write_path(&path, &save(kind, has_macros, session.is_strict())?).map_err(|error| error.to_string())?;
                session.saved_to(Some(&path));
                this.tell_macros("PresentationSave");
                then();
                return Ok(());
            }
            let name = session.path().and_then(|path| Some(path.file_stem()?.to_string_lossy().into_owned()));
            let name = name.or_else(|| session.read(|editor| editor.document().slides().next()?.title()));
            let mut kinds: Vec<_> = SAVED_KINDS.to_vec();
            // The kind that keeps everything comes first.
            if document.has_macros() {
                kinds.rotate_right(MACRO_KINDS);
            } else if session.is_strict() {
                kinds.sort_by_key(|kind| *kind != STRICT_KIND);
            }
            let extension = kinds[0].1;
            let choices =
                kinds.iter().map(|(name, extension)| kind(name, &[&format!("*.{extension}")], &[PRESENTATION]));
            let mut options = FilePickerSaveOptions::new()
                .with_default_extension(extension)
                .with_file_type_choices(choices.collect());
            options.set_suggested_file_name(Some(format!("{}.{extension}", file_name(&name.unwrap_or_default()))));
            let picked = storage.save_file_picker_with_result_async(options).await;
            let picked = picked.map_err(|error| error.to_string())?;
            let Some(file) = picked.file else { return Ok(()) };
            let chosen = picked.selected_file_type.as_ref().map(|chosen| chosen.name());
            let (kind, has_macros, is_strict) = form_of(&file.name(), chosen, session.is_strict());
            write(&file, save(kind, has_macros, is_strict)?).await?;
            session.set_strict(is_strict);
            session.saved_to(path_of(&file).as_deref());
            this.tell_macros("PresentationSave");
            then();
            Ok(())
        })
    }

    /// Asks for a file, and makes an animated picture or a video of the show while the editor shows how
    /// far it is.
    pub(super) fn export_film(&self, title: &'static str, options: FilmExport) -> bool {
        let kind = match options.format {
            FilmFormat::Gif => kind("Animated GIF Picture", &["*.gif"], &["image/gif"]),
            FilmFormat::Avi => kind("AVI Video", &["*.avi"], &["video/x-msvideo"]),
        };
        self.run_files(title, move |this, session, storage| async move {
            let options_of_file = save_options(&session, "Presentation", kind, options.format.extension());
            let file = storage.save_file_picker_async(options_of_file).await.map_err(|error| error.to_string())?;
            let Some(file) = file else { return Ok(()) };
            let Some(data) = this.make_film(title, &session, options).await? else { return Ok(()) };
            write(&file, data).await
        })
    }

    /// Makes a film frame by frame. `None` when the user does not want it any more.
    pub(crate) async fn make_film(
        &self,
        title: &str,
        session: &Rc<PresentationSession>,
        options: FilmExport,
    ) -> Result<Option<Vec<u8>>, String> {
        let mut writer =
            FilmWriter::with_decoder(session, options, self.sound_decoder()).map_err(|error| error.to_string())?;
        let progress = self.show_progress(title);
        loop {
            progress.set(writer.progress());
            // What the user does comes first, so that the work can be stopped.
            Dispatcher::yield_now().await;
            if !self.is_wanted(&progress) {
                return Ok(None);
            }
            match writer.step() {
                Ok(true) => {}
                Ok(false) => break,
                Err(error) => {
                    self.end_progress(&progress);
                    return Err(error.to_string());
                }
            }
        }
        self.end_progress(&progress);
        writer.finish().map(Some).map_err(|error| error.to_string())
    }

    /// Asks for a file and writes what `make` gives into it.
    fn export(
        &self,
        name: &'static str,
        kind: Rc<FilePickerFileType>,
        extension: &'static str,
        make: impl FnOnce(&Rc<PresentationSession>) -> Result<Vec<u8>, String> + 'static,
    ) -> bool {
        self.run_files("Export", move |_, session, storage| async move {
            let options = save_options(&session, name, kind, extension);
            let file = storage.save_file_picker_async(options).await.map_err(|error| error.to_string())?;
            let Some(file) = file else { return Ok(()) };
            let data = make(&session)?;
            write(&file, data).await
        })
    }

    pub(super) fn export_pdf(&self) -> bool {
        let kind = kind("PDF Document", &["*.pdf"], &["application/pdf"]);
        let options = self.print_options();
        let make =
            move |session: &Rc<PresentationSession>| session.pdf(&options, None).map_err(|error| error.to_string());
        self.export("Presentation", kind, "pdf", make)
    }

    pub(super) fn export_selection(&self) -> bool {
        let kind = kind("PNG Picture", &["*.png"], &["image/png"]);
        self.export("Picture", kind, "png", |session| {
            let picture = session.selection_png(ExportOptions::default()).ok_or("nothing is selected")?;
            picture.map_err(|error| error.to_string())
        })
    }

    /// How the presentation is printed, and exported to PDF.
    pub fn print_options(&self) -> PresentationPrintOptions {
        self.print_options.borrow().clone()
    }

    pub fn set_print_options(&self, options: PresentationPrintOptions) {
        *self.print_options.borrow_mut() = options;
    }

    /// Asks for a printer and its settings, with a preview of the pages, and prints. `ticket` is the
    /// paper that is offered first, without one it is what suits the pages.
    pub fn print(&self, ticket: Option<PrintTicket>) -> bool {
        let (Some(top_level), Some(session)) = (TopLevel::get_top_level(Some(self)), self.session()) else {
            return false;
        };
        let (options, this, provider) = (self.print_options(), self.to_ref(), top_level.print_provider());
        let path = session.path();
        let name = path.as_ref().and_then(|path| path.file_stem()).map(|name| name.to_string_lossy().into_owned());
        let name = name.unwrap_or_else(|| "Presentation".to_owned());
        let pages = session.print_pages(options.clone());
        let ticket = ticket.unwrap_or_else(|| options.ticket(&session));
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
            if let PrintJobResult::Failed(error) = provider.print_async(PrintJob::new(name, pages, settings)).await {
                this.tell("Print", &error.to_string());
            }
        });
        true
    }

    /// Writes a picture of each slide into a folder.
    pub(super) fn export_pictures(&self, format: PictureFormat) -> bool {
        self.run_files("Export", move |_, session, storage| async move {
            let options = ferroui_base::platform::storage::FolderPickerOpenOptions::new();
            let folders = storage.open_folder_picker_async(options).await.map_err(|error| error.to_string())?;
            let Some(folder) = folders.first() else { return Ok(()) };
            let options = ExportOptions::default();
            for slide in exported_slides(&session, options) {
                let data = session.slide_picture(slide, format, options).map_err(|error| error.to_string())?;
                let name = format!("Slide{}.{}", slide + 1, format.extension());
                let file = folder.create_file_async(&name).await.map_err(|error| error.to_string())?;
                let Some(file) = file else { return Err(format!("{name} cannot be written")) };
                write(&file, data).await?;
            }
            Ok(())
        })
    }

    /// Asks for pictures and does something with each of them.
    fn with_pictures(
        &self,
        title: &'static str,
        several: bool,
        take: impl Fn(&mut Editor, &Arc<[u8]>, &str) -> bool + 'static,
    ) -> bool {
        self.run_files(title, move |_, session, storage| async move {
            let options =
                FilePickerOpenOptions::new().with_allow_multiple(several).with_file_type_filter(vec![pictures()]);
            let files = storage.open_file_picker_async(options).await.map_err(|error| error.to_string())?;
            for file in &files {
                let data: Arc<[u8]> = read(file).await.map_err(|error| error.to_string())?.into();
                let is_known = session.read(|editor| editor.image_size(&data).is_some());
                if !is_known || !session.edit(|editor| take(editor, &data, &stem_of(file))) {
                    return Err(format!("{} is not a picture that can be shown.", file.name()));
                }
            }
            Ok(())
        })
    }

    pub(super) fn insert_picture_files(&self) -> bool {
        self.with_pictures("Insert Picture", true, |editor, data, name| {
            editor.insert_picture(data, name, None).is_some()
        })
    }

    /// Asks for the pictures of an album, and then how its slides look.
    pub(super) fn choose_album_pictures(&self) -> bool {
        self.run_files("Photo Album", |this, session, storage| async move {
            let options =
                FilePickerOpenOptions::new().with_allow_multiple(true).with_file_type_filter(vec![pictures()]);
            let files = storage.open_file_picker_async(options).await.map_err(|error| error.to_string())?;
            let mut album = Vec::new();
            for file in &files {
                let data: Arc<[u8]> = read(file).await.map_err(|error| error.to_string())?.into();
                if session.read(|editor| editor.image_size(&data).is_none()) {
                    return Err(format!("{} is not a picture that can be shown.", file.name()));
                }
                album.push((data, stem_of(file)));
            }
            if !album.is_empty() {
                this.ask_for_album(album);
            }
            Ok(())
        })
    }

    /// Asks for the picture of the selected node of a SmartArt graphic, when it has a place for one.
    pub(super) fn ask_for_diagram_picture(&self) -> bool {
        let session = self.session().filter(|_| !self.is_locked());
        session.is_some_and(|session| session.read(|editor| editor.can_have_diagram_picture()))
            && self.with_pictures("Insert Picture", false, |editor, data, _| editor.set_diagram_picture(data))
    }

    pub(super) fn change_picture_file(&self) -> bool {
        self.with_pictures("Change Picture", false, |editor, data, _| editor.replace_picture(data))
    }

    /// Fills the selected shapes, or the background when nothing is selected, with a picture of a
    /// file.
    pub fn fill_with_picture_file(&self) -> bool {
        self.with_pictures("Picture Fill", false, |editor, data, _| match editor.selection().is_empty() {
            true => editor.set_background_picture(data, false),
            false => editor.fill_with_picture(data),
        })
    }

    pub(super) fn insert_media_file(&self, is_video: bool) -> bool {
        let title = if is_video { "Insert Video" } else { "Insert Audio" };
        self.run_files(title, move |_, session, storage| async move {
            let filter = match is_video {
                true => kind(
                    "Videos",
                    &["*.mp4", "*.m4v", "*.mov", "*.avi", "*.wmv", "*.mpg", "*.mpeg", "*.webm", "*.mkv"],
                    &["video/*"],
                ),
                false => {
                    let patterns = ["*.mp3", "*.m4a", "*.wav", "*.wma", "*.aac", "*.ogg", "*.flac"];
                    kind("Sounds", &patterns, &["audio/*"])
                }
            };
            let options = FilePickerOpenOptions::new().with_file_type_filter(vec![filter]);
            let files = storage.open_file_picker_async(options).await.map_err(|error| error.to_string())?;
            let Some(file) = files.first() else { return Ok(()) };
            let data: Arc<[u8]> = read(file).await.map_err(|error| error.to_string())?.into();
            let media = crate::export::media_file(data, &extension_of(&file.name()));
            let media = media.ok_or_else(|| format!("{} is not a file of a known kind.", file.name()))?;
            let media = media.map_err(|error| error.to_string())?;
            session.edit(|editor| editor.insert_media(&media, &stem_of(file), None));
            Ok(())
        })
    }

    /// Asks for a sound for a transition or an effect. Other programs only play those in files of this
    /// kind.
    pub(crate) fn choose_sound(&self, take: impl Fn(&mut Editor, SoundChoice) -> bool + 'static) -> bool {
        self.run_files("Add Audio", move |_, session, storage| async move {
            let filter = kind("Sounds", &["*.wav"], &["audio/wav", "audio/x-wav"]);
            let options = FilePickerOpenOptions::new().with_file_type_filter(vec![filter]);
            let files = storage.open_file_picker_async(options).await.map_err(|error| error.to_string())?;
            let Some(file) = files.first() else { return Ok(()) };
            let data = read(file).await.map_err(|error| error.to_string())?;
            if data.get(..4) != Some(b"RIFF") || data.get(8..12) != Some(b"WAVE") {
                return Err(format!("{} is not a WAV file.", file.name()));
            }
            let sound = SoundFile { data: data.into(), name: file.name(), content_type: "audio/wav".to_owned() };
            session.edit(|editor| take(editor, SoundChoice::File(sound)));
            Ok(())
        })
    }

    /// Asks for a file of any kind, and embeds it in the slide or puts it into the selected object.
    pub(super) fn choose_object(&self, is_new_version: bool) -> bool {
        let title = if is_new_version { "Replace Object" } else { "Insert Object" };
        self.run_files(title, move |this, session, storage| async move {
            let files = storage.open_file_picker_async(FilePickerOpenOptions::new()).await;
            let files = files.map_err(|error| error.to_string())?;
            let Some(file) = files.first() else { return Ok(()) };
            let data = read(file).await.map_err(|error| error.to_string())?;
            let object = ObjectFile::new(&file.name(), data);
            let picture = this.object_picture(&object);
            let is_done = session.edit(|editor| match is_new_version {
                true => editor.replace_object(&object, picture.as_ref()),
                false => editor.insert_object(&object, picture.as_ref(), None).is_some(),
            });
            is_done.then_some(()).ok_or_else(|| format!("{} cannot be embedded.", object.name))
        })
    }

    /// Saves the file that is in the selected object.
    pub(super) fn save_object(&self) -> bool {
        self.run_files("Save Object", |_, session, storage| async move {
            let Some(object) = session.read(|editor| editor.object_file()) else {
                return Err("The file of this object is not in the presentation.".to_owned());
            };
            let extension = object.extension();
            let mut options = FilePickerSaveOptions::new();
            if !extension.is_empty() {
                options = options.with_default_extension(extension.as_str());
            }
            options.set_suggested_file_name(Some(object.name.clone()));
            let file = storage.save_file_picker_async(options).await.map_err(|error| error.to_string())?;
            let Some(file) = file else { return Ok(()) };
            write(&file, object.data.to_vec()).await
        })
    }

    /// Follows the link of the selected text or shape.
    pub(super) fn open_link(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let Some((action, _)) = session.read(|editor| editor.link()) else { return false };
        let count = session.read(|editor| editor.document().slide_count());
        let current = session.read(|editor| editor.slide()).unwrap_or(0);
        let slide = match action {
            LinkAction::Open(address) => return open_address(self, &address),
            LinkAction::Slide(slide) => slide,
            LinkAction::Next => current + 1,
            LinkAction::Previous => current.saturating_sub(1),
            LinkAction::First => 0,
            LinkAction::Last => count.saturating_sub(1),
            #[cfg(feature = "macros")]
            LinkAction::Macro(name) => return self.run_macro(&name),
            _ => return false,
        };
        if slide >= count {
            return false;
        }
        session.edit(|editor| editor.select_slides(&[slide], slide));
        true
    }
}

async fn write(file: &Rc<dyn IStorageFile>, data: Vec<u8>) -> Result<(), String> {
    let write = Box::new(move |target: &mut dyn Write| {
        target.write_all(&data)?;
        target.flush()
    });
    file.write_with_async(write).await.map_err(|error| error.to_string())
}

/// How a file of a kind is asked for that is made from the presentation, whose name is offered.
fn save_options(
    session: &PresentationSession,
    name: &str,
    kind: Rc<FilePickerFileType>,
    extension: &str,
) -> FilePickerSaveOptions {
    let path = session.path();
    let stem = path.as_ref().and_then(|path| path.file_stem()).map(|name| name.to_string_lossy().into_owned());
    let mut options = FilePickerSaveOptions::new().with_default_extension(extension).with_file_type_choices(vec![kind]);
    options.set_suggested_file_name(Some(format!("{}.{extension}", stem.unwrap_or_else(|| name.to_owned()))));
    options
}

/// The kind of a file to save by its name and the name of the kind that was chosen for it, whether it can
/// have macros, and whether it has the Strict form.
fn form_of(name: &str, chosen: Option<&str>, was_strict: bool) -> (FileKind, bool, bool) {
    let (kind, has_macros) = FileKind::of_extension(&extension_of(name)).unwrap_or_default();
    // Two kinds have the same extension, and not every system says which one was chosen.
    let is_strict = chosen.map_or(was_strict, |chosen| chosen == STRICT_KIND.0);
    (kind, has_macros, is_strict && !has_macros && kind == FileKind::Presentation)
}

/// A title as the name of a file.
fn file_name(title: &str) -> String {
    let name: String = title
        .chars()
        .map(|letter| if letter.is_alphanumeric() || " -_".contains(letter) { letter } else { ' ' })
        .collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect::<String>();
    if name.is_empty() {
        "Presentation".to_owned()
    } else {
        name
    }
}
