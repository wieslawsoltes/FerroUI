import FerroLean.Core.Models.EditCoreDocumentAndRope

/-!
  # FerroLean.Src.FerroUIReactiveUIControls.Root
-/

namespace FerroLean.Src.FerroUIReactiveUIControls.Root
open FerroLean.Core.Models.EditCoreDocumentAndRope

-- 26. src/FerroUI.ReactiveUI.Controls (`ferro_scheduler.rs:L167-199`)
def tryPostDrain (queueEmpty drainPosted : Bool) : Bool × Bool :=
  if queueEmpty || drainPosted then (false, drainPosted) else (true, true)

theorem reactiveui_controls_scheduler_single_in_flight_drain (empty posted : Bool) :
    (posted = true → (tryPostDrain empty posted).1 = false) ∧
    (empty = true → (tryPostDrain empty posted).1 = false) := by
  cases empty <;> cases posted <;> decide

end FerroLean.Src.FerroUIReactiveUIControls.Root
