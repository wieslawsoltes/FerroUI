/-!
  # FerroLean.Src.FerroUIControls.Automation
-/

namespace FerroLean.Src.FerroUIControls.Automation

theorem text_span_rebase_preserves_length_and_weight_bounds
    (reqS reqE runS runE w : Nat) (h1 : reqS ≤ runS) (h2 : runS < runE) (h3 : runE ≤ reqE) :
    let ns := runS - reqS
    let ne := runE - reqS
    ns < ne ∧ ne ≤ reqE - reqS ∧ ne - ns = runE - runS ∧
    1 ≤ min 1000 (max 1 w) ∧ min 1000 (max 1 w) ≤ 1000 := by
  dsimp
  omega

end FerroLean.Src.FerroUIControls.Automation
