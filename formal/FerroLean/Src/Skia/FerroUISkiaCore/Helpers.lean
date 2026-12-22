/-!
  # FerroLean.Src.Skia.FerroUISkiaCore.Helpers
-/

namespace FerroLean.Src.Skia.FerroUISkiaCore.Helpers

def dashLen (n : Nat) : Nat := if n % 2 = 0 then n else 2 * n

theorem skia_dash_interval_parity_doubling_even_and_idempotent (n : Nat) (hn : 0 < n) :
    dashLen n % 2 = 0 ∧
    2 ≤ dashLen n ∧
    dashLen (dashLen n) = dashLen n := by
  by_cases h : n % 2 = 0
  · simp [dashLen, h]; omega
  · have h2 : (2 * n) % 2 = 0 := by omega
    simp [dashLen, h, h2]; omega

end FerroLean.Src.Skia.FerroUISkiaCore.Helpers
