/-!
  # FerroLean.Src.FerroUIControls.Chrome
-/

namespace FerroLean.Src.FerroUIControls.Chrome

theorem resize_grip_8_regions_plus_client_exact_area (w h l r t b : Nat)
    (hw : l + r ≤ w) (hh : t + b ≤ h) :
    let cw := w - l - r
    let ch := h - t - b
    l + cw + r = w ∧ t + ch + b = h ∧
    (l * t + cw * t + r * t) + (l * ch + cw * ch + r * ch) + (l * b + cw * b + r * b) = w * h := by
  dsimp
  have h1 : l + (w - l - r) + r = w := by omega
  have h2 : t + (h - t - b) + b = h := by omega
  refine ⟨h1, h2, ?_⟩
  have hr1 : l * t + (w - l - r) * t + r * t = w * t := by
    rw [← Nat.add_mul, ← Nat.add_mul, h1]
  have hr2 : l * (h - t - b) + (w - l - r) * (h - t - b) + r * (h - t - b) = w * (h - t - b) := by
    rw [← Nat.add_mul, ← Nat.add_mul, h1]
  have hr3 : l * b + (w - l - r) * b + r * b = w * b := by
    rw [← Nat.add_mul, ← Nat.add_mul, h1]
  rw [hr1, hr2, hr3, ← Nat.mul_add, ← Nat.mul_add, h2]

end FerroLean.Src.FerroUIControls.Chrome
