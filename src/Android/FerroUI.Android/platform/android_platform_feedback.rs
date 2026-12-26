//! The feedback of the platform for an action of the user: a click sound,
//! a vibration.
//!
//! Every kind of `FeedbackAction` maps to the `HapticFeedbackConstants` constant that fits it best
//! on the API level of the device (#1836, docs/porting/native-os-integration.md, section 3.4): the
//! newer constants (`CONFIRM` and `REJECT` from API 30, `TOGGLE_ON`, `TOGGLE_OFF`,
//! `GESTURE_THRESHOLD_ACTIVATE`, `SEGMENT_TICK` and `SEGMENT_FREQUENT_TICK` from API 34) fall back
//! to an older one that feels alike, or to none, on older levels. The feedback is one call of
//! `View.performHapticFeedback(int)` on the view of the top level, which needs no `VIBRATE`
//! permission and plays nothing where the user turned touch feedback off; the click sound is
//! `View.playSoundEffect(SoundEffectConstants.CLICK)`, which follows the touch sounds setting, as
//! the buttons of the platform do.

use ferroui_windowing_contracts::platform::{FeedbackAction, FeedbackType, IPlatformFeedback};

/// `SoundEffectConstants.CLICK`.
pub(crate) const SOUND_EFFECT_CLICK: i32 = 0;

/// `HapticFeedbackConstants.LONG_PRESS` (API 3).
pub(crate) const FEEDBACK_LONG_PRESS: i32 = 0;
/// `HapticFeedbackConstants.VIRTUAL_KEY` (API 5).
pub(crate) const FEEDBACK_VIRTUAL_KEY: i32 = 1;
/// `HapticFeedbackConstants.CLOCK_TICK` (API 21).
pub(crate) const FEEDBACK_CLOCK_TICK: i32 = 4;
/// `HapticFeedbackConstants.CONTEXT_CLICK` (API 23).
pub(crate) const FEEDBACK_CONTEXT_CLICK: i32 = 6;
/// `HapticFeedbackConstants.TEXT_HANDLE_MOVE` (API 27).
pub(crate) const FEEDBACK_TEXT_HANDLE_MOVE: i32 = 9;
/// `HapticFeedbackConstants.CONFIRM` (API 30).
pub(crate) const FEEDBACK_CONFIRM: i32 = 16;
/// `HapticFeedbackConstants.REJECT` (API 30).
pub(crate) const FEEDBACK_REJECT: i32 = 17;
/// `HapticFeedbackConstants.TOGGLE_ON` (API 34).
pub(crate) const FEEDBACK_TOGGLE_ON: i32 = 21;
/// `HapticFeedbackConstants.TOGGLE_OFF` (API 34).
pub(crate) const FEEDBACK_TOGGLE_OFF: i32 = 22;
/// `HapticFeedbackConstants.GESTURE_THRESHOLD_ACTIVATE` (API 34).
pub(crate) const FEEDBACK_GESTURE_THRESHOLD_ACTIVATE: i32 = 23;
/// `HapticFeedbackConstants.SEGMENT_TICK` (API 34).
pub(crate) const FEEDBACK_SEGMENT_TICK: i32 = 26;
/// `HapticFeedbackConstants.SEGMENT_FREQUENT_TICK` (API 34).
pub(crate) const FEEDBACK_SEGMENT_FREQUENT_TICK: i32 = 27;

/// `Build.VERSION_CODES.M`.
const API_23: i32 = 23;
/// `Build.VERSION_CODES.O_MR1`.
const API_27: i32 = 27;
/// `Build.VERSION_CODES.R`.
const API_30: i32 = 30;
/// `Build.VERSION_CODES.UPSIDE_DOWN_CAKE`.
const API_34: i32 = 34;

/// The `HapticFeedbackConstants` constant of `feedback` on the API level `api_level`, or `None`
/// where the level has no constant for it (and for an action that is not a haptic one).
///
/// | Action | API 34 | API 30 | API 27 | API 23 | older |
/// |---|---|---|---|---|---|
/// | `Click` | `CONTEXT_CLICK` | `CONTEXT_CLICK` | `CONTEXT_CLICK` | `CONTEXT_CLICK` | `VIRTUAL_KEY` |
/// | `Hold` | `LONG_PRESS` | `LONG_PRESS` | `LONG_PRESS` | `LONG_PRESS` | `LONG_PRESS` |
/// | `SelectionChanged` | `SEGMENT_FREQUENT_TICK` | `CLOCK_TICK` | `CLOCK_TICK` | `CLOCK_TICK` | `CLOCK_TICK` |
/// | `ToggleOn` | `TOGGLE_ON` | `CONTEXT_CLICK` | `CONTEXT_CLICK` | `CONTEXT_CLICK` | `VIRTUAL_KEY` |
/// | `ToggleOff` | `TOGGLE_OFF` | `CLOCK_TICK` | `CLOCK_TICK` | `CLOCK_TICK` | `CLOCK_TICK` |
/// | `Confirm` | `CONFIRM` | `CONFIRM` | `VIRTUAL_KEY` | `VIRTUAL_KEY` | `VIRTUAL_KEY` |
/// | `Reject` | `REJECT` | `REJECT` | `LONG_PRESS` | `LONG_PRESS` | `LONG_PRESS` |
/// | `ThresholdReached` | `GESTURE_THRESHOLD_ACTIVATE` | `LONG_PRESS` | `LONG_PRESS` | `LONG_PRESS` | `LONG_PRESS` |
/// | `Alignment` | `SEGMENT_TICK` | `CONTEXT_CLICK` | `CONTEXT_CLICK` | `CONTEXT_CLICK` | `CLOCK_TICK` |
/// | `LevelChanged` | `SEGMENT_TICK` | `CONTEXT_CLICK` | `CONTEXT_CLICK` | `CONTEXT_CLICK` | `CLOCK_TICK` |
/// | `TextHandleMove` | `TEXT_HANDLE_MOVE` | `TEXT_HANDLE_MOVE` | `TEXT_HANDLE_MOVE` | none | none |
///
/// The fallbacks keep the character of the newer constant: a light tick for the frequent steps,
/// a short click for an action that completed or a switch turned on, the stronger long press for a
/// refusal and for a gesture that passed its threshold.
pub(crate) fn haptic_constant(feedback: FeedbackAction, api_level: i32) -> Option<i32> {
    // A short, crisp click; `CONTEXT_CLICK` exists from API 23.
    let click = if api_level >= API_23 { FEEDBACK_CONTEXT_CLICK } else { FEEDBACK_VIRTUAL_KEY };
    // A snap to one of a few positions; `CLOCK_TICK` below API 23, where `CONTEXT_CLICK` is missing.
    let segment = if api_level >= API_34 {
        FEEDBACK_SEGMENT_TICK
    } else if api_level >= API_23 {
        FEEDBACK_CONTEXT_CLICK
    } else {
        FEEDBACK_CLOCK_TICK
    };

    let constant = if feedback == FeedbackAction::click() {
        click
    } else if feedback == FeedbackAction::hold() {
        FEEDBACK_LONG_PRESS
    } else if feedback == FeedbackAction::selection_changed() {
        if api_level >= API_34 { FEEDBACK_SEGMENT_FREQUENT_TICK } else { FEEDBACK_CLOCK_TICK }
    } else if feedback == FeedbackAction::toggle_on() {
        if api_level >= API_34 { FEEDBACK_TOGGLE_ON } else { click }
    } else if feedback == FeedbackAction::toggle_off() {
        if api_level >= API_34 { FEEDBACK_TOGGLE_OFF } else { FEEDBACK_CLOCK_TICK }
    } else if feedback == FeedbackAction::confirm() {
        if api_level >= API_30 { FEEDBACK_CONFIRM } else { FEEDBACK_VIRTUAL_KEY }
    } else if feedback == FeedbackAction::reject() {
        if api_level >= API_30 { FEEDBACK_REJECT } else { FEEDBACK_LONG_PRESS }
    } else if feedback == FeedbackAction::threshold_reached() {
        if api_level >= API_34 { FEEDBACK_GESTURE_THRESHOLD_ACTIVATE } else { FEEDBACK_LONG_PRESS }
    } else if feedback == FeedbackAction::alignment() || feedback == FeedbackAction::level_changed() {
        segment
    } else if feedback == FeedbackAction::text_handle_move() {
        if api_level >= API_27 {
            FEEDBACK_TEXT_HANDLE_MOVE
        } else {
            return None;
        }
    } else {
        return None;
    };
    Some(constant)
}

/// The view the feedback is performed on.
pub(crate) trait IFeedbackView {
    /// `view.playSoundEffect(effect)`.
    fn play_sound_effect(&self, effect: i32);
    /// `view.performHapticFeedback(feedback)`: whether the view performed it.
    fn perform_haptic_feedback(&self, feedback: i32) -> bool;
}

pub(crate) struct AndroidPlatformFeedback {
    view: Box<dyn IFeedbackView>,
    /// `Build.VERSION.SDK_INT`, which picks the constants.
    api_level: i32,
}

impl AndroidPlatformFeedback {
    pub fn new(view: Box<dyn IFeedbackView>, api_level: i32) -> Self {
        Self { view, api_level }
    }
}

impl IPlatformFeedback for AndroidPlatformFeedback {
    fn perform(&self, feedback: FeedbackAction, type_: FeedbackType) -> bool {
        let play_sound = matches!(type_, FeedbackType::Auto | FeedbackType::Sound);
        let vibrate = matches!(type_, FeedbackType::Auto | FeedbackType::Haptic);

        // A click sounds, as the buttons of the platform do; only the click has a sound.
        if feedback == FeedbackAction::click() && play_sound {
            self.view.play_sound_effect(SOUND_EFFECT_CLICK);

            return true;
        }
        if !vibrate {
            return false;
        }
        match haptic_constant(feedback, self.api_level) {
            Some(constant) => self.view.perform_haptic_feedback(constant),
            None => false,
        }
    }
}

#[cfg(target_os = "android")]
pub(crate) use imp::ViewFeedback;

#[cfg(target_os = "android")]
mod imp {
    use super::IFeedbackView;
    use crate::interop::java::{call_boolean, call_void, JavaObject, JavaValue};

    /// A view of the system.
    pub(crate) struct ViewFeedback {
        view: JavaObject,
    }

    impl ViewFeedback {
        pub fn new(view: JavaObject) -> Self {
            Self { view }
        }
    }

    impl IFeedbackView for ViewFeedback {
        fn play_sound_effect(&self, effect: i32) {
            call_void(&self.view, "playSoundEffect", "(I)V", &[JavaValue::Int(effect)]);
        }

        fn perform_haptic_feedback(&self, feedback: i32) -> bool {
            call_boolean(&self.view, "performHapticFeedback", "(I)Z", &[JavaValue::Int(feedback)])
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no tests of the feedback.
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct View {
        calls: Rc<RefCell<Vec<String>>>,
        performs: bool,
    }

    impl IFeedbackView for View {
        fn play_sound_effect(&self, effect: i32) {
            self.calls.borrow_mut().push(format!("sound {effect}"));
        }

        fn perform_haptic_feedback(&self, feedback: i32) -> bool {
            self.calls.borrow_mut().push(format!("haptic {feedback}"));
            self.performs
        }
    }

    fn feedback(api_level: i32) -> (AndroidPlatformFeedback, Rc<RefCell<Vec<String>>>) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let view = View { calls: calls.clone(), performs: true };
        (AndroidPlatformFeedback::new(Box::new(view), api_level), calls)
    }

    const ALL: [FeedbackAction; 11] = [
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

    #[test]
    fn a_click_sounds_unless_it_is_haptic_and_a_hold_only_vibrates() {
        let (feedback, calls) = feedback(34);

        assert!(feedback.perform(FeedbackAction::click(), FeedbackType::Auto));
        assert!(feedback.perform(FeedbackAction::click(), FeedbackType::Sound));
        assert!(feedback.perform(FeedbackAction::click(), FeedbackType::Haptic));
        assert!(feedback.perform(FeedbackAction::hold(), FeedbackType::Auto));
        assert!(feedback.perform(FeedbackAction::hold(), FeedbackType::Haptic));
        assert!(!feedback.perform(FeedbackAction::hold(), FeedbackType::Sound));
        assert!(!feedback.perform(FeedbackAction::click(), FeedbackType::None));

        assert_eq!(*calls.borrow(), ["sound 0", "sound 0", "haptic 6", "haptic 0", "haptic 0"]);
    }

    #[test]
    fn api_34_uses_the_newest_constants() {
        let expected = [
            (FeedbackAction::click(), FEEDBACK_CONTEXT_CLICK),
            (FeedbackAction::hold(), FEEDBACK_LONG_PRESS),
            (FeedbackAction::selection_changed(), FEEDBACK_SEGMENT_FREQUENT_TICK),
            (FeedbackAction::toggle_on(), FEEDBACK_TOGGLE_ON),
            (FeedbackAction::toggle_off(), FEEDBACK_TOGGLE_OFF),
            (FeedbackAction::confirm(), FEEDBACK_CONFIRM),
            (FeedbackAction::reject(), FEEDBACK_REJECT),
            (FeedbackAction::threshold_reached(), FEEDBACK_GESTURE_THRESHOLD_ACTIVATE),
            (FeedbackAction::alignment(), FEEDBACK_SEGMENT_TICK),
            (FeedbackAction::level_changed(), FEEDBACK_SEGMENT_TICK),
            (FeedbackAction::text_handle_move(), FEEDBACK_TEXT_HANDLE_MOVE),
        ];
        for level in [34, 35, 36] {
            for (action, constant) in expected {
                assert_eq!(haptic_constant(action, level), Some(constant), "{} at API {level}", action.key());
            }
        }
    }

    #[test]
    fn api_30_to_33_keep_confirm_and_reject_and_fall_back_for_the_rest() {
        for level in 30..34 {
            assert_eq!(haptic_constant(FeedbackAction::confirm(), level), Some(FEEDBACK_CONFIRM));
            assert_eq!(haptic_constant(FeedbackAction::reject(), level), Some(FEEDBACK_REJECT));
            assert_eq!(haptic_constant(FeedbackAction::selection_changed(), level), Some(FEEDBACK_CLOCK_TICK));
            assert_eq!(haptic_constant(FeedbackAction::toggle_on(), level), Some(FEEDBACK_CONTEXT_CLICK));
            assert_eq!(haptic_constant(FeedbackAction::toggle_off(), level), Some(FEEDBACK_CLOCK_TICK));
            assert_eq!(haptic_constant(FeedbackAction::threshold_reached(), level), Some(FEEDBACK_LONG_PRESS));
            assert_eq!(haptic_constant(FeedbackAction::alignment(), level), Some(FEEDBACK_CONTEXT_CLICK));
            assert_eq!(haptic_constant(FeedbackAction::level_changed(), level), Some(FEEDBACK_CONTEXT_CLICK));
            assert_eq!(haptic_constant(FeedbackAction::text_handle_move(), level), Some(FEEDBACK_TEXT_HANDLE_MOVE));
        }
    }

    #[test]
    fn below_api_30_confirm_and_reject_fall_back() {
        for level in [26, 27, 28, 29] {
            assert_eq!(haptic_constant(FeedbackAction::confirm(), level), Some(FEEDBACK_VIRTUAL_KEY));
            assert_eq!(haptic_constant(FeedbackAction::reject(), level), Some(FEEDBACK_LONG_PRESS));
        }
    }

    #[test]
    fn the_text_handle_has_no_feedback_below_api_27() {
        assert_eq!(haptic_constant(FeedbackAction::text_handle_move(), 27), Some(FEEDBACK_TEXT_HANDLE_MOVE));
        assert_eq!(haptic_constant(FeedbackAction::text_handle_move(), 26), None);

        let (feedback, calls) = feedback(26);
        assert!(!feedback.perform(FeedbackAction::text_handle_move(), FeedbackType::Haptic));
        assert!(calls.borrow().is_empty());
    }

    #[test]
    fn below_api_23_the_context_click_is_replaced() {
        for level in [21, 22] {
            assert_eq!(haptic_constant(FeedbackAction::click(), level), Some(FEEDBACK_VIRTUAL_KEY));
            assert_eq!(haptic_constant(FeedbackAction::toggle_on(), level), Some(FEEDBACK_VIRTUAL_KEY));
            assert_eq!(haptic_constant(FeedbackAction::alignment(), level), Some(FEEDBACK_CLOCK_TICK));
            assert_eq!(haptic_constant(FeedbackAction::level_changed(), level), Some(FEEDBACK_CLOCK_TICK));
        }
    }

    #[test]
    fn every_action_has_a_constant_known_to_its_api_level() {
        // The API level each constant was added in.
        let added_in = |constant: i32| match constant {
            FEEDBACK_LONG_PRESS | FEEDBACK_VIRTUAL_KEY => 5,
            FEEDBACK_CLOCK_TICK => 21,
            FEEDBACK_CONTEXT_CLICK => 23,
            FEEDBACK_TEXT_HANDLE_MOVE => 27,
            FEEDBACK_CONFIRM | FEEDBACK_REJECT => 30,
            FEEDBACK_TOGGLE_ON
            | FEEDBACK_TOGGLE_OFF
            | FEEDBACK_GESTURE_THRESHOLD_ACTIVATE
            | FEEDBACK_SEGMENT_TICK
            | FEEDBACK_SEGMENT_FREQUENT_TICK => 34,
            other => panic!("unknown constant {other}"),
        };
        for level in 21..=36 {
            for action in ALL {
                match haptic_constant(action, level) {
                    Some(constant) => assert!(added_in(constant) <= level, "{} at API {level}", action.key()),
                    None => assert_eq!(action, FeedbackAction::text_handle_move(), "API {level}"),
                }
            }
        }
    }

    #[test]
    fn every_haptic_kind_vibrates_once_with_auto_or_haptic_and_never_with_sound() {
        let (feedback, calls) = feedback(34);
        for action in ALL.into_iter().filter(|action| *action != FeedbackAction::click()) {
            assert!(feedback.perform(action, FeedbackType::Haptic), "{}", action.key());
            assert!(feedback.perform(action, FeedbackType::Auto), "{}", action.key());
            assert!(!feedback.perform(action, FeedbackType::Sound), "{}", action.key());
            assert!(!feedback.perform(action, FeedbackType::None), "{}", action.key());
        }
        assert_eq!(calls.borrow().len(), 2 * (ALL.len() - 1));
        assert!(calls.borrow().iter().all(|call| call.starts_with("haptic ")));
    }

    #[test]
    fn the_answer_is_the_answer_of_the_view() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let view = View { calls: calls.clone(), performs: false };
        let feedback = AndroidPlatformFeedback::new(Box::new(view), 34);

        assert!(!feedback.perform(FeedbackAction::toggle_on(), FeedbackType::Haptic));
        assert_eq!(*calls.borrow(), ["haptic 21"]);
    }
}
