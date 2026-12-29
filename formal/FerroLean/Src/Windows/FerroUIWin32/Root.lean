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

/-- `src/Windows/FerroUI.Win32/open_gl/angle/swap_chain_gl_surface.rs`:
    clamps DXGI `Present` sync interval to `[0, 4]` and checks 1 px host/scene sync tolerance. -/
def win32ClampSyncInterval (syncInterval : Nat) : Nat :=
  min syncInterval 4

def win32SwapChainDimsInSync (sceneW sceneH hostW hostH : Int) : Bool :=
  if hostW ≤ 0 || hostH ≤ 0 then
    false
  else if sceneW > 0 && sceneH > 0 then
    decide (Int.natAbs (sceneW - hostW) ≤ 1 ∧ Int.natAbs (sceneH - hostH) ≤ 1)
  else
    true

theorem win32_swapchain_sync_and_clamp_sound (syncInterval : Nat) (sceneW sceneH hostW hostH : Int) :
    win32ClampSyncInterval syncInterval ≤ 4 ∧
    (hostW ≤ 0 → win32SwapChainDimsInSync sceneW sceneH hostW hostH = false) ∧
    (hostH ≤ 0 → win32SwapChainDimsInSync sceneW sceneH hostW hostH = false) ∧
    (hostW > 0 → hostH > 0 → win32SwapChainDimsInSync hostW hostH hostW hostH = true) := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · unfold win32ClampSyncInterval; omega
  · intro hw; unfold win32SwapChainDimsInSync; simp [hw]
  · intro hh; unfold win32SwapChainDimsInSync; simp [hh]
  · intro hw hh
    unfold win32SwapChainDimsInSync
    have hnw : ¬ hostW ≤ 0 := by omega
    have hnh : ¬ hostH ≤ 0 := by omega
    simp [hnw, hnh, hw, hh]

end FerroLean.Src.Windows.FerroUIWin32.Root
