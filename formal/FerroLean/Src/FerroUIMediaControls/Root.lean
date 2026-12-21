/-!
  # FerroLean.Src.FerroUIMediaControls.Root
-/

namespace FerroLean.Src.FerroUIMediaControls.Root

-- 11. src/FerroUI.Media.Controls (`texture_presenter.rs:L410-468`)
theorem media_controls_uniform_stretch_fits_bounds (bw bh w h : Nat)
    (_hw : 0 < w) (_hh : 0 < h) :
    let s := min ((bw * 1000) / w) ((bh * 1000) / h)
    (w * s) / 1000 ≤ bw ∧ (h * s) / 1000 ≤ bh := by
  dsimp only
  let s := min (bw * 1000 / w) (bh * 1000 / h)
  have hs1 : s ≤ bw * 1000 / w := Nat.min_le_left _ _
  have hs2 : s ≤ bh * 1000 / h := Nat.min_le_right _ _
  have hm1 : w * s ≤ w * (bw * 1000 / w) := Nat.mul_le_mul_left w hs1
  have hm2 : w * (bw * 1000 / w) ≤ bw * 1000 := Nat.mul_div_le _ _
  have hm3 : h * s ≤ h * (bh * 1000 / h) := Nat.mul_le_mul_left h hs2
  have hm4 : h * (bh * 1000 / h) ≤ bh * 1000 := Nat.mul_div_le _ _
  change (w * s) / 1000 ≤ bw ∧ (h * s) / 1000 ≤ bh
  constructor <;> omega

end FerroLean.Src.FerroUIMediaControls.Root
