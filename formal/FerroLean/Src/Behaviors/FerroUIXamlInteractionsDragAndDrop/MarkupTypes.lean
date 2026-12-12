/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsDragAndDrop.MarkupTypes
-/

namespace FerroLean.DragAndDrop.MarkupTypes

def dndIfaces : List String := ["IDragHandler", "IDropHandler"]
def dndNullables : List String := ["IDragHandler", "IDropHandler"]

theorem drag_and_drop_markup_handler_interfaces_complete :
    dndIfaces.length = 2 ∧ dndIfaces.Nodup ∧ dndIfaces = dndNullables := by
  decide

end FerroLean.DragAndDrop.MarkupTypes
