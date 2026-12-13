/-!
  # FerroLean.Src.Android.FerroUIAndroid
-/

namespace FerroLean.Platform

/-- `Android` `buffer_layout` stride: `RGB565 (4)` uses `stride * 2`, `RGBA8888 (1)` uses `stride * 4`. -/
def androidRowBytes (formatCode stride : Nat) : Nat :=
  if formatCode == 4 then stride * 2 else stride * 4

theorem android_buffer_stride_exact (stride : Nat) :
    androidRowBytes 4 stride = stride * 2 ∧ androidRowBytes 1 stride = stride * 4 := by
  simp [androidRowBytes]

end FerroLean.Platform
