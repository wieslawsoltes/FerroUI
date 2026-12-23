/-!
  # FerroLean.Components.FerroRibbon.FerroRibbon.Compat
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.Compat

def closestStep (prev next v : Int) : Int :=
  if next - v < v - prev then next else prev

theorem ribbon_slider_closest_step_bounds_and_tie_break (lo hi prev next v : Int)
    (h1 : lo ≤ prev) (h2 : prev ≤ v) (h3 : v ≤ next) (h4 : next ≤ hi) :
    lo ≤ closestStep prev next v ∧ closestStep prev next v ≤ hi ∧
    (next - v = v - prev → closestStep prev next v = prev) := by
  unfold closestStep
  refine ⟨by split <;> omega, by split <;> omega, fun h => by split <;> omega⟩

end FerroLean.Components.FerroRibbon.FerroRibbon.Compat
