/-!
  # FerroLean.Src.FerroUIMediaQrAndroid.Root
-/

namespace FerroLean.Src.FerroUIMediaQrAndroid.Root

-- 14. src/FerroUI.Media.Qr.Android (`lib.rs:L20-44`)
def androidQrMaxAgeMs (ageMs : Nat) : Nat := min ageMs 250

theorem media_qr_android_age_clamped_and_plane_bounded (w h ageMs : Nat)
    (hw : 1 ≤ w ∧ w ≤ 1280) (hh : 1 ≤ h ∧ h ≤ 720) :
    w * h ≤ 921600 ∧ androidQrMaxAgeMs ageMs ≤ 250 := by
  unfold androidQrMaxAgeMs
  have hp : w * h ≤ 1280 * 720 := Nat.mul_le_mul hw.2 hh.2
  omega

end FerroLean.Src.FerroUIMediaQrAndroid.Root
