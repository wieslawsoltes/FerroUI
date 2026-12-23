/-!
  # FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Presentation
-/

namespace FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Presentation

def poolAdd (count : Nat) : Nat × Nat :=
  if count ≥ 256 then (256, count - 255) else (count + 1, 0)

theorem cell_model_pool_bounded_lru_and_conservation (count : Nat) :
    let (nextCount, evicted) := poolAdd count
    nextCount ≤ 256 ∧ nextCount + evicted = count + 1 := by
  dsimp only
  unfold poolAdd
  by_cases h : count ≥ 256 <;> simp [h] <;> omega

end FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Presentation
