/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.InputElement
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.InputElement

inductive ClickMode | press | release | hover deriving DecidableEq

def clickCycleCount (m : ClickMode) (inBounds : Bool) : Nat :=
  let onPress := if m = .press then 1 else 0
  let onRelease := if m = .release && inBounds then 1 else 0
  onPress + onRelease

theorem click_event_trigger_press_release_fires_at_most_once (m : ClickMode) (ib : Bool) :
    clickCycleCount m ib ≤ 1 ∧ clickCycleCount .hover ib = 0 := by
  cases m <;> cases ib <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.InputElement
