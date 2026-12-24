/-!
  # FerroLean.Src.FerroUIControls.CommandBar
-/

namespace FerroLean.Src.FerroUIControls.CommandBar

def keepCmdItem (isSep vis hasBefore hasAfter : Bool) : Bool :=
  if !vis then false
  else if !isSep then true
  else hasBefore && hasAfter

theorem command_bar_trim_separators_preserves_non_separators (isSep vis hb ha : Bool) :
    keepCmdItem false vis hb ha = vis ∧
    keepCmdItem true vis false ha = false ∧
    keepCmdItem true vis hb false = false ∧
    (keepCmdItem isSep vis hb ha = true → vis = true) := by
  cases isSep <;> cases vis <;> cases hb <;> cases ha <;> decide

end FerroLean.Src.FerroUIControls.CommandBar
