/-!
  # FerroLean.Src.FerroUISystem.ExecutorRepollProtocol

  Deep formal verification of PR #503 & FerroUI's single-threaded async task executor
  (`src/FerroUI.System/task/executor.rs`):
  PR #503 executor lost-wake freedom across arbitrary interleavings of `wake`,
  `dispatchScheduledPoll` (including synchronous re-entrant dispatch during an active poll),
  and `finishPollPending`: a woken pending task is NEVER stranded with
  `scheduled = false ∧ repoll = false ∧ polling = false`.
-/

namespace FerroLean.Src.FerroUISystem.ExecutorRepollProtocol

/-- Exact model of `Header` + `LocalTask` poll/wake flags (`executor.rs:104-153, 199-311`). -/
structure ExecTaskState where
  polling   : Bool  -- `LocalTask::polling`
  repoll    : Bool  -- `LocalTask::repoll`
  scheduled : Bool  -- `Header::scheduled`
  needsPoll : Bool  -- ghost obligation: a wake arrived since the last poll started
  deriving DecidableEq, Repr

/-- Safety invariant for lost-wake freedom: whenever `needsPoll = true`, either a poll is
    currently scheduled in the queue (`scheduled`), OR the task is currently polling AND will
    re-poll (`polling ∧ repoll`). Specifically, when NOT polling (`polling = false`),
    `needsPoll = true → scheduled = true`. -/
def ExecTaskState.noLostWake (s : ExecTaskState) : Prop :=
  (s.needsPoll = true → s.scheduled = true ∨ (s.polling = true ∧ s.repoll = true)) ∧
  (s.polling = false → s.repoll = false)

inductive ExecStep where
  | wake
  | dispatchScheduledPoll  -- clears `scheduled`, enters `poll_task`
  | finishPollPending      -- poll returns `Poll::Pending`, re-queues if `repoll = true`
  deriving DecidableEq, Repr

/-- Exact transition system for PR #503 (`executor.rs:140-153, 252-311`). -/
def stepExec (s : ExecTaskState) : ExecStep → ExecTaskState
  | .wake =>
    { s with scheduled := true, needsPoll := true }
  | .dispatchScheduledPoll =>
    if !s.scheduled then s
    else if s.polling then
      -- PR #503 F1 fix (`executor.rs:254-257`): re-entrant poll sets `repoll = true`
      { s with scheduled := false, repoll := true }
    else
      -- Enters fresh poll: clears `scheduled`, sets `polling = true`, consumes `needsPoll`
      { polling := true, repoll := false, scheduled := false, needsPoll := false }
  | .finishPollPending =>
    if !s.polling then s
    else if s.repoll then
      -- PR #503 F1 fix (`executor.rs:298-309`): `repoll = true` guarantees re-schedule
      { polling := false, repoll := false, scheduled := true, needsPoll := s.needsPoll }
    else
      { s with polling := false, repoll := false }

def runExecTrace (s : ExecTaskState) : List ExecStep → ExecTaskState
  | [] => s
  | st :: rest => runExecTrace (stepExec s st) rest

private theorem step_exec_preserves_no_lost_wake (s : ExecTaskState) (ev : ExecStep)
    (h : s.noLostWake) :
    (stepExec s ev).noLostWake := by
  rcases s with ⟨pol, rep, sch, need⟩
  rcases h with ⟨h1, h2⟩
  cases ev with
  | wake =>
    simp only [stepExec, ExecTaskState.noLostWake] at *
    exact ⟨fun _ => Or.inl trivial, h2⟩
  | dispatchScheduledPoll =>
    cases sch with
    | false => exact ⟨h1, h2⟩
    | true =>
      cases pol with
      | true =>
        simp only [stepExec, ExecTaskState.noLostWake, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
        exact ⟨fun _ => Or.inr ⟨trivial, trivial⟩, fun hf => by cases hf⟩
      | false =>
        simp only [stepExec, ExecTaskState.noLostWake, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
        exact ⟨(fun hf => by cases hf), (fun hf => by cases hf)⟩
  | finishPollPending =>
    cases pol with
    | false => exact ⟨h1, h2⟩
    | true =>
      cases rep with
      | true =>
        simp only [stepExec, ExecTaskState.noLostWake, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
        exact ⟨fun _ => Or.inl trivial, fun _ => trivial⟩
      | false =>
        simp only [stepExec, ExecTaskState.noLostWake, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
        refine ⟨?_, fun _ => trivial⟩
        intro hneed
        rcases h1 hneed with hsch | ⟨_, hrep⟩
        · exact Or.inl hsch
        · cases hrep

/-- **Law 1 (PR #503 Executor Lost-Wake Freedom Across Arbitrary Interleavings)**:
    Starting from an idle state (`polling = false, repoll = false, scheduled = false, needsPoll = false`),
    across EVERY finite interleaving trace of `wake`, `dispatchScheduledPoll` (including re-entrant
    nested dispatch during an active poll), and `finishPollPending`, a task with an unserved wake
    (`needsPoll = true`) when idle (`polling = false`) ALWAYS has `scheduled = true` — ZERO lost wakes. -/
theorem executor_repoll_protocol_lost_wake_free (trace : List ExecStep) :
    let init : ExecTaskState := ⟨false, false, false, false⟩
    let fin := runExecTrace init trace
    fin.noLostWake ∧ (fin.polling = false → fin.needsPoll = true → fin.scheduled = true) := by
  have hgen : ∀ (s : ExecTaskState) (tr : List ExecStep),
      s.noLostWake → (runExecTrace s tr).noLostWake := by
    intro s tr
    induction tr generalizing s with
    | nil => intro h; exact h
    | cons ev rest ih => intro h; exact ih (stepExec s ev) (step_exec_preserves_no_lost_wake s ev h)
  have hinit : (ExecTaskState.mk false false false false).noLostWake :=
    ⟨(fun h => by cases h), (fun _ => rfl)⟩
  have hfin := hgen ⟨false, false, false, false⟩ trace hinit
  refine ⟨hfin, ?_⟩
  intro hpol hneed
  rcases hfin.1 hneed with hsch | ⟨ht, _⟩
  · exact hsch
  · rw [hpol] at ht; cases ht

end FerroLean.Src.FerroUISystem.ExecutorRepollProtocol
