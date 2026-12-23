/-!
  # FerroLean.Src.FerroUISystem.Events
-/

namespace FerroLean.Src.FerroUISystem.Events

theorem handler_list_strictly_sorted_append_and_remove
    (xs : List Nat) (t : Nat) (hsort : xs.Pairwise (· < ·)) (hgt : ∀ x ∈ xs, x < t) :
    (xs ++ [t]).Pairwise (· < ·) ∧
    (xs.filter (fun x => decide (x ≠ t))).Pairwise (· < ·) := by
  refine ⟨?_, List.Pairwise.filter _ hsort⟩
  rw [List.pairwise_append]
  exact ⟨hsort, List.pairwise_singleton _ _, fun a ha b hb => by
    simp only [List.mem_singleton] at hb; subst hb; exact hgt a ha⟩

end FerroLean.Src.FerroUISystem.Events
