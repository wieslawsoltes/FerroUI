/-!
  # FerroLean.Src.FerroUIDesignerTools.TokenHandoff
-/

namespace FerroLean.Src.FerroUIDesignerTools.TokenHandoff

def validBezier (scale : Int) (xs : List Int) : Bool :=
  match xs with
  | [x1, _, x2, _] => decide (0 ≤ x1) && decide (x1 ≤ scale) && decide (0 ≤ x2) && decide (x2 ≤ scale)
  | _ => false

theorem cubic_bezier_validation_clamps_x_controls_and_len4 (s x1 y1 x2 y2 : Int) :
    (validBezier s [x1, y1, x2, y2] = true ↔ 0 ≤ x1 ∧ x1 ≤ s ∧ 0 ≤ x2 ∧ x2 ≤ s) ∧
    validBezier s [x1, y1, x2] = false := by
  unfold validBezier
  simp [Bool.and_eq_true, and_assoc]

end FerroLean.Src.FerroUIDesignerTools.TokenHandoff
