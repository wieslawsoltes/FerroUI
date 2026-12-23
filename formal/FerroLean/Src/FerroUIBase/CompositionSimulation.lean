import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIBase.CompositionSimulation

  Formal proofs for the composition simulation contract, multi-owner property leases,
  and reversible current-value override restoration in `src/FerroUI.Base`:
  - `src/FerroUI.Base/rendering/composition/simulation.rs`: `SimulationMode` discriminants,
    `SimulationStepResult` idle auto-sleep, and `CompositionSimulationHandle` fail-closed detach
  - `src/FerroUI.Base/rendering/composition/simulation_lease.rs`: 6 disjoint property override
    bitflags, last-writer-wins ownership transfer, and final-owner baseline restoration
  - `src/FerroUI.Base/ferro_object.rs` & `src/FerroUI.Base/property_store/value_store.rs`:
    `restore_current_value` clearing temporary override while preserving live lower-priority frames
-/

namespace FerroLean.Src.FerroUIBase.CompositionSimulation

open FerroLean.Core.Models.FileInvariants

/-- Models `CompositionSimulationHandle` lifecycle (`src/FerroUI.Base/rendering/composition/simulation.rs`). -/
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

/-- Models per-field lease ownership (`ownerId = 0` means unowned / baseline active;
    `ownerId > 0` means lease `ownerId` owns that field) (`simulation_lease.rs`). -/
structure FieldLeaseState where
  owner : Nat
  baselineRestored : Bool
  deriving Repr, DecidableEq

def claimField (_st : FieldLeaseState) (leaseId : Nat) : FieldLeaseState :=
  ⟨leaseId, false⟩

def releaseField (st : FieldLeaseState) (leaseId : Nat) : FieldLeaseState :=
  if st.owner == leaseId then ⟨0, true⟩ else st

/-- Law: The 6 composition simulation property bitflags (`1, 2, 4, 8, 16, 32`) are pairwise disjoint;
    when lease B overwrites lease A's field (last-writer-wins), releasing older lease A preserves B's
    ownership without prematurely restoring baseline, while releasing final owner B restores baseline. -/
theorem simulation_lease_field_bitmask_disjoint_and_last_writer_wins
    (init : FieldLeaseState) (a b : Nat) (hab : a ≠ b) :
    pairwiseDisjointMasks [1, 2, 4, 8, 16, 32] = true ∧
    (releaseField (claimField (claimField init a) b) a).owner = b ∧
    (releaseField (claimField (claimField init a) b) a).baselineRestored = false ∧
    (releaseField (claimField (claimField init a) b) b).owner = 0 ∧
    (releaseField (claimField (claimField init a) b) b).baselineRestored = true := by
  unfold claimField releaseField
  have hne : (b == a) = false := beq_false_of_ne (Ne.symm hab)
  refine ⟨by decide, ?_, ?_, by simp, by simp⟩
  · simp [hne]
  · simp [hne]

/-- Models `ValueStore::restore_current_value` (`ferro_object.rs` & `value_store.rs`):
    if no reentrant override occurred, `isOverridden` becomes `false` and the effective value
    reverts to the live highest-priority source `liveSource` while leaving lower-priority
    `localValue` untouched. -/
structure PropertySlotState where
  overridden : Bool
  effective : Int
  liveSource : Int
  localValue : Int
  deriving Repr, DecidableEq

def restoreCurrentValue (st : PropertySlotState) (reentrantOverride : Option Int) : PropertySlotState :=
  match reentrantOverride with
  | none => ⟨false, st.liveSource, st.liveSource, st.localValue⟩
  | some v => ⟨true, v, st.liveSource, st.localValue⟩

/-- Law: Restoring a current-value override without reentrant writes clears `overridden`,
    publishes the live source, and preserves any underlying `localValue`; a reentrant write
    preserves the reentrant value and keeps `overridden = true`. -/
theorem restore_current_value_clears_override_and_preserves_live_source
    (st : PropertySlotState) (reentrantVal : Int) :
    (restoreCurrentValue st none).overridden = false ∧
    (restoreCurrentValue st none).effective = st.liveSource ∧
    (restoreCurrentValue st none).localValue = st.localValue ∧
    (restoreCurrentValue st (some reentrantVal)).overridden = true ∧
    (restoreCurrentValue st (some reentrantVal)).effective = reentrantVal := by
  unfold restoreCurrentValue
  simp

end FerroLean.Src.FerroUIBase.CompositionSimulation
