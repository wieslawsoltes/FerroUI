/-!
  # FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Selection
-/

namespace FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Selection

def inclusiveCount (d : Int) : Int :=
  if 0 ≤ d then d + 1 else d - 1

theorem tdg_inclusive_count_nonzero_sign_preserving_abs_succ (d : Int) :
    inclusiveCount d ≠ 0 ∧
    (inclusiveCount d).natAbs = d.natAbs + 1 ∧
    (0 ≤ d → 1 ≤ inclusiveCount d) ∧
    (d < 0 → inclusiveCount d ≤ -1) := by
  unfold inclusiveCount
  split <;> omega

end FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Selection
