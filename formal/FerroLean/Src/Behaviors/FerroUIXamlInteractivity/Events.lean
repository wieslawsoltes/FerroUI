/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Events
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Events

def regHandler (hs : List Nat) (h : Nat) : List Nat :=
  if h ∈ hs then hs else hs ++ [h]

def unregHandler (hs : List Nat) (h : Nat) : List Nat :=
  hs.filter (fun x => decide (x ≠ h))

theorem event_handler_registry_register_unregister_idempotent (hs : List Nat) (h : Nat) :
    h ∈ regHandler hs h ∧
    regHandler (regHandler hs h) h = regHandler hs h ∧
    h ∉ unregHandler hs h := by
  unfold regHandler unregHandler
  refine ⟨?_, ?_, by simp⟩
  · by_cases hc : h ∈ hs <;> simp [hc]
  · by_cases hc : h ∈ hs <;> simp [hc]

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Events
