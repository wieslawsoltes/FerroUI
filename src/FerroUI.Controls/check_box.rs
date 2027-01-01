use crate::primitives::{TemplatedControlImpl, ToggleButton, ToggleButtonImpl};
use crate::platform::{FeedbackType, PlatformFeedback};
use crate::{ButtonImpl, ContentControlImpl, ControlImpl, HapticFeedback};
use ferroui_base::input::{InputElementImpl, InputElementImplExt, PointerPressedEventArgs, PointerReleasedEventArgs};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref, StyledElementImpl, VisualImpl,
};

/// A check box control.
#[repr(C)]
pub struct CheckBox {
    base: ToggleButton,
}

ferro_class!(CheckBox: ToggleButton);
ferroui_base::ferro_class_info!(CheckBox { new: CheckBox::new });
ferro_impl_classes!(
    CheckBox: FerroObjectImpl,
    StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    ControlImpl,
    TemplatedControlImpl,
    ContentControlImpl,
    ButtonImpl,
    ToggleButtonImpl
);

#[ferroui_base::ferro_override]
impl InputElementImpl for CheckBox {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        let was_checked = this.is_checked();
        Self::parent_on_pointer_pressed(this, e);
        HapticFeedback::touch_toggled(this, e.pointer().type_(), was_checked, this.is_checked());
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        let was_checked = this.is_checked();
        Self::parent_on_pointer_released(this, e);
        HapticFeedback::touch_toggled(this, e.pointer().type_(), was_checked, this.is_checked());
    }
}

impl CheckBox {
    fn static_constructor() {
        // Not upstream (#1835): the click of a check box is its sound; its haptic is the touch
        // click of `HapticFeedback`.
        PlatformFeedback::feedback_type_property().override_default_value::<CheckBox>(FeedbackType::Sound);
        crate::visual_state::state_mappers::register::<CheckBox>(crate::visual_state::state_mappers::check_box);
        crate::automation::AutomationProperties::control_type_override_property()
            .override_default_value::<CheckBox>(Some(crate::automation::peers::AutomationControlType::CheckBox));
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: ToggleButton::construct() }
    }

    /// Creates a check box.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }
}
