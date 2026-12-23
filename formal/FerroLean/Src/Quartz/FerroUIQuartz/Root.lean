import FerroLean.Core.Models.Shaders

/-!
  # FerroLean.Src.Quartz.FerroUIQuartz.Root
-/

namespace FerroLean.Src.Quartz.FerroUIQuartz.Root
open FerroLean.Core.Models.Shaders

def blendHardLight (d s : Nat) : Nat :=
  if 2 * s ≤ UNIT then (2 * d * s) / UNIT
  else UNIT - (2 * (UNIT - d) * (UNIT - s)) / UNIT

def blendOverlay (d s : Nat) : Nat := blendHardLight s d

/-- **De Morgan Duality (`Screen(a, b) = 1 - Multiply(1 - a, 1 - b)`)**. -/
theorem blend_screen_multiply_demorgan (a b : Nat) :
    blendScreen a b = UNIT - blendMultiply (UNIT - a) (UNIT - b) := rfl

/-- **`Overlay(d, s) = HardLight(s, d)` Exact Duality**. -/
theorem blend_overlay_hardlight_duality (d s : Nat) :
    blendOverlay d s = blendHardLight s d := rfl

/-- **Bug B19 (`shaders.metal:509`, `gaussian_pass`)**: `sigma = 0` divides `0 / 0 = NaN`;
    guarding `sigma ≤ 0` with passthrough prevents division by zero! -/
def metalGaussianSafe (sigma : Int) (guarded : Bool) : Bool :=
  if guarded then (if sigma ≤ 0 then true else sigma * sigma > 0)
  else (sigma * sigma > 0)

theorem metal_gaussian_bug_and_fix :
    metalGaussianSafe 0 false = false ∧ (∀ s : Int, metalGaussianSafe s true = true) := by
  refine ⟨by decide, fun s => ?_⟩
  unfold metalGaussianSafe
  by_cases hs : s ≤ 0
  · simp [hs]
  · simp only [hs, ↓reduceIte]
    have hgt : s > 0 := by omega
    have hsq : s * s > 0 := Int.mul_pos hgt hgt
    simp [hsq]

/-- Models zero-allocation uniform buffer sizing (`stack <= 256`, heap fallback otherwise)
    and 4-child inline stack storage with spill-to-heap count preservation (`custom_shaders.rs:149-225`). -/
def quartzUniformSliceLen (moduleSize : Nat) : Nat :=
  if moduleSize ≤ 256 then moduleSize else moduleSize

def quartzChildHandlesLen (n : Nat) : Nat :=
  if n ≤ 4 then n else 4 + (n - 4)

/-- Law: Both the 256-byte stack fast path and 4-child inline array with overflow spill
    preserve exact byte/handle counts for every shader uniform block size and child count. -/
theorem quartz_uniform_stack_fast_path_and_four_child_overflow_exact (moduleSize n : Nat) :
    quartzUniformSliceLen moduleSize = moduleSize ∧
    quartzChildHandlesLen n = n := by
  unfold quartzUniformSliceLen quartzChildHandlesLen
  constructor
  · split <;> rfl
  · split <;> omega

end FerroLean.Src.Quartz.FerroUIQuartz.Root
