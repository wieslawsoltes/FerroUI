import FerroLean.Core.Models.Ieee754LayoutMath

/-!
# Deep Browser Software Render Target & ResizeHandler Proofs (`src/Browser/FerroUI.Browser`)

Formalizes:
1. `SoftwareRenderTarget.unpremultiply` (`softwareRenderTarget.ts:57-85`): byte clamping
   in `[0, 255]`, `alpha ∈ {0, 255}` pass-through, and exact straight-alpha recovery `unpremul(a, a) = 255`.
2. `ResizeHandler` (`resizeHandler.ts:10-101`): positive finite DPR fallback to `1`, and the
   `±1px` device-pixel consistency gate preventing Retina 2x doubling at DPR=1 and stale 1x halving at DPR=2.
-/

namespace FerroLean.Src.Browser.FerroUIBrowser.BrowserRenderResize
open FerroLean.Core.Models.Ieee754LayoutMath

theorem browser_software_unpremul_in_u8_and_opaque_white (c alpha : Nat) :
    browserUnpremulByte c alpha ≤ 255 ∧
    (0 < alpha → alpha < 255 → browserUnpremulByte alpha alpha = 255) :=
  browser_unpremul_byte_bounded_and_full_alpha_255 c alpha

/-- Millipixel-scaled DPR sanitizer matching `ResizeHandler.currentDpr()` (`resizeHandler.ts:10-13`).
    `dprMilli = 1000` represents `1.0`; non-positive or non-finite falls back to `1000`. -/
def sanitizeDprMilli (isFinite : Bool) (dprMilli : Int) : Int :=
  if isFinite && dprMilli > 0 then dprMilli else 1000

/-- Millipixel-scaled device-pixel box consistency predicate matching `ResizeHandler.onResize` (`resizeHandler.ts:93-96`).
    A device-pixel box is accepted iff both axes are non-negative and within `±1.0 px` (`1000` milli-px)
    of `css * dpr`. -/
def deviceBoxConsistent (cssW_m cssH_m devW_m devH_m : Int) : Bool :=
  decide (0 ≤ devW_m ∧ 0 ≤ devH_m ∧
    Int.natAbs (devW_m - cssW_m) ≤ 1000 ∧
    Int.natAbs (devH_m - cssH_m) ≤ 1000)

/-- Resolved physical pixel dimensions `(w, h)` (non-negative clamped) matching `resizeHandler.ts:97-100`. -/
def resolveResizeBox (cssW_m cssH_m devW_m devH_m : Int) : Int × Int :=
  if deviceBoxConsistent cssW_m cssH_m devW_m devH_m then
    (max 0 ((devW_m + 500) / 1000), max 0 ((devH_m + 500) / 1000))
  else
    (max 0 ((cssW_m + 500) / 1000), max 0 ((cssH_m + 500) / 1000))

theorem browser_resize_dpr_always_positive (fin : Bool) (dpr : Int) :
    sanitizeDprMilli fin dpr > 0 := by
  unfold sanitizeDprMilli
  by_cases h : fin = true ∧ dpr > 0
  · simp [h.1, h.2]
  · cases fin
    · simp
    · have hle : ¬(dpr > 0) := fun hp => h ⟨rfl, hp⟩
      have hd : decide (dpr > 0) = false := decide_eq_false hle
      simp [hd]

theorem browser_resize_resolved_dimensions_nonneg (cw ch dw dh : Int) :
    (resolveResizeBox cw ch dw dh).1 ≥ 0 ∧
    (resolveResizeBox cw ch dw dh).2 ≥ 0 := by
  unfold resolveResizeBox
  split <;> simp <;> omega

theorem browser_resize_rejects_retina_doubling_and_stale_halving :
    -- Retina 2x device box (640x1688) rejected at DPR=1 emulated CSS box (320x844)
    deviceBoxConsistent 320000 844000 640000 1688000 = false ∧
    resolveResizeBox 320000 844000 640000 1688000 = (320, 844) ∧
    -- Stale 1x device box (320x844) rejected at DPR=2 CSS*DPR box (640x1688)
    deviceBoxConsistent 640000 1688000 320000 844000 = false ∧
    resolveResizeBox 640000 1688000 320000 844000 = (640, 1688) ∧
    -- Consistent 1px edge snapping accepted (400.2 -> 401, 300.2 -> 300)
    deviceBoxConsistent 400200 300200 401000 300000 = true ∧
    resolveResizeBox 400200 300200 401000 300000 = (401, 300) ∧
    -- Single-axis mismatch rejected (401 matches 400.2, but 600 fails 300.2)
    deviceBoxConsistent 400200 300200 401000 600000 = false := by
  decide

/-- Render-loop selection in `BrowserSharedRenderLoop::render_loop` (#2260): a host render loop
    bound in `FerroLocator` takes precedence over the default page `RENDER_LOOP`. -/
inductive BrowserRenderLoopSource
  | hostLocator
  | pageShared
  deriving DecidableEq, Repr

def selectBrowserRenderLoop (hasLocatorLoop : Bool) : BrowserRenderLoopSource :=
  if hasLocatorLoop then .hostLocator else .pageShared

theorem browser_shared_render_loop_locator_override :
    selectBrowserRenderLoop true = .hostLocator ∧
    selectBrowserRenderLoop false = .pageShared ∧
    selectBrowserRenderLoop true ≠ selectBrowserRenderLoop false := by
  decide

end FerroLean.Src.Browser.FerroUIBrowser.BrowserRenderResize
