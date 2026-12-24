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

def resolveBudget (opt : Option Int) (defaultBudget : Nat) : Nat :=
  match opt with
  | some b => if b ≥ 0 then b.toNat else defaultBudget
  | none => defaultBudget

def hardBurstCap (softBudget : Nat) : Nat :=
  softBudget * 2

theorem vello_configurable_gpu_image_budget_defaults_and_burst_cap (d n s age : Nat) (k : Int) :
    resolveBudget none d = d ∧
    (k < 0 → resolveBudget (some k) d = d) ∧
    resolveBudget (some (Int.ofNat n)) d = n ∧
    s ≤ hardBurstCap s ∧
    hardBurstCap 0 = 0 ∧
    (age ≥ 4 → isEvictable age true = true) := by
  refine ⟨rfl, ?_, ?_, ?_, rfl, ?_⟩
  · intro hk
    have hnot : ¬ (k ≥ 0) := by omega
    simp [resolveBudget, hnot]
  · simp [resolveBudget]
  · unfold hardBurstCap
    omega
  · intro hage
    unfold isEvictable
    simp [hage]

end FerroLean.Src.Vello.FerroUIVello.Scene
