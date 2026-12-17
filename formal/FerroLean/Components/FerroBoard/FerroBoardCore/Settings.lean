/-!
  # FerroLean.Components.FerroBoard.FerroBoardCore.Settings
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.Settings

def clampSetting (lo hi v : Int) : Int :=
  if v < lo then lo else if hi < v then hi else v

theorem keyboard_settings_clamp_bounds_idempotent_dedup (v : Int) :
    100 ≤ clampSetting 100 1000 v ∧ clampSetting 100 1000 v ≤ 1000 ∧
    clampSetting 100 1000 (clampSetting 100 1000 v) = clampSetting 100 1000 v := by
  unfold clampSetting
  refine ⟨by split; omega; split <;> omega, by split; omega; split <;> omega, ?_⟩
  by_cases h1 : v < 100
  · simp [h1]
  · by_cases h2 : 1000 < v
    · simp [h1, h2]
    · simp [h1, h2]

end FerroLean.Components.FerroBoard.FerroBoardCore.Settings
