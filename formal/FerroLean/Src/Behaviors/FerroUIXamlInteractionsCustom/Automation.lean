/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Automation
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Automation

def onPropChange (isNameProp : Bool) (cur next : Option Nat) : Option Nat :=
  if isNameProp then next else cur

def onDetach (_cur : Option Nat) : Option Nat := none

theorem automation_name_behavior_sync_and_detach_clears (cur next : Option Nat) :
    onPropChange true cur next = next ∧
    onPropChange false cur next = cur ∧
    onDetach cur = none ∧
    onDetach (onDetach cur) = none := by
  simp [onPropChange, onDetach]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Automation
