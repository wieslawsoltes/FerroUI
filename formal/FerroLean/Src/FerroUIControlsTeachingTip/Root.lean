/-!
  # FerroLean.Src.FerroUIControlsTeachingTip.Root
-/

namespace FerroLean.Src.FerroUIControlsTeachingTip.Root

-- 20. src/FerroUI.Controls.TeachingTip (`teaching_tip.rs:L80-87, L547-560`)
inductive TipSide | top | bottom | left | right
  deriving Repr, DecidableEq

def oppositeTailEdge : TipSide → TipSide
  | .top => .bottom
  | .bottom => .top
  | .left => .right
  | .right => .left

theorem controls_teaching_tip_tail_opposite_involution (s : TipSide) :
    oppositeTailEdge (oppositeTailEdge s) = s ∧ oppositeTailEdge s ≠ s := by
  cases s <;> decide

end FerroLean.Src.FerroUIControlsTeachingTip.Root
