/-!
  # FerroLean.Src.FerroUI.ReactiveUI.Scheduler
-/

namespace FerroLean.ReactiveUI.Scheduler

def defaultActive (refCount : Nat) : Bool := decide (refCount = 0)

theorem scheduled_subject_default_observer_handoff_invariant (rc : Nat) :
    defaultActive (rc + 1) = false ∧
    defaultActive (1 - 1) = true ∧
    defaultActive (0 - 1) = true := by
  unfold defaultActive
  simp

end FerroLean.ReactiveUI.Scheduler
