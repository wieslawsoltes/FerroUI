/-!
  # FerroLean.Src.FerroUIReactiveUI.Activation
-/

namespace FerroLean.Src.FerroUIReactiveUI.Activation

def activateStep (rc : Nat) : Bool × Nat := (decide (rc = 0), rc + 1)
def deactivateStep (rc : Nat) (ignoreRef : Bool) : Bool × Nat :=
  if ignoreRef then (true, 0)
  else if rc = 0 then (false, 0)
  else (decide (rc = 1), rc - 1)

theorem viewmodel_activator_refcount_edge_transitions (rc : Nat) :
    activateStep 0 = (true, 1) ∧
    (activateStep (rc + 1)).1 = false ∧
    deactivateStep 0 false = (false, 0) ∧
    deactivateStep 1 false = (true, 0) ∧
    deactivateStep rc true = (true, 0) := by
  simp [activateStep, deactivateStep]

end FerroLean.Src.FerroUIReactiveUI.Activation
