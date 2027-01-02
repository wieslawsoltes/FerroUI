//! Runs macros: for the user, for a click on a shape in a show, and for events.

use super::deck::OpenDeck;
use super::{as_deck, PresentationMacros};
use crate::editor::PresentationEditor;
use ferroui_base::reactive::Subscription;
use ferroui_base::{Rect, Ref, Visual};
use ferroui_controls::primitives::OverlayLayer;
use ferroui_controls::{Control, TopLevel};
use ferroui_controls_visualbasic::{Desk, MacroAction, MacroList, MacroListOptions, MacroRunner, MacroSurface};
use ferroui_visualbasic_host::{parse_macro_name, Macros};
use ferroui_visualbasic_runtime::Value;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// What the runner needs of the application.
struct Surface(Weak<PresentationMacros>);

impl MacroSurface for Surface {
    fn title(&self) -> String {
        self.0.upgrade().map_or_else(|| "PowerPoint".to_owned(), |this| this.title())
    }

    fn began(&self) {
        if let Some(this) = self.0.upgrade() {
            this.place_desk();
        }
    }

    fn paused(&self, _macros: &Rc<Macros>) {
        if let Some(this) = self.0.upgrade() {
            this.show_changes();
            this.place_desk();
        }
    }

    fn desk(&self) -> Option<Ref<Desk>> {
        let this = self.0.upgrade()?;
        this.deck_of_show()?;
        this.place_desk();
        Some(this.running().desk.clone())
    }

    fn finished(&self) {
        if let Some(this) = self.0.upgrade() {
            this.powerpoint().finish();
            this.show_changes();
            // Slides that macros made are no news for them.
            let decks = this.decks.borrow().clone();
            decks.iter().for_each(|deck| drop(deck.new_slides()));
            this.post_later();
        }
    }
}

/// The runner of an application with its desk, which is in the window that the user looks at.
pub(super) struct Running {
    pub runner: Rc<MacroRunner>,
    desk: Ref<Desk>,
    /// The layer that the desk is in, and what keeps its size.
    layer: RefCell<Option<(Ref<OverlayLayer>, Subscription)>>,
    /// The editor for Visual Basic, where errors and `Stop` lead.
    #[cfg(feature = "visual-basic-editor")]
    pub visual_basic: Rc<ferroui_controls_visualbasic::EditorOnDemand>,
}

impl Running {
    pub fn new(of: Weak<PresentationMacros>) -> Self {
        let desk = Desk::new();
        desk.set_z_index(i32::MAX);
        let runner = MacroRunner::new(&desk, Rc::new(Surface(of.clone())));
        #[cfg(feature = "visual-basic-editor")]
        let visual_basic =
            ferroui_controls_visualbasic::EditorOnDemand::new(&runner, Rc::new(super::visual_basic::Projects(of)));
        Self {
            runner,
            desk,
            layer: RefCell::default(),
            #[cfg(feature = "visual-basic-editor")]
            visual_basic,
        }
    }

    /// Moves the desk above everything in a window.
    fn place(&self, top_level: &TopLevel) {
        let Some(layer) = OverlayLayer::get_overlay_layer(top_level) else { return };
        if self.layer.borrow().as_ref().is_some_and(|(known, _)| std::ptr::eq(&**known, &*layer)) {
            return;
        }
        self.remove();
        // The layer gives its children all the space they want, so the desk takes that of the layer.
        let fit = |desk: &Desk, bounds: Rect| {
            desk.set_width(bounds.width);
            desk.set_height(bounds.height);
        };
        fit(&self.desk, layer.bounds());
        let weak = self.desk.downgrade();
        let resized = layer.property_changed_for(Visual::bounds_property().as_property().id(), move |change| {
            if let Some(desk) = weak.upgrade() {
                fit(&desk, change.get_old_and_new_value::<Rect>().1);
            }
        });
        layer.children().add(&self.desk);
        *self.layer.borrow_mut() = Some((layer, resized));
    }

    fn remove(&self) {
        if let Some((layer, _)) = self.layer.take() {
            layer.children().remove(&self.desk);
        }
    }
}

impl PresentationMacros {
    /// Runs the macros of all presentations.
    pub fn runner(&self) -> &Rc<MacroRunner> {
        &self.running().runner
    }

    pub(super) fn running(&self) -> &Running {
        self.running.get_or_init(|| {
            let running = Running::new(self.own.clone());
            self.environment.follow(&running.runner);
            running
        })
    }

    /// The title of message boxes.
    pub(super) fn title(&self) -> String {
        self.powerpoint().appearance().caption.unwrap_or_else(|| self.application.title())
    }

    /// The presentation whose show runs.
    fn deck_of_show(&self) -> Option<u64> {
        self.shows.borrow().iter().rev().find(|show| !show.is_over.get()).map(|show| show.deck)
    }

    /// Puts message boxes where the user looks: above a show that runs, or above the editor.
    pub(super) fn place_desk(&self) {
        let deck = self.active_deck();
        let shown = self.deck_of_show();
        let editor_of = |deck: Option<Rc<OpenDeck>>| deck.and_then(|deck| deck.editor());
        let view = editor_of(shown.and_then(|id| self.deck(id))).and_then(|editor| editor.show_view());
        self.place_desk_in(view.or_else(|| editor_of(deck).map(|editor| editor.upcast())));
    }

    /// Puts them above everything in the window of a control.
    pub(super) fn place_desk_in(&self, owner: Option<Ref<Control>>) {
        if let Some(top_level) = owner.and_then(|owner| TopLevel::get_top_level(Some(&*owner))) {
            self.running().place(&top_level);
        }
    }

    /// Shows what macros changed until now.
    fn show_changes(&self) {
        let decks = self.decks.borrow().clone();
        let was_telling = self.is_telling.replace(true);
        decks.iter().for_each(|deck| deck.session.tell_held());
        self.is_telling.set(was_telling);
    }

    /// Runs a macro of the presentation that the user works with, or of another one whose name is
    /// before it, such as `Sales.pptm!Module1.Main`. Says why it cannot run.
    pub fn run(&self, name: &str) -> bool {
        let Some(active) = self.active_deck() else { return false };
        let has = |deck: &Rc<OpenDeck>| {
            let program = &deck.macros.compilation().program;
            program.procedure_named(&parse_macro_name(name).name).is_some()
        };
        // Macros of another presentation are there too.
        let other = || self.decks.borrow().iter().find(|deck| deck.macros.is_enabled() && has(deck)).cloned();
        let deck = if has(&active) { None } else { other() };
        self.run_in(&deck.unwrap_or(active), name, Vec::new())
    }

    /// Runs a macro of the presentation in an editor.
    pub(crate) fn run_of(&self, editor: &PresentationEditor, name: &str) -> bool {
        self.deck_of(editor).is_some_and(|deck| self.run_in(&deck, name, Vec::new()))
    }

    pub(super) fn run_in(&self, deck: &Rc<OpenDeck>, name: &str, usual: Vec<Value>) -> bool {
        let parsed = parse_macro_name(name);
        let other = parsed.document.as_ref().and_then(|document| {
            use ferroui_presentation_automation::Deck;
            self.decks.borrow().iter().find(|deck| deck.name().eq_ignore_ascii_case(document)).cloned()
        });
        let deck = other.as_ref().unwrap_or(deck);
        let arguments = if parsed.arguments.is_empty() {
            // A macro gets as many arguments as it has parameters.
            let program = deck.macros.compilation().program.clone();
            let count = program
                .procedure_named(&parsed.name)
                .map_or(0, |at| program.procedures[usize::from(at)].parameters.len());
            usual.into_iter().take(count).collect()
        } else {
            parsed.arguments
        };
        self.place_desk();
        self.runner().run(&deck.macros, &parsed.name, arguments)
    }

    /// Runs the macro of a shape that was clicked in a show. The macro can have the shape as its argument.
    pub(super) fn run_for_shape(&self, deck: u64, name: &str, shape: Option<u32>) {
        let Some(deck) = self.deck(deck) else { return };
        let slide = deck.editor().and_then(|editor| editor.show()).and_then(|show| show.slide());
        let object =
            slide.zip(shape).and_then(|(slide, shape)| self.powerpoint().shape_object(&as_deck(&deck), slide, shape));
        self.run_in(&deck, name, object.into_iter().map(Value::from).collect());
    }

    /// Shows the list of the macros of all presentations, which runs them.
    pub fn show_list(&self) -> bool {
        #[cfg(feature = "visual-basic-editor")]
        let act = Some(self.place_for_editor().actions());
        #[cfg(not(feature = "visual-basic-editor"))]
        let act = None;
        self.show_list_with(act)
    }

    /// The same with something that edits macros, or goes through them step by step.
    #[allow(clippy::type_complexity)]
    pub fn show_list_with(&self, act: Option<Rc<dyn Fn(MacroAction, &Rc<Macros>, &str)>>) -> bool {
        self.place_desk();
        let (documents, current) = self.documents();
        let options = MacroListOptions { documents, current, act, ..MacroListOptions::default() };
        MacroList::show(self.runner(), options).is_some()
    }

    /// Lets the user choose what happens with the macros of files.
    pub fn show_security(&self) {
        self.place_desk();
        let own = self.own.clone();
        self.security().choose(&self.running().desk, move |security| {
            if let Some(this) = own.upgrade() {
                this.set_security(security);
            }
        });
    }
}

impl PresentationEditor {
    /// What is seen of the show that runs, for what has to be above it.
    fn show_view(&self) -> Option<Ref<Control>> {
        self.show_host()?.view()
    }
}
