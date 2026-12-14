/-!
  # FerroLean.Src.FerroUIControls.Navigation
-/

namespace FerroLean.Src.FerroUIControls.Navigation

inductive NavTrans | none | suppress | entrance | drillIn | slideRight | slideLeft
  deriving DecidableEq, Repr

def NavTrans.rev : NavTrans → NavTrans
  | .slideRight => .slideLeft | .slideLeft => .slideRight | other => other

def NavTrans.startX : NavTrans → Int
  | .slideRight => 1 | .slideLeft => -1 | _ => 0

theorem navigation_transition_reversed_involution_antisymmetric_x (t : NavTrans) :
    t.rev.rev = t ∧ t.rev.startX = -(t.startX) := by
  cases t <;> decide

end FerroLean.Src.FerroUIControls.Navigation
