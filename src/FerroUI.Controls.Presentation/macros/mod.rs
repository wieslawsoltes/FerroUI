//! The macros of the presentations that are open in editors.

mod deck;
mod events;
mod host;
mod runner;
mod show;
#[cfg(test)]
mod tests;
#[cfg(feature = "visual-basic-editor")]
mod visual_basic;

use crate::editor::PresentationEditor;
use crate::session::PresentationSession;
use deck::OpenDeck;
use ferroui_base::input::InputElement;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::{TopLevel, Window};
use ferroui_controls_visualbasic::{MacroSecurity, RunnerEnvironment};
use ferroui_presentation::model::Presentation;
use ferroui_presentation_automation::{Appearance, Deck, PowerPoint};
use ferroui_visualbasic_host::Macros;
use ferroui_visualbasic_runtime::{Environment, FileSystem};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

/// What an application does for the macros of its presentations. Each function has a usual answer.
pub trait PresentationApplication {
    /// The name of the application, which message boxes have as their title.
    fn title(&self) -> String {
        "Presentation".to_owned()
    }

    /// Opens a window with an editor, for a macro that makes or opens a presentation. Without one,
    /// macros can only work with presentations that have no window.
    fn create(&self) -> Option<Ref<PresentationEditor>> {
        None
    }

    /// Shows the window of an editor.
    fn activate(&self, editor: &PresentationEditor) {
        if let Some(window) = window_of(editor) {
            window.activate();
        }
        editor.focus_slide();
    }

    /// Closes the window of an editor. Its presentation is not saved.
    fn close(&self, editor: &PresentationEditor) {
        if let Some(window) = window_of(editor) {
            window.close();
        }
    }

    /// Whether the macros of a file run without a question, such as those of a folder of the user.
    fn is_trusted(&self, _path: &Path) -> bool {
        false
    }

    /// A macro wants another title.
    fn changed(&self, _what: &Appearance) {}

    /// Closes the application.
    fn quit(&self) {}
}

fn window_of(editor: &PresentationEditor) -> Option<Ref<Window>> {
    TopLevel::get_top_level(Some(editor))?.cast::<Window>()
}

/// What is followed of an editor.
struct Place {
    editor: WeakRef<PresentationEditor>,
    /// The presentation that it shows now.
    deck: u64,
    _subscriptions: [Subscription; 3],
}

/// Something to do when no macro runs.
type Later = Box<dyn FnOnce(&PresentationMacros)>;

/// The macros of all presentations of an application. There is one for all its editors, as macros see
/// all presentations that are open.
///
/// ```no_run
/// use ferroui_controls_presentation::{PresentationApplication, PresentationEditor, PresentationMacros};
/// use ferroui_visualbasic_runtime::NoEnvironment;
/// use std::rc::Rc;
///
/// struct Application;
///
/// impl PresentationApplication for Application {}
///
/// let macros = PresentationMacros::new(Rc::new(Application), Rc::new(NoEnvironment));
/// let editor = PresentationEditor::new();
/// macros.add(&editor);
/// ```
///
/// Macros can use the presentations, and of the rest of the computer what the environment gives them.
/// Those of a file do not run until the user enables them, unless [`set_security`](Self::set_security)
/// says something else.
pub struct PresentationMacros {
    own: Weak<Self>,
    application: Rc<dyn PresentationApplication>,
    powerpoint: OnceCell<PowerPoint>,
    environment: Rc<RunnerEnvironment>,
    security: Cell<MacroSecurity>,
    decks: RefCell<Vec<Rc<OpenDeck>>>,
    places: RefCell<Vec<Place>>,
    active: Cell<u64>,
    count: Cell<u64>,
    /// A macro opens a presentation: the macros know of it.
    is_opening: Cell<bool>,
    /// What is told of the presentations now was done by a macro.
    is_telling: Cell<bool>,
    handlers: Rc<HandlerList<dyn Fn()>>,
    later: RefCell<VecDeque<Later>>,
    is_posted: Cell<bool>,
    shows: RefCell<Vec<events::ShowPlace>>,
    running: OnceCell<runner::Running>,
}

impl PresentationMacros {
    /// The macros of an application that has no editor yet. They see the files of the computer and the
    /// rest of the world through the environment.
    pub fn new(application: Rc<dyn PresentationApplication>, environment: Rc<dyn Environment>) -> Rc<Self> {
        Rc::new_cyclic(|own| Self {
            own: own.clone(),
            application,
            powerpoint: OnceCell::new(),
            environment: RunnerEnvironment::new(environment),
            security: Cell::default(),
            decks: RefCell::default(),
            places: RefCell::default(),
            active: Cell::new(0),
            count: Cell::new(0),
            is_opening: Cell::new(false),
            is_telling: Cell::new(false),
            handlers: Rc::new(HandlerList::new()),
            later: RefCell::default(),
            is_posted: Cell::new(false),
            shows: RefCell::default(),
            running: OnceCell::new(),
        })
    }

    /// The application with all presentations, as the macros see it.
    pub fn powerpoint(&self) -> &PowerPoint {
        self.powerpoint.get_or_init(|| PowerPoint::new(Rc::new(host::Link(self.own.clone()))))
    }

    fn environment(&self) -> Rc<dyn Environment> {
        self.environment.clone()
    }

    fn files(&self) -> Result<Rc<dyn FileSystem>, String> {
        self.environment.files().ok_or_else(|| "Macros can't use files here.".to_owned())
    }

    /// The whole path of a file that a macro names.
    fn path_of(&self, name: &str) -> PathBuf {
        let folder = self.environment.files().map(|files| files.current_folder());
        folder.map_or_else(|| PathBuf::from(name), |folder| Path::new(&folder).join(name))
    }

    /// Calls a handler when other presentations are open, when one has other macros, or when they may
    /// run now.
    pub fn changed(&self, handler: impl Fn() + 'static) -> Subscription {
        crate::util::subscribe(&self.handlers, Rc::new(handler))
    }

    fn raise(&self) {
        self.handlers.snapshot().iter().for_each(|(_, handler)| handler());
        let editors: Vec<_> = self.places.borrow().iter().filter_map(|place| place.editor.upgrade()).collect();
        editors.iter().for_each(|editor| editor.post_status());
        #[cfg(feature = "visual-basic-editor")]
        if let Some(running) = self.running.get() {
            running.visual_basic.refresh();
        }
    }

    /// What happens with the macros of a file that is opened.
    pub fn security(&self) -> MacroSecurity {
        self.security.get()
    }

    /// Sets what happens with the macros of files that are opened from now on.
    pub fn set_security(&self, security: MacroSecurity) {
        self.security.set(security);
        let decks = self.decks.borrow().clone();
        decks.iter().for_each(|deck| deck.show_bar(self));
        self.raise();
    }

    // The editors and their presentations

    /// Takes the presentation of an editor, and the ones that it opens later.
    pub fn add(&self, editor: &Ref<PresentationEditor>) {
        if let Some(this) = self.own.upgrade() {
            editor.set_macros(Some(&this));
            self.follow(editor);
        }
    }

    /// Lets go of an editor that is closed.
    pub fn remove(&self, editor: &PresentationEditor) {
        editor.set_macros(None);
        self.let_go(editor);
        self.raise();
    }

    fn let_go(&self, editor: &PresentationEditor) {
        if let Some(deck) = self.deck_of(editor) {
            self.forget(&deck);
        }
        self.places.borrow_mut().retain(|place| !is_it(&place.editor, editor));
    }

    /// Takes the session that an editor has now.
    pub(crate) fn follow(&self, editor: &Ref<PresentationEditor>) {
        self.let_go(editor);
        let Some(session) = editor.session() else { return };
        let (own, weak) = (self.own.clone(), editor.downgrade());
        let changes = session.changed(move |change| {
            let Some((this, editor)) = own.upgrade().zip(weak.upgrade()) else { return };
            match change.reset {
                true => this.take(&editor),
                false => this.session_changed(&editor, change),
            }
        });
        let (own, weak) = (self.own.clone(), editor.downgrade());
        let focus = InputElement::is_keyboard_focus_within_property().as_property().id();
        let focused = editor.property_changed_for(focus, move |_| {
            let Some((this, editor)) = own.upgrade().zip(weak.upgrade()) else { return };
            if let Some(deck) = this.deck_of(&editor).filter(|_| editor.is_keyboard_focus_within()) {
                this.set_active(&deck);
            }
        });
        let (own, weak) = (self.own.clone(), editor.downgrade());
        let started = editor.show_started(move |show| {
            let Some((this, editor)) = own.upgrade().zip(weak.upgrade()) else { return };
            if let Some(deck) = this.deck_of(&editor) {
                this.follow_show(&deck, show);
            }
        });
        let subscriptions = [changes, focused, started];
        self.places.borrow_mut().push(Place { editor: editor.downgrade(), deck: 0, _subscriptions: subscriptions });
        self.take(editor);
    }

    /// The presentation in an editor is another one now.
    fn take(&self, editor: &Ref<PresentationEditor>) {
        let (Some(this), Some(session)) = (self.own.upgrade(), editor.session()) else { return };
        if let Some(old) = self.deck_of(editor) {
            self.forget(&old);
        }
        let deck = Rc::new(OpenDeck::new(&this, self.next(), Some(editor), &session, false));
        if let Some(place) = self.places.borrow_mut().iter_mut().find(|place| is_it(&place.editor, editor)) {
            place.deck = deck.id;
        }
        self.keep(&deck);
        self.active.set(deck.id);
        if !self.is_opening.get() {
            self.tell_opened(&deck);
        }
    }

    /// The number of the next presentation, and the name that it has without a file.
    fn next(&self) -> (u64, String) {
        let id = self.count.get() + 1;
        self.count.set(id);
        let is_free = |name: &String| !self.decks.borrow().iter().any(|deck| deck.name == *name);
        (id, (1..).map(|number| format!("Presentation{number}")).find(is_free).unwrap_or_default())
    }

    fn keep(&self, deck: &Rc<OpenDeck>) {
        self.decks.borrow_mut().push(deck.clone());
        deck.admit(self);
        self.raise();
    }

    fn forget(&self, deck: &Rc<OpenDeck>) {
        self.decks.borrow_mut().retain(|own| own.id != deck.id);
        self.shows.borrow_mut().retain(|show| show.deck != deck.id);
        self.powerpoint().forget(deck.id);
        deck.bar.hide();
        if let Some(editor) = deck.editor() {
            editor.remove_bar(deck.bar.control());
        }
        if deck.macros.is_running() && !self.is_closing(deck) {
            self.runner().stop();
        }
    }

    fn deck(&self, id: u64) -> Option<Rc<OpenDeck>> {
        self.decks.borrow().iter().find(|deck| deck.id == id).cloned()
    }

    fn deck_of(&self, editor: &PresentationEditor) -> Option<Rc<OpenDeck>> {
        let id = self.places.borrow().iter().find(|place| is_it(&place.editor, editor)).map(|place| place.deck)?;
        self.deck(id)
    }

    fn active_deck(&self) -> Option<Rc<OpenDeck>> {
        let with_window = || self.decks.borrow().iter().rev().find(|deck| deck.editor.is_some()).cloned();
        self.deck(self.active.get()).or_else(with_window).or_else(|| self.decks.borrow().last().cloned())
    }

    /// The macros of the presentation in an editor.
    pub fn macros_of(&self, editor: &PresentationEditor) -> Option<Rc<Macros>> {
        self.deck_of(editor).map(|deck| deck.macros.clone())
    }

    /// Whether the macros of the presentation in an editor wait for the user.
    pub fn is_blocked(&self, editor: &PresentationEditor) -> bool {
        self.deck_of(editor).is_some_and(|deck| deck.is_blocked.get())
    }

    /// Lets the macros of the presentation in an editor run.
    pub fn enable_content(&self, editor: &PresentationEditor) -> bool {
        let Some(deck) = self.deck_of(editor).filter(|deck| deck.is_blocked.replace(false)) else { return false };
        deck.macros.set_enabled(true);
        deck.show_bar(self);
        self.raise();
        true
    }

    /// The name of the presentation in an editor: that of its file, or `Presentation1` and so on.
    pub fn name_of(&self, editor: &PresentationEditor) -> Option<String> {
        self.deck_of(editor).map(|deck| deck.name())
    }

    /// The names and the macros of all presentations, and the place of the one that the user works with.
    pub fn documents(&self) -> (Vec<(String, Rc<Macros>)>, usize) {
        let active = self.active_deck().map(|deck| deck.id);
        let decks = self.decks.borrow();
        let current = decks.iter().position(|deck| Some(deck.id) == active).unwrap_or(0);
        (decks.iter().map(|deck| (deck.name(), deck.macros.clone())).collect(), current)
    }

    /// The names of the macros that a shape of the presentation in an editor can run.
    pub(crate) fn names_of(&self, editor: &PresentationEditor) -> Vec<String> {
        let list = self.macros_of(editor).map(|macros| macros.list()).unwrap_or_default();
        list.iter().map(|own| own.name.clone()).collect()
    }

    /// The presentation of a file that is open.
    fn deck_of_path(&self, path: &Path) -> Option<Rc<OpenDeck>> {
        self.decks.borrow().iter().find(|deck| deck.session.path().as_deref() == Some(path)).cloned()
    }

    /// Opens a presentation for a macro.
    fn open(
        &self,
        document: Presentation,
        path: Option<&Path>,
        has_window: bool,
        is_read_only: bool,
    ) -> Result<Rc<OpenDeck>, String> {
        let this = self.own.upgrade().ok_or(host::CLOSED)?;
        if !has_window {
            let renderer = self.active_deck().map(|deck| deck.session.renderer());
            let session = match renderer {
                Some(renderer) => PresentationSession::with_renderer(renderer, document),
                None => PresentationSession::new(document),
            };
            session.saved_to(path);
            let deck = Rc::new(OpenDeck::new(&this, self.next(), None, &session, is_read_only));
            self.keep(&deck);
            return Ok(deck);
        }
        let was_opening = self.is_opening.replace(true);
        let editor = self.application.create();
        if let Some(editor) = &editor {
            match editor.session() {
                Some(session) => {
                    if self.deck_of(editor).is_none() {
                        self.add(editor);
                    }
                    session.open(document, path);
                }
                None => {
                    let session = PresentationSession::new(document);
                    session.saved_to(path);
                    editor.set_session(Some(&session));
                    self.add(editor);
                }
            }
        }
        self.is_opening.set(was_opening);
        let editor = editor.ok_or("Another window is not possible here.")?;
        let deck = self.deck_of(&editor).ok_or("The presentation cannot be shown.")?;
        deck.is_read_only.set(is_read_only);
        editor.set_is_read_only(is_read_only);
        Ok(deck)
    }

    fn set_active(&self, deck: &Rc<OpenDeck>) {
        let before = self.active.replace(deck.id);
        if before != deck.id {
            self.tell_activated(self.deck(before), deck);
        }
    }

    fn activate(&self, deck: u64) {
        let Some(deck) = self.deck(deck) else { return };
        self.active.set(deck.id);
        if let Some(editor) = deck.editor() {
            self.application.activate(&editor);
        }
    }

    /// Whether a macro closes its own presentation: it goes on to its end.
    fn is_closing(&self, deck: &OpenDeck) -> bool {
        deck.is_closing.get()
    }

    /// Closes a presentation for a macro.
    fn close(&self, deck: u64) {
        let Some(deck) = self.deck(deck) else { return };
        deck.is_closing.set(true);
        let editor = deck.editor();
        match &editor {
            Some(editor) => self.remove(editor),
            None => self.forget(&deck),
        }
        // The macro that closes it can be one of its own, which has to end before.
        if let Some(editor) = editor {
            self.later(move |this| this.application.close(&editor));
        }
    }

    // What waits for the end of the macros

    /// Does something when no macro runs, after what was asked for before.
    fn later(&self, work: impl FnOnce(&Self) + 'static) {
        self.later.borrow_mut().push_back(Box::new(work));
        self.post_later();
    }

    fn post_later(&self) {
        if self.later.borrow().is_empty() || self.is_posted.replace(true) {
            return;
        }
        let weak = self.own.clone();
        let run = move || {
            if let Some(this) = weak.upgrade() {
                this.is_posted.set(false);
                while !this.is_running() {
                    let Some(work) = this.later.borrow_mut().pop_front() else { return };
                    work(&this);
                }
            }
        };
        Dispatcher::ui_thread().post_local(run, DispatcherPriority::NORMAL);
    }

    /// Whether a macro runs, or waits for the user.
    pub fn is_running(&self) -> bool {
        self.running.get().is_some_and(|running| running.runner.is_running())
    }
}

fn is_it(known: &WeakRef<PresentationEditor>, editor: &PresentationEditor) -> bool {
    known.upgrade().is_some_and(|known| std::ptr::eq(&*known, editor))
}

fn as_deck(deck: &Rc<OpenDeck>) -> Rc<dyn Deck> {
    deck.clone()
}
