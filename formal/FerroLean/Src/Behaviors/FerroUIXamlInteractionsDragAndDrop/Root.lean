/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsDragAndDrop.Root
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsDragAndDrop.Root

/-- `ContextDragBehaviorBase::drag_effects_of`: `Alt → Link(4)`, `Shift → Move(2)`, `Ctrl → Copy(1)`, default `Move(2)`. -/
def dragEffectsOf (alt shift ctrl : Bool) : Nat :=
  if alt then 4 else if shift then 2 else if ctrl then 1 else 2

theorem behaviors_drag_effects_never_none (alt shift ctrl : Bool) :
    dragEffectsOf alt shift ctrl ≠ 0 := by
  cases alt <;> cases shift <;> cases ctrl <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsDragAndDrop.Root
