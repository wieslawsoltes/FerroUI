/-!
  # FerroUI.Presentation: slides of another size

  The model of `Scale::new` in `model/scale.rs`. The factor is a fraction here, so that nothing is
  rounded: `factor = top / bottom`.
-/

namespace FerroLean.Src.OpenXml.FerroUIPresentation.SlideSize

structure Factor where
  top : Nat
  bottom : Nat

/-- The smaller one of `to / from` in both directions. -/
def fit (fromWidth fromHeight toWidth toHeight : Nat) : Factor :=
  if toWidth * fromHeight ≤ toHeight * fromWidth then ⟨toWidth, fromWidth⟩ else ⟨toHeight, fromHeight⟩

/-- The larger one. -/
def fill (fromWidth fromHeight toWidth toHeight : Nat) : Factor :=
  if toWidth * fromHeight ≤ toHeight * fromWidth then ⟨toHeight, fromHeight⟩ else ⟨toWidth, fromWidth⟩

/-- `model/scale.rs`: what is made to fit is not larger than the new slide in any direction, and as
    large as it in one. -/
theorem slide_fit_is_inside (fw fh tw th : Nat) :
    let factor := fit fw fh tw th
    fw * factor.top ≤ tw * factor.bottom ∧ fh * factor.top ≤ th * factor.bottom ∧
    (fw * factor.top = tw * factor.bottom ∨ fh * factor.top = th * factor.bottom) := by
  simp only [fit]
  split
  · rename_i h
    refine ⟨by simp [Nat.mul_comm], by rw [Nat.mul_comm fh tw]; exact h, Or.inl (Nat.mul_comm _ _)⟩
  · rename_i h
    refine ⟨?_, by simp [Nat.mul_comm], Or.inr (Nat.mul_comm _ _)⟩
    show fw * th ≤ tw * fh
    rw [Nat.mul_comm fw th]
    omega

/-- `model/scale.rs`: what is made to fill the new slide covers it in both directions. -/
theorem slide_fill_covers (fw fh tw th : Nat) :
    let factor := fill fw fh tw th
    tw * factor.bottom ≤ fw * factor.top ∧ th * factor.bottom ≤ fh * factor.top := by
  simp only [fill]
  split
  · rename_i h
    exact ⟨by rw [Nat.mul_comm fw th]; exact h, by simp [Nat.mul_comm]⟩
  · rename_i h
    refine ⟨by simp [Nat.mul_comm], ?_⟩
    show th * fw ≤ fh * tw
    rw [Nat.mul_comm fh tw]
    omega

/-- `Scale::new`, with all lengths doubled so that the half is a whole number: the contents have the
    same space on both sides. -/
theorem slide_scaled_contents_are_in_the_middle (size scaled left : Int) (h : left = size - scaled) :
    2 * size - (left + 2 * scaled) = left := by
  omega

end FerroLean.Src.OpenXml.FerroUIPresentation.SlideSize
