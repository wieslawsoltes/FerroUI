/-!
  # FerroLean.Src.Windows.FerroUIWin32.Root
-/

namespace FerroLean.Src.Windows.FerroUIWin32.Root

def win32ClampFbDim (w h : Int) : Int × Int := (max 1 w, max 1 h)

theorem win32_fb_dims_positive (w h : Int) :
    let (cw, ch) := win32ClampFbDim w h
    1 ≤ cw ∧ 1 ≤ ch := by
  unfold win32ClampFbDim; omega

/-- `src/Windows/FerroUI.Win32/win32_overlay_surface_provider.rs`: `WM_NCHITTEST` routes hits
    inside the committed `PixelRegion` to `HTCLIENT` (`1`) and outside to `HTTRANSPARENT` (`-1`). -/
def win32OverlayNcHitTest (inRegion : Bool) : Int :=
  if inRegion then 1 else (-1)

theorem win32_overlay_nchittest_partition (inRegion : Bool) :
    (inRegion = true → win32OverlayNcHitTest inRegion = 1) ∧
    (inRegion = false → win32OverlayNcHitTest inRegion = (-1)) ∧
    win32OverlayNcHitTest true ≠ win32OverlayNcHitTest false := by
  cases inRegion <;> decide

end FerroLean.Src.Windows.FerroUIWin32.Root
