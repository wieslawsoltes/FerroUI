//! The element that the visuals of the cells belong to.

use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::rendering::composition::{CompositionVisual, Compositor, ElementComposition};
use ferroui_base::{ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref, StyledElementImpl, VisualImpl};
use ferroui_controls::{Control, ControlImpl};
use std::rc::Rc;

/// Shows the visuals of a worksheet. They are a child of its own visual, so what is above the
/// element in the tree of controls is above the cells.
#[repr(C)]
pub struct SheetSurface {
    base: Control,
}

ferro_class!(SheetSurface: Control);
ferroui_base::ferro_class_info!(SheetSurface { new: SheetSurface::new });
ferro_impl_classes!(SheetSurface: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl, FerroObjectImpl);
ferro_impl_classes!(SheetSurface: InputElementImpl, VisualImpl);

impl SheetSurface {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: Control::construct() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this
    }

    /// The compositor of the window, while the element is in one.
    pub(super) fn compositor(&self) -> Option<Rc<Compositor>> {
        ElementComposition::get_element_visual(self).map(|visual| Rc::clone(visual.compositor()))
    }

    pub(super) fn host(&self, visual: Option<Rc<CompositionVisual>>) {
        ElementComposition::set_element_child_visual(self, visual);
    }
}
