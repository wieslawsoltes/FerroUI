/-!
  # FerroLean.Src.FerroUIControls.AutoCompleteBox
-/

namespace FerroLean.Src.FerroUIControls.AutoCompleteBox

def autoCompleteBuiltin (mode : Nat) : Bool := decide (1 ≤ mode) && decide (mode ≤ 12)

theorem autocomplete_14_filter_modes_partition_12_vs_2 :
    ((List.range 14).filter autoCompleteBuiltin).length = 12 ∧
    autoCompleteBuiltin 0 = false ∧ autoCompleteBuiltin 13 = false := by
  decide

end FerroLean.Src.FerroUIControls.AutoCompleteBox
