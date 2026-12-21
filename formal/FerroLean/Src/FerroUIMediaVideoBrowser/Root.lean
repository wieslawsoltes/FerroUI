import FerroLean.Core.Models.UnicodeBidiAndBreaking

/-!
  # FerroLean.Src.FerroUIMediaVideoBrowser.Root
-/

namespace FerroLean.Src.FerroUIMediaVideoBrowser.Root
open FerroLean.Core.Models.UnicodeBidiAndBreaking

-- 19. src/FerroUI.Media.Video.Browser (`lib.rs:L115-123`)
def maxBrowserVideoBytes : Nat := 256 * 1024 * 1024

def browserVideoResourceOk (len : Nat) : Bool := decide (len ≤ maxBrowserVideoBytes)

theorem media_video_browser_resource_cap_fits_u32 (len : Nat)
    (h : browserVideoResourceOk len = true) :
    len ≤ 256 * 1024 * 1024 ∧ len < 4294967296 := by
  unfold browserVideoResourceOk maxBrowserVideoBytes at h
  simp only [decide_eq_true_eq] at h
  omega

end FerroLean.Src.FerroUIMediaVideoBrowser.Root
