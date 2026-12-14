/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Notifications
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Notifications

def resolveHost (direct root : Option Nat) : Option Nat :=
  direct.orElse (fun _ => root)

theorem notification_manager_host_priority_and_dispose_clears (d : Nat) (r : Option Nat) :
    resolveHost (some d) r = some d ∧
    resolveHost none r = r := by
  simp [resolveHost, Option.orElse]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Notifications
