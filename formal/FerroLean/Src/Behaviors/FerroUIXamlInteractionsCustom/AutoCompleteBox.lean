/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.AutoCompleteBox
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.AutoCompleteBox

def clearAcb (en hasTarget : Bool) (st : Option Nat × Option String) : Option Nat × Option String :=
  if en && hasTarget then (none, some "") else st

theorem clear_autocomplete_selection_idempotent_and_gated
    (en ht : Bool) (st : Option Nat × Option String) :
    clearAcb false ht st = st ∧
    clearAcb en false st = st ∧
    clearAcb en ht (clearAcb en ht st) = clearAcb en ht st := by
  cases en <;> cases ht <;> simp [clearAcb]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.AutoCompleteBox
