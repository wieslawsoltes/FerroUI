//! The feedback of the platform: the sound of a click, and the taps of
//! the haptic engine.
//!
//! Every haptic kind of `HapticFeedback` (#1835, #1837) plays through one of
//! the three feedback generators of UIKit: the selection generator for a
//! value that moved by one step, the impact generator of a style for a
//! press, a switch or a snap, and the notification generator for an action
//! that completed or failed. The feedback keeps one generator per kind,
//! created the first time that kind plays, and prepares the generators it
//! has when a touch begins, so the Taptic Engine is ready when the
//! interaction plays its feedback.

use ferroui_windowing_contracts::platform::{FeedbackAction, FeedbackType};

/// The strength of a tap of the haptic engine (`UIImpactFeedbackStyle`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(isize)]
pub enum ImpactStyle {
    Light = 0,
    Medium = 1,
    Heavy = 2,
    Soft = 3,
    Rigid = 4,
}

impl ImpactStyle {
    /// Every style, in the order of its value: the index of the generator
    /// of a style.
    pub const ALL: [ImpactStyle; 5] = [Self::Light, Self::Medium, Self::Heavy, Self::Soft, Self::Rigid];
}

/// The outcome a notification feedback tells of
/// (`UINotificationFeedbackType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(isize)]
pub enum NotificationKind {
    Success = 0,
    Warning = 1,
    Error = 2,
}

/// The haptic of a feedback: which generator plays it, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Haptic {
    /// `UISelectionFeedbackGenerator.selectionChanged`.
    Selection,
    /// `UIImpactFeedbackGenerator.impactOccurred` of the style.
    Impact(ImpactStyle),
    /// `UINotificationFeedbackGenerator.notificationOccurred` of the kind.
    Notification(NotificationKind),
}

/// The identifier of the system sound of a click.
pub const DEFAULT_SOUND: u32 = 1104;

/// What a feedback of a type consists of: whether the sound of a click is
/// played, and the tap of the impact engine, if one.
pub fn feedback_plan(feedback: FeedbackAction, type_: FeedbackType) -> (bool, Option<ImpactStyle>) {
    let (sound, haptic) = feedback_haptic_plan(feedback, type_);
    let impact = match haptic {
        Some(Haptic::Impact(style)) => Some(style),
        _ => None,
    };
    (sound, impact)
}

/// What a feedback of a type consists of: whether the sound of a click is
/// played, and the haptic (selection, impact or notification), if one.
pub fn feedback_haptic_plan(feedback: FeedbackAction, type_: FeedbackType) -> (bool, Option<Haptic>) {
    let play_sound = matches!(type_, FeedbackType::Sound | FeedbackType::Auto);
    let vibrate = matches!(type_, FeedbackType::Haptic | FeedbackType::Auto);

    let sound = feedback == FeedbackAction::click() && play_sound;
    let haptic = if vibrate { feedback_to_haptic(feedback) } else { None };

    (sound, haptic)
}

/// The haptic of an action, as the controls of UIKit play it: a light tap
/// for a press and a switch, a medium one for a hold and a pull past its
/// threshold, a rigid one for a snap against a limit, the selection tick for
/// a value, a picker item, a level or a text handle that moved by one step,
/// and the notification of success or of an error for an action that
/// completed or was refused. An action the platform has no haptic for plays
/// none.
pub fn feedback_to_haptic(feedback: FeedbackAction) -> Option<Haptic> {
    const HAPTICS: [(FeedbackAction, Haptic); 11] = [
        (FeedbackAction::click(), Haptic::Impact(ImpactStyle::Light)),
        (FeedbackAction::hold(), Haptic::Impact(ImpactStyle::Medium)),
        (FeedbackAction::selection_changed(), Haptic::Selection),
        (FeedbackAction::toggle_on(), Haptic::Impact(ImpactStyle::Light)),
        (FeedbackAction::toggle_off(), Haptic::Impact(ImpactStyle::Light)),
        (FeedbackAction::confirm(), Haptic::Notification(NotificationKind::Success)),
        (FeedbackAction::reject(), Haptic::Notification(NotificationKind::Error)),
        (FeedbackAction::threshold_reached(), Haptic::Impact(ImpactStyle::Medium)),
        (FeedbackAction::alignment(), Haptic::Impact(ImpactStyle::Rigid)),
        (FeedbackAction::level_changed(), Haptic::Selection),
        (FeedbackAction::text_handle_move(), Haptic::Selection),
    ];
    HAPTICS.iter().find(|(action, _)| *action == feedback).map(|&(_, haptic)| haptic)
}

#[cfg(target_os = "ios")]
pub use uikit::IosPlatformFeedback;

#[cfg(target_os = "ios")]
mod uikit {
    use super::{feedback_haptic_plan, Haptic, ImpactStyle, NotificationKind, DEFAULT_SOUND};
    use crate::ferro_view::FerroView;
    use ferroui_windowing_contracts::platform::{FeedbackAction, FeedbackType, IPlatformFeedback};
    use objc2::rc::{Retained, Weak};
    use objc2::{available, MainThreadMarker, MainThreadOnly};
    use objc2_ui_kit::{
        UIImpactFeedbackGenerator, UIImpactFeedbackStyle, UINotificationFeedbackGenerator,
        UINotificationFeedbackType, UISelectionFeedbackGenerator,
    };
    use std::cell::RefCell;

    const _: () = {
        assert!(ImpactStyle::Light as isize == UIImpactFeedbackStyle::Light.0);
        assert!(ImpactStyle::Medium as isize == UIImpactFeedbackStyle::Medium.0);
        assert!(ImpactStyle::Heavy as isize == UIImpactFeedbackStyle::Heavy.0);
        assert!(ImpactStyle::Soft as isize == UIImpactFeedbackStyle::Soft.0);
        assert!(ImpactStyle::Rigid as isize == UIImpactFeedbackStyle::Rigid.0);
        assert!(NotificationKind::Success as isize == UINotificationFeedbackType::Success.0);
        assert!(NotificationKind::Warning as isize == UINotificationFeedbackType::Warning.0);
        assert!(NotificationKind::Error as isize == UINotificationFeedbackType::Error.0);
    };

    #[link(name = "AudioToolbox", kind = "framework")]
    extern "C" {
        /// `void AudioServicesPlaySystemSound(SystemSoundID inSystemSoundID)`
        /// of `AudioToolbox/AudioServices.h`.
        fn AudioServicesPlaySystemSound(in_system_sound_id: u32);
    }

    /// The feedback of a view: the sound of a click and the generators of
    /// the haptics, one per kind, created when the kind first plays.
    pub struct IosPlatformFeedback {
        view: Weak<FerroView>,
        selection: RefCell<Option<Retained<UISelectionFeedbackGenerator>>>,
        notification: RefCell<Option<Retained<UINotificationFeedbackGenerator>>>,
        impacts: [RefCell<Option<Retained<UIImpactFeedbackGenerator>>>; ImpactStyle::ALL.len()],
    }

    impl IosPlatformFeedback {
        /// Creates the feedback of `view`. No generator is created before a
        /// feedback plays.
        pub fn new(view: Weak<FerroView>) -> Self {
            Self {
                view,
                selection: RefCell::new(None),
                notification: RefCell::new(None),
                impacts: Default::default(),
            }
        }

        /// Prepares the generators that exist, which lowers the latency of
        /// the next feedback (`UIFeedbackGenerator.prepare`): the view calls
        /// it when a touch begins. A generator not yet created stays so.
        pub fn prepare(&self) {
            if let Some(generator) = &*self.selection.borrow() {
                generator.prepare();
            }
            if let Some(generator) = &*self.notification.borrow() {
                generator.prepare();
            }
            for impact in &self.impacts {
                if let Some(generator) = &*impact.borrow() {
                    generator.prepare();
                }
            }
        }

        fn play(&self, haptic: Haptic) -> bool {
            let view = self.view.load();
            // The generators of a view exist since iOS 17.5; before, and
            // once the view is gone, those of the application, on the main
            // thread the feedback of a top-level is asked for on.
            let for_view = view.as_deref().filter(|_| available!(ios = 17.5));
            let mtm = match &view {
                Some(view) => view.mtm(),
                None => match MainThreadMarker::new() {
                    Some(mtm) => mtm,
                    None => return false,
                },
            };
            match haptic {
                Haptic::Selection => {
                    let mut slot = self.selection.borrow_mut();
                    let generator = slot.get_or_insert_with(|| match for_view {
                        Some(view) => UISelectionFeedbackGenerator::feedbackGeneratorForView(view),
                        #[allow(deprecated)]
                        None => UISelectionFeedbackGenerator::init(mtm.alloc()),
                    });
                    generator.selectionChanged();
                }
                Haptic::Impact(style) => {
                    let mut slot = self.impacts[style as usize].borrow_mut();
                    let style = UIImpactFeedbackStyle(style as isize);
                    let generator = slot.get_or_insert_with(|| match for_view {
                        Some(view) => UIImpactFeedbackGenerator::feedbackGeneratorWithStyle_forView(style, view),
                        // Deprecated since iOS 17.5 for the generator of a
                        // view, which the branch above takes there.
                        #[allow(deprecated)]
                        None => UIImpactFeedbackGenerator::initWithStyle(mtm.alloc(), style),
                    });
                    generator.impactOccurred();
                }
                Haptic::Notification(kind) => {
                    let mut slot = self.notification.borrow_mut();
                    let generator = slot.get_or_insert_with(|| match for_view {
                        Some(view) => UINotificationFeedbackGenerator::feedbackGeneratorForView(view),
                        #[allow(deprecated)]
                        None => UINotificationFeedbackGenerator::init(mtm.alloc()),
                    });
                    generator.notificationOccurred(UINotificationFeedbackType(kind as isize));
                }
            }
            true
        }
    }

    impl IPlatformFeedback for IosPlatformFeedback {
        fn perform(&self, feedback: FeedbackAction, type_: FeedbackType) -> bool {
            let mut performed_feedback = false;
            let (play_sound, haptic) = feedback_haptic_plan(feedback, type_);

            if play_sound {
                // SAFETY: the function takes an identifier by value; an
                // identifier the system does not know plays nothing.
                unsafe { AudioServicesPlaySystemSound(DEFAULT_SOUND) };
                performed_feedback = true;
            }

            if let Some(haptic) = haptic {
                performed_feedback |= self.play(haptic);
            }

            performed_feedback
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no tests of this file.
    use super::*;

    #[test]
    fn a_click_sounds_and_taps_lightly() {
        let light = Some(Haptic::Impact(ImpactStyle::Light));
        assert_eq!((true, light), feedback_haptic_plan(FeedbackAction::click(), FeedbackType::Auto));
        assert_eq!((true, None), feedback_haptic_plan(FeedbackAction::click(), FeedbackType::Sound));
        assert_eq!((false, light), feedback_haptic_plan(FeedbackAction::click(), FeedbackType::Haptic));
        assert_eq!((false, None), feedback_haptic_plan(FeedbackAction::click(), FeedbackType::None));
    }

    #[test]
    fn holding_taps_and_has_no_sound() {
        let medium = Some(Haptic::Impact(ImpactStyle::Medium));
        assert_eq!((false, medium), feedback_haptic_plan(FeedbackAction::hold(), FeedbackType::Auto));
        assert_eq!((false, None), feedback_haptic_plan(FeedbackAction::hold(), FeedbackType::Sound));
        assert_eq!((false, medium), feedback_haptic_plan(FeedbackAction::hold(), FeedbackType::Haptic));
        assert_eq!((false, None), feedback_haptic_plan(FeedbackAction::hold(), FeedbackType::None));
    }

    #[test]
    fn the_sound_is_the_one_of_the_reference() {
        assert_eq!(1104, DEFAULT_SOUND);
    }

    #[test]
    fn every_haptic_kind_has_a_generator() {
        // The kinds of `HapticFeedbackType` (#1835) and the generator each one plays on.
        let expected = [
            (FeedbackAction::click(), Haptic::Impact(ImpactStyle::Light)),
            (FeedbackAction::hold(), Haptic::Impact(ImpactStyle::Medium)),
            (FeedbackAction::selection_changed(), Haptic::Selection),
            (FeedbackAction::toggle_on(), Haptic::Impact(ImpactStyle::Light)),
            (FeedbackAction::toggle_off(), Haptic::Impact(ImpactStyle::Light)),
            (FeedbackAction::confirm(), Haptic::Notification(NotificationKind::Success)),
            (FeedbackAction::reject(), Haptic::Notification(NotificationKind::Error)),
            (FeedbackAction::threshold_reached(), Haptic::Impact(ImpactStyle::Medium)),
            (FeedbackAction::alignment(), Haptic::Impact(ImpactStyle::Rigid)),
            (FeedbackAction::level_changed(), Haptic::Selection),
            (FeedbackAction::text_handle_move(), Haptic::Selection),
        ];
        for (action, haptic) in expected {
            assert_eq!(Some(haptic), feedback_to_haptic(action), "{}", action.key());
            assert_eq!((false, Some(haptic)), feedback_haptic_plan(action, FeedbackType::Haptic), "{}", action.key());
        }
    }

    #[test]
    fn only_a_click_has_a_sound() {
        for action in [
            FeedbackAction::selection_changed(),
            FeedbackAction::toggle_on(),
            FeedbackAction::confirm(),
            FeedbackAction::reject(),
            FeedbackAction::alignment(),
        ] {
            assert!(!feedback_haptic_plan(action, FeedbackType::Sound).0, "{}", action.key());
            assert_eq!((false, None), feedback_haptic_plan(action, FeedbackType::None), "{}", action.key());
        }
    }

    #[test]
    fn the_styles_index_their_generators() {
        for (index, style) in ImpactStyle::ALL.into_iter().enumerate() {
            assert_eq!(index, style as usize);
        }
    }
}
