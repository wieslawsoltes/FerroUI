/-!
  # FerroLean.Src.FerroUIDesignerRsx.Columns
-/

namespace FerroLean.Src.FerroUIDesignerRsx.Columns

def movePatchCount (n fromIdx toIdx : Nat) : Nat :=
  if n ≤ fromIdx ∨ n ≤ toIdx ∨ fromIdx = toIdx then 0
  else (max fromIdx toIdx - min fromIdx toIdx) + 1

theorem rsx_column_array_move_patch_span_exact (n f t : Nat) (hf : f < n) (ht : t < n) :
    movePatchCount n f f = 0 ∧
    movePatchCount n f t ≤ n ∧
    (f ≠ t → 2 ≤ movePatchCount n f t) := by
  unfold movePatchCount
  refine ⟨by simp, ?_, ?_⟩
  · split <;> omega
  · intro hne
    have hcond : ¬ (n ≤ f ∨ n ≤ t ∨ f = t) := by omega
    simp only [hcond, ↓reduceIte]
    omega

end FerroLean.Src.FerroUIDesignerRsx.Columns
