/-!
  # FerroLean.Components.FerroRibbon.FerroRibbon.Controls
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.Controls

def completeDeferral (done : Bool) (outstanding : Nat) : Bool × Nat :=
  if done then (false, outstanding) else (true, outstanding - 1)

def canCommitClose (outstanding : Nat) (cancel : Bool) (hostGen argsGen : Nat) : Bool :=
  decide (outstanding = 0) && !cancel && decide (hostGen = argsGen)

theorem ribbon_dialog_deferral_oneshot_and_generation_fence (out g : Nat) (c : Bool) :
    completeDeferral true out = (false, out) ∧
    canCommitClose 0 false g (g + 1) = false ∧
    canCommitClose 0 false g g = true ∧
    canCommitClose (out + 1) c g g = false := by
  unfold completeDeferral canCommitClose
  have hne : g ≠ g + 1 := by omega
  cases c <;> simp [hne]

end FerroLean.Components.FerroRibbon.FerroRibbon.Controls
