/-!
  # FerroLean.Src.FerroUIDesigner.DesignHandoff
-/

namespace FerroLean.Src.FerroUIDesigner.DesignHandoff

def approveRow (destCount : Nat) : Option Bool :=
  if destCount > 1 then none else some true

theorem handoff_review_clears_colliding_copy_destinations (c : Nat) :
    (c > 1 → approveRow c = none) ∧
    (approveRow c = some true → c ≤ 1) := by
  unfold approveRow
  by_cases h : c > 1
  · simp [h]
  · simp [h]; omega

end FerroLean.Src.FerroUIDesigner.DesignHandoff
