/-!
  # FerroLean.Src.FerroUI.ReactiveUI.Suspension
-/

namespace FerroLean.ReactiveUI.Suspension

def takeLoad (slot : Option Nat) : Option Nat × Option Nat := (slot, none)

theorem pending_load_oneshot_arm_and_take_idempotent (f : Nat) :
    let (r1, s1) := takeLoad (some f)
    let (r2, s2) := takeLoad s1
    r1 = some f ∧ s1 = none ∧ r2 = none ∧ s2 = none := by
  simp [takeLoad]

end FerroLean.ReactiveUI.Suspension
