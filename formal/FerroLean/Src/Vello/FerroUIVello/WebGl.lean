/-!
  # FerroLean.Src.Vello.FerroUIVello.WebGl
-/

namespace FerroLean.Src.Vello.FerroUIVello.WebGl

def round32 (x : Nat) : Nat := ((max x 1 + 31) / 32) * 32

def poolDim (v m : Nat) : Nat := min (round32 v) (max m 1)

theorem round32_idempotent (x : Nat) : round32 (round32 x) = round32 x := by
  unfold round32
  omega

theorem vello_webgl_pooled_size_bounds_alignment_idempotent (v m : Nat) :
    1 ≤ poolDim v m ∧
    poolDim v m ≤ max m 1 ∧
    (1 ≤ v → v ≤ m → v ≤ poolDim v m) ∧
    poolDim (poolDim v m) m = poolDim v m := by
  unfold poolDim
  refine ⟨by unfold round32; omega, by omega, by unfold round32; omega, ?_⟩
  by_cases h : round32 v ≤ max m 1
  · have hmin : min (round32 v) (max m 1) = round32 v := Nat.min_eq_left h
    rw [hmin, round32_idempotent, hmin]
  · have hmin : min (round32 v) (max m 1) = max m 1 := Nat.min_eq_right (by omega)
    rw [hmin]
    have hge : max m 1 ≤ round32 (max m 1) := by unfold round32; omega
    exact Nat.min_eq_right hge

end FerroLean.Src.Vello.FerroUIVello.WebGl
