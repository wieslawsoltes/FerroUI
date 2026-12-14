/-!
  # FerroLean.Src.FerroUIMediaMetal.Native
-/

namespace FerroLean.Src.FerroUIMediaMetal.Native

def alignUp (n a : Nat) : Nat := ((n + a - 1) / a) * a

theorem align_up_ge (n a : Nat) (ha : 0 < a) : n ≤ alignUp n a := by
  unfold alignUp
  have hmod := Nat.div_add_mod (n + a - 1) a
  have hlt := Nat.mod_lt (n + a - 1) ha
  have hcomm : a * ((n + a - 1) / a) = ((n + a - 1) / a) * a := Nat.mul_comm _ _
  omega

theorem metal_iosurface_aligned_stride_and_alloc_bounds (w h aRow aAlloc : Nat)
    (hr : 0 < aRow) (ha : 0 < aAlloc) :
    let stride := alignUp (w * 4) aRow
    let bytes := alignUp (stride * h) aAlloc
    w * 4 ≤ stride ∧ stride % aRow = 0 ∧
    w * 4 * h ≤ stride * h ∧ stride * h ≤ bytes ∧ bytes % aAlloc = 0 := by
  dsimp only
  have hs := align_up_ge (w * 4) aRow hr
  have hb := align_up_ge (alignUp (w * 4) aRow * h) aAlloc ha
  refine ⟨hs, Nat.mul_mod_left _ _, Nat.mul_le_mul_right h hs, hb, Nat.mul_mod_left _ _⟩

end FerroLean.Src.FerroUIMediaMetal.Native
