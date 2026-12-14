/-!
  # FerroLean.Src.FerroUIControlsColorPicker.ColorPalettes
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.ColorPalettes

def clampIdx (hi x : Int) : Int :=
  if x < 0 then 0 else if hi < x then hi else x

theorem fluent_color_palette_clamp_bounds_and_idempotent (ci si : Int) :
    0 ≤ clampIdx 5 ci ∧ clampIdx 5 ci ≤ 5 ∧
    0 ≤ clampIdx 7 si ∧ clampIdx 7 si ≤ 7 ∧
    clampIdx 5 (clampIdx 5 ci) = clampIdx 5 ci := by
  unfold clampIdx
  refine ⟨by split; omega; split <;> omega, by split; omega; split <;> omega,
    by split; omega; split <;> omega, by split; omega; split <;> omega, ?_⟩
  by_cases h1 : ci < 0
  · simp [h1]
  · by_cases h2 : 5 < ci <;> simp [h1, h2]

end FerroLean.Src.FerroUIControlsColorPicker.ColorPalettes
