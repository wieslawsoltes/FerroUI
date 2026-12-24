/-!
  # FerroLean.Src.FerroUIDesignerAnimation.KeyframeSource
-/

namespace FerroLean.Src.FerroUIDesignerAnimation.KeyframeSource

def allEqualOpt : Option Nat → List Nat → Bool
  | _, [] => true
  | none, x :: xs => allEqualOpt (some x) xs
  | some t, x :: xs => decide (x = t) && allEqualOpt (some t) xs

theorem keyframe_shared_timing_unanimity_check (t : Nat) (xs : List Nat) :
    allEqualOpt (some t) xs = true → ∀ x ∈ xs, x = t := by
  induction xs with
  | nil => intro _ x hx; cases hx
  | cons y ys ih =>
    unfold allEqualOpt
    simp only [Bool.and_eq_true, decide_eq_true_eq]
    rintro ⟨rfl, hrest⟩ x hx
    cases List.mem_cons.mp hx with
    | inl h => exact h
    | inr h => exact ih hrest x h

end FerroLean.Src.FerroUIDesignerAnimation.KeyframeSource
