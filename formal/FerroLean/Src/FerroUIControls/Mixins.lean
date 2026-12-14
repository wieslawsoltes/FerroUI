/-!
  # FerroLean.Src.FerroUIControls.Mixins
-/

namespace FerroLean.Src.FerroUIControls.Mixins

inductive PressEv | leftDown | otherDown | released | captureLost deriving DecidableEq, Repr

def pressedStep (cur : Bool) : PressEv → Bool
  | .leftDown => true | .otherDown => cur | .released | .captureLost => false

theorem pressed_mixin_release_and_capture_lost_clear_idempotent (cur : Bool) :
    pressedStep cur .leftDown = true ∧
    pressedStep cur .otherDown = cur ∧
    pressedStep cur .released = false ∧
    pressedStep cur .captureLost = false := by
  cases cur <;> decide

end FerroLean.Src.FerroUIControls.Mixins
