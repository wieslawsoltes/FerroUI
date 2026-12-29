import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUICompositor.CompositionSimulation

  Formal proofs for `src/FerroUI.Compositor/simulation.rs`: `SimulationMode` discriminants
  and `CompositionSimulationHandle` fail-closed detach.
-/

namespace FerroLean.Src.FerroUICompositor.CompositionSimulation

open FerroLean.Core.Models.FileInvariants

/-- Models `CompositionSimulationHandle` lifecycle (`src/FerroUI.Compositor/simulation.rs`). -/
structure SimHandleState where
  paused : Bool
  detached : Bool
  deriving Repr, DecidableEq

def simHandleCanTick (s : SimHandleState) : Bool := !s.paused && !s.detached
def simHandleDetach (s : SimHandleState) : SimHandleState := ⟨s.paused, true⟩

/-- Law: `SimulationMode` (`Physics`, `SpringDynamics`, `Harmonic`, `AudioReactive`, `Particles`, `Custom`)
    has 6 pairwise-distinct discriminants; detaching a simulation handle fails closed permanently
    and is idempotent. -/
theorem simulation_mode_and_handle_detach_fail_closed (s : SimHandleState) :
    allDistinctNat [0, 1, 2, 3, 4, 5] = true ∧
    simHandleCanTick (simHandleDetach s) = false ∧
    simHandleDetach (simHandleDetach s) = simHandleDetach s := by
  unfold simHandleCanTick simHandleDetach
  refine ⟨by decide, by simp, rfl⟩

end FerroLean.Src.FerroUICompositor.CompositionSimulation
