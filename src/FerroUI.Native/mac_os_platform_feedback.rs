//! The feedback of the platform on macOS (#1837, docs/porting/native-os-integration.md, section
//! 3.4): the patterns of the default performer of `NSHapticFeedbackManager`, played on a Force
//! Touch trackpad through the native top level (`IFrnHapticFeedback`). A value that snaps
//! (`SelectionChanged`, `Alignment`) plays `alignment`, a level that changes (`LevelChanged`)
//! plays `levelChange`. macOS has no sound for a click and no haptic for the moments of a phone
//! (a toggle, a confirmation, a long press, a pull past its threshold): those perform nothing.

use crate::interop::*;
use ferroui_windowing_contracts::platform::{FeedbackAction, FeedbackType, IPlatformFeedback};
use ferroui_microcom::ComPtr;

/// The pattern of the trackpad that plays `feedback` of `type_`, if one does.
pub(crate) fn haptic_pattern(feedback: FeedbackAction, type_: FeedbackType) -> Option<FrnHapticFeedbackPattern> {
    if !matches!(type_, FeedbackType::Haptic | FeedbackType::Auto) {
        return None;
    }
    if feedback == FeedbackAction::selection_changed() || feedback == FeedbackAction::alignment() {
        Some(FrnHapticFeedbackPattern::FrnHapticFeedbackPatternAlignment)
    } else if feedback == FeedbackAction::level_changed() {
        Some(FrnHapticFeedbackPattern::FrnHapticFeedbackPatternLevelChange)
    } else {
        None
    }
}

/// What the feedback asks of the native top level.
pub(crate) trait INativeHapticFeedback {
    /// Plays `pattern`; `false` when the native library cannot.
    fn perform(&self, pattern: FrnHapticFeedbackPattern) -> bool;
}

impl INativeHapticFeedback for ComPtr<IFrnHapticFeedback> {
    fn perform(&self, pattern: FrnHapticFeedbackPattern) -> bool {
        self.perform_haptic_feedback(pattern).is_ok()
    }
}

/// The feedback of the platform of a macOS top level, made when a control first asks for it.
pub(crate) struct MacPlatformFeedback {
    native: Box<dyn INativeHapticFeedback>,
}

impl MacPlatformFeedback {
    pub(crate) fn new(native: Box<dyn INativeHapticFeedback>) -> Self {
        Self { native }
    }
}

impl IPlatformFeedback for MacPlatformFeedback {
    fn perform(&self, feedback: FeedbackAction, type_: FeedbackType) -> bool {
        haptic_pattern(feedback, type_).is_some_and(|pattern| self.native.perform(pattern))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Native(Rc<RefCell<Vec<i32>>>, bool);

    impl INativeHapticFeedback for Native {
        fn perform(&self, pattern: FrnHapticFeedbackPattern) -> bool {
            self.0.borrow_mut().push(pattern.0);
            self.1
        }
    }

    fn pattern(feedback: FeedbackAction, type_: FeedbackType) -> Option<i32> {
        haptic_pattern(feedback, type_).map(|pattern| pattern.0)
    }

    #[test]
    fn the_patterns_are_the_ones_of_appkit() {
        // NSHapticFeedbackPatternGeneric, Alignment and LevelChange.
        assert_eq!(FrnHapticFeedbackPattern::FrnHapticFeedbackPatternGeneric.0, 0);
        assert_eq!(FrnHapticFeedbackPattern::FrnHapticFeedbackPatternAlignment.0, 1);
        assert_eq!(FrnHapticFeedbackPattern::FrnHapticFeedbackPatternLevelChange.0, 2);
    }

    #[test]
    fn snapping_plays_alignment_and_a_level_plays_level_change() {
        for type_ in [FeedbackType::Haptic, FeedbackType::Auto] {
            assert_eq!(pattern(FeedbackAction::selection_changed(), type_), Some(1));
            assert_eq!(pattern(FeedbackAction::alignment(), type_), Some(1));
            assert_eq!(pattern(FeedbackAction::level_changed(), type_), Some(2));
        }
    }

    #[test]
    fn the_moments_of_a_phone_and_the_sounds_play_nothing() {
        let phone_only = [
            FeedbackAction::click(),
            FeedbackAction::hold(),
            FeedbackAction::toggle_on(),
            FeedbackAction::toggle_off(),
            FeedbackAction::confirm(),
            FeedbackAction::reject(),
            FeedbackAction::threshold_reached(),
            FeedbackAction::text_handle_move(),
        ];
        for feedback in phone_only {
            assert_eq!(pattern(feedback, FeedbackType::Haptic), None, "{}", feedback.key());
            assert_eq!(pattern(feedback, FeedbackType::Auto), None, "{}", feedback.key());
        }
        for type_ in [FeedbackType::None, FeedbackType::Sound] {
            assert_eq!(pattern(FeedbackAction::alignment(), type_), None);
            assert_eq!(pattern(FeedbackAction::level_changed(), type_), None);
        }
    }

    #[test]
    fn the_feedback_is_performed_only_when_the_native_library_plays_it() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let feedback = MacPlatformFeedback::new(Box::new(Native(log.clone(), true)));
        assert!(feedback.perform(FeedbackAction::selection_changed(), FeedbackType::Haptic));
        assert!(feedback.perform(FeedbackAction::level_changed(), FeedbackType::Auto));
        assert!(!feedback.perform(FeedbackAction::toggle_on(), FeedbackType::Haptic));
        assert!(!feedback.perform(FeedbackAction::alignment(), FeedbackType::Sound));
        assert_eq!(*log.borrow(), [1, 2]);

        let refused = MacPlatformFeedback::new(Box::new(Native(log.clone(), false)));
        assert!(!refused.perform(FeedbackAction::alignment(), FeedbackType::Haptic));
        assert_eq!(*log.borrow(), [1, 2, 1]);
    }
}
