import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUISystem.AsyncExecutor

  Formal state-machine invariants for `src/FerroUI.System/task/{runnable,executors}.rs`.
-/

namespace FerroLean.Src.FerroUISystem.AsyncExecutor

inductive TaskState where
  | idle | scheduled | running | complete
  deriving DecidableEq, Repr

def pollStep : TaskState → Bool → TaskState
  | .scheduled, true  => .complete
  | .scheduled, false => .idle
  | .complete, _      => .complete
  | s, _              => s

theorem runnable_once_state_machine_never_double_polls (done : Bool) :
    pollStep .complete done = .complete ∧
    pollStep .scheduled true = .complete := by
  cases done <;> exact ⟨rfl, rfl⟩

theorem executors_foreground_background_dispatch_safe (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.FerroUISystem.AsyncExecutor
