//! New workbooks.

use crate::host::Excel;
use crate::templates::Template;
use ferroui_base::Ref;
use ferroui_controls::Control;
use ferroui_controls_office::{TileGallery, TileLabels};
use ferroui_controls_spreadsheet::workbook_tile;
use ferroui_spreadsheet_xlsx::Source;
use std::cell::Cell;
use std::rc::Rc;
use studio_support::backstage::{Context, Page};

/// The templates that a workbook can begin with.
pub struct NewPage {
    context: Context<Excel>,
    gallery: Ref<TileGallery>,
    is_filled: Cell<bool>,
}

impl NewPage {
    pub fn new(context: &Context<Excel>) -> (Rc<Self>, Ref<Control>) {
        let gallery = TileGallery::new();
        gallery.set_tile_size(220.0, 170.0);
        gallery.set_tile_spacing(16.0);
        gallery.set_labels(TileLabels::Below(24.0));
        let own = context.clone();
        gallery
            .picked(move |index| {
                own.leave(|excel| {
                    excel.editor().leave(move |editor| {
                        let template = Template::all().get(index);
                        if let (Some(template), Some(session)) = (template, editor.session()) {
                            session.open(template.workbook(), Source::default(), None);
                        }
                        editor.focus_cells();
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
            workbook_tile(session, template.name, || template.workbook())
        };
        self.gallery
            .set_tiles(Template::all().iter().map(tile).collect());
    }
}
