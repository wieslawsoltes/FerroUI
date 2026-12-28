//! The root FerroUI has for a class of .NET that derives from `TopLevel`, which brings its platform with it.

use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{FerroObjectImpl, Ref, StyledElementImpl, VisualImpl};
use ferroui_controls::platform::PlatformManager;
use ferroui_controls::primitives::TemplatedControlImpl;
use ferroui_controls::{ContentControlImpl, ControlImpl, TopLevel, TopLevelImpl};

/// A root whose platform is in .NET. What it has of the platform of FerroUI is that of a control tree in the surface of somebody else.
#[repr(C)]
pub struct ManagedTopLevel {
    base: TopLevel,
}

ferroui_base::ferro_class!(ManagedTopLevel: TopLevel);
ferroui_base::ferro_class_info!(ManagedTopLevel { new: ManagedTopLevel::new });
ferroui_base::ferro_impl_classes!(
    ManagedTopLevel: FerroObjectImpl,
    StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl,
    TemplatedControlImpl,
    ContentControlImpl,
    TopLevelImpl
);

impl ManagedTopLevel {
    fn new() -> Ref<Self> {
        ferroui_base::instantiate!(Self { base: TopLevel::construct(PlatformManager::create_embeddable_top_level()) })
    }
}
