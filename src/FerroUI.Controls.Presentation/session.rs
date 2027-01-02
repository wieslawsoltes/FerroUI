//! The presentation that is edited, shared by all controls that show a part of it.

use crate::canvas::TakeColor;
use crate::spelling::Spelling;
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::utilities::HandlerList;
use ferroui_document_text::TextContext;
use ferroui_presentation::edit::{Clip, CopiedEffects, CopiedFormat, CorrectOptions, Editor, Selection, SnapOptions};
use ferroui_presentation::model::{Presentation, SheetRef};
use ferroui_presentation::render::{LaidSheet, SheetColors, SlideRenderer, SlideTime};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

/// What is different after an edit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionChange {
    /// The document: a slide, a layout, a comment or anything else that is saved.
    pub document: bool,
    /// The sheet that is edited.
    pub view: bool,
    /// What is selected on the sheet.
    pub selection: bool,
    /// The slides that are selected in the list of slides.
    pub slides: bool,
    /// An option of the session, or whether there is something to save.
    pub options: bool,
    /// The whole document was replaced by another one.
    pub reset: bool,
    /// More is known about the spelling of the texts.
    pub spelling: bool,
}

impl SessionChange {
    pub fn is_any(self) -> bool {
        self != Self::default()
    }
}

/// How the sheet is shown while it is edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewOptions {
    pub shows_grid: bool,
    pub shows_guides: bool,
    pub shows_rulers: bool,
    /// Whether the marks of comments are shown.
    pub shows_comments: bool,
    /// Whether wrong words are looked for and marked, if the application has a
    /// [spell checker](ferroui_base::platform::register_spell_checker).
    pub checks_spelling: bool,
    /// Whether the sheet is shown as it is printed without colors.
    pub colors: SheetColors,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            shows_grid: false,
            shows_guides: false,
            shows_rulers: false,
            shows_comments: true,
            checks_spelling: true,
            colors: SheetColors::Own,
        }
    }
}

/// The state before some edits that nothing was told of yet.
struct Before {
    version: u64,
    zooms: u64,
    view: SheetRef,
    is_modified: bool,
    selection: Selection,
    slides: Vec<usize>,
}

impl Before {
    fn of(editor: &Editor) -> Self {
        Self {
            version: editor.version(),
            zooms: editor.zooms_version(),
            view: editor.view(),
            is_modified: editor.is_modified(),
            selection: editor.selection().clone(),
            slides: editor.selected_slides().to_vec(),
        }
    }

    fn change_to(&self, editor: &Editor) -> SessionChange {
        SessionChange {
            document: editor.version() != self.version || editor.zooms_version() != self.zooms,
            view: editor.view() != self.view,
            selection: *editor.selection() != self.selection,
            slides: editor.selected_slides() != self.slides,
            options: editor.is_modified() != self.is_modified,
            reset: false,
            spelling: false,
        }
    }
}

/// Puts what is kept beside a presentation into it.
type Completion = Rc<dyn Fn(&mut Editor)>;

/// An editor of a presentation with what its controls share: the clipboard, the copied format and
/// the options. All controls of one window hold the same session.
pub struct PresentationSession {
    editor: RefCell<Editor>,
    handlers: Rc<HandlerList<dyn Fn(SessionChange)>>,
    clip: RefCell<Option<Rc<Clip>>>,
    format: RefCell<Option<Rc<CopiedFormat>>>,
    effects: RefCell<Option<Rc<CopiedEffects>>>,
    correct: Cell<CorrectOptions>,
    snap: Cell<SnapOptions>,
    view: Cell<ViewOptions>,
    path: RefCell<Option<PathBuf>>,
    /// Whether the file has the Strict form of the format. It is kept beside the history: undo does not
    /// change what was saved.
    is_strict: Cell<bool>,
    author: RefCell<(String, String)>,
    /// Something is shown as it would be, and is taken back before the next edit.
    is_previewing: Cell<bool>,
    color_picker: RefCell<Option<TakeColor>>,
    spelling: Spelling,
    /// What was there before the edits that are told of together.
    held: RefCell<Option<Before>>,
    completion: RefCell<Option<Completion>>,
    weak: Weak<Self>,
}

impl PresentationSession {
    /// A session with a document. It needs the services of the application: fonts, text shaping and
    /// the render interface.
    pub fn new(document: Presentation) -> Rc<Self> {
        let renderer = SlideRenderer::new(ferroui_base::platform::render_interface(), TextContext::new());
        Self::with_renderer(Rc::new(renderer), document)
    }

    /// A session with a renderer that was made for it, such as one that draws charts of its own.
    pub fn with_renderer(renderer: Rc<SlideRenderer>, document: Presentation) -> Rc<Self> {
        renderer.images().add_vector_reader(ferroui_controls_office::svg_reader());
        let is_strict = Cell::new(document.is_strict());
        let mut editor = Editor::new(renderer, document);
        editor.set_now(Some(now()));
        Rc::new_cyclic(|weak| Self {
            is_strict,
            editor: RefCell::new(editor),
            handlers: Rc::new(HandlerList::new()),
            clip: RefCell::default(),
            format: RefCell::default(),
            effects: RefCell::default(),
            correct: Cell::new(CorrectOptions::default()),
            snap: Cell::new(SnapOptions::default()),
            view: Cell::default(),
            path: RefCell::default(),
            author: RefCell::new(("Author".to_owned(), "A".to_owned())),
            is_previewing: Cell::new(false),
            color_picker: RefCell::default(),
            spelling: Spelling::default(),
            held: RefCell::default(),
            completion: RefCell::default(),
            weak: Weak::clone(weak),
        })
    }

    /// Reads something of the editor.
    pub fn read<T>(&self, read: impl FnOnce(&Editor) -> T) -> T {
        read(&self.editor.borrow())
    }

    /// Changes something, and tells every control what is different after it.
    pub fn edit<T>(&self, edit: impl FnOnce(&mut Editor) -> T) -> T {
        let was_previewing = self.is_previewing.take();
        self.change(|editor| {
            if was_previewing {
                editor.cancel_gesture();
            }
            edit(editor)
        })
    }

    /// Shows what an edit would do, for a palette while the pointer is over it. `None` takes it
    /// back, and so does the next edit. It is not in the history.
    pub fn preview(&self, edit: Option<&dyn Fn(&mut Editor)>) {
        match edit {
            Some(edit) => {
                if !self.is_previewing.get() && self.read(|editor| editor.is_in_gesture()) {
                    // Something is being dragged.
                    return;
                }
                self.is_previewing.set(true);
                self.change(|editor| {
                    editor.begin_gesture();
                    editor.update_gesture(|editor| edit(editor));
                });
            }
            None if self.is_previewing.take() => self.change(|editor| editor.cancel_gesture()),
            None => {}
        }
    }

    fn change<T>(&self, edit: impl FnOnce(&mut Editor) -> T) -> T {
        let (result, change) = {
            let mut editor = self.editor.borrow_mut();
            let before = self.held.take().unwrap_or_else(|| Before::of(&editor));
            let result = edit(&mut editor);
            (result, before.change_to(&editor))
        };
        if change.is_any() {
            self.raise(change);
        }
        result
    }

    /// Changes something, and tells of it with the next edits together: soon, or when
    /// [`tell_held`](Self::tell_held) is called. A program that makes many small edits is fast with it.
    pub fn edit_held<T>(&self, edit: impl FnOnce(&mut Editor) -> T) -> T {
        self.preview(None);
        let mut editor = self.editor.borrow_mut();
        if self.held.borrow().is_none() {
            *self.held.borrow_mut() = Some(Before::of(&editor));
            let weak = self.downgrade();
            let tell = move || {
                if let Some(this) = weak.upgrade() {
                    this.tell_held();
                }
            };
            Dispatcher::ui_thread().post_local(tell, DispatcherPriority::RENDER);
        }
        edit(&mut editor)
    }

    /// Tells every control of the edits that were held.
    pub fn tell_held(&self) {
        if self.held.borrow().is_some() {
            self.change(|_| {});
        }
    }

    /// Calls a handler after every change, until the subscription is dropped.
    pub fn changed(&self, handler: impl Fn(SessionChange) + 'static) -> Subscription {
        let handlers = Rc::clone(&self.handlers);
        let token = handlers.add(Rc::new(handler));
        let disposable: Rc<dyn IDisposable> = Disposable::create(move || {
            handlers.remove(token);
        });
        disposable.into()
    }

    pub(crate) fn spelling(&self) -> &Spelling {
        &self.spelling
    }

    pub(crate) fn downgrade(&self) -> Weak<Self> {
        Weak::clone(&self.weak)
    }

    pub(crate) fn raise(&self, change: SessionChange) {
        self.spelling_changed(change);
        for (_, handler) in self.handlers.snapshot().iter() {
            handler(change);
        }
    }

    pub(crate) fn color_picker(&self) -> &RefCell<Option<TakeColor>> {
        &self.color_picker
    }

    pub(crate) fn raise_options(&self) {
        self.raise(SessionChange { options: true, ..SessionChange::default() });
    }

    /// Replaces the document. Nothing of the one before can be undone any more.
    pub fn open(&self, document: Presentation, path: Option<&Path>) {
        {
            let mut editor = self.editor.borrow_mut();
            let renderer = Rc::clone(editor.renderer());
            *editor = Editor::new(renderer, document);
            editor.set_now(Some(now()));
            *self.path.borrow_mut() = path.map(Path::to_owned);
            self.is_strict.set(editor.document().is_strict());
            self.held.take();
            self.completion.take();
        }
        self.raise(SessionChange {
            document: true,
            view: true,
            selection: true,
            slides: true,
            options: true,
            reset: true,
            spelling: false,
        });
    }

    /// The file the document is from.
    pub fn path(&self) -> Option<PathBuf> {
        self.path.borrow().clone()
    }

    /// Says that the document was saved to a file as it is now.
    pub fn saved_to(&self, path: Option<&Path>) {
        if let Some(path) = path {
            *self.path.borrow_mut() = Some(path.to_owned());
        }
        self.editor.borrow_mut().mark_saved();
        self.raise_options();
    }

    /// Whether the presentation is saved in the Strict form of the format (ISO/IEC 29500).
    pub fn is_strict(&self) -> bool {
        self.is_strict.get()
    }

    /// Chooses the form of the format that the presentation is saved in.
    pub fn set_strict(&self, is_strict: bool) {
        self.is_strict.set(is_strict);
    }

    /// The presentation as it is now, to save it, to show it and so on. The pictures of its zooms are
    /// those of their slides as they are now.
    pub fn document(&self) -> Presentation {
        let completion = self.completion.borrow().clone();
        self.change(|editor| {
            editor.update_zooms();
            if let Some(complete) = completion {
                complete(editor);
            }
        });
        let mut document = self.read(|editor| editor.document().clone());
        document.set_strict(self.is_strict());
        document
    }

    /// Lets something that is kept beside the presentation get into it when it is saved, such as its
    /// macros, until another document is opened.
    pub fn set_completion(&self, completion: Option<Completion>) {
        *self.completion.borrow_mut() = completion;
    }

    pub fn renderer(&self) -> Rc<SlideRenderer> {
        self.read(|editor| Rc::clone(editor.renderer()))
    }

    /// A sheet as it is laid out now.
    pub fn laid_at(&self, view: SheetRef) -> Option<Rc<LaidSheet>> {
        self.read(|editor| editor.laid_at(view))
    }

    /// A sheet laid out to be drawn without its colors, or with them.
    pub fn laid_in(&self, view: SheetRef, colors: SheetColors) -> Option<Rc<LaidSheet>> {
        self.read(|editor| editor.laid_in(view, colors))
    }

    /// What was copied last in this application.
    pub fn clip(&self) -> Option<Rc<Clip>> {
        self.clip.borrow().clone()
    }

    pub fn set_clip(&self, clip: Option<Rc<Clip>>) {
        *self.clip.borrow_mut() = clip;
        self.raise_options();
    }

    /// The format that was copied last with the format painter.
    pub fn copied_format(&self) -> Option<Rc<CopiedFormat>> {
        self.format.borrow().clone()
    }

    pub fn set_copied_format(&self, format: Option<Rc<CopiedFormat>>) {
        *self.format.borrow_mut() = format;
        self.raise_options();
    }

    /// The effects that were copied last with the animation painter.
    pub fn copied_effects(&self) -> Option<Rc<CopiedEffects>> {
        self.effects.borrow().clone()
    }

    pub fn set_copied_effects(&self, effects: Option<Rc<CopiedEffects>>) {
        *self.effects.borrow_mut() = effects;
        self.raise_options();
    }

    /// What is corrected while text is typed.
    pub fn correct_options(&self) -> CorrectOptions {
        self.correct.get()
    }

    pub fn set_correct_options(&self, options: CorrectOptions) {
        self.correct.set(options);
        self.raise_options();
    }

    /// To what shapes snap while they are moved.
    pub fn snap_options(&self) -> SnapOptions {
        self.snap.get()
    }

    pub fn set_snap_options(&self, options: SnapOptions) {
        self.snap.set(options);
        self.raise_options();
    }

    pub fn view_options(&self) -> ViewOptions {
        self.view.get()
    }

    pub fn set_view_options(&self, options: ViewOptions) {
        if self.view.replace(options) != options {
            self.raise_options();
        }
    }

    /// The name and the initials in new comments.
    pub fn author(&self) -> (String, String) {
        self.author.borrow().clone()
    }

    pub fn set_author(&self, name: &str, initials: &str) {
        *self.author.borrow_mut() = (name.to_owned(), initials.to_owned());
    }
}

/// The local time, for fields with the date and for comments.
pub(crate) fn now() -> SlideTime {
    let now = ferroui_base::utilities::DateTime::now();
    SlideTime {
        year: now.year(),
        month: now.month() as u8,
        day: now.day() as u8,
        hour: now.hour() as u8,
        minute: now.minute() as u8,
        second: now.second() as u8,
    }
}
