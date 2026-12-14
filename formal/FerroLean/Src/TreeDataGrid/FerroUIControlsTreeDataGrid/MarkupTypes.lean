/-!
  # FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.MarkupTypes
-/

namespace FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.MarkupTypes

def liftOpt (o : Option Nat) : Except String Nat :=
  match o with | some v => .ok v | none => .error "invalid"

theorem tdg_parse_option_to_result_lift_preserves_value (o : Option Nat) :
    (liftOpt o).isOk = o.isSome ∧
    (∀ v, liftOpt (some v) = .ok v) := by
  cases o <;> exact ⟨rfl, fun _ => rfl⟩

end FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.MarkupTypes
