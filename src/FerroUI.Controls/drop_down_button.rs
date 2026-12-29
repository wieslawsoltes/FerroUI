use crate::primitives::TemplatedControlImpl;
use crate::{Button, ButtonImpl, ButtonImplExt, ContentControlImpl, ControlImpl};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref, StyledElementImpl, VisualImpl,
};

/// A button with an added drop-down chevron to visually indicate it has a
/// flyout with additional actions.
#[repr(C)]
pub struct DropDownButton {
    base: Button,
}

ferro_class!(DropDownButton: Button);
ferroui_base::ferro_class_info!(DropDownButton { new: DropDownButton::new });
ferro_impl_classes!(
    DropDownButton: FerroObjectImpl,
    StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl,
    TemplatedControlImpl,
    ContentControlImpl
);

ferroui_base::ferro_overrides! { impl ButtonImpl for DropDownButton {
    // A flyout whose content is a drawn picker, or a menu of radio items of one group, shows the
    // picker of the platform in place of the flyout (#1852). Kept on `DropDownButton` (and
    // `SplitButton`) so plain `Button` and `TextBox` (which references `MenuFlyout`) link none of
    // the picker path.
    fn open_flyout(this: &Self) {
        if let Some(flyout) = this.flyout() {
            if crate::PlatformPicker::try_show_for_button_flyout(this, &flyout) {
                return;
            }
        }
        Self::parent_open_flyout(this);
    }
} }

impl DropDownButton {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: Button::construct() }
    }

    /// Creates a drop-down button.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }
}
