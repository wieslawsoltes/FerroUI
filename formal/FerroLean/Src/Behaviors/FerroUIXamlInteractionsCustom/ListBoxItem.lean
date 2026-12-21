/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ListBoxItem
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ListBoxItem

def ptrMoved (hasParent curSel : Bool) : Bool :=
  if hasParent then true else curSel

theorem select_listbox_item_pointer_moved_monotone_idempotent (p s : Bool) :
    ptrMoved p (ptrMoved p s) = ptrMoved p s ∧
    ptrMoved true s = true ∧
    ptrMoved false s = s := by
  cases p <;> cases s <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ListBoxItem
