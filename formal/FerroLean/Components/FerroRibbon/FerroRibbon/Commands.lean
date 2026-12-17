/-!
  # FerroLean.Components.FerroRibbon.FerroRibbon.Commands
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.Commands

/-- Non-reentrant async command execution gate (`commands/async_executor.rs`). -/
def tryEnterCommand (running : Bool) : Bool × Bool :=
  if running then (false, true) else (true, true)

theorem ribbon_reentrancy_mutual_exclusion (running : Bool) :
    (tryEnterCommand running).1 = !running ∧ (tryEnterCommand running).2 = true := by
  cases running <;> exact ⟨rfl, rfl⟩

end FerroLean.Components.FerroRibbon.FerroRibbon.Commands
