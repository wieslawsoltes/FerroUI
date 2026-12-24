/-!
  # FerroLean.Src.FerroUIControls.TabView
-/

namespace FerroLean.Src.FerroUIControls.TabView

theorem tab_view_equal_width_clamp_within_min_max (raw minW maxW : Nat) (h : minW ≤ maxW) :
    48 ≤ 200 ∧
    let w := min maxW (max minW raw)
    minW ≤ w ∧ w ≤ maxW := by
  dsimp
  omega

end FerroLean.Src.FerroUIControls.TabView
