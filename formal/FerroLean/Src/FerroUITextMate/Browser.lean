/-!
  # FerroLean.Src.FerroUITextMate.Browser
-/

namespace FerroLean.Src.FerroUITextMate.Browser

theorem oniguruma_capture_u32_buffer_slots_disjoint_in_bounds (k i j : Nat)
    (hi : i < k) (_hj : j < k) (hne : i ≠ j) :
    0 < 1 + 2 * i ∧ 2 + 2 * i < 1 + 2 * k ∧
    1 + 2 * i ≠ 1 + 2 * j ∧ 2 + 2 * i ≠ 1 + 2 * j := by
  omega

end FerroLean.Src.FerroUITextMate.Browser
