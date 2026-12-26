//! The haptic feedback of the browser: `navigator.vibrate` where the browser has it (#1838, part
//! of #1834; docs/porting/native-os-integration.md).
//!
//! Not in the original, whose browser backend has no platform feedback. Chromium on Android
//! vibrates; Safari has no `vibrate` and desktop Firefox removed it, so there nothing happens and
//! the feedback answers `false`. A vibration motor is coarse next to the haptic engines of the
//! phones, so only the strong moments vibrate, each with one short pattern, and never a moment
//! that repeats while a finger moves (a selection tick, an alignment, a text handle): a long
//! press, a confirmation, a refusal and a threshold reached. The browser allows a vibration only
//! after the user has interacted with the page (sticky activation), which these moments follow.

use crate::interop::feedback_helper;
use ferroui_windowing_contracts::platform::{FeedbackAction, FeedbackType, IPlatformFeedback};

/// The vibration of a feedback, in milliseconds of vibration and pause, or `None` for a feedback
/// the browser leaves silent: anything but a haptic (or automatic) feedback of a long press, a
/// confirmation, a refusal or a threshold reached.
pub(crate) fn vibration_pattern(feedback: FeedbackAction, type_: FeedbackType) -> Option<&'static [u32]> {
    if !matches!(type_, FeedbackType::Haptic | FeedbackType::Auto) {
        return None;
    }
    if feedback == FeedbackAction::hold() {
        Some(&[25])
    } else if feedback == FeedbackAction::confirm() {
        Some(&[15])
    } else if feedback == FeedbackAction::reject() {
        Some(&[20, 60, 20])
    } else if feedback == FeedbackAction::threshold_reached() {
        Some(&[12])
    } else {
        None
    }
}

/// What the feedback asks of the page; replaced by a recorder in the tests.
pub(crate) trait IVibrator {
    /// `navigator.vibrate(pattern)` where the page has it and the user has interacted with it;
    /// whether the browser took the pattern.
    fn vibrate(&self, pattern: &[u32]) -> bool;
}

struct PageVibrator;

impl IVibrator for PageVibrator {
    fn vibrate(&self, pattern: &[u32]) -> bool {
        feedback_helper::vibrate(pattern)
    }
}

/// The platform feedback of a browser view.
pub(crate) struct BrowserPlatformFeedback {
    vibrator: Box<dyn IVibrator>,
}

impl BrowserPlatformFeedback {
    pub(crate) fn new() -> Self {
        Self::with_vibrator(Box::new(PageVibrator))
    }

    pub(crate) fn with_vibrator(vibrator: Box<dyn IVibrator>) -> Self {
        Self { vibrator }
    }
}

impl IPlatformFeedback for BrowserPlatformFeedback {
    fn perform(&self, feedback: FeedbackAction, type_: FeedbackType) -> bool {
        match vibration_pattern(feedback, type_) {
            Some(pattern) => self.vibrator.vibrate(pattern),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Recorder {
        patterns: Rc<RefCell<Vec<Vec<u32>>>>,
        supported: bool,
    }

    impl IVibrator for Recorder {
        fn vibrate(&self, pattern: &[u32]) -> bool {
            self.patterns.borrow_mut().push(pattern.to_vec());
            self.supported
        }
    }

    fn feedback(supported: bool) -> (BrowserPlatformFeedback, Rc<RefCell<Vec<Vec<u32>>>>) {
        let patterns = Rc::new(RefCell::new(Vec::new()));
        let feedback =
            BrowserPlatformFeedback::with_vibrator(Box::new(Recorder { patterns: patterns.clone(), supported }));
        (feedback, patterns)
    }

    #[test]
    fn only_the_strong_moments_vibrate_and_each_briefly() {
        for action in [
            FeedbackAction::hold(),
            FeedbackAction::confirm(),
            FeedbackAction::reject(),
            FeedbackAction::threshold_reached(),
        ] {
            let pattern = vibration_pattern(action, FeedbackType::Haptic).expect("a strong moment vibrates");
            assert!(pattern.iter().sum::<u32>() <= 100, "{action:?}: {pattern:?}");
            assert_eq!(vibration_pattern(action, FeedbackType::Auto), Some(pattern));
        }
        // Moments that repeat while a finger moves, and the ones a phone plays as a light tick.
        for action in [
            FeedbackAction::click(),
            FeedbackAction::selection_changed(),
            FeedbackAction::toggle_on(),
            FeedbackAction::toggle_off(),
            FeedbackAction::alignment(),
            FeedbackAction::level_changed(),
            FeedbackAction::text_handle_move(),
        ] {
            assert_eq!(vibration_pattern(action, FeedbackType::Haptic), None, "{action:?}");
        }
    }

    #[test]
    fn sound_and_no_feedback_never_vibrate() {
        for type_ in [FeedbackType::None, FeedbackType::Sound] {
            assert_eq!(vibration_pattern(FeedbackAction::hold(), type_), None, "{type_:?}");
        }
    }

    #[test]
    fn the_feedback_vibrates_and_answers_what_the_browser_answers() {
        let (supported, patterns) = feedback(true);
        assert!(supported.perform(FeedbackAction::reject(), FeedbackType::Haptic));
        assert!(!supported.perform(FeedbackAction::selection_changed(), FeedbackType::Haptic));
        assert_eq!(*patterns.borrow(), [vec![20, 60, 20]]);

        // Safari and desktop Firefox have no `vibrate`: nothing is performed.
        let (unsupported, _) = feedback(false);
        assert!(!unsupported.perform(FeedbackAction::hold(), FeedbackType::Haptic));
    }
}
