/-!
  # src/Android/FerroUI.Android :: `platform/android_platform_menu.rs`, `FerroMenu.java` (#1860)

  Pairwise-disjoint JNI menu item bit flags and result codes shared between Rust and Java.
-/

namespace FerroLean.Src.Android.FerroUIAndroid.PlatformMenus

def flagEnabled : Nat := 1
def flagCheckable : Nat := 2
def flagChecked : Nat := 4
def flagRadio : Nat := 8

def resultInvoked : Nat := 1
def resultClosed : Nat := 2

/-- `android_platform_menu.rs` & `FerroMenu.java`: all four item flags are disjoint
    powers of two (`1, 2, 4, 8`) and result codes (`1, 2`) are distinct and non-zero. -/
theorem android_menu_flags_and_results_disjoint :
    flagEnabled &&& flagCheckable = 0 ∧
    flagEnabled &&& flagChecked = 0 ∧
    flagEnabled &&& flagRadio = 0 ∧
    flagCheckable &&& flagChecked = 0 ∧
    flagCheckable &&& flagRadio = 0 ∧
    flagChecked &&& flagRadio = 0 ∧
    resultInvoked ≠ resultClosed ∧
    resultInvoked > 0 ∧ resultClosed > 0 := by
  decide

end FerroLean.Src.Android.FerroUIAndroid.PlatformMenus
