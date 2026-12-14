/-!
  # FerroLean.Src.Vello.FerroUIVello.Scene
-/

namespace FerroLean.Src.Vello.FerroUIVello.Scene

def isEvictable (age : Nat) (overBudget : Bool) : Bool :=
  decide (age ≥ 300) || (overBudget && decide (age ≥ 4))

def isHardBurstEvictable (age : Nat) (overHardBudget : Bool) : Bool :=
  overHardBudget && decide (0 < age)

theorem vello_image_texture_active_protection_and_idle_eviction (age w h : Nat) (over : Bool) :
    (age < 4 → isEvictable age over = false) ∧
    (age ≥ 300 → isEvictable age over = true) ∧
    (isHardBurstEvictable 0 over = false) ∧
    (w * h * 4) % 4 = 0 := by
  unfold isEvictable isHardBurstEvictable
  refine ⟨?_, ?_, ?_, Nat.mul_mod_left _ _⟩
  · intro h
    have h1 : ¬ (age ≥ 300) := by omega
    have h2 : ¬ (age ≥ 4) := by omega
    simp [h1, h2]
  · intro h; simp [h]
  · simp

end FerroLean.Src.Vello.FerroUIVello.Scene
