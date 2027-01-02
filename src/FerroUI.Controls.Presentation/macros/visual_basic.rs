//! The editor for Visual Basic with the projects of the open presentations.

use super::deck::OpenDeck;
use super::PresentationMacros;
use crate::commands::EditorCommand;
use ferroui_controls_visualbasic::{EditorDocument, EditorHost, EditorOnDemand, VisualBasicEditor};
use ferroui_visualbasic_host::Macros;
use std::rc::{Rc, Weak};

/// The application as the editor for Visual Basic sees it.
pub(super) struct Projects(pub Weak<PresentationMacros>);

impl Projects {
    fn deck_of(&self, macros: &Rc<Macros>) -> Option<Rc<OpenDeck>> {
        let home = self.0.upgrade()?;
        let decks = home.decks.borrow();
        decks.iter().find(|deck| Rc::ptr_eq(&deck.macros, macros)).cloned()
    }
}

impl EditorHost for Projects {
    fn title(&self) -> String {
        self.0.upgrade().map(|home| home.title()).unwrap_or_default()
    }

    fn documents(&self) -> Vec<EditorDocument> {
        let Some(home) = self.0.upgrade() else { return Vec::new() };
        // The window of the editor will belong to that of the presentation, and stays when a show ends.
        if !home.visual_basic_is_shown() {
            home.place_desk_in(home.active_deck().and_then(|deck| deck.editor()).map(|editor| editor.upcast()));
        }
        let decks = home.decks.borrow().clone();
        decks.iter().for_each(|deck| deck.make_project());
        home.documents().0.into_iter().map(|(title, macros)| EditorDocument { title, macros }).collect()
    }

    fn current(&self) -> usize {
        self.0.upgrade().map_or(0, |home| home.documents().1)
    }

    fn can_change(&self, macros: &Rc<Macros>) -> bool {
        // The file keeps macros that cannot be read, and so none can be added to it.
        self.deck_of(macros).is_some_and(|deck| !deck.has_problem())
    }

    fn save(&self, macros: &Rc<Macros>) {
        if let Some(editor) = self.deck_of(macros).and_then(|deck| deck.editor()) {
            editor.execute(EditorCommand::Save);
        }
    }

    fn show_application(&self) {
        let Some(home) = self.0.upgrade() else { return };
        if let Some(deck) = home.active_deck() {
            home.activate(deck.id);
        }
    }
}

impl PresentationMacros {
    /// The place for the editor of this application, which also has the debugger of the macros.
    pub(super) fn place_for_editor(&self) -> &Rc<EditorOnDemand> {
        &self.running().visual_basic
    }

    /// The editor for Visual Basic, which is made when it is asked for first.
    pub fn visual_basic(&self) -> Rc<VisualBasicEditor> {
        self.place_for_editor().editor().clone()
    }

    /// Opens the editor for Visual Basic.
    pub fn show_visual_basic(&self) -> bool {
        self.visual_basic().show();
        true
    }

    fn visual_basic_is_shown(&self) -> bool {
        self.running.get().and_then(|running| running.visual_basic.made()).is_some_and(|editor| editor.is_shown())
    }
}
