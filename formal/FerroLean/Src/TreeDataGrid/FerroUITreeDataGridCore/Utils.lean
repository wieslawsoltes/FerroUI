/-!
  # FerroLean.Src.TreeDataGrid.FerroUITreeDataGridCore.Utils
-/

namespace FerroLean.Src.TreeDataGrid.FerroUITreeDataGridCore.Utils

def midIdx (lo hi : Nat) : Nat := lo + (hi - lo) / 2
def bitNotInt (x : Int) : Int := -(x + 1)

theorem sort_helper_midpoint_in_range_and_insertion_complement (lo hi : Nat) (h : lo ≤ hi) (x : Int) :
    lo ≤ midIdx lo hi ∧ midIdx lo hi ≤ hi ∧
    bitNotInt (bitNotInt x) = x ∧
    (0 ≤ x → bitNotInt x < 0) := by
  unfold midIdx bitNotInt
  omega

end FerroLean.Src.TreeDataGrid.FerroUITreeDataGridCore.Utils
