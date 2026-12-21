/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsDragAndDrop.Contract
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsDragAndDrop.Contract

theorem drop_handler_addr_eq_equivalence_relation (a b c : Nat) :
    (a = a) ∧ (a = b → b = a) ∧ (a = b → b = c → a = c) := by
  exact ⟨rfl, Eq.symm, Eq.trans⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsDragAndDrop.Contract
