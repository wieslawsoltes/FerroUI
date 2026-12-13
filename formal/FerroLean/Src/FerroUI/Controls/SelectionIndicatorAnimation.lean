/-!
  # FerroLean.Src.FerroUI.Controls.SelectionIndicatorAnimation
-/

namespace FerroLean.Controls.SelectionIndicator

def crossDepthScale (outgoing : Bool) : Nat × Nat := if outgoing then (1, 0) else (0, 1)

theorem selection_indicator_cross_depth_scale_complement (outgoing : Bool) :
    (crossDepthScale outgoing).1 + (crossDepthScale outgoing).2 = 1 ∧
    crossDepthScale (!outgoing) = ((crossDepthScale outgoing).2, (crossDepthScale outgoing).1) := by
  cases outgoing <;> decide

end FerroLean.Controls.SelectionIndicator
