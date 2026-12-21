/-!
  # FerroLean.Src.FerroUIReactiveUI.ReactiveObject
-/

namespace FerroLean.Src.FerroUIReactiveUI.ReactiveObject

def dedupKeepLast : List Nat → List Nat
  | [] => []
  | x :: xs =>
    let rest := dedupKeepLast xs
    if x ∈ rest then rest else x :: rest

theorem distinct_events_preserves_membership_and_len_le (xs : List Nat) :
    (dedupKeepLast xs).length ≤ xs.length ∧
    ∀ y, y ∈ dedupKeepLast xs ↔ y ∈ xs := by
  induction xs with
  | nil => simp [dedupKeepLast]
  | cons x tl ih =>
    unfold dedupKeepLast
    by_cases hc : x ∈ dedupKeepLast tl
    · simp only [hc, ↓reduceIte, List.length_cons]
      refine ⟨by omega, fun y => ?_⟩
      rw [ih.2 y, List.mem_cons]
      have hx : x ∈ tl := (ih.2 x).mp hc
      exact ⟨Or.inr, fun h => h.elim (fun heq => heq ▸ hx) id⟩
    · simp only [hc, ↓reduceIte, List.length_cons, List.mem_cons]
      exact ⟨by omega, fun y => by rw [ih.2 y]⟩

end FerroLean.Src.FerroUIReactiveUI.ReactiveObject
