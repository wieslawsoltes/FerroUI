/-!
  # FerroLean.Src.FerroUIReactiveUI.Internal
-/

namespace FerroLean.Src.FerroUIReactiveUI.Internal

def enqSched (draining : Bool) (q : List Nat) (x : Nat) : Bool × Bool × List Nat :=
  (!draining, true, q ++ [x])

theorem scheduling_observer_single_flight_drain_latch (q : List Nat) (x : Nat) :
    (enqSched false q x).1 = true ∧
    (enqSched false q x).2.1 = true ∧
    (enqSched true q x).1 = false ∧
    (enqSched false q x).2.2.length = q.length + 1 := by
  simp [enqSched]

end FerroLean.Src.FerroUIReactiveUI.Internal
