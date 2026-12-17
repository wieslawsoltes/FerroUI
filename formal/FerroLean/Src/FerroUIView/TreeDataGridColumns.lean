/-!
  # FerroLean.Src.FerroUIView.TreeDataGridColumns
-/

namespace FerroLean.Src.FerroUIView.TreeDataGridColumns

structure ColTpl where
  inlineTpl : Option Nat
  resKey : Option String
  deriving DecidableEq, Repr

def ColTpl.withResKey (_c : ColTpl) (k : String) : ColTpl := ⟨none, some k⟩

theorem cell_template_resource_key_exclusive_with_inline (c : ColTpl) (k : String) :
    (c.withResKey k).inlineTpl = none ∧ (c.withResKey k).resKey = some k := by
  simp [ColTpl.withResKey]

end FerroLean.Src.FerroUIView.TreeDataGridColumns
