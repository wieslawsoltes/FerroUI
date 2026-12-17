/-!
  # FerroLean.Core.Models.LayoutPanels
-/

namespace FerroLean.Core.Models.LayoutPanels

theorem div_mul_le_self (a b c : Nat) (h : b ≤ c) (_hc : 0 < c) :
    (a * b) / c ≤ a := by
  have h1 : a * b ≤ c * a := by
    rw [Nat.mul_comm c a]
    exact Nat.mul_le_mul_left a h
  exact Nat.div_le_of_le_mul h1

end FerroLean.Core.Models.LayoutPanels
