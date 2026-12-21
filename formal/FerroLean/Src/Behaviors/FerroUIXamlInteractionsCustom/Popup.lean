/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Popup
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Popup

def popupExec (en att : Bool) : Bool := en && att
def popupUnsub (hasSub : Bool) : Bool × Bool := (hasSub, false)

theorem popup_opened_trigger_lifecycle_and_execution_gate (en att s : Bool) :
    (popupExec en att = true ↔ en = true ∧ att = true) ∧
    (popupUnsub (popupUnsub s).2) = (false, false) := by
  cases en <;> cases att <;> cases s <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Popup
