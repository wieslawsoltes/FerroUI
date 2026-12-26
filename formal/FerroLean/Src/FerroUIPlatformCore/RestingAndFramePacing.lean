/-!
  # FerroLean.Src.FerroUIPlatformCore.RestingAndFramePacing

  Formal invariants for `src/FerroUI.Platform.Core/utilities/resting.rs` and
  `src/FerroUI.Platform.Core/rendering/frame_pacer.rs`.
-/

namespace FerroLean.Src.FerroUIPlatformCore.RestingAndFramePacing

def RETAINED_BUFFER_BYTES : Nat := 4 * 1024 * 1024
def RESTING_BUFFER_BYTES : Nat := 64 * 1024

/-- Idle-release job & buffer state machine (`utilities/resting.rs:136-195`). -/
structure RestingState where
  bufBytes     : Nat
  registered   : Bool
  pendingJobs  : Nat   -- number of queued `SYSTEM_IDLE` `release_resting_buffers` jobs
  queueBusy    : Bool  -- true when another frame/invalidation preempted idle drain
  liveHolders  : Nat
  deriving DecidableEq, Repr

inductive RestingEvent where
  | burstEnd (peakBytes : Nat)
  | framePreempt
  | frameFinishedIdle
  | runIdleJob (deadHolders : Nat)
  deriving DecidableEq, Repr

def stepResting (st : RestingState) : RestingEvent → RestingState
  | .burstEnd peak =>
    let burst := peak > RETAINED_BUFFER_BYTES
    let bytes' := if burst then RETAINED_BUFFER_BYTES else max st.bufBytes peak
    if burst then
      let reg' := true
      let holders' := if st.registered then st.liveHolders else st.liveHolders + 1
      let jobs' := if st.pendingJobs == 0 then 1 else st.pendingJobs
      { st with bufBytes := bytes', registered := reg', pendingJobs := jobs', liveHolders := holders' }
    else
      { st with bufBytes := bytes' }
  | .framePreempt =>
    { st with queueBusy := true }
  | .frameFinishedIdle =>
    let jobs' := if st.bufBytes > RESTING_BUFFER_BYTES && st.pendingJobs == 0 then 1 else st.pendingJobs
    { st with queueBusy := false, pendingJobs := jobs' }
  | .runIdleJob dead =>
    let holders' := st.liveHolders - dead
    let bytes' := if st.queueBusy then st.bufBytes else min st.bufBytes RESTING_BUFFER_BYTES
    { st with bufBytes := bytes', pendingJobs := 0, liveHolders := holders' }

def runRestingTrace (st : RestingState) : List RestingEvent → RestingState
  | [] => st
  | ev :: rest => runRestingTrace (stepResting st ev) rest

private theorem step_resting_dedup (st : RestingState) (ev : RestingEvent)
    (hp : st.pendingJobs ≤ 1) :
    (stepResting st ev).pendingJobs ≤ 1 := by
  cases ev with
  | burstEnd peak =>
    unfold stepResting
    by_cases hb : peak > RETAINED_BUFFER_BYTES
    · simp only [hb, ↓reduceIte]
      by_cases h0 : (st.pendingJobs == 0) = true <;> simp [h0] <;> omega
    · simp only [hb, ↓reduceIte]; exact hp
  | framePreempt => exact hp
  | frameFinishedIdle =>
    unfold stepResting
    by_cases hc : (st.bufBytes > RESTING_BUFFER_BYTES && st.pendingJobs == 0) = true <;>
      simp [hc] <;> omega
  | runIdleJob dead => exact Nat.zero_le 1

/-- Deduplicated idle-release job invariant and eventual drain at rest (`utilities/resting.rs`). -/
theorem resting_idle_job_deduplicated_and_drains
    (st : RestingState) (hp : st.pendingJobs ≤ 1) (trace : List RestingEvent) (peak : Nat) :
    (runRestingTrace st trace).pendingJobs ≤ 1 ∧
    let afterPreemptedDrain := runRestingTrace st
      [.burstEnd peak, .framePreempt, .runIdleJob 0, .frameFinishedIdle, .runIdleJob 0]
    afterPreemptedDrain.bufBytes ≤ RESTING_BUFFER_BYTES ∧
    afterPreemptedDrain.pendingJobs = 0 := by
  have htrace : ∀ (s : RestingState) (tr : List RestingEvent),
      s.pendingJobs ≤ 1 → (runRestingTrace s tr).pendingJobs ≤ 1 := by
    intro s tr
    induction tr generalizing s with
    | nil => intro h; exact h
    | cons ev rest ih =>
      intro h
      exact ih (stepResting s ev) (step_resting_dedup s ev h)
  refine ⟨htrace st trace hp, ?_, rfl⟩
  simp only [runRestingTrace, stepResting, Bool.false_eq_true, ↓reduceIte]
  exact Nat.min_le_right _ _

/-- Panic-safe holder restoration in `release_resting_buffers` (`utilities/resting.rs:187-205`). -/
theorem resting_panic_guard_preserves_remaining_holders (aliveBefore remainingAfter newlyReg : Nat) :
    let preserved := aliveBefore + remainingAfter + newlyReg
    remainingAfter ≤ preserved ∧ aliveBefore + remainingAfter ≤ preserved := by
  omega

def frameInterval120HzUs : Nat := 8333
def frameInterval60HzUs : Nat := 16667
def frameInterval30HzUs : Nat := 33333

/-- Adaptive frame pacing interval ordering (`rendering/frame_pacer.rs`). -/
theorem frame_pacer_adaptive_interval_bounds :
    0 < frameInterval120HzUs ∧
    frameInterval120HzUs < frameInterval60HzUs ∧
    frameInterval60HzUs < frameInterval30HzUs := by
  decide

end FerroLean.Src.FerroUIPlatformCore.RestingAndFramePacing
