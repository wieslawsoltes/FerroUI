//! What the drawings of a worksheet are as markup, and changes of how they look.

use ferroui_drawingml::properties::ShapeProperties;
use ferroui_openxml::{Element, Ns};
pub(crate) use ferroui_spreadsheet_xlsx::shapes::{
    change_drawing, change_look, each_shape, first_shape, is_picture, look_of, markup_of,
};
use std::rc::Rc;

/// A change of the markup of one shape, line or picture.
pub(crate) type Change = Rc<dyn Fn(&mut Element)>;

pub(crate) fn on_properties(change: impl Fn(&mut Element) + 'static) -> Change {
    Rc::new(move |element: &mut Element| {
        if let Some(properties) = element.child_mut(Ns::XDR, "spPr") {
            change(properties);
        }
    })
}

/// A change of how shapes look, for a gallery.
pub(crate) fn on_look(change: impl Fn(&mut ShapeProperties) + 'static) -> Change {
    Rc::new(move |shape: &mut Element| change_look(shape, &change))
}
