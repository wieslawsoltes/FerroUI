/-!
  # src/Windows/FerroUI.Win32 :: Windows Share UI (`win32_share.rs`, #1848)
-/

namespace FerroLean.Src.Windows.FerroUIWin32.Share

/-- `win32_share.rs`: Windows requires a non-empty DataPackage title; fallback produces length > 0. -/
def resolvedShareTitle (explicitLen textLineLen fallbackLen : Nat) : Nat :=
  if explicitLen > 0 then explicitLen
  else if textLineLen > 0 then textLineLen
  else fallbackLen

theorem win32_share_title_never_empty (explicitLen textLineLen fallbackLen : Nat)
    (hFallback : fallbackLen > 0) :
    resolvedShareTitle explicitLen textLineLen fallbackLen > 0 := by
  unfold resolvedShareTitle
  split <;> try omega
  split <;> omega

end FerroLean.Src.Windows.FerroUIWin32.Share
