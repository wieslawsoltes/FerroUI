/-!
  # FerroLean.Src.FerroUIControls.DateTimePickers
-/

namespace FerroLean.Src.FerroUIControls.DateTimePickers

theorem date_time_picker_viewport_pool_bounds (k sel total : Nat) (hsel : sel < total) :
    (2 * k + 1) % 2 = 1 ∧ 1 ≤ 2 * k + 1 ∧
    let nonLoop := min k sel + min k (total - 1 - sel) + 1
    1 ≤ nonLoop ∧ nonLoop ≤ total ∧ nonLoop ≤ 2 * k + 1 := by
  dsimp
  omega

end FerroLean.Src.FerroUIControls.DateTimePickers
