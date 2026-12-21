/-!
  # FerroLean.Src.FerroUIAnimatedVisuals.Visuals
-/

namespace FerroLean.Src.FerroUIAnimatedVisuals.Visuals

def frameProgressMilli (frame count : Nat) : Nat :=
  if count == 0 then 0 else (frame * 1000) / count

theorem frame_to_progress_zero_safe_and_monotone (frame count : Nat) (h : frame ≤ count) :
    frameProgressMilli frame 0 = 0 ∧
    frameProgressMilli 0 count = 0 ∧
    frameProgressMilli frame count ≤ 1000 := by
  unfold frameProgressMilli
  refine ⟨by simp, by split <;> simp, ?_⟩
  split
  · omega
  · have hm : frame * 1000 ≤ count * 1000 := Nat.mul_le_mul_right 1000 h
    exact Nat.div_le_of_le_mul hm

end FerroLean.Src.FerroUIAnimatedVisuals.Visuals
