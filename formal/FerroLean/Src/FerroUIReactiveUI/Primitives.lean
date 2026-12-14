/-!
  # FerroLean.Src.FerroUIReactiveUI.Primitives
-/

namespace FerroLean.Src.FerroUIReactiveUI.Primitives

def removeSub (id : Nat) (xs : List Nat) : List Nat :=
  xs.filter (fun x => decide (x ≠ id))

theorem broadcaster_monotonic_id_and_idempotent_remove (id nextId : Nat) (xs : List Nat) :
    nextId < nextId + 1 ∧
    removeSub id (removeSub id xs) = removeSub id xs ∧
    (removeSub id xs).length ≤ xs.length := by
  refine ⟨by omega, ?_, List.length_filter_le _ _⟩
  induction xs with
  | nil => rfl
  | cons x tl ih =>
    unfold removeSub at *
    by_cases h : x ≠ id <;> simp [h, ih]

end FerroLean.Src.FerroUIReactiveUI.Primitives
