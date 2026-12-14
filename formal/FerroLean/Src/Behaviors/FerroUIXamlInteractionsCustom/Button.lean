/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Button
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Button

def clickFires (en att : Bool) (req saved : Nat) : Bool :=
  en && att && decide (req = saved)

theorem button_click_modifier_latch_and_gate (req m : Nat) :
    clickFires true true req m = decide (req = m) ∧
    (clickFires true true req 0 = true ↔ req = 0) ∧
    clickFires false true req m = false := by
  simp [clickFires]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Button
