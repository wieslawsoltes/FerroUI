import FerroLean.Core.Models.DesignerMarkupAndText

/-!
  # FerroLean.Src.Headless.FerroUIHeadless.Root
-/

namespace FerroLean.Src.Headless.FerroUIHeadless.Root
open FerroLean.Core.Models.DesignerMarkupAndText

def headlessRowBytes (width bpp : Nat) : Nat := 4 * ((width * bpp + 3) / 4)

theorem headless_row_bytes_aligned_and_ge (width bpp : Nat) :
    width * bpp ≤ headlessRowBytes width bpp ∧ headlessRowBytes width bpp % 4 = 0 := by
  unfold headlessRowBytes
  omega

end FerroLean.Src.Headless.FerroUIHeadless.Root
