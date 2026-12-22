/-!
  # FerroLean.Src.Skia.FerroUISkiaCore.Gpu
-/

namespace FerroLean.Src.Skia.FerroUISkiaCore.Gpu

def shouldPrewarm (frame : Nat) : Bool := decide (frame = 1)

theorem skia_gpu_prewarm_fires_exactly_on_second_frame (n : Nat) :
    shouldPrewarm 0 = false ∧
    shouldPrewarm 1 = true ∧
    (2 ≤ n → shouldPrewarm n = false) := by
  unfold shouldPrewarm
  refine ⟨by decide, by decide, ?_⟩
  intro h; simp [Nat.ne_of_gt (Nat.lt_of_lt_of_le (by decide : 1 < 2) h)]

end FerroLean.Src.Skia.FerroUISkiaCore.Gpu
