/-!
  # FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Models
-/

namespace FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Models

def areCloseInt (eps x y : Int) : Bool := decide ((x - y).natAbs ≤ eps.natAbs)
def gtCloseInt (eps x y : Int) : Bool := decide (y < x) && !areCloseInt eps x y

theorem double_utils_are_close_symm_and_gt_disjoint (eps x y : Int) :
    areCloseInt eps x x = true ∧
    areCloseInt eps x y = areCloseInt eps y x ∧
    gtCloseInt eps x x = false ∧
    (gtCloseInt eps x y = true → areCloseInt eps x y = false ∧ gtCloseInt eps y x = false) := by
  refine ⟨by simp [areCloseInt], ?_, by simp [gtCloseInt], ?_⟩
  · unfold areCloseInt
    have h : (x - y).natAbs = (y - x).natAbs := by omega
    rw [h]
  · intro h
    unfold gtCloseInt at h ⊢
    simp only [Bool.and_eq_true, Bool.not_eq_true', decide_eq_true_eq] at h
    refine ⟨h.2, ?_⟩
    have hnot : ¬ (x < y) := by omega
    simp [hnot]

end FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Models
