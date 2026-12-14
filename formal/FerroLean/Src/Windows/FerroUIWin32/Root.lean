/-!
  # FerroLean.Src.Windows.FerroUIWin32.Root
-/

namespace FerroLean.Src.Windows.FerroUIWin32.Root

def win32ClampFbDim (w h : Int) : Int × Int := (max 1 w, max 1 h)

theorem win32_fb_dims_positive (w h : Int) :
    let (cw, ch) := win32ClampFbDim w h
    1 ≤ cw ∧ 1 ≤ ch := by
  unfold win32ClampFbDim; omega

end FerroLean.Src.Windows.FerroUIWin32.Root
