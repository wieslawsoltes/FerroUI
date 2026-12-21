/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Triggers
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Triggers

def setSource (old next : Option Nat) : Bool × Option Nat :=
  if old = next then (false, old) else (true, next)

def regLoaded (isReg : Bool) : Bool × Bool :=
  if isReg then (false, true) else (true, true)

theorem event_trigger_same_source_noop_and_loaded_idempotent (s : Option Nat) :
    setSource s s = (false, s) ∧
    (regLoaded (regLoaded false).2) = (false, true) := by
  simp [setSource, regLoaded]

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Triggers
