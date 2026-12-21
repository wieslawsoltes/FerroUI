/-!
  # FerroLean.Src.Browser.FerroUIBrowser.RootPart01
-/

namespace FerroLean.Src.Browser.FerroUIBrowser.RootPart01

/-- `BrowserSurfaceShared` seqlock: writer increments version `2k → 2k+1 (odd, writing) → 2k+2 (even, committed)`.
    Reader accepts snapshot ONLY when `v1 = v2` and `v1 % 2 = 0`. -/
theorem browser_seqlock_write_is_odd_and_commit_is_even (k : Nat) :
    (2 * k + 1) % 2 = 1 ∧ (2 * k + 2) % 2 = 0 := by
  omega

end FerroLean.Src.Browser.FerroUIBrowser.RootPart01
