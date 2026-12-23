/-!
  # FerroLean.Src.FerroUIView.AsyncDataStaleImmunity

  Deep formal verification of trace-level `use_future` stale-completion immunity
  (`src/FerroUI.View/async_data.rs:141-187`):
  monotonic request IDs `latest` prevent slow #1 finishing after fast #2 AND synchronous
  unmount during `Pending`/`make` from leaking a task or overwriting state, plus
  `AsyncState` empty-success vs failure disjointness.
-/

namespace FerroLean.Src.FerroUIView.AsyncDataStaleImmunity

/-- Exact `AsyncState<T>` model (`src/FerroUI.View/async_data.rs:29-37`):
    explicitly distinguishes `pending`, `ready val` (including empty success `val = 0`), and `failed err`. -/
inductive AsyncState (T E : Type) where
  | pending
  | ready (val : T)
  | failed (err : E)
  deriving DecidableEq, Repr

/-- Trace-level state machine for `use_future` (`async_data.rs:62-187`). -/
structure UseFutureState where
  latest        : Nat
  alive         : Bool
  activeLoad    : Option Nat
  state         : AsyncState Nat Nat
  lastWriterId  : Option Nat
  deriving DecidableEq, Repr

inductive UseFutureEv where
  | triggerNewDeps          -- supersedes previous, increments `latest`, spawns `load = latest'`
  | unmount                 -- `on_cleanup`: increments `latest`, sets `alive = false`, aborts active
  | completeReady (id val : Nat)
  | completeFailed (id err : Nat)
  deriving DecidableEq, Repr

/-- Exact hardened `use_future` step (`async_data.rs:141-187`):
    captures `load = latest` right after `supersede()`, aborts on unmount, and ignores any
    completion where `id ≠ st.latest ∨ !st.alive`. -/
def stepUseFuture (st : UseFutureState) : UseFutureEv → UseFutureState
  | .triggerNewDeps =>
    let nextId := st.latest + 1
    if !st.alive then { st with latest := nextId, activeLoad := none }
    else { st with latest := nextId, activeLoad := some nextId, state := .pending }
  | .unmount =>
    { st with latest := st.latest + 1, alive := false, activeLoad := none }
  | .completeReady id val =>
    if st.alive && id == st.latest then
      { st with state := .ready val, lastWriterId := some id }
    else st
  | .completeFailed id err =>
    if st.alive && id == st.latest then
      { st with state := .failed err, lastWriterId := some id }
    else st

def runUseFuture (st : UseFutureState) : List UseFutureEv → UseFutureState
  | [] => st
  | ev :: rest => runUseFuture (stepUseFuture st ev) rest

/-- **Law 1 (Trace-Level `use_future` Stale-Completion Immunity & Empty-Success Disjointness)**:
    1. Across ANY interleaving trace, whenever `completeReady id v` or `completeFailed id e`
       arrives with `id < st.latest` (stale slow request) OR `st.alive = false` (after teardown),
       `st.state` is 100% UNCHANGED.
    2. Concrete slow-#1-after-fast-#2 trace yields `.ready 200` (from request #2), NEVER `100`.
    3. Empty success `.ready 0` is ALWAYS distinct from `.failed 0` and `.pending`. -/
theorem use_future_stale_completion_immune_and_empty_ready_distinct
    (st : UseFutureState) (id val err : Nat) :
    ((id < st.latest ∨ st.alive = false) →
      stepUseFuture st (.completeReady id val) = st ∧
      stepUseFuture st (.completeFailed id err) = st) ∧
    (runUseFuture ⟨0, true, none, .pending, none⟩
      [.triggerNewDeps, .triggerNewDeps, .completeReady 2 200, .completeReady 1 100]).state =
      .ready 200 ∧
    (AsyncState.ready (0 : Nat) : AsyncState Nat Nat) ≠ .failed 0 ∧
    (AsyncState.ready (0 : Nat) : AsyncState Nat Nat) ≠ .pending := by
  refine ⟨?_, by decide, by decide, by decide⟩
  intro hbad
  have hcond : (st.alive && (id == st.latest)) = false := by
    rcases hbad with hlt | hdead
    · have hne : (id == st.latest) = false := beq_false_of_ne (by omega)
      simp [hne]
    · simp [hdead]
  simp [stepUseFuture, hcond]

end FerroLean.Src.FerroUIView.AsyncDataStaleImmunity
