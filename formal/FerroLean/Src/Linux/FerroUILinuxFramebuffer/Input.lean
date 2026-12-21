/-!
  # FerroLean.Src.Linux.FerroUILinuxFramebuffer.Input
-/

namespace FerroLean.Src.Linux.FerroUILinuxFramebuffer.Input

inductive EvKind | synDropped | synReport | data deriving DecidableEq

def stepEv (dropped : Bool) (ev : EvKind) : Bool × Bool × Bool :=
  match ev with
  | .synDropped => (true, false, false)
  | .synReport => if dropped then (false, true, false) else (false, false, true)
  | .data => if dropped then (true, false, false) else (false, false, true)

theorem evdev_syn_dropped_suppresses_until_syn_report_reset (ev : EvKind) :
    (stepEv true .data) = (true, false, false) ∧
    (stepEv true .synReport) = (false, true, false) ∧
    (stepEv false .synDropped).1 = true ∧
    (ev ≠ .synReport → (stepEv true ev).2.1 = false ∧ (stepEv true ev).2.2 = false) := by
  cases ev <;> decide

end FerroLean.Src.Linux.FerroUILinuxFramebuffer.Input
