/-!
  # FerroLean.Src.FerroUIDesignerRsx.LayoutEdits
-/

namespace FerroLean.Src.FerroUIDesignerRsx.LayoutEdits

def inRange (i lo hi : Nat) : Bool := decide (lo ≤ i) && decide (i < hi)

def recordSubtree (lo1 hi1 i2 : Nat) : Bool := !inRange i2 lo1 hi1

theorem rsx_removed_subtrees_skips_nested_descendants (lo1 hi1 i2 : Nat) :
    (lo1 ≤ i2 ∧ i2 < hi1 → recordSubtree lo1 hi1 i2 = false) ∧
    (hi1 ≤ i2 → recordSubtree lo1 hi1 i2 = true) := by
  unfold recordSubtree inRange
  refine ⟨fun ⟨h1, h2⟩ => by simp [h1, h2], fun h => ?_⟩
  have hnot : ¬ (i2 < hi1) := by omega
  simp [hnot]

end FerroLean.Src.FerroUIDesignerRsx.LayoutEdits
