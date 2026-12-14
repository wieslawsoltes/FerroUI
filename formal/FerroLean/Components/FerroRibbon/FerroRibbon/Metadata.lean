/-!
  # FerroLean.Components.FerroRibbon.FerroRibbon.Metadata
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.Metadata

def visToBool (v : Int) : Bool := decide (v = 0)
def boolToVis (b : Bool) : Int := if b then 0 else 1

theorem ribbon_visibility_converter_retraction_and_idempotent (b : Bool) (v : Int) :
    visToBool (boolToVis b) = b ∧
    boolToVis (visToBool (boolToVis (visToBool v))) = boolToVis (visToBool v) := by
  refine ⟨by cases b <;> decide, ?_⟩
  unfold visToBool boolToVis
  by_cases h : v = 0 <;> simp [h]

end FerroLean.Components.FerroRibbon.FerroRibbon.Metadata
