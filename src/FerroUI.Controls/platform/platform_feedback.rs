use super::{FeedbackAction, FeedbackType, IPlatformFeedback};
use crate::TopLevel;
use ferroui_base::input::InputElement;
use ferroui_base::platform::IOptionalFeatureProvider;
use ferroui_base::{ferro_property, AttachedProperty, FerroProperty};
use std::rc::Rc;

/// Defines the `FeedbackType` attached property: the kind of audible or
/// haptic feedback an input element gives for user interactions.
pub struct PlatformFeedback;

ferroui_base::ferro_static_type!(PlatformFeedback);

ferroui_base::ferro_properties! { impl PlatformFeedback {
    ferro_property!(
        /// Defines the `FeedbackType` attached property.
        pub fn feedback_type_property() -> AttachedProperty<FeedbackType> {
            FerroProperty::register_attached::<PlatformFeedback, InputElement, _>("FeedbackType", FeedbackType::None)
        }
    );
} }

impl PlatformFeedback {
    /// Sets the value of the attached `FeedbackType` property.
    pub fn set_feedback_type(control: &InputElement, feedback_type: FeedbackType) {
        control.set_value(Self::feedback_type_property(), feedback_type)
    }

    /// Gets the value of the attached `FeedbackType` property.
    pub fn get_feedback_type(control: &InputElement) -> FeedbackType {
        control.get_value(Self::feedback_type_property())
    }
}

/// Platform feedback on input elements.
pub trait PlatformFeedbackExtensions {
    /// Performs the specified [`FeedbackAction`] on this input element. The
    /// type of feedback to perform is defined by the `FeedbackType`
    /// attached property. Not upstream (#1835): with `HapticFeedback.IsEnabled` `false` the
    /// haptic part is left out (`Auto` performs `Sound`, `Haptic` nothing), and a hold also
    /// performs the haptic long press where the type has no haptic part (`None`, `Sound`).
    ///
    /// Returns true if the platform performed the requested feedback; false
    /// otherwise.
    fn perform_feedback(&self, feedback_action: FeedbackAction) -> bool;
}

impl PlatformFeedbackExtensions for InputElement {
    fn perform_feedback(&self, feedback_action: FeedbackAction) -> bool {
        // Not upstream (#1835): once `HapticFeedback` is in use (its property registered: an
        // application or a control that plays haptics, or a page that sets `IsEnabled`), the
        // feedback follows `HapticFeedback.IsEnabled` (`haptic_feedback.rs`); until then it is
        // upstream's, and this path names nothing of `HapticFeedback`.
        if let Some(perform) = crate::haptic_feedback::stated_perform_feedback() {
            return perform(self, feedback_action);
        }
        let feedback = PlatformFeedback::get_feedback_type(self);
        if feedback == FeedbackType::None {
            return false;
        }
        match platform_feedback_of(self) {
            Some(platform_feedback) => platform_feedback.perform(feedback_action, feedback),
            None => false,
        }
    }
}

/// The platform feedback of the top level of `element`, if it is in one whose platform has one.
pub(crate) fn platform_feedback_of(element: &InputElement) -> Option<Rc<dyn IPlatformFeedback>> {
    let platform_impl = TopLevel::get_top_level(Some(element))?.platform_impl()?;
    let provider: &dyn IOptionalFeatureProvider = &*platform_impl;
    provider.try_get::<dyn IPlatformFeedback>()
}
