//! The edges between the parts of the editor, which are taken with the pointer to move them.

use ferroui_base::input::{Cursor, StandardCursorType};
use ferroui_base::media::Brushes;
use ferroui_base::Ref;
use ferroui_controls::primitives::Thumb;
use ferroui_controls::templates::FuncControlTemplate;
use ferroui_controls::Border;

/// An edge that is not seen. It has a template of its own, since not every theme has one for a
/// thumb, and without one there is nothing to take.
pub(crate) fn edge(cursor: StandardCursorType) -> Ref<Thumb> {
    let edge = Thumb::new();
    edge.set_template(Some(FuncControlTemplate::new(|_, _| {
        let area = Border::new();
        area.set_background(Some(Brushes::transparent()));
        area.upcast()
    })));
    edge.set_cursor(Some(Cursor::new(cursor)));
    edge
}
