/-!
  # FerroLean.Src.Vello.FerroUIVello.Scene
-/

namespace FerroLean.Src.Vello.FerroUIVello.Scene

def isEvictable (age : Nat) (overBudget : Bool) : Bool :=
  decide (age ≥ 3600) || (overBudget && decide (age ≥ 16))

theorem vello_image_texture_active_protection_and_idle_eviction (age w h : Nat) (over : Bool) :
    (age < 16 → isEvictable age over = false) ∧
    (age ≥ 3600 → isEvictable age over = true) ∧
    (w * h * 4) % 4 = 0 := by
  unfold isEvictable
  refine ⟨?_, ?_, Nat.mul_mod_left _ _⟩
  · intro h
    have h1 : ¬ (age ≥ 3600) := by omega
    have h2 : ¬ (age ≥ 16) := by omega
    simp [h1, h2]
  · intro h; simp [h]

end FerroLean.Src.Vello.FerroUIVello.Scene
