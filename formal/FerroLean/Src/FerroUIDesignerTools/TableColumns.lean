/-!
  # FerroLean.Src.FerroUIDesignerTools.TableColumns
-/

namespace FerroLean.Src.FerroUIDesignerTools.TableColumns

def canClearField (editable hasSource required : Bool) : Bool :=
  editable && hasSource && !required

theorem table_column_field_can_clear_requires_editable_and_optional (e s r : Bool) :
    canClearField e s true = false ∧
    (canClearField e s r = true ↔ e = true ∧ s = true ∧ r = false) := by
  cases e <;> cases s <;> cases r <;> decide

end FerroLean.Src.FerroUIDesignerTools.TableColumns
