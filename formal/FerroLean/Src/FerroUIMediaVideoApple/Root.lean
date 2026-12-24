/-!
  # FerroLean.Src.FerroUIMediaVideoApple.Root
-/

namespace FerroLean.Src.FerroUIMediaVideoApple.Root

-- 18. src/FerroUI.Media.Video.Apple (`geometry.rs:L12-75`)
def appleCleanApertureOk (x y cw ch w h : Nat) : Bool :=
  decide (0 < cw) && decide (0 < ch) && decide (x + cw ≤ w) && decide (y + ch ≤ h)

theorem media_video_apple_clean_aperture_contained (x y cw ch w h : Nat)
    (hok : appleCleanApertureOk x y cw ch w h = true) :
    0 < cw ∧ 0 < ch ∧ x + cw ≤ w ∧ y + ch ≤ h := by
  unfold appleCleanApertureOk at hok
  simp only [Bool.and_eq_true, decide_eq_true_eq] at hok
  exact ⟨hok.1.1.1, hok.1.1.2, hok.1.2, hok.2⟩

end FerroLean.Src.FerroUIMediaVideoApple.Root
