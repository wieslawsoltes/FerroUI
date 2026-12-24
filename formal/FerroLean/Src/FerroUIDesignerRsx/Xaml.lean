/-!
  # FerroLean.Src.FerroUIDesignerRsx.Xaml
-/

namespace FerroLean.Src.FerroUIDesignerRsx.Xaml

def shapesMatch : List Nat → List Nat → Bool
  | [], [] => true
  | x :: xs, y :: ys => decide (x = y) && shapesMatch xs ys
  | _, _ => false

theorem rsx_behavior_patch_enforces_shape_and_self_zero_diff (xs ys : List Nat) :
    shapesMatch xs xs = true ∧
    (shapesMatch xs ys = true → xs.length = ys.length) := by
  refine ⟨?_, ?_⟩
  · induction xs with
    | nil => rfl
    | cons x tl ih => simp [shapesMatch, ih]
  · induction xs generalizing ys with
    | nil => cases ys <;> simp [shapesMatch]
    | cons x tl ih =>
      cases ys with
      | nil => simp [shapesMatch]
      | cons y yt =>
        unfold shapesMatch
        simp only [Bool.and_eq_true, decide_eq_true_eq]
        rintro ⟨_, hrest⟩
        simp [ih yt hrest]

end FerroLean.Src.FerroUIDesignerRsx.Xaml
