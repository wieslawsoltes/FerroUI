import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase17NativeHaptics : List LawEntry := [
  -- Android (#1836)
  LawEntry.mk "FerroLean.Src.Android.FerroUI.Android.HapticsP17.android_constant_known_on_level" "Android/Haptics" "src/Android/FerroUI.Android/platform/android_platform_feedback.rs" "L73-L113" "From API 21 on, the HapticFeedbackConstants constant of every action exists on the level of the device; only the text handle below API 27 and an action without a haptic have none.",
  LawEntry.mk "FerroLean.Src.Android.FerroUI.Android.HapticsP17.android_constant_rows" "Android/Haptics" "src/Android/FerroUI.Android/platform/android_platform_feedback.rs" "L53-L113" "The constants of the eleven actions at API 34, 30, 27, 23 and 22 are the rows of the table, and every level from 34 on plays the constants of 34.",
  LawEntry.mk "FerroLean.Src.Android.FerroUI.Android.HapticsP17.android_perform_sound_or_haptic" "Android/Haptics" "src/Android/FerroUI.Android/platform/android_platform_feedback.rs" "L136-L154" "None and Sound never vibrate and only a click sounds; a click with Auto or Sound plays the click sound only; a haptic is one call answered by the view.",
  -- iOS (#1835, #1837)
  LawEntry.mk "FerroLean.Src.IOS.FerroUI.IOS.HapticsP17.ios_haptic_table" "iOS/Haptics" "src/iOS/FerroUI.iOS/ios_platform_feedback.rs" "L15-L90" "Impact styles 0..4 and notification kinds 0..2 have the values of UIKit; the eleven actions all have a haptic, the notification is success for a confirmation and error for a refusal.",
  LawEntry.mk "FerroLean.Src.IOS.FerroUI.IOS.HapticsP17.ios_feedback_plan" "iOS/Haptics" "src/iOS/FerroUI.iOS/ios_platform_feedback.rs" "L56-L66" "Only a click sounds, with Sound or Auto; only Haptic and Auto play the haptic of the table; None plays nothing.",
  LawEntry.mk "FerroLean.Src.IOS.FerroUI.IOS.HapticsP17.ios_generators_created_once" "iOS/Haptics" "src/iOS/FerroUI.iOS/ios_platform_feedback.rs" "L126-L210" "A generator exists exactly for the kinds that played, once each and at most seven; prepare prepares those and creates none.",
  -- Browser (#1838)
  LawEntry.mk "FerroLean.Src.Browser.FerroUI.Browser.HapticsP17.browser_strong_moments_only" "Browser/Haptics" "src/Browser/FerroUI.Browser/browser_platform_feedback.rs" "L15-L33" "Only a hold, a confirmation, a refusal and a threshold reached vibrate, for Haptic or Auto, with a pattern of at most 100 ms that starts and ends with a vibration.",
  LawEntry.mk "FerroLean.Src.Browser.FerroUI.Browser.HapticsP17.browser_perform_answers_vibrator" "Browser/Haptics" "src/Browser/FerroUI.Browser/browser_platform_feedback.rs" "L65-L72" "A feedback with a pattern asks the vibrator once and answers what it answers; one without asks nothing and answers false.",
  LawEntry.mk "FerroLean.Src.Browser.FerroUI.Browser.HapticsP17.ts_vibrate_feature_detected" "Browser/Haptics" "src/Browser/FerroUI.Browser/webapp/modules/ferroui/feedback.ts" "L8-L19" "FeedbackHelper.vibrate answers true only with navigator.vibrate, after a user activation where the browser tells, without an exception, and when the browser takes the pattern.",
  LawEntry.mk "FerroLean.Src.Browser.FerroUI.Browser.HapticsP17.helper_page_feedback" "Browser/Haptics" "src/Browser/FerroUI.Browser/interop/feedback_helper.rs" "L6-L12" "Through the vibrate binding a page without vibrate or before any interaction performs no feedback, and a page that vibrates performs exactly the strong moments.",
  -- macOS (#1837)
  LawEntry.mk "FerroLean.Src.FerroUI.Native.MacOsHapticsP17.mac_haptic_patterns" "Native/Haptics" "src/FerroUI.Native/mac_os_platform_feedback.rs" "L12-L24" "The patterns have the AppKit values 0..2; only a snap (Alignment, 1) and a level change (LevelChange, 2) play one, for Haptic or Auto, never the generic one.",
  LawEntry.mk "FerroLean.Src.FerroUI.Native.MacOsHapticsP17.mac_perform_answers_native" "Native/Haptics" "src/FerroUI.Native/mac_os_platform_feedback.rs" "L49-L53" "A feedback with a pattern answers what the native top level answers; one without answers false.",
  LawEntry.mk "FerroLean.Native.FerroUINative.OSXHapticsP17.native_haptic_pattern_switch" "Native/OSX" "native/FerroUI.Native/src/OSX/TopLevelImpl.mm" "L398-L425" "PerformHapticFeedback plays the AppKit pattern of the same value for 0, 1 and 2, one to one, and refuses any other value with E_INVALIDARG."
]

end FerroLean.Registry
