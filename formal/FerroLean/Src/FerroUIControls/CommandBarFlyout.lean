/-!
  # FerroLean.Src.FerroUIControls.CommandBarFlyout
-/

namespace FerroLean.Src.FerroUIControls.CommandBarFlyout

inductive SecondaryKind | button (hasFlyout : Bool) | toggleButton | other deriving DecidableEq, Repr

def autoCloseSecondary : SecondaryKind → Bool
  | .button hasFlyout => !hasFlyout
  | .toggleButton => true
  | .other => false

theorem command_bar_flyout_secondary_auto_close_predicate :
    autoCloseSecondary (.button false) = true ∧
    autoCloseSecondary (.button true) = false ∧
    autoCloseSecondary .toggleButton = true ∧
    autoCloseSecondary .other = false := by
  decide

end FerroLean.Src.FerroUIControls.CommandBarFlyout
