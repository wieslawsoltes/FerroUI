//! `HapticFeedback`: the haptic feedback of the platform at the moments the controls give it
//! (docs/porting/native-os-integration.md, #1835). Not in the original: there only
//! `PlatformFeedback` exists, and it gives nothing unless an element asks for it.
//!
//! The feedback is the platform feedback of the top level (`IPlatformFeedback`, an optional
//! feature of its platform implementation) performed as `FeedbackType::Haptic`; a control asks
//! for it only at the moment it plays, so nothing is looked up or created before, and nothing at
//! all where the platform has no feedback.

use crate::platform::{platform_feedback_of, FeedbackAction, FeedbackType, PlatformFeedback};
use ferroui_base::input::{InputElement, PointerType};
use ferroui_base::{
    ferro_properties, ferro_property, ferro_static_type, AttachedProperty, FerroProperty, StyledPropertyOptions,
};
use std::sync::OnceLock;

/// The kinds of haptic feedback, the moments at which a control plays one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum HapticFeedbackType {
    /// A press that acted: a check box or a radio button tapped.
    #[default]
    Click = 0,
    /// A press held until it acted: a context menu opened by holding.
    LongPress = 1,
    /// A value changed by one selection step: a tick or a snap point of a slider, an item of a
    /// date or time picker.
    SelectionChanged = 2,
    /// A switch turned on.
    ToggleOn = 3,
    /// A switch turned off.
    ToggleOff = 4,
    /// An action that completed.
    Confirm = 5,
    /// An action that was refused or failed.
    Reject = 6,
    /// A gesture that passed the distance at which it acts: pull to refresh.
    ThresholdReached = 7,
    /// A dragged object that snapped into alignment or reached a limit: a grid splitter, the
    /// pane of a drawer.
    Alignment = 8,
    /// A pressure or zoom level that changed.
    LevelChanged = 9,
    /// A dragged text selection or caret handle that moved to another character.
    TextHandleMove = 10,
}

ferroui_base::ferro_markup_enum!(
    HapticFeedbackType {
        Click, LongPress, SelectionChanged, ToggleOn, ToggleOff, Confirm, Reject, ThresholdReached, Alignment,
        LevelChanged, TextHandleMove,
    },
    { namespace: "FerroUI.Controls" }
);

impl HapticFeedbackType {
    /// The action of the platform feedback that plays this kind.
    pub const fn action(self) -> FeedbackAction {
        match self {
            Self::Click => FeedbackAction::click(),
            Self::LongPress => FeedbackAction::hold(),
            Self::SelectionChanged => FeedbackAction::selection_changed(),
            Self::ToggleOn => FeedbackAction::toggle_on(),
            Self::ToggleOff => FeedbackAction::toggle_off(),
            Self::Confirm => FeedbackAction::confirm(),
            Self::Reject => FeedbackAction::reject(),
            Self::ThresholdReached => FeedbackAction::threshold_reached(),
            Self::Alignment => FeedbackAction::alignment(),
            Self::LevelChanged => FeedbackAction::level_changed(),
            Self::TextHandleMove => FeedbackAction::text_handle_move(),
        }
    }
}

/// Plays the haptic feedback of the platform, and holds `HapticFeedback.IsEnabled`, the choice of
/// whether the controls play it.
///
/// With `IsEnabled` `true` (the default) the controls play the platform's haptic feedback at the
/// moments the platform's own controls do: a toggle switch turned on or off, a check box or a
/// radio button tapped, a slider reaching a tick or a snap point, a date or time picker moving to
/// another item, a context menu opened by holding, pull to refresh reaching its threshold, a grid
/// splitter reaching its limit or an increment, a drawer snapping open or closed. The platform
/// plays nothing where it has no haptics or where the user turned them off. With `false` nothing
/// plays, and the haptic part of `PlatformFeedback.FeedbackType` (`Auto`, `Haptic`) is not
/// performed either. The value is inherited, so one setter on a window, a page or an application
/// style applies to every control below it.
///
/// Applications play feedback for their own moments with [`HapticFeedback::perform`].
pub struct HapticFeedback;

ferro_static_type!(HapticFeedback);

ferro_properties! { impl HapticFeedback, also [HapticFeedback::enable] {
    ferro_property!(
        /// Defines the `IsEnabled` attached property.
        pub fn is_enabled_property() -> AttachedProperty<bool> {
            FerroProperty::register_attached_with::<HapticFeedback, InputElement, _>(
                "IsEnabled",
                StyledPropertyOptions::new(true).inherits(true),
            )
        }
    );
}}

/// The `perform_feedback` of `PlatformFeedbackExtensions` that follows `HapticFeedback.IsEnabled`,
/// stated when the class is initialised (its property is first used): the common path of
/// `perform_feedback` names only this, so an application that never uses `HapticFeedback` links
/// none of it (docs/binary-size.md, section 10, rule 10).
static PERFORM_FEEDBACK: OnceLock<fn(&InputElement, FeedbackAction) -> bool> = OnceLock::new();

/// The `perform_feedback` that follows `HapticFeedback.IsEnabled`, once `HapticFeedback` is in use.
#[inline]
pub(crate) fn stated_perform_feedback() -> Option<fn(&InputElement, FeedbackAction) -> bool> {
    // The unit tests of the crate share one process: they run with `HapticFeedback` in use, so
    // that a test does not depend on the ones that ran before it.
    #[cfg(test)]
    HapticFeedback::enable();
    PERFORM_FEEDBACK.get().copied()
}

/// `perform_feedback` with `HapticFeedback` (#1835): with `IsEnabled` `false` the haptic part is
/// left out (`Auto` performs `Sound`, `Haptic` nothing), and a hold also performs the haptic long
/// press where the type has no haptic part (`None`, `Sound`).
fn perform_feedback_with_haptics(element: &InputElement, feedback_action: FeedbackAction) -> bool {
    let feedback = PlatformFeedback::get_feedback_type(element);
    // A hold plays the long press even where the element asks for no feedback of its own.
    let is_hold = feedback_action == FeedbackAction::hold();
    if feedback == FeedbackType::None && !is_hold {
        return false;
    }
    let Some(platform_feedback) = platform_feedback_of(element) else {
        return false;
    };
    let haptics = HapticFeedback::get_is_enabled(element);
    let feedback = match feedback {
        FeedbackType::Auto if !haptics => FeedbackType::Sound,
        FeedbackType::Haptic if !haptics => FeedbackType::None,
        feedback => feedback,
    };
    let mut performed = feedback != FeedbackType::None && platform_feedback.perform(feedback_action, feedback);
    if is_hold && haptics && matches!(feedback, FeedbackType::None | FeedbackType::Sound) {
        performed |= platform_feedback.perform(feedback_action, FeedbackType::Haptic);
    }
    performed
}

impl HapticFeedback {
    /// States the `perform_feedback` that follows `IsEnabled`; named by the `ferro_properties!`
    /// block, so it runs with the class initialisation, which the first use of the property runs.
    fn enable() {
        PERFORM_FEEDBACK.get_or_init(|| perform_feedback_with_haptics);
    }

    /// Whether the controls at `element` and below play haptic feedback.
    pub fn get_is_enabled(element: &InputElement) -> bool {
        element.get_value(Self::is_enabled_property())
    }

    /// Sets whether the controls at `element` and below play haptic feedback.
    pub fn set_is_enabled(element: &InputElement, value: bool) {
        element.set_value(Self::is_enabled_property(), value);
    }

    /// Plays the haptic feedback `feedback_type` for `element`, through the platform feedback of
    /// its top level. Returns whether the platform played it: `false` when `element` is in no top
    /// level, its platform has no feedback or none for this kind, or haptic feedback is turned
    /// off for it (`HapticFeedback.IsEnabled`).
    pub fn perform(element: &InputElement, feedback_type: HapticFeedbackType) -> bool {
        // The platform first: without one nothing else is read.
        let Some(platform) = platform_feedback_of(element) else {
            return false;
        };
        Self::get_is_enabled(element) && platform.perform(feedback_type.action(), FeedbackType::Haptic)
    }

    /// The `Click` of a toggle button that a touch pressed or released into another state; a
    /// check box and a radio button call it after the handling of the press or the release of the
    /// button, with the state from before it.
    pub(crate) fn touch_toggled(
        element: &InputElement,
        pointer_type: PointerType,
        was_checked: Option<bool>,
        is_checked: Option<bool>,
    ) {
        if pointer_type == PointerType::Touch && was_checked != is_checked {
            Self::perform(element, HapticFeedbackType::Click);
        }
    }
}
