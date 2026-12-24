/-!
  # FerroLean.Src.FerroUIControls.UiCommand
-/

namespace FerroLean.Src.FerroUIControls.UiCommand

def hasStdCmdProps (k : Nat) : Bool := decide (1 ≤ k) && decide (k ≤ 16)

theorem standard_ui_command_17_kinds_and_16_non_none :
    ((List.range 17).filter hasStdCmdProps).length = 16 ∧
    hasStdCmdProps 0 = false := by
  decide

end FerroLean.Src.FerroUIControls.UiCommand
