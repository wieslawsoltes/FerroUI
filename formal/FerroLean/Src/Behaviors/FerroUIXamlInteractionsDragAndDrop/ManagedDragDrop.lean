/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsDragAndDrop.ManagedDragDrop
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsDragAndDrop.ManagedDragDrop

structure DragSt where
  dragging : Bool
  payload : Option Nat
  effects : Nat
  deriving DecidableEq

def idleDrag : DragSt := ⟨false, none, 0⟩
def beginDrag (p e : Nat) : DragSt := ⟨true, some p, e⟩
def endDrag (_s : DragSt) : DragSt := idleDrag

theorem managed_drag_drop_end_resets_to_idle_idempotently (p e : Nat) (s : DragSt) :
    endDrag (beginDrag p e) = idleDrag ∧
    endDrag (endDrag s) = idleDrag := by
  simp [endDrag, beginDrag, idleDrag]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsDragAndDrop.ManagedDragDrop
