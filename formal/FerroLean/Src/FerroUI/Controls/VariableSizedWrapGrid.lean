/-!
  # FerroLean.Src.FerroUI.Controls.VariableSizedWrapGrid
-/

namespace FerroLean.Controls.VariableSizedWrapGrid

def swapSpan (rc : Nat × Nat) : Nat × Nat := (rc.2, rc.1)

theorem occupancy_map_tag_nonzero_and_span_swap_involution (idx r c : Nat) :
    0 < idx + 1 ∧ (idx + 1) - 1 = idx ∧ swapSpan (swapSpan (r, c)) = (r, c) := by
  simp [swapSpan]

end FerroLean.Controls.VariableSizedWrapGrid
