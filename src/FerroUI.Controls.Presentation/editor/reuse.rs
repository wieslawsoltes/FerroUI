//! Another presentation whose slides can be taken into the one that is edited.

use super::{EditorPane, PresentationEditor};
use ferroui_base::reactive::Subscription;
use ferroui_presentation::model::{PasteLook, Presentation};
use std::rc::Rc;

/// A presentation that slides are taken from.
pub(crate) struct SlideSource {
    /// The name of its file.
    pub name: String,
    pub document: Presentation,
}

impl PresentationEditor {
    /// Shows the slides of another presentation in the pane to reuse slides.
    pub fn reuse_slides(&self, name: &str, document: Presentation) {
        self.source.replace(Some(Rc::new(SlideSource { name: name.to_owned(), document })));
        self.show_pane(Some(EditorPane::Reuse));
        for (_, handler) in self.source_handlers.snapshot().iter() {
            handler();
        }
    }

    pub(crate) fn slide_source(&self) -> Option<Rc<SlideSource>> {
        self.source.borrow().clone()
    }

    /// Calls a handler when the slides of another presentation are to be shown.
    pub(crate) fn source_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        crate::util::subscribe(&self.source_handlers, Rc::new(handler))
    }

    /// Inserts slides of the presentation in the pane behind the selected ones, or all of them.
    pub(crate) fn insert_source_slides(&self, slides: Option<&[usize]>, look: PasteLook) -> bool {
        let (Some(session), Some(source)) = (self.session(), self.slide_source()) else { return false };
        let all: Vec<usize> = (0..source.document.slide_count()).collect();
        session.edit(|editor| editor.insert_slides(&source.document, slides.unwrap_or(&all), look))
    }

    /// Gives the presentation the design of the one in the pane.
    pub(crate) fn apply_source_design(&self) -> bool {
        let (Some(session), Some(source)) = (self.session(), self.slide_source()) else { return false };
        session.edit(|editor| editor.apply_design(&source.document, false))
    }
}
