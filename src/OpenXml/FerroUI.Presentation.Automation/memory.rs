//! An application without a window, for programs that only run macros and for tests.

use crate::{
    Appearance, Deck, Host, OpenRequest, PictureRequest, PowerPoint, PrintRequest, SaveRequest, Show, ShowRequest,
    ShowState, VideoRequest, VideoStatus,
};
use ferroui_presentation::edit::Editor;
use ferroui_presentation::model::Presentation;
use ferroui_presentation::render::SlideRenderer;
use ferroui_visualbasic_host::{FileRequest, Macros, Prompt, Question};
use ferroui_visualbasic_runtime::{
    Environment, ErrorInfo, Fault, FrameInfo, NoEnvironment, Outcome, Progress, Request, Value,
};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What macros can use of the world, which the application and its presentations share.
type World = Rc<RefCell<Rc<dyn Environment>>>;

/// The presentations of a program without a window.
pub struct MemoryHost {
    renderer: Rc<SlideRenderer>,
    decks: RefCell<Vec<Rc<MemoryDeck>>>,
    active: Cell<u64>,
    next: Cell<u64>,
    app: RefCell<Option<Weak<crate::powerpoint::State>>>,
    environment: World,
    appearance: RefCell<Appearance>,
}

/// A presentation of [`MemoryHost`].
pub struct MemoryDeck {
    id: u64,
    name: RefCell<String>,
    folder: RefCell<String>,
    editor: RefCell<Editor>,
    macros: Rc<Macros>,
    environment: World,
    is_read_only: bool,
    is_closed: Cell<bool>,
    has_window: bool,
    zoom: Cell<f64>,
    view_type: Cell<i32>,
    show: RefCell<Option<Rc<MemoryShow>>>,
    /// Answers for the questions of macros; without one, OK is the answer.
    answers: RefCell<Vec<Value>>,
    questions: RefCell<Vec<String>>,
    requests: RefCell<Vec<String>>,
    failure: RefCell<Option<FrameInfo>>,
}

impl MemoryHost {
    /// An application that measures texts with a renderer.
    pub fn new(renderer: Rc<SlideRenderer>) -> Self {
        Self {
            renderer,
            decks: RefCell::default(),
            active: Cell::new(0),
            next: Cell::new(1),
            app: RefCell::default(),
            environment: Rc::new(RefCell::new(Rc::new(NoEnvironment))),
            appearance: RefCell::default(),
        }
    }

    /// Sets what macros can use of the world. Presentations are read from its files and written to them.
    pub fn set_environment(&self, environment: Rc<dyn Environment>) {
        *self.environment.borrow_mut() = environment;
    }

    /// Adds a presentation, which is the active one then.
    pub fn add_deck(&self, app: &PowerPoint, name: &str, document: Presentation) -> Rc<MemoryDeck> {
        self.add(app, name, document, &OpenRequest::default())
    }

    fn add(&self, app: &PowerPoint, name: &str, document: Presentation, request: &OpenRequest) -> Rc<MemoryDeck> {
        *self.app.borrow_mut() = Some(Rc::downgrade(&app.0));
        let id = self.next.replace(self.next.get() + 1);
        let deck = Rc::new(MemoryDeck {
            id,
            name: RefCell::new(name.to_owned()),
            folder: RefCell::default(),
            editor: RefCell::new(Editor::new(self.renderer.clone(), document)),
            macros: app.macros_of(id),
            environment: self.environment.clone(),
            is_read_only: request.is_read_only,
            is_closed: Cell::new(false),
            has_window: !request.has_no_window,
            zoom: Cell::new(100.0),
            view_type: Cell::new(9),
            show: RefCell::default(),
            answers: RefCell::default(),
            questions: RefCell::default(),
            requests: RefCell::default(),
            failure: RefCell::default(),
        });
        self.decks.borrow_mut().push(deck.clone());
        if !request.has_no_window {
            self.active.set(id);
        }
        deck
    }

    /// The name of a presentation that has no file yet.
    fn free_name(&self) -> String {
        let is_free = |name: &String| !self.decks.borrow().iter().any(|deck| *deck.name.borrow() == *name);
        (1..).map(|number| format!("Presentation{number}")).find(is_free).unwrap_or_default()
    }

    fn app(&self) -> Result<PowerPoint, String> {
        let app = self.app.borrow().as_ref().and_then(Weak::upgrade);
        app.map(PowerPoint).ok_or_else(|| "The application is closed.".to_owned())
    }

    /// How macros wanted the application to look last.
    pub fn appearance(&self) -> Appearance {
        self.appearance.borrow().clone()
    }

    /// The open presentations.
    pub fn open_decks(&self) -> Vec<Rc<MemoryDeck>> {
        self.decks.borrow().iter().filter(|deck| !deck.is_closed.get()).cloned().collect()
    }
}

impl Host for MemoryHost {
    fn decks(&self) -> Vec<Rc<dyn Deck>> {
        self.open_decks().into_iter().map(|deck| -> Rc<dyn Deck> { deck }).collect()
    }

    fn active_deck(&self) -> Option<Rc<dyn Deck>> {
        let decks = self.decks();
        decks.iter().find(|deck| deck.id() == self.active.get()).or(decks.last()).cloned()
    }

    fn activate(&self, deck: &dyn Deck) {
        self.active.set(deck.id());
    }

    fn create_deck(&self, has_window: bool) -> Result<Rc<dyn Deck>, String> {
        let app = self.app()?;
        let name = self.free_name();
        let mut document = Presentation::new();
        document.delete_slides(&[0]);
        Ok(self.add(&app, &name, document, &OpenRequest { has_no_window: !has_window, ..OpenRequest::default() }))
    }

    fn open_deck(&self, request: &OpenRequest) -> Result<Rc<dyn Deck>, String> {
        let app = self.app()?;
        let environment = self.environment();
        let files = environment.files().ok_or("There are no files here.")?;
        let data = files.read(&request.path).map_err(|fault| fault.to_string())?;
        let document = Presentation::open(data).map_err(|error| error.to_string())?;
        let (folder, name) = parts(&request.path);
        let name = if request.is_untitled { self.free_name() } else { name.to_owned() };
        let deck = self.add(&app, &name, document, request);
        if !request.is_untitled {
            folder.clone_into(&mut deck.folder.borrow_mut());
        }
        Ok(deck)
    }

    fn environment(&self) -> Rc<dyn Environment> {
        self.environment.borrow().clone()
    }

    fn changed(&self, what: &Appearance) {
        self.appearance.borrow_mut().clone_from(what);
    }
}

impl MemoryDeck {
    pub fn macros(&self) -> &Rc<Macros> {
        &self.macros
    }

    /// The editor with the presentation.
    pub fn editor(&self) -> std::cell::RefMut<'_, Editor> {
        self.editor.borrow_mut()
    }

    /// The presentation as it is now.
    pub fn document(&self) -> Presentation {
        self.editor.borrow().document().clone()
    }

    /// Sets the answers for the next questions of macros, such as 6 for a click on Yes.
    pub fn set_answers(&self, answers: Vec<Value>) {
        *self.answers.borrow_mut() = answers;
    }

    /// The texts that macros showed or asked.
    pub fn take_questions(&self) -> Vec<String> {
        self.questions.take()
    }

    /// What macros wanted of the application, such as `print 1-3`, when nothing here can do it.
    pub fn take_requests(&self) -> Vec<String> {
        self.requests.take()
    }

    fn request(&self, text: String) -> Result<(), String> {
        self.requests.borrow_mut().push(text);
        Ok(())
    }

    /// Runs a macro to its end. It is one step for undo.
    pub fn run(&self, app: &PowerPoint, name: &str) -> Result<Value, ErrorInfo> {
        let failed =
            |text: String| ErrorInfo { number: -2_147_467_259, description: text.into(), ..ErrorInfo::default() };
        let parsed = ferroui_visualbasic_host::parse_macro_name(name);
        self.macros.start(&parsed.name, parsed.arguments).map_err(|error| failed(error.to_string()))?;
        let result = self.drive();
        app.finish();
        result
    }

    /// Runs what was started, such as the procedures for events.
    pub fn drive(&self) -> Result<Value, ErrorInfo> {
        loop {
            match self.macros.step(1_000_000) {
                Progress::Finished(value) => return Ok(value),
                Progress::Waiting(request) => self.macros.answer(self.answer(&request)),
                Progress::Yielded | Progress::Paused => {}
                Progress::Failed(error) => {
                    let calls = self.macros.with_machine(|machine| machine.calls()).unwrap_or_default();
                    *self.failure.borrow_mut() = calls.into_iter().next();
                    self.macros.stop();
                    return Err(error);
                }
                Progress::Ended | Progress::Idle => return Ok(Value::Empty),
            }
        }
    }

    /// Where the last error was that no procedure handled.
    pub fn failure(&self) -> Option<FrameInfo> {
        self.failure.borrow().clone()
    }

    fn answer(&self, request: &Request) -> Outcome {
        let next = |text: String| {
            self.questions.borrow_mut().push(text);
            let mut answers = self.answers.borrow_mut();
            (!answers.is_empty()).then(|| answers.remove(0))
        };
        match request {
            Request::Message { text, .. } => Ok(next(text.to_str().to_string()).unwrap_or(Value::Long(1))),
            Request::Input { text, usual, .. } => {
                Ok(next(text.to_str().to_string()).unwrap_or_else(|| Value::String(usual.clone())))
            }
            Request::Host(request) => {
                if let Some(question) = request.downcast_ref::<Question>() {
                    let button = next(question.text.clone()).map_or(Ok(1), |value| value.to_i32())?;
                    return question.finish(button);
                }
                if let Some(prompt) = request.downcast_ref::<Prompt>() {
                    let text = match next(prompt.text.clone()) {
                        Some(value) => value.to_str()?,
                        None => return prompt.finish(None),
                    };
                    return prompt.finish(Some(&text));
                }
                if let Some(files) = request.downcast_ref::<FileRequest>() {
                    let chosen = next(files.title.clone()).map(|value| value.to_str()).transpose()?;
                    return files.finish(chosen.map(|path| vec![path.to_string()]));
                }
                Err(Fault::error(398))
            }
            Request::Form(_) => Err(Fault::error(398)),
            _ => Ok(Value::TRUE),
        }
    }
}

impl Deck for MemoryDeck {
    fn id(&self) -> u64 {
        self.id
    }

    fn name(&self) -> String {
        self.name.borrow().clone()
    }

    fn folder(&self) -> String {
        self.folder.borrow().clone()
    }

    fn is_read_only(&self) -> bool {
        self.is_read_only
    }

    fn has_window(&self) -> bool {
        self.has_window
    }

    fn with(&self, work: &mut dyn FnMut(&mut Editor)) {
        work(&mut self.editor.borrow_mut());
    }

    fn macros(&self) -> Option<Rc<Macros>> {
        Some(self.macros.clone())
    }

    fn save(&self, request: &SaveRequest) -> Result<(), String> {
        let (folder, name) = match &request.path {
            Some(path) => parts(path),
            None if self.is_read_only => return Err(format!("{} is read-only.", self.name())),
            None => (&*self.folder(), &*self.name()),
        };
        if folder.is_empty() {
            return Err("The presentation has no file yet.".into());
        }
        let (folder, name) = (folder.to_owned(), name.to_owned());
        let environment = self.environment.borrow().clone();
        let files = environment.files().ok_or("There are no files here.")?;
        let (kind, with_macros) = request.file_kind(&name).ok_or("This kind of file cannot be written here.")?;
        let data = self.editor.borrow().document().save_as(kind, with_macros).map_err(|error| error.to_string())?;
        let separator = files.separator();
        files.write(&format!("{folder}{separator}{name}"), &data).map_err(|fault| fault.to_string())?;
        if !request.is_copy {
            *self.name.borrow_mut() = name;
            *self.folder.borrow_mut() = folder;
        }
        if !request.is_copy {
            self.editor.borrow_mut().mark_saved();
        }
        Ok(())
    }

    fn close(&self) -> Result<(), String> {
        self.is_closed.set(true);
        Ok(())
    }

    fn export_picture(&self, request: &PictureRequest) -> Result<(), String> {
        self.request(format!("picture {} {}", request.slide + 1, request.path))
    }

    fn export(&self, path: &str, slides: &[usize]) -> Result<(), String> {
        self.request(format!("pdf {path} {}", list(slides)))
    }

    fn create_video(&self, request: &VideoRequest) -> Result<(), String> {
        let VideoRequest { path, height, frames_per_second, seconds, .. } = request;
        self.request(format!("video {path} {height} at {frames_per_second}, {seconds} s"))
    }

    fn video_status(&self) -> VideoStatus {
        let was_there = self.requests.borrow().iter().any(|request| request.starts_with("video "));
        if was_there {
            VideoStatus::Done
        } else {
            VideoStatus::None
        }
    }

    fn print(&self, request: &PrintRequest) -> Result<(), String> {
        self.request(format!("print {} x{} as {}", list(&request.slides), request.copies, request.output))
    }

    fn start_show(&self, request: &ShowRequest) -> Result<(), String> {
        let count = self.editor.borrow().document().slide_count();
        if count == 0 {
            return Err("There are no slides.".into());
        }
        let show = MemoryShow { slide: Cell::new(Some(request.start)), count, ..MemoryShow::default() };
        *self.show.borrow_mut() = Some(Rc::new(show));
        Ok(())
    }

    fn show(&self) -> Option<Rc<dyn Show>> {
        let show = self.show.borrow().clone().filter(|show| !show.is_closed.get())?;
        Some(show)
    }

    fn view_type(&self) -> i32 {
        self.view_type.get()
    }

    fn set_view_type(&self, view: i32) -> Result<(), String> {
        self.view_type.set(view);
        Ok(())
    }

    fn zoom(&self) -> f64 {
        self.zoom.get()
    }

    fn set_zoom(&self, percent: Option<f64>) {
        self.zoom.set(percent.unwrap_or(100.0));
    }

    fn follow(&self, address: &str) -> Result<(), String> {
        self.request(format!("follow {address}"))
    }
}

/// The folder and the name of a path.
fn parts(path: &str) -> (&str, &str) {
    path.rfind(['/', '\\']).map_or(("", path), |at| (&path[..at], &path[at + 1..]))
}

/// Slides as their numbers, such as `1,2`.
fn list(slides: &[usize]) -> String {
    slides.iter().map(|slide| (slide + 1).to_string()).collect::<Vec<_>>().join(",")
}

/// A show that nobody sees. It knows slides, and no animations.
#[derive(Default)]
struct MemoryShow {
    slide: Cell<Option<usize>>,
    before: Cell<Option<usize>>,
    count: usize,
    state: Cell<ShowState>,
    pointer: Cell<i32>,
    is_closed: Cell<bool>,
}

impl MemoryShow {
    fn show(&self, slide: Option<usize>) {
        if let Some(old) = self.slide.replace(slide) {
            self.before.set(Some(old));
        }
        self.state.set(if slide.is_some() { ShowState::Running } else { ShowState::Done });
    }
}

impl Show for MemoryShow {
    fn slide(&self) -> Option<usize> {
        self.slide.get()
    }

    fn position(&self) -> usize {
        self.slide.get().map_or(self.count + 1, |slide| slide + 1)
    }

    fn next(&self) {
        match self.slide.get() {
            Some(slide) if slide + 1 < self.count => self.show(Some(slide + 1)),
            Some(_) => self.show(None),
            None => self.exit(),
        }
    }

    fn previous(&self) {
        self.show(Some(self.slide.get().unwrap_or(self.count).saturating_sub(1)));
    }

    fn first(&self) {
        self.show(Some(0));
    }

    fn last(&self) {
        self.show(Some(self.count - 1));
    }

    fn go_to(&self, slide: usize, _resets: bool) {
        self.show(Some(slide));
    }

    fn exit(&self) {
        self.is_closed.set(true);
    }

    fn state(&self) -> ShowState {
        self.state.get()
    }

    fn set_state(&self, state: ShowState) {
        self.state.set(state);
    }

    fn last_viewed(&self) -> Option<usize> {
        self.before.get()
    }

    fn pointer(&self) -> i32 {
        self.pointer.get()
    }

    fn set_pointer(&self, pointer: i32) {
        self.pointer.set(pointer);
    }
}
