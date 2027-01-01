//! New documents.

use crate::host::Word;
use crate::templates::Template;
use ferroui_base::Ref;
use ferroui_controls::Control;
use ferroui_controls_office::{TileGallery, TileLabels};
use ferroui_controls_word::document_tile;
use std::cell::Cell;
use std::rc::Rc;
use studio_support::backstage::{Context, Page};

/// The templates that a document can begin with.
pub struct NewPage {
    context: Context<Word>,
    gallery: Ref<TileGallery>,
    is_filled: Cell<bool>,
}

impl NewPage {
    pub fn new(context: &Context<Word>) -> (Rc<Self>, Ref<Control>) {
        let gallery = TileGallery::new();
        gallery.set_tile_size(150.0, 196.0);
        gallery.set_tile_spacing(14.0);
        gallery.set_labels(TileLabels::Below(24.0));
        let own = context.clone();
        gallery
            .picked(move |index| {
                own.leave(|word| {
                    word.editor().leave(move |editor| {
                        let template = Template::all().get(index);
                        if let (Some(template), Some(session)) = (template, editor.session()) {
                            session.open(template.document(), None);
                            // The places of the pages and the dates are those of today.
                            session.update_fields(None);
                            session.saved_to(None);
                        }
                    });
                });
            })
            .detach();
        let content = gallery.clone().upcast();
        let this = Self {
            context: context.clone(),
            gallery,
            is_filled: Cell::new(false),
        };
        (Rc::new(this), content)
    }
}

impl Page for NewPage {
    fn show(&self) {
        if self.is_filled.replace(true) {
            return;
        }
        let session = self.context.host.session();
        let tile = |template: &'static Template| {
            document_tile(session, template.name, || template.document())
        };
        self.gallery
            .set_tiles(Template::all().iter().map(tile).collect());
    }
}
