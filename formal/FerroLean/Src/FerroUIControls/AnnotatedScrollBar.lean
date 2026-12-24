/-!
  # FerroLean.Src.FerroUIControls.AnnotatedScrollBar
-/

namespace FerroLean.Src.FerroUIControls.AnnotatedScrollBar

def labelInBounds (top bottom gridH : Int) : Bool :=
  decide (0 ≤ top) && decide (bottom ≤ gridH)

def firstWinsCollision (curIdx prevIdx n : Nat) : Bool :=
  (curIdx == 0) && decide (prevIdx < n - 1)

theorem annotated_scrollbar_label_oob_hidden_and_first_priority (n : Nat) (hn : 2 ≤ n) :
    labelInBounds (-1) 10 100 = false ∧
    labelInBounds 90 101 100 = false ∧
    firstWinsCollision 0 (n - 1) n = false ∧
    firstWinsCollision 0 0 n = true := by
  unfold labelInBounds firstWinsCollision
  refine ⟨by decide, by decide, by simp, ?_⟩
  simp only [beq_self_eq_true, Bool.true_and, decide_eq_true_eq]
  omega

end FerroLean.Src.FerroUIControls.AnnotatedScrollBar
