/-!
  # FerroLean.Src.Android.FerroUIAndroid.Automation
-/

namespace FerroLean.Src.Android.FerroUIAndroid.Automation

def androidActionBits : List Nat :=
  [1, 2, 4, 16, 64, 128, 4096, 8192, 262144, 524288, 2097152]

theorem android_accessibility_action_bits_disjoint_powers :
    androidActionBits.length = 11 ∧
    (androidActionBits.all fun a => (a &&& (a - 1)) == 0 && a > 0) = true ∧
    (androidActionBits.all fun a => androidActionBits.all fun b =>
      !(a != b) || (a &&& b) == 0) = true := by
  decide

end FerroLean.Src.Android.FerroUIAndroid.Automation
