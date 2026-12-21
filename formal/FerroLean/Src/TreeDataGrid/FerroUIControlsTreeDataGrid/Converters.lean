/-!
  # FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Converters
-/

namespace FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Converters

def indentLeft (k : Option Int) : Int :=
  match k with | some i => 20 * i | none => 0

theorem tdg_indent_converter_linear_and_zero_margins (a b : Int) :
    indentLeft (some (a + b)) = indentLeft (some a) + indentLeft (some b) ∧
    indentLeft (some 0) = 0 ∧
    indentLeft none = 0 := by
  simp only [indentLeft, Int.mul_add, Int.mul_zero, and_self]

end FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Converters
