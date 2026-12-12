/-!
  # FerroLean.Src.FerroUI.Reactive.Concurrency
-/

namespace FerroLean.Reactive.Concurrency

def runNextClock (clock due : Nat) : Nat := max clock due

theorem virtual_time_scheduler_clock_monotone_and_horizon (clock due target : Nat)
    (hle : clock ≤ target) (hdue : due ≤ target) :
    clock ≤ runNextClock clock due ∧
    runNextClock clock due ≤ target ∧
    max (runNextClock clock due) target = target := by
  unfold runNextClock
  omega

end FerroLean.Reactive.Concurrency
