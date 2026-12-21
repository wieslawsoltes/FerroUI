/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ExecuteCommand
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ExecuteCommand

def canRunCmd (en obj vis objEn cmd canEx : Bool) : Bool :=
  en && obj && vis && objEn && cmd && canEx

theorem execute_command_six_conjunct_gate_sound (en obj vis objEn cmd canEx : Bool) :
    (canRunCmd en obj vis objEn cmd canEx = true ↔
      en = true ∧ obj = true ∧ vis = true ∧ objEn = true ∧ cmd = true ∧ canEx = true) ∧
    canRunCmd en obj false objEn cmd canEx = false ∧
    canRunCmd en obj vis false cmd canEx = false := by
  cases en <;> cases obj <;> cases vis <;> cases objEn <;> cases cmd <;> cases canEx <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ExecuteCommand
