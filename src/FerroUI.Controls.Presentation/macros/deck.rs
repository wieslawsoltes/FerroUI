//! An open presentation, as macros see it.

use super::host::{text_of, CLOSED};
use super::show::RunningShow;
use super::PresentationMacros;
use crate::commands::EditorCommand;
use crate::editor::{EditorView, PresentationEditor};
use crate::export::{shapes_picture, ExportOptions, PictureFormat};
use crate::film::{FilmExport, FilmFormat};
use crate::print::{PresentationPrintOptions, PrintLayout};
use crate::session::PresentationSession;
use crate::util::open_address;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::TopLevel;
use ferroui_controls_visualbasic::{MacroBar, MacroSecurity};
use ferroui_presentation::edit::{Editor, Selection};
use ferroui_presentation::model::SheetRef;
use ferroui_presentation_automation::{
    Deck, PictureRequest, PrintRequest, SaveRequest, ShapePictureRequest, Show, ShowRequest, VideoRequest, VideoStatus,
};
use ferroui_printing::{Collation, PrintJob, PrintJobResult, PrintSettings, TopLevelPrintExtensions as _};
use ferroui_visualbasic_host::Macros;
use ferroui_visualbasic_project::VisualBasicProject;
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// The numbers of `PpViewType`.
mod view {
    pub const SLIDE: i32 = 1;
    pub const SLIDE_MASTER: i32 = 2;
    pub const NOTES_PAGE: i32 = 3;
    pub const HANDOUT_MASTER: i32 = 4;
    pub const NOTES_MASTER: i32 = 5;
    pub const OUTLINE: i32 = 6;
    pub const SORTER: i32 = 7;
    pub const TITLE_MASTER: i32 = 8;
    pub const NORMAL: i32 = 9;
    pub const THUMBNAILS: i32 = 11;
    pub const MASTER_THUMBNAILS: i32 = 12;
}

const NO_WINDOW: &str = "The presentation has no window.";

/// A presentation in an editor, or one without a window.
pub(super) struct OpenDeck {
    pub id: u64,
    /// Its name as long as it has no file.
    pub name: String,
    pub editor: Option<WeakRef<PresentationEditor>>,
    pub session: Rc<PresentationSession>,
    pub macros: Rc<Macros>,
    pub bar: MacroBar,
    pub is_read_only: Cell<bool>,
    /// The macros run only when the user says so.
    pub is_blocked: Cell<bool>,
    /// A macro closes it.
    pub is_closing: Cell<bool>,
    /// The macros will get to know that something else is selected.
    pub is_selecting: Cell<bool>,
    /// Why the macros of the file cannot be read or written.
    problem: RefCell<Option<String>>,
    /// The macros as the file has them, and the number of the project that they are of.
    written: RefCell<Option<Arc<[u8]>>>,
    revision: Cell<u64>,
    /// The identifiers of the slides that the macros know.
    slides: RefCell<Vec<u32>>,
    video: Rc<Cell<VideoStatus>>,
    of: Weak<PresentationMacros>,
}

impl OpenDeck {
    pub fn new(
        of: &Rc<PresentationMacros>,
        (id, name): (u64, String),
        editor: Option<&Ref<PresentationEditor>>,
        session: &Rc<PresentationSession>,
        is_read_only: bool,
    ) -> Self {
        let bar = MacroBar::new();
        if let Some(editor) = editor {
            editor.add_bar(bar.control());
        }
        Self {
            id,
            name,
            editor: editor.map(|editor| editor.downgrade()),
            session: session.clone(),
            macros: of.powerpoint().macros_of(id),
            bar,
            is_read_only: Cell::new(is_read_only),
            is_blocked: Cell::default(),
            is_closing: Cell::default(),
            is_selecting: Cell::default(),
            problem: RefCell::default(),
            written: RefCell::default(),
            revision: Cell::new(0),
            slides: RefCell::new(session.read(slide_ids)),
            video: Rc::default(),
            of: Rc::downgrade(of),
        }
    }

    /// Takes the macros of the file, and decides whether they run.
    pub fn admit(self: &Rc<Self>, of: &PresentationMacros) {
        let data = self.session.read(|editor| editor.document().macros());
        let (project, problem) = match data.as_ref().map(|data| VisualBasicProject::from_binary(data)) {
            Some(Ok(project)) => (Some(project), None),
            // The file keeps what cannot be read here.
            Some(Err(error)) => (None, Some(error.to_string())),
            None => (None, None),
        };
        self.macros.set_enabled(false);
        self.macros.set_project(project);
        *self.written.borrow_mut() = data;
        *self.problem.borrow_mut() = problem;
        let is_trusted = || self.session.path().is_some_and(|path| of.application.is_trusted(&path));
        let runs = !self.macros.has_code() || of.security() == MacroSecurity::Enabled || is_trusted();
        self.macros.set_enabled(runs);
        self.is_blocked.set(!runs);
        self.revision.set(self.macros.revision());
        let own = Rc::downgrade(self);
        self.session.set_completion(Some(Rc::new(move |editor: &mut Editor| {
            if let Some(this) = own.upgrade() {
                this.complete(editor);
            }
        })));
        self.show_bar(of);
    }

    /// Shows above the slide what the macros wait for.
    pub fn show_bar(self: &Rc<Self>, of: &PresentationMacros) {
        let problem = self.problem.borrow().clone();
        if let Some(problem) = problem {
            let text = format!("The macros of this presentation can't be read: {problem} They stay in the file.");
            self.bar.show("MACROS", &text, "", || {});
        } else if self.is_blocked.get() && of.security() != MacroSecurity::Disabled {
            let own = Rc::downgrade(self);
            self.bar.show("SECURITY WARNING", "Macros have been disabled.", "Enable Content", move || {
                let Some(this) = own.upgrade() else { return };
                if let Some((of, editor)) = this.of.upgrade().zip(this.editor()) {
                    of.enable_content(&editor);
                }
            });
        } else {
            self.bar.hide();
        }
    }

    /// Whether the macros of the file cannot be read.
    #[cfg(feature = "visual-basic-editor")]
    pub fn has_problem(&self) -> bool {
        self.problem.borrow().is_some()
    }

    /// Lets the presentation have a project, as the editor for Visual Basic shows it. That does not change the
    /// file.
    #[cfg(feature = "visual-basic-editor")]
    pub fn make_project(&self) {
        if self.macros.project().is_some() || self.has_problem() {
            return;
        }
        let mut project = VisualBasicProject::new("VBAProject");
        project.add_references("PowerPoint");
        self.macros.set_project(Some(project));
        self.revision.set(self.macros.revision());
    }

    /// Looks whether the macros are still those of the file.
    pub fn note_project(&self) {
        if self.macros.revision() != self.revision.get() && !self.is_closing.get() {
            self.session.edit(|editor| editor.mark_changed());
        }
    }

    /// Gives the presentation that is saved the macros as they are now. Those that nobody changed stay as
    /// they were.
    fn complete(&self, editor: &mut Editor) {
        let revision = self.macros.revision();
        if revision != self.revision.get() {
            let data = match &*self.macros.project() {
                Some(project) if project.has_code() || self.written.borrow().is_some() => Some(project.to_binary()),
                _ => None,
            };
            match data.transpose() {
                Ok(data) => *self.written.borrow_mut() = data.map(Into::into),
                // The file keeps the macros that it had.
                Err(error) => *self.problem.borrow_mut() = Some(error.to_string()),
            }
            self.revision.set(revision);
        }
        editor.set_macros(self.written.borrow().clone());
    }

    /// The slides from 0 that came since this was asked for last.
    pub fn new_slides(&self) -> Vec<usize> {
        let now = self.session.read(slide_ids);
        let before = self.slides.replace(now.clone());
        (0..now.len()).filter(|slide| !before.contains(&now[*slide])).collect()
    }

    pub fn editor(&self) -> Option<Ref<PresentationEditor>> {
        self.editor.as_ref()?.upgrade()
    }

    fn window(&self) -> Result<Ref<PresentationEditor>, String> {
        self.editor().ok_or_else(|| NO_WINDOW.to_owned())
    }

    /// Writes a file with the files that macros have.
    fn write(&self, path: &str, data: &[u8]) -> Result<(), String> {
        let of = self.of.upgrade().ok_or(CLOSED)?;
        of.files()?.write(&of.path_of(path).to_string_lossy(), data).map_err(|fault| text_of(&fault))
    }

    fn execute(&self, command: EditorCommand) -> Result<(), String> {
        match self.window()?.execute(command) {
            true => Ok(()),
            false => Err("This view is not possible now.".into()),
        }
    }

    /// Writes the presentation as something else than a file with slides.
    fn save_other(&self, path: &str, format: Option<i32>) -> Result<(), String> {
        let extension = Path::new(path).extension().map(|own| own.to_string_lossy().to_lowercase()).unwrap_or_default();
        let pictures = match (format, &*extension) {
            (Some(32), _) | (None, "pdf") => return self.export(path, &self.slides()),
            (Some(17), _) | (None, "jpg" | "jpeg") => PictureFormat::Jpeg,
            (Some(18), _) | (None, "png") => PictureFormat::Png,
            (Some(16), _) | (None, "gif") => PictureFormat::Gif,
            (Some(19), _) | (None, "bmp") => PictureFormat::Bmp,
            _ => return Err("This kind of file cannot be written here.".into()),
        };
        // Each slide is a picture in a folder with the name of the file.
        let of = self.of.upgrade().ok_or(CLOSED)?;
        let files = of.files()?;
        let folder = of.path_of(path).with_extension("").to_string_lossy().into_owned();
        if files.info(&folder).is_err() {
            files.create_folder(&folder).map_err(|fault| text_of(&fault))?;
        }
        for slide in self.slides() {
            let picture = self.session.slide_picture(slide, pictures, ExportOptions { scale: 1.0, with_hidden: true });
            let name =
                format!("{folder}{}Slide{}.{}", files.separator(), slide + 1, pictures.extension().to_uppercase());
            self.write(&name, &picture.map_err(|error| error.to_string())?)?;
        }
        Ok(())
    }

    fn slides(&self) -> Vec<usize> {
        (0..self.session.read(|editor| editor.document().slide_count())).collect()
    }
}

/// The identifiers of the slides, which stay the same when they are moved.
fn slide_ids(editor: &Editor) -> Vec<u32> {
    let document = editor.document();
    (0..document.slide_count()).filter_map(|slide| document.slide_id(slide)).collect()
}

/// How many pixels of a picture there are for each unit, for a picture with a width.
fn scale_for(size: Option<(u32, u32)>, width: f64, usual: f64) -> f64 {
    size.map_or(usual, |(wanted, _)| f64::from(wanted.max(1)) / width.max(1.0))
}

fn format_of(filter: &str, path: &str) -> Result<PictureFormat, String> {
    let extension = || path.rsplit_once('.').map_or("", |(_, extension)| extension);
    let name = if filter.is_empty() { extension() } else { filter };
    PictureFormat::of_extension(name).ok_or_else(|| format!("Pictures of the kind {name} cannot be written here."))
}

impl Deck for OpenDeck {
    fn id(&self) -> u64 {
        self.id
    }

    fn name(&self) -> String {
        let path = self.session.path();
        let name = path.as_ref().and_then(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned());
        name.unwrap_or_else(|| self.name.clone())
    }

    fn folder(&self) -> String {
        let path = self.session.path();
        path.as_ref().and_then(|path| path.parent()).map(|path| path.to_string_lossy().into_owned()).unwrap_or_default()
    }

    fn is_read_only(&self) -> bool {
        self.is_read_only.get()
    }

    fn has_window(&self) -> bool {
        self.editor.is_some()
    }

    fn with(&self, work: &mut dyn FnMut(&mut Editor)) {
        self.session.edit_held(|editor| work(editor));
    }

    fn macros(&self) -> Option<Rc<Macros>> {
        Some(self.macros.clone())
    }

    fn save(&self, request: &SaveRequest) -> Result<(), String> {
        let own = self.session.path();
        let path = match &request.path {
            Some(path) => path.clone(),
            None if self.is_read_only.get() => return Err(format!("{} is read-only.", self.name())),
            None => own.ok_or("The presentation has no file yet.")?.to_string_lossy().into_owned(),
        };
        let Some((kind, has_macros)) = request.file_kind(&path) else { return self.save_other(&path, request.format) };
        let data = self.session.document().save_as(kind, has_macros).map_err(|error| error.to_string())?;
        self.write(&path, &data)?;
        if !request.is_copy {
            let path = self.of.upgrade().map_or_else(|| path.clone().into(), |of| of.path_of(&path));
            self.session.saved_to(Some(&path));
        }
        Ok(())
    }

    fn close(&self) -> Result<(), String> {
        let of = self.of.upgrade().ok_or(CLOSED)?;
        of.close(self.id);
        Ok(())
    }

    fn export_picture(&self, request: &PictureRequest) -> Result<(), String> {
        let format = format_of(&request.filter, &request.path)?;
        let width = self.session.read(|editor| editor.document().slide_size().0);
        let scale = scale_for(request.size, ferroui_openxml::units::emu_to_pixels(width), 1.0);
        let options = ExportOptions { scale, with_hidden: true };
        let data = self.session.slide_picture(request.slide, format, options).map_err(|error| error.to_string())?;
        self.write(&request.path, &data)
    }

    fn export_shape(&self, request: &ShapePictureRequest) -> Result<(), String> {
        let format = format_of(&request.filter, &request.path)?;
        let sheet = self.session.laid_at(request.sheet).ok_or("There is no such slide.")?;
        let shape = sheet.shape(request.shape).ok_or("There is no such shape.")?;
        let scale = |width: f64| scale_for(request.size, width, 1.0);
        let drawn = shapes_picture(&self.session.renderer(), std::slice::from_ref(shape), format, scale);
        let (data, _) = drawn.ok_or("The shape has no size.")?.map_err(|error| error.to_string())?;
        self.write(&request.path, &data)
    }

    fn open_object(&self, slide: usize, shape: u32) -> Result<(), String> {
        let editor = self.window()?;
        self.session.edit(|own| {
            own.select_slides(&[slide], slide);
            own.select(Selection { shapes: vec![shape], ..Selection::default() });
        });
        match editor.execute(EditorCommand::EditObject) {
            true => Ok(()),
            false => Err("This object cannot be opened here.".into()),
        }
    }

    fn export(&self, path: &str, slides: &[usize]) -> Result<(), String> {
        let options = PresentationPrintOptions {
            slides: Some(slides.to_vec()),
            with_hidden: true,
            ..PresentationPrintOptions::default()
        };
        let data = self.session.pdf(&options, None).map_err(|error| error.to_string())?;
        self.write(path, &data)
    }

    fn create_video(&self, request: &VideoRequest) -> Result<(), String> {
        let editor = self.window()?;
        let extension = request.path.rsplit_once('.').map(|(_, extension)| extension.to_lowercase());
        let format = match extension.as_deref() {
            Some("gif") => FilmFormat::Gif,
            Some("avi") => FilmFormat::Avi,
            _ => return Err("Only AVI videos and animated GIF pictures can be written here.".into()),
        };
        let mut options = FilmExport::new(format);
        options.height = request.height;
        options.film.slide_time = request.seconds * 1_000.0;
        options.film.frame_rate = f64::from(request.frames_per_second.max(1));
        options.film.uses_timings = request.uses_timings;
        let (session, of, path) = (self.session.clone(), self.of.clone(), request.path.clone());
        let status = self.video.clone();
        status.set(VideoStatus::InProgress);
        Dispatcher::ui_thread().spawn_local(async move {
            let made = editor.make_film("Create a Video", &session, options).await;
            let is_written = match (made, of.upgrade()) {
                (Ok(Some(data)), Some(of)) => {
                    of.files().is_ok_and(|files| files.write(&of.path_of(&path).to_string_lossy(), &data).is_ok())
                }
                _ => false,
            };
            status.set(if is_written { VideoStatus::Done } else { VideoStatus::Failed });
        });
        Ok(())
    }

    fn video_status(&self) -> VideoStatus {
        self.video.get()
    }

    fn print(&self, request: &PrintRequest) -> Result<(), String> {
        let layout = match request.output {
            2 => PrintLayout::Handouts(2),
            3 => PrintLayout::Handouts(3),
            4 => PrintLayout::Handouts(6),
            5 => PrintLayout::NotesPages,
            6 => PrintLayout::Outline,
            8 => PrintLayout::Handouts(4),
            9 => PrintLayout::Handouts(9),
            10 => PrintLayout::Handouts(1),
            _ => PrintLayout::Slides,
        };
        let options = PresentationPrintOptions {
            slides: Some(request.slides.clone()),
            with_hidden: true,
            ..PresentationPrintOptions::new(layout)
        };
        if let Some(path) = &request.path {
            let data = self.session.pdf(&options, None).map_err(|error| error.to_string())?;
            return self.write(path, &data);
        }
        let editor = self.window()?;
        let top_level = TopLevel::get_top_level(Some(&*editor)).ok_or(NO_WINDOW)?;
        let provider = top_level.print_provider();
        let collation = if request.is_collated { Collation::Collated } else { Collation::Uncollated };
        let mut ticket = options.ticket(&self.session).with_copy_count(request.copies);
        ticket.collation = collation;
        let job = PrintJob::new(self.name(), self.session.print_pages(options), PrintSettings::new(None, ticket));
        Dispatcher::ui_thread().spawn_local(async move {
            if let PrintJobResult::Failed(error) = provider.print_async(job).await {
                editor.tell("Print", &error.to_string());
            }
        });
        Ok(())
    }

    fn start_show(&self, request: &ShowRequest) -> Result<(), String> {
        match self.window()?.start_show_from(request.start) {
            true => Ok(()),
            false => Err("The show cannot start.".into()),
        }
    }

    fn show(&self) -> Option<Rc<dyn Show>> {
        self.of.upgrade().filter(|of| of.is_shown(self.id))?;
        Some(Rc::new(RunningShow(self.editor()?.show()?)))
    }

    fn view_type(&self) -> i32 {
        let Some(editor) = self.editor() else { return view::NORMAL };
        match self.session.read(|editor| editor.view()) {
            SheetRef::Notes(_) => view::NOTES_PAGE,
            SheetRef::NotesMaster => view::NOTES_MASTER,
            SheetRef::HandoutMaster => view::HANDOUT_MASTER,
            SheetRef::Slide(_) => match editor.view() {
                EditorView::Normal => view::NORMAL,
                EditorView::Outline => view::OUTLINE,
                EditorView::Sorter => view::SORTER,
            },
            _ => view::SLIDE_MASTER,
        }
    }

    fn set_view_type(&self, view: i32) -> Result<(), String> {
        self.execute(match view {
            view::SLIDE | view::NORMAL | view::THUMBNAILS => EditorCommand::NormalView,
            view::SLIDE_MASTER | view::TITLE_MASTER | view::MASTER_THUMBNAILS => EditorCommand::MasterView,
            view::NOTES_PAGE => EditorCommand::NotesPageView,
            view::HANDOUT_MASTER => EditorCommand::HandoutMasterView,
            view::NOTES_MASTER => EditorCommand::NotesMasterView,
            view::OUTLINE => EditorCommand::OutlineView,
            view::SORTER => EditorCommand::SorterView,
            _ => return Err("There is no such view.".into()),
        })
    }

    fn zoom(&self) -> f64 {
        self.editor().map_or(100.0, |editor| editor.slide_editor().zoom_factor() * 100.0)
    }

    fn set_zoom(&self, percent: Option<f64>) {
        let Some(editor) = self.editor() else { return };
        let editor = editor.slide_editor();
        editor.set_is_zoom_to_fit(percent.is_none());
        if let Some(percent) = percent {
            editor.set_zoom_factor(percent / 100.0);
        }
    }

    fn follow(&self, address: &str) -> Result<(), String> {
        match open_address(&*self.window()?, address) {
            true => Ok(()),
            false => Err(format!("{address} cannot be opened.")),
        }
    }
}
