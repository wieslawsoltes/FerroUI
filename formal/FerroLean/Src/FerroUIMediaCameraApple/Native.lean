/-!
  # FerroLean.Src.FerroUIMediaCameraApple.Native
-/

namespace FerroLean.Src.FerroUIMediaCameraApple.Native

def clampDur (d lo hi : Nat) : Option Nat :=
  if lo = 0 ∨ hi < lo then none
  else some (if d < lo then lo else if hi < d then hi else d)

theorem apple_camera_frame_duration_clamp_bounds (d lo hi : Nat) (hlo : 0 < lo) (hle : lo ≤ hi) :
    ∃ r, clampDur d lo hi = some r ∧ lo ≤ r ∧ r ≤ hi ∧
      clampDur lo lo hi = some lo ∧ clampDur hi lo hi = some hi := by
  unfold clampDur
  have h1 : ¬ (lo = 0 ∨ hi < lo) := by omega
  simp only [h1, ↓reduceIte]
  refine ⟨if d < lo then lo else if hi < d then hi else d, rfl, ?_, ?_, ?_, ?_⟩
  · split
    · omega
    · split <;> omega
  · split
    · omega
    · split <;> omega
  · have hlt : ¬ (lo < lo) := by omega
    have hgt : ¬ (hi < lo) := by omega
    simp [hlt, hgt]
  · have hlt : ¬ (hi < lo) := by omega
    have hgt : ¬ (hi < hi) := by omega
    simp [hlt, hgt]

end FerroLean.Src.FerroUIMediaCameraApple.Native
