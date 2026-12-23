/-!
  # FerroLean.Src.Vello.FerroUIVello.Helpers
-/

namespace FerroLean.Src.Vello.FerroUIVello.Helpers

/-- `Vello` integer premultiply `(c * a + 127) / 255 ≤ a` for all `c, a ≤ 255`. -/
def velloPremul (c a : Nat) : Nat := (c * a + 127) / 255

theorem vello_premul_le_alpha (c a : Nat) (hc : c ≤ 255) :
    velloPremul c a ≤ a := by
  unfold velloPremul
  have h1 : c * a ≤ 255 * a := Nat.mul_le_mul_right a hc
  omega

end FerroLean.Src.Vello.FerroUIVello.Helpers
