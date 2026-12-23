/-!
  # FerroLean.Components.FerroBoard.FerroBoardCore.Engine
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.Engine

inductive ShiftSt | unshifted | manual | auto_ | capsLock deriving DecidableEq

def afterChar (held : Bool) (s : ShiftSt) : ShiftSt :=
  if held then s
  else match s with
  | .manual | .auto_ => .unshifted
  | other => other

def tapShift (doubleTap inWin : Bool) : ShiftSt → ShiftSt
  | .unshifted => .manual
  | .manual => if doubleTap && inWin then .capsLock else .unshifted
  | .auto_ => .unshifted
  | .capsLock => .unshifted

theorem engine_shift_state_capslock_sticky_and_double_tap (held : Bool) (s : ShiftSt) :
    afterChar held .capsLock = .capsLock ∧
    afterChar true s = s ∧
    tapShift true true (tapShift true true .unshifted) = .capsLock := by
  cases held <;> cases s <;> decide

end FerroLean.Components.FerroBoard.FerroBoardCore.Engine
