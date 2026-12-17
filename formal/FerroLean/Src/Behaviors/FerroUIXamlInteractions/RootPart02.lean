/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractions.RootPart02
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractions.RootPart02

inductive TaskOut | ok | canceled | panicked deriving DecidableEq
inductive TaskSt | running | completed | canceled | faulted deriving DecidableEq

def recordOut : TaskOut → TaskSt
  | .ok => .completed | .canceled => .canceled | .panicked => .faulted

theorem action_task_outcome_bijects_terminal_status_partition (o1 o2 : TaskOut) :
    recordOut o1 ≠ .running ∧
    (recordOut o1 = recordOut o2 → o1 = o2) := by
  cases o1 <;> cases o2 <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractions.RootPart02
