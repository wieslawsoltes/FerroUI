/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Input
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Input

structure InactState where
  hasTimer : Bool
  running : Bool
  interval : Nat
  fired : Nat
  deriving DecidableEq

def resetTimer (s : InactState) (t : Nat) : InactState :=
  if s.hasTimer then { s with running := true, interval := t } else s

def timerTick (s : InactState) : InactState :=
  { s with running := false, fired := s.fired + 1 }

theorem inactivity_trigger_tick_stops_timer_oneshot (s : InactState) (t : Nat) :
    (timerTick s).running = false ∧
    (timerTick s).fired = s.fired + 1 ∧
    (resetTimer s t).fired = s.fired := by
  cases s with | mk h r i f => cases h <;> simp [resetTimer, timerTick]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Input
