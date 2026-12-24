/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ContextDialogs
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ContextDialogs

inductive DlgEvt | none_ | opened | closed deriving DecidableEq

def updatePopup (hasPopup isOpen : Bool) : DlgEvt :=
  if !hasPopup then .none_ else if isOpen then .opened else .closed

theorem context_dialog_opened_closed_mutual_exclusion (isOpen : Bool) :
    updatePopup false isOpen = .none_ ∧
    updatePopup true true = .opened ∧
    updatePopup true false = .closed := by
  cases isOpen <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ContextDialogs
