/-!
  # FerroLean.Src.FerroUIDesigner.InteractionSession
-/

namespace FerroLean.Src.FerroUIDesigner.InteractionSession

def applyTriggerEdit (canManip dirty : Bool) (patches : List Nat) : Bool × Bool :=
  if !canManip then (false, dirty)
  else if patches.isEmpty then (true, dirty)
  else (true, true)

theorem interaction_session_state_trigger_guard_and_noop (dirty : Bool) (ps : List Nat) :
    applyTriggerEdit false dirty ps = (false, dirty) ∧
    applyTriggerEdit true dirty [] = (true, dirty) ∧
    (∀ x xs, applyTriggerEdit true dirty (x :: xs) = (true, true)) := by
  cases dirty <;> simp [applyTriggerEdit]

end FerroLean.Src.FerroUIDesigner.InteractionSession
