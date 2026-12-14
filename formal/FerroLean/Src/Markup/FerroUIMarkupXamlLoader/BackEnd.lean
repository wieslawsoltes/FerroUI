/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlLoader.BackEnd
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.BackEnd

def pruneSetters (isValueType : Bool) (setters : List Nat) : List Nat :=
  match setters with
  | [] => []
  | s :: rest => if isValueType then [s] else s :: rest

theorem assignment_plan_value_type_singleton_nonempty (isVal : Bool) (s : Nat) (rest : List Nat) :
    1 ≤ (pruneSetters isVal (s :: rest)).length ∧
    (pruneSetters true (s :: rest)).length = 1 := by
  cases isVal <;> simp [pruneSetters]

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.BackEnd
