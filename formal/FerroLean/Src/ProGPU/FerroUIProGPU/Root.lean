/-!
  # FerroLean.Src.ProGPU.FerroUIProGPU.Root
-/

namespace FerroLean.Src.ProGPU.FerroUIProGPU.Root

/-- `ProGPU` `BandBalance`: `bandCountForHeight` keeps every band `≥ 64` when `height ≥ 64` and `bands ∈ [1, 8]`. -/
def progpuBandCount (height maxBands : Nat) : Nat :=
  let cap := min maxBands 8
  max 1 (min cap (height / 64))

theorem progpu_band_count_valid (height maxBands : Nat) :
    1 ≤ progpuBandCount height maxBands ∧ progpuBandCount height maxBands ≤ 8 := by
  unfold progpuBandCount
  dsimp only
  omega



def alignUp (off align : Nat) : Nat :=
  if align = 0 then off else ((off + align - 1) / align) * align

theorem std140_align_up_ge (off align : Nat) (ha : align > 0) :
    alignUp off align ≥ off := by
  unfold alignUp
  have hne : align ≠ 0 := by omega
  simp only [hne, ↓reduceIte]
  have hmod := Nat.div_add_mod (off + align - 1) align
  have hlt := Nat.mod_lt (off + align - 1) ha
  rw [Nat.mul_comm] at hmod
  omega

theorem std140_align_up_dvd (off align : Nat) (ha : align > 0) :
    align ∣ alignUp off align := by
  unfold alignUp
  have hne : align ≠ 0 := by omega
  simp only [hne, ↓reduceIte]
  exact Nat.dvd_mul_left align _

/-- Two consecutive std140 fields `[off1, off1 + sz1)` and `[off2, off2 + sz2)`
    where `off2 = alignUp (off1 + sz1) a2` NEVER overlap! -/
theorem std140_consecutive_fields_disjoint (off1 sz1 a2 : Nat) (ha : a2 > 0) :
    off1 + sz1 ≤ alignUp (off1 + sz1) a2 :=
  std140_align_up_ge (off1 + sz1) a2 ha

end FerroLean.Src.ProGPU.FerroUIProGPU.Root
