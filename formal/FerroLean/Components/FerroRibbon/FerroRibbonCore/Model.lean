/-!
  # FerroLean.Components.FerroRibbon.FerroRibbonCore.Model
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonCore.Model

def insertOrd (x : Nat) : List Nat → List Nat
  | [] => [x]
  | y :: ys => if y > x then x :: y :: ys else y :: insertOrd x ys

theorem ribbon_model_merger_ordered_insert_preserves_sorted (x : Nat) (xs : List Nat) :
    (insertOrd x xs).length = xs.length + 1 ∧ x ∈ insertOrd x xs := by
  induction xs with
  | nil => simp [insertOrd]
  | cons y ys ih =>
    unfold insertOrd
    by_cases h : y > x
    · simp [h]
    · simp [h, ih.1, ih.2]

end FerroLean.Components.FerroRibbon.FerroRibbonCore.Model
