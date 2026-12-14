/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractivity.MarkupTypes
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.MarkupTypes

inductive BoxVal | rc (x : Nat) | opt (o : Option Nat) | bare (x : Nat) | other deriving DecidableEq

def rcOf : BoxVal → Option Nat
  | .rc x => some x
  | .opt o => o
  | .bare x => some x
  | .other => none

theorem interactivity_rc_of_uniform_three_box_unboxing (x : Nat) :
    rcOf (.rc x) = some x ∧
    rcOf (.opt (some x)) = some x ∧
    rcOf (.bare x) = some x ∧
    rcOf (.opt none) = none ∧
    rcOf .other = none := by
  simp [rcOf]

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.MarkupTypes
