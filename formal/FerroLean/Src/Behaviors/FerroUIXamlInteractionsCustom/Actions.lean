/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Actions
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Actions

def toggleClass (active cur : Bool) : Bool × Bool :=
  if active then (true, !cur) else (false, cur)

theorem toggle_class_action_gated_involution (a c : Bool) :
    (toggleClass a (toggleClass a c).2).2 = c ∧
    (toggleClass true c).2 ≠ c ∧
    toggleClass false c = (false, c) := by
  cases a <;> cases c <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Actions
