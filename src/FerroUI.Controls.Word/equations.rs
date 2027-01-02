//! The galleries for equations with the fonts of the document.

use crate::canvas::WordCanvas;
use crate::session::WordSession;
use ferroui_base::media::Color;
use ferroui_controls_office::{EquationContent, EquationGroup, EquationItem, TileGroup};
use std::rc::Rc;

/// The tiles of a group for a gallery. `color` is the one of their text.
pub fn equation_tiles(group: &EquationGroup, session: &Rc<WordSession>, color: Color) -> TileGroup {
    let tile = |item: &EquationItem| {
        let session = Rc::downgrade(session);
        item.tile(color, move |math, options| {
            let session = session.upgrade()?;
            let fonts = session.layout(|layout, _| layout.math_fonts());
            Some(fonts.lay_out(math, options))
        })
    };
    TileGroup::new(group.name, group.items.iter().map(tile).collect())
}

impl WordCanvas {
    /// Puts an item at the caret of an equation. Outside of an equation it begins one.
    pub fn insert_equation_item(&self, item: &EquationItem) -> bool {
        match &item.content {
            EquationContent::Template(template) => self.insert_template(template),
            EquationContent::Sign(sign) => self.insert_sign(sign),
            EquationContent::Ready(_) => self.insert_equation(Some(item.math())),
        }
    }
}
