/-!
  # FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Root
-/

namespace FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Root

def modeContains (a b : Nat) : Bool := (a &&& b) == b

theorem tdg_selection_mode_three_bit_lattice_laws :
    let vals := [0, 1, 2, 3, 4, 5, 6, 7]
    ((1 &&& 2) = 0 ∧ (1 &&& 4) = 0 ∧ (2 &&& 4) = 0) ∧
    (vals.all fun a => modeContains a a) = true ∧
    (vals.all fun a => vals.all fun b =>
      modeContains (a ||| b) a && modeContains (a ||| b) b) = true := by
  decide

end FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Root
