import FerroLean.Core.Models.DirectDesignerMarkupAndText

/-!
  # FerroLean.Src.Headless.FerroUIHeadless
-/

namespace FerroLean.Platform

def headlessRowBytes (width bpp : Nat) : Nat := 4 * ((width * bpp + 3) / 4)

theorem headless_row_bytes_aligned_and_ge (width bpp : Nat) :
    width * bpp ≤ headlessRowBytes width bpp ∧ headlessRowBytes width bpp % 4 = 0 := by
  unfold headlessRowBytes
  omega

end FerroLean.Platform
