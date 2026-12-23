/-!
  # FerroLean.Src.FerroUIControlsInking.Root
-/

namespace FerroLean.Src.FerroUIControlsInking.Root

-- 11. src/FerroUI.Controls.Inking (`ink_point.rs:L72-119`)
def shortestTwistDelta (a b : Int) : Int :=
  ((b - a + 540) % 360) - 180

theorem controls_inking_shortest_twist_delta_bounded (a b : Int) :
    -180 ≤ shortestTwistDelta a b ∧ shortestTwistDelta a b < 180 := by
  unfold shortestTwistDelta
  have h1 : 0 ≤ (b - a + 540) % 360 := Int.emod_nonneg _ (by decide)
  have h2 : (b - a + 540) % 360 < 360 := Int.emod_lt_of_pos _ (by decide)
  omega

end FerroLean.Src.FerroUIControlsInking.Root
