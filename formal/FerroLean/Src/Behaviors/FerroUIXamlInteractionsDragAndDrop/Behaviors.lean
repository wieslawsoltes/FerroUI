/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsDragAndDrop.Behaviors
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsDragAndDrop.Behaviors

def b2n (b : Bool) : Nat := if b then 1 else 0

def applyDragStyle (diffParent isUp : Bool) : Bool × Bool × Bool :=
  if diffParent then (false, false, true)
  else if isUp then (true, false, false)
  else (false, true, false)

theorem treeview_drop_handler_exactly_one_drag_class_active (dp iu : Bool) :
    let (u, d, t) := applyDragStyle dp iu
    b2n u + b2n d + b2n t = 1 := by
  cases dp <;> cases iu <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsDragAndDrop.Behaviors
