/-!
  # FerroLean.Components.FerroBoard.FerroBoardCore.Root
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.Root

theorem shared_event_monotonic_token_fresh_and_wf
    (hs : List Nat) (nextId : Nat) (hpos : 1 ≤ nextId) (hwf : ∀ x ∈ hs, 1 ≤ x ∧ x < nextId) :
    nextId ∉ hs ∧
    ∀ x ∈ (nextId :: hs), 1 ≤ x ∧ x < nextId + 1 := by
  refine ⟨fun hm => by have := (hwf nextId hm).2; omega, ?_⟩
  intro x hx
  cases List.mem_cons.mp hx with
  | inl h => subst h; omega
  | inr h => have := hwf x h; omega

end FerroLean.Components.FerroBoard.FerroBoardCore.Root
