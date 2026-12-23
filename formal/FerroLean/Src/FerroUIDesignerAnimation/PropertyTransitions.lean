/-!
  # FerroLean.Src.FerroUIDesignerAnimation.PropertyTransitions
-/

namespace FerroLean.Src.FerroUIDesignerAnimation.PropertyTransitions

def clockRangeOk (maxTicks d l : Nat) : Prop := d + l ≤ maxTicks

theorem transition_clock_range_symmetric_and_downward_closed (m d l d' l' : Nat)
    (hok : clockRangeOk m d l) (hd : d' ≤ d) (hl : l' ≤ l) :
    clockRangeOk m l d ∧ clockRangeOk m d' l' ∧ d ≤ m ∧ l ≤ m := by
  unfold clockRangeOk at *
  omega

end FerroLean.Src.FerroUIDesignerAnimation.PropertyTransitions
