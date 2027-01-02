//! The application, as macros see it.

use super::PresentationMacros;
use ferroui_base::Size;
use ferroui_presentation::edit::{Clip, MediaFile};
use ferroui_presentation::model::Presentation;
use ferroui_presentation_automation::{Appearance, Deck, Host, OpenRequest};
use ferroui_visualbasic_runtime::{Environment, Fault, NoEnvironment};
use std::rc::{Rc, Weak};
use std::sync::Arc;

pub(super) const CLOSED: &str = "The application is closed.";

/// What a fault says.
pub(super) fn text_of(fault: &Fault) -> String {
    fault.as_error().map(|error| error.description.to_str()).unwrap_or_default()
}

/// Does not keep the application, which has the objects that have this.
pub(super) struct Link(pub Weak<PresentationMacros>);

impl Link {
    fn of(&self) -> Result<Rc<PresentationMacros>, String> {
        self.0.upgrade().ok_or_else(|| CLOSED.to_owned())
    }
}

impl Host for Link {
    fn decks(&self) -> Vec<Rc<dyn Deck>> {
        let Some(of) = self.0.upgrade() else { return Vec::new() };
        let decks = of.decks.borrow();
        decks.iter().map(super::as_deck).collect()
    }

    fn active_deck(&self) -> Option<Rc<dyn Deck>> {
        Some(self.0.upgrade()?.active_deck()?)
    }

    fn activate(&self, deck: &dyn Deck) {
        if let Some(of) = self.0.upgrade() {
            of.activate(deck.id());
        }
    }

    fn create_deck(&self, has_window: bool) -> Result<Rc<dyn Deck>, String> {
        let mut document = Presentation::new();
        document.delete_slides(&[0]);
        Ok(self.of()?.open(document, None, has_window, false)?)
    }

    fn open_deck(&self, request: &OpenRequest) -> Result<Rc<dyn Deck>, String> {
        let of = self.of()?;
        let path = of.path_of(&request.path);
        if let Some(known) = of.deck_of_path(&path).filter(|_| !request.is_untitled) {
            of.activate(known.id);
            return Ok(known);
        }
        let data = of.files()?.read(&path.to_string_lossy()).map_err(|fault| text_of(&fault))?;
        let document = Presentation::open(data).map_err(|error| error.to_string())?;
        let path = (!request.is_untitled).then_some(&*path);
        Ok(of.open(document, path, !request.has_no_window, request.is_read_only)?)
    }

    fn environment(&self) -> Rc<dyn Environment> {
        self.0.upgrade().map_or_else(|| Rc::new(NoEnvironment) as _, |of| of.environment())
    }

    fn changed(&self, what: &Appearance) {
        if let Some(of) = self.0.upgrade() {
            of.application.changed(what);
        }
    }

    fn macros_changed(&self, deck: u64) {
        if let Some(of) = self.0.upgrade() {
            of.later(move |this| {
                if let Some(deck) = this.deck(deck) {
                    deck.note_project();
                }
                this.raise();
            });
        }
    }

    fn media_file(&self, data: Arc<[u8]>, extension: &str) -> Option<MediaFile> {
        crate::export::media_file(data, extension)?.ok()
    }

    fn picture_of(&self, clip: &Clip) -> Option<(Arc<[u8]>, Size)> {
        let deck = self.0.upgrade()?.active_deck()?;
        crate::export::clip_png(&deck.session.renderer(), clip)
    }

    fn user_name(&self) -> String {
        let deck = self.0.upgrade().and_then(|of| of.active_deck());
        deck.map_or_else(|| "User".into(), |deck| deck.session.author().0)
    }

    fn quit(&self) {
        if let Some(of) = self.0.upgrade() {
            of.later(|this| this.application.quit());
        }
    }
}
