/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsReactiveUI.MarkupTypes
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsReactiveUI.MarkupTypes

def castDirect (i : Nat) : Nat := i
def castOpt (i : Nat) : Option Nat := some (castDirect i)

theorem reactive_ui_interaction_cast_commutes_with_some (i : Nat) :
    castOpt i = some (castDirect i) ∧ (castOpt i).isSome = true := by
  exact ⟨rfl, rfl⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsReactiveUI.MarkupTypes
