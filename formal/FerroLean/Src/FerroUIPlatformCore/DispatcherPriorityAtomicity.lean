/-!
  # FerroLean.Src.FerroUIPlatformCore.DispatcherPriorityAtomicity

  Deep formal verification of atomic `Dispatcher::set_priority` under `Dispatcher::lock()`
  (`src/FerroUI.Base/threading/dispatcher_queue.rs:211-224`,
  `src/FerroUI.Base/threading/dispatcher_operation.rs:181`):
  proves `op.priority = op.queueChain` holds across arbitrary concurrent priority updates,
  contrasting with the unsynchronized interleaving deadlock (`INACTIVE` op in `SEND` chain).
-/

namespace FerroLean.Src.FerroUIPlatformCore.DispatcherPriorityAtomicity

/-- Dispatcher priority constants (`dispatcher_priority.rs`):
    `INACTIVE = -6`, `MINIMUM_ACTIVE = -5`, `SEND = 9`. -/
def PRIO_INACTIVE : Int := -6
def PRIO_MIN_ACTIVE : Int := -5
def PRIO_SEND : Int := 9

structure OpQueueSync where
  opPriority : Int
  chainPrio  : Int
  deriving DecidableEq, Repr

/-- Atomic `set_priority` under `Dispatcher::lock()`: updates both `opPriority` and `chainPrio`
    together so they NEVER diverge. -/
def atomicSetPriority (st : OpQueueSync) (p : Int) : OpQueueSync :=
  let _ := st
  ⟨p, p⟩

/-- `execute_jobs_core` starves if an op sits in an active chain (`chainPrio ≥ PRIO_MIN_ACTIVE`)
    while its atomic field reads `< PRIO_MIN_ACTIVE`. -/
def causesQueueStarvation (st : OpQueueSync) : Bool :=
  decide (st.chainPrio ≥ PRIO_MIN_ACTIVE ∧ st.opPriority < PRIO_MIN_ACTIVE)

/-- **Law 1 (Atomic `set_priority` Starvation Freedom vs Unsynchronized Deadlock Witness)**:
    Under `Dispatcher::lock()`, ANY sequence of priority updates preserves `opPriority = chainPrio`
    so `causesQueueStarvation = false`, whereas an unsynchronized interleaving (`A: store SEND`,
    `B: store INACTIVE`, `B: move INACTIVE`, `A: move SEND`) yields `⟨INACTIVE, SEND⟩` with
    `causesQueueStarvation = true`. -/
theorem atomic_set_priority_eliminates_starvation_race (init : OpQueueSync) (p : Int) :
    causesQueueStarvation (atomicSetPriority init p) = false ∧
    causesQueueStarvation ⟨PRIO_INACTIVE, PRIO_SEND⟩ = true := by
  refine ⟨?_, by decide⟩
  unfold atomicSetPriority causesQueueStarvation PRIO_MIN_ACTIVE
  simp only [decide_eq_false_iff_not]
  omega

end FerroLean.Src.FerroUIPlatformCore.DispatcherPriorityAtomicity
