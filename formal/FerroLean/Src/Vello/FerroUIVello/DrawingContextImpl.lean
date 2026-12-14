/-!
  # FerroLean.Src.Vello.FerroUIVello.DrawingContextImpl
-/

namespace FerroLean.Src.Vello.FerroUIVello.DrawingContextImpl

def closedFormOk (w h sigma r : Nat) : Bool :=
  decide (1 ≤ sigma) && decide (5 * sigma ≤ min w h) && decide (3 * r ≤ min w h)

theorem vello_box_shadow_closed_form_admissibility_bounds (w h sigma r : Nat)
    (hok : closedFormOk w h sigma r = true) :
    3 * r ≤ w ∧ 3 * r ≤ h ∧ 5 * sigma ≤ w ∧ 5 * sigma ≤ h := by
  unfold closedFormOk at hok
  simp only [Bool.and_eq_true, decide_eq_true_eq] at hok
  omega

end FerroLean.Src.Vello.FerroUIVello.DrawingContextImpl
