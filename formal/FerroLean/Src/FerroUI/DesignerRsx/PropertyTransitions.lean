/-!
  # FerroLean.Src.FerroUI.DesignerRsx.PropertyTransitions
-/

namespace FerroLean.DesignerRsx.PropertyTransitions

def diffSlots (prev next : List Nat) : Nat :=
  ((prev.zip next).filter fun p => decide (p.1 ≠ p.2)).length

theorem rsx_property_transition_move_len_and_noop (xs : List Nat) :
    diffSlots xs xs = 0 := by
  unfold diffSlots
  induction xs with
  | nil => rfl
  | cons x tl ih => simpa using ih

end FerroLean.DesignerRsx.PropertyTransitions
