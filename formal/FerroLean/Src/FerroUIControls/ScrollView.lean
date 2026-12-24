/-!
  # FerroLean.Src.FerroUIControls.ScrollView
-/

namespace FerroLean.Src.FerroUIControls.ScrollView

theorem scroll_bar_controller_clamp_and_small_change_ge_1 (off minO maxO viewport : Int) :
    let hi := max maxO minO
    let clamped := min hi (max minO off)
    minO ≤ clamped ∧ clamped ≤ hi ∧ 1 ≤ max (viewport / 8) 1 := by
  dsimp
  omega

end FerroLean.Src.FerroUIControls.ScrollView
