import FerroLean.Core.Models.HitTestAndPointer

/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractions.RootPart01
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractions.RootPart01
open FerroLean.Core.Models.HitTestAndPointer

/-- `DataTriggerBehavior` (`revert_on_false = true`): applying/reverting strictly tracks `met`. -/
def dataTriggerStep (applied met : Bool) : Bool × Nat :=
  -- returns (newApplied, action: 0=none, 1=apply, 2=revert)
  if met && !applied then (true, 1)
  else if !met && applied then (false, 2)
  else (applied, 0)

theorem behaviors_data_trigger_idempotent (applied met : Bool) :
    let (applied', _) := dataTriggerStep applied met
    (dataTriggerStep applied' met).2 = 0 := by
  cases applied <;> cases met <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractions.RootPart01
