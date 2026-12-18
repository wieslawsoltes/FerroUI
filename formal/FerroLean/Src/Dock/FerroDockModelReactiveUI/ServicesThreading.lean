/-!
  # FerroLean.Src.Dock.FerroDockModelReactiveUI.ServicesThreading
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUI.ServicesThreading

def runDispN : Bool → Nat → Nat
  | _, 0 => 0
  | hasAct, k + 1 => (if hasAct then 1 else 0) + runDispN false k

theorem run_disp_n_false (k : Nat) : runDispN false k = 0 := by
  induction k with
  | zero => rfl
  | succ j ih => simp [runDispN, ih]

theorem dock_action_disposable_executes_at_most_once (n : Nat) :
    runDispN true n = if n = 0 then 0 else 1 := by
  cases n with
  | zero => rfl
  | succ k => simp [runDispN, run_disp_n_false]

end FerroLean.Src.Dock.FerroDockModelReactiveUI.ServicesThreading
