/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Animations
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Animations

def runAnimTrigger (hasObj hasAnim enabled : Bool) : Bool :=
  if !hasObj then false else if !hasAnim then enabled else enabled

theorem animation_completed_trigger_runs_iff_attached_and_enabled (o a e : Bool) :
    runAnimTrigger o a e = (o && e) := by
  cases o <;> cases a <;> cases e <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Animations
