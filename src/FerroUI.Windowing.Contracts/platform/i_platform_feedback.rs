/// Performs audible or haptic feedback for user interactions.
pub trait IPlatformFeedback {
    /// Performs the feedback; returns whether it was performed.
    fn perform(&self, feedback: FeedbackAction, type_: FeedbackType) -> bool;
}

/// The kind of feedback an element gives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum FeedbackType {
    #[default]
    None = 0,
    Auto = 1,
    Sound = 2,
    Haptic = 3,
}

/// An interaction that feedback can be given for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FeedbackAction {
    key: &'static str,
}

/// The moments of the haptic feedback of `HapticFeedback` (#1835), which
/// `HapticFeedbackType` names. A platform without a feedback for one of them
/// performs none and answers `false`.
impl FeedbackAction {
    /// A value changed by one selection step: a tick or a snap point of a
    /// slider, an item of a looping selector.
    pub const fn selection_changed() -> Self {
        Self { key: "SelectionChanged" }
    }

    /// A switch turned on.
    pub const fn toggle_on() -> Self {
        Self { key: "ToggleOn" }
    }

    /// A switch turned off.
    pub const fn toggle_off() -> Self {
        Self { key: "ToggleOff" }
    }

    /// An action that completed.
    pub const fn confirm() -> Self {
        Self { key: "Confirm" }
    }

    /// An action that was refused or failed.
    pub const fn reject() -> Self {
        Self { key: "Reject" }
    }

    /// A gesture that passed the distance at which it acts: pull to refresh,
    /// the start of a drag.
    pub const fn threshold_reached() -> Self {
        Self { key: "ThresholdReached" }
    }

    /// A dragged object that snapped into alignment, or reached a limit.
    pub const fn alignment() -> Self {
        Self { key: "Alignment" }
    }

    /// A pressure or zoom level that changed.
    pub const fn level_changed() -> Self {
        Self { key: "LevelChanged" }
    }
}

impl FeedbackAction {
    /// The key that identifies the action. For platform backends.
    pub const fn key(&self) -> &'static str {
        self.key
    }

    /// The feedback of a click.
    pub const fn click() -> Self {
        Self { key: "Click" }
    }

    /// The feedback of holding.
    pub const fn hold() -> Self {
        Self { key: "Hold" }
    }

    /// The feedback of a dragged text selection or caret handle that moved to another character
    /// (#1794). Platforms without such a feedback perform none.
    pub const fn text_handle_move() -> Self {
        Self { key: "TextHandleMove" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_are_identified_by_their_key() {
        assert_eq!(FeedbackAction::click().key(), "Click");
        assert_eq!(FeedbackAction::hold().key(), "Hold");
        assert_eq!(FeedbackAction::click(), FeedbackAction::click());
        assert_ne!(FeedbackAction::click(), FeedbackAction::hold());
    }

    #[test]
    fn the_haptic_actions_have_distinct_keys() {
        let actions = [
            FeedbackAction::click(),
            FeedbackAction::hold(),
            FeedbackAction::selection_changed(),
            FeedbackAction::toggle_on(),
            FeedbackAction::toggle_off(),
            FeedbackAction::confirm(),
            FeedbackAction::reject(),
            FeedbackAction::threshold_reached(),
            FeedbackAction::alignment(),
            FeedbackAction::level_changed(),
            FeedbackAction::text_handle_move(),
        ];
        let keys: std::collections::HashSet<_> = actions.iter().map(|action| action.key()).collect();
        assert_eq!(actions.len(), keys.len());
        assert_eq!("SelectionChanged", FeedbackAction::selection_changed().key());
        assert_eq!("TextHandleMove", FeedbackAction::text_handle_move().key());
    }
}
