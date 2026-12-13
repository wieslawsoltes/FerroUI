/-!
  # FerroLean.Src.FerroUI.DesignerRsx.Names
-/

namespace FerroLean.DesignerRsx.Names

inductive SelScope | view | template | mixed deriving DecidableEq

def stepScope (s : SelScope) (hasView hasTmpl : Bool) : SelScope :=
  match hasView, hasTmpl with
  | false, true => .template
  | true, true => .mixed
  | _, false => s

theorem rsx_selector_scope_template_mixed_monotone (s : SelScope) (hv ht : Bool) :
    (s ≠ .view → stepScope s hv ht ≠ .view) ∧
    stepScope s hv false = s := by
  cases s <;> cases hv <;> cases ht <;> decide

end FerroLean.DesignerRsx.Names
