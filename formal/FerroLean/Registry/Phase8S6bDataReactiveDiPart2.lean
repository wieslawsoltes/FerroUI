import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S6bDataReactiveDiPart2 : List LawEntry := [
  { theoremName := "FerroLean.System.ComponentModel.property_path_then_associative_and_additive_len"
    subsystem   := "System PropertyPath"
    sourceFile  := "src/FerroUI.System/component_model/property_path.rs"
    sourceLines := "L360-L373"
    summary     := "PropertyPath::then concatenates step lists associatively with additive length len(p.then q) = len p + len q." },
  { theoremName := "FerroLean.System.Task.oneshot_complete_rejects_zero_receivers_and_drains"
    subsystem   := "System Oneshot Task"
    sourceFile  := "src/FerroUI.System/task/oneshot.rs"
    sourceLines := "L67-L109"
    summary     := "oneshot::Inner::complete fails when receivers==0 without completing, and otherwise stores value, sets complete=true, and drains wakers." },
  { theoremName := "FerroLean.System.Threading.cancellation_token_none_and_irreversible_cancel"
    subsystem   := "System CancellationToken"
    sourceFile  := "src/FerroUI.System/threading/cancellation_token.rs"
    sourceLines := "L103-L159"
    summary     := "CancellationToken::none cannot be cancelled, and cancel() swaps canceled false->true once draining all callbacks idempotently." },
  { theoremName := "FerroLean.System.Events.handler_list_strictly_sorted_append_and_remove"
    subsystem   := "System HandlerList"
    sourceFile  := "src/FerroUI.System/events/handler_list.rs"
    sourceLines := "L89-L109"
    summary     := "HandlerList preserves strict ascending token order on monotonic append and on element removal for sound binary search." },
  { theoremName := "FerroLean.System.FerroThreadLocal.thread_local_slot_three_state_destroyed_absorbing"
    subsystem   := "System ThreadLocal Table"
    sourceFile  := "src/FerroUI.System/ferro_thread_local/table.rs"
    sourceLines := "L312-L389"
    summary     := "FerroThreadLocal slot lifecycle maps Empty->Alive(New), Alive->Alive(Replaced), and Destroyed->Destroyed(Refused absorbing state)." }
]

end FerroLean.Registry
