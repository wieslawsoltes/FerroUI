// Copyright (c) Wiesław Šoltés. All rights reserved.
// Licensed under the MIT license. See LICENSE.TXT in the workspace root.
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, input::InputElementImpl, instantiate,
    interactivity::InteractiveImpl, layout::LayoutableImpl, FerroObjectImpl, FerroObjectImplExt,
    Ref, StyledElementImpl, VisualImpl,
};
use ferroui_controls::{
    primitives::TemplatedControlImpl, ContentControlImpl, ControlImpl, UserControl,
};
/// Original passive `RootDockInfoDebugView` inspector property view.
#[repr(C)]
pub struct RootDockInfoDebugView {
    base: UserControl,
}
ferro_class!(RootDockInfoDebugView:UserControl);
ferro_class_info!(RootDockInfoDebugView {
    new: RootDockInfoDebugView::new
});
ferro_impl_classes!(RootDockInfoDebugView:StyledElementImpl,VisualImpl,LayoutableImpl,InteractiveImpl,InputElementImpl,ControlImpl,TemplatedControlImpl,ContentControlImpl);
#[ferroui_base::ferro_override]
impl FerroObjectImpl for RootDockInfoDebugView {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        this.initialize_component();
    }
}
impl RootDockInfoDebugView {
    /// Initializes the inherited native class fields.
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: UserControl::construct(),
        }
    }
    /// Creates and initializes the original compiled property view.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }
    fn initialize_component(&self) {
        crate::diagnostics::register_types();
        crate::compiled_root_dock_info_debug_view::populate(None, &self.to_ref())
            .unwrap_or_else(|error| panic!("{error}"));
    }
}
