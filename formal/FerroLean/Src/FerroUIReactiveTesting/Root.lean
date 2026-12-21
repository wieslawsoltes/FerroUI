/-!
  # FerroLean.Src.FerroUIReactiveTesting.Root
-/

namespace FerroLean.Src.FerroUIReactiveTesting.Root

-- 25. src/FerroUI.Reactive.Testing (`lib.rs:L57-74`)
def adjustDueTime (due clock : Int) : Int :=
  if due ≤ clock then clock + 1 else due

theorem reactive_testing_due_time_strict_forward_progress (due clock : Int) :
    clock < adjustDueTime due clock ∧ due ≤ adjustDueTime due clock := by
  unfold adjustDueTime
  split <;> omega

end FerroLean.Src.FerroUIReactiveTesting.Root
