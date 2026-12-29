//! What an object of an application's class is made as where its class in FerroUI is abstract.

use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{FerroObjectImpl, Ref, StyledElementImpl, VisualImpl};
use ferroui_controls::primitives::{FlyoutBase, FlyoutBaseImpl, RangeBase, TemplatedControlImpl};
use ferroui_controls::ControlImpl;

/// The range of a class of .NET, which has the template of that class and no parts of its own.
#[repr(C)]
pub struct ManagedRange {
    base: RangeBase,
}

ferroui_base::ferro_class!(ManagedRange: RangeBase);
ferroui_base::ferro_class_info!(ManagedRange { new: ManagedRange::new });
ferroui_base::ferro_impl_classes!(
    ManagedRange: FerroObjectImpl,
    StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl,
    TemplatedControlImpl
);

/// The flyout of a class of .NET, which shows and hides it.
#[repr(C)]
pub struct ManagedFlyout {
    base: FlyoutBase,
}

ferroui_base::ferro_class!(ManagedFlyout: FlyoutBase);
ferroui_base::ferro_class_info!(ManagedFlyout { new: ManagedFlyout::new });
ferroui_base::ferro_impl_classes!(ManagedFlyout: FerroObjectImpl, FlyoutBaseImpl);

impl ManagedFlyout {
    fn new() -> Ref<Self> {
        ferroui_base::instantiate(Self { base: FlyoutBase::construct() })
    }
}

impl ManagedRange {
    fn new() -> Ref<Self> {
        ferroui_base::instantiate!(Self { base: RangeBase::construct() })
    }
}
