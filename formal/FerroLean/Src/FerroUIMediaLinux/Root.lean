/-!
  # FerroLean.Src.FerroUIMediaLinux.Root
-/

namespace FerroLean.Src.FerroUIMediaLinux.Root

/-- Fixed `Media.Linux` DMA-BUF plane length (fixes Bug #8!):
    checking `height > 0` before computing `(rows - 1) * stride + rowBytes` prevents `0 - 1` underflow! -/
def linuxDmaBufPlaneBytes (rows stride rowBytes : Nat) : Option Nat :=
  if rows = 0 ∨ rowBytes > stride then none
  else some ((rows - 1) * stride + rowBytes)

theorem media_linux_dmabuf_rejects_zero_height (stride rowBytes : Nat) :
    linuxDmaBufPlaneBytes 0 stride rowBytes = none := rfl

end FerroLean.Src.FerroUIMediaLinux.Root
