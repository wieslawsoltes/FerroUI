/-!
  # FerroLean.Src.ProGPU.FerroUIProGPURust.Root
-/

namespace FerroLean.Src.ProGPU.FerroUIProGPURust.Root

-- 26. src/ProGPU/FerroUI.ProGPU.Rust (`bitmap.rs:L112-141`)
theorem progpu_rust_bitmap_row_copy_in_bounds (stride rowBytes height dataLen row : Nat)
    (_hstride : rowBytes ≤ stride)
    (hlen : height > 0 → stride * (height - 1) + rowBytes ≤ dataLen)
    (hrow : row < height) :
    row * stride + rowBytes ≤ dataLen := by
  have hpos : height > 0 := by omega
  have hbound := hlen hpos
  have hrle : row ≤ height - 1 := by omega
  have hmul : row * stride ≤ (height - 1) * stride := Nat.mul_le_mul_right stride hrle
  have hcomm : (height - 1) * stride = stride * (height - 1) := Nat.mul_comm _ _
  omega

end FerroLean.Src.ProGPU.FerroUIProGPURust.Root
