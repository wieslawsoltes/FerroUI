//! What the shapes of a slide snap to while they are dragged.

use super::Editor;
use crate::render::LaidShape;
pub use ferroui_drawingml::snap::{Snap, SnapLine, SnapOptions, Snapper};
use ferroui_geometry::Rect;
use ferroui_openxml::units::emu_to_pixels;
use std::rc::Rc;

/// The shapes that are not dragged. Of a group with a dragged shape in it, its other shapes count.
fn collect(shapes: &[Rc<LaidShape>], dragged: &[u32], others: &mut Vec<Rect>) {
    for laid in shapes.iter().filter(|laid| !laid.shape.is_hidden && !dragged.contains(&laid.shape.id)) {
        let mut is_around = false;
        laid.shape.visit(&mut |shape| is_around |= dragged.contains(&shape.id));
        if is_around {
            collect(&laid.children, dragged, others);
        } else {
            others.push(laid.bounds());
        }
    }
}

impl Editor {
    /// What the selected shapes snap to while they are dragged.
    pub fn snapper(&self, options: SnapOptions) -> Snapper {
        let laid = self.laid();
        let mut others = Vec::new();
        collect(&laid.shapes, &self.selection().shapes, &mut others);
        let guides = self.document().guides();
        let places = |is_horizontal: bool| {
            let own = guides.iter().filter(|guide| guide.is_horizontal == is_horizontal);
            own.map(|guide| emu_to_pixels(guide.position)).collect()
        };
        Snapper::new(Rect::from_size(laid.size), others, [places(false), places(true)], options)
    }
}
