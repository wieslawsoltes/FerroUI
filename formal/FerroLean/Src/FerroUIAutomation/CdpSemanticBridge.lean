/-!
  # FerroLean.Src.FerroUIAutomation.CdpSemanticBridge

  Formal specification of FerroUI's Semantic CDP Projection Bridge (`src/FerroUI.Automation/cdp_bridge.rs`):
  1. Complete 4-way CDP method routing partition (`ferroUiOnly`, `dualRoute`, `chromiumSynced`,
     `chromiumPassthrough`), proving native input & screenshot commands never leak to Chromium and
     `FerroUI.*` commands always route to FerroUI.
  2. Semantic HTML element projection soundness: atomic void/text-only elements (`<input>`,
     `<textarea>`, `<h1>..<h6>`, `<span>`) never mount FerroUI template children, and heading levels
     clamp cleanly into `[1, 6]`.

  Rust anchors:
  - `src/FerroUI.Automation/cdp_bridge.rs`
-/

namespace FerroLean.Src.FerroUIAutomation.CdpSemanticBridge

/-- 4-way routing classification for incoming CDP methods on `CdpBridgeServer`. -/
inductive CdpRouteKind
  | ferroUiOnly
  | dualRoute
  | chromiumSynced
  | chromiumPassthrough
  deriving DecidableEq, Repr

/-- Canonical CDP domain/method categories handled by the Semantic CDP Projection Bridge
    (`classify_cdp_method` in `src/FerroUI.Automation/cdp_bridge.rs`).
    - `inputDispatch`: the 5 native input methods (`dispatchMouseEvent`, `dispatchKeyEvent`,
      `insertText`, `dispatchTouchEvent`, `emulateTouchFromMouseEvent`).
    - `emulationOverride`: the 3 dual-routed methods (`setDeviceMetricsOverride`,
      `clearDeviceMetricsOverride`, `setEmulatedMedia`).
    - `pageReload` & `pageHistory`: `Page.reload`, `Page.getNavigationHistory`,
      `Page.navigateToHistoryEntry`.
    - `navigateFerroUi` vs `navigateExternal`: `Page.navigate` with `ferroui://` vs other URLs. -/
inductive CdpMethodClass
  | ferroUiDomain
  | inputDispatch
  | captureScreenshot
  | bringToFront
  | pageReload
  | pageHistory
  | navigateFerroUi
  | navigateExternal
  | emulationOverride
  | domRuntimeInspect
  | targetLifecycle
  deriving DecidableEq, Repr

def routeForMethod : CdpMethodClass → CdpRouteKind
  | .ferroUiDomain     => .ferroUiOnly
  | .inputDispatch     => .ferroUiOnly
  | .captureScreenshot => .ferroUiOnly
  | .bringToFront      => .ferroUiOnly
  | .pageReload        => .ferroUiOnly
  | .pageHistory       => .ferroUiOnly
  | .navigateFerroUi   => .ferroUiOnly
  | .navigateExternal  => .chromiumPassthrough
  | .emulationOverride => .dualRoute
  | .domRuntimeInspect => .chromiumSynced
  | .targetLifecycle   => .chromiumPassthrough

/-- Native input, screenshots, `FerroUI.*`, `Page.reload`, history navigation, and `ferroui://`
    navigation route exclusively to FerroUI; external `Page.navigate` passes through to Chromium;
    the 3 `Emulation.*` override methods dual-route; DOM/Runtime inspection syncs Chromium. -/
theorem cdp_bridge_routing_sound (m : CdpMethodClass) :
    (m = .ferroUiDomain ∨ m = .inputDispatch ∨ m = .captureScreenshot ∨
      m = .pageReload ∨ m = .pageHistory ∨ m = .navigateFerroUi →
      routeForMethod m = .ferroUiOnly) ∧
    (m = .navigateExternal → routeForMethod m = .chromiumPassthrough) ∧
    (m = .emulationOverride → routeForMethod m = .dualRoute) ∧
    (m = .domRuntimeInspect → routeForMethod m = .chromiumSynced) := by
  cases m <;> decide

/-- Canonical HTML tag families emitted by `classify_semantic_element`.
    `divAtomic` models atomic `<div>` projections (`progressbar`, `img`, `separator`),
    whereas `divContainer` models non-atomic container `<div>`s. -/
inductive ProjectedTagKind
  | button
  | inputCheckbox
  | inputRadio
  | inputText
  | inputPassword
  | inputRange
  | inputNumber
  | textarea
  | heading
  | anchor
  | span
  | divAtomic
  | divContainer
  deriving DecidableEq, Repr

def isVoidOrAtomicTag : ProjectedTagKind → Bool
  | .inputCheckbox | .inputRadio | .inputText | .inputPassword
  | .inputRange | .inputNumber | .textarea | .heading | .span | .divAtomic => true
  | .button | .anchor | .divContainer => false

/-- Every HTML `<input>`, `<textarea>`, and atomic leaf `<div>` (`progressbar`/`img`/`separator`)
    is marked atomic so internal FerroUI control templates never attach invalid child nodes. -/
theorem projected_inputs_always_atomic (t : ProjectedTagKind) :
    (t = .inputCheckbox ∨ t = .inputRadio ∨ t = .inputText ∨
      t = .inputPassword ∨ t = .inputRange ∨ t = .inputNumber ∨
      t = .textarea ∨ t = .divAtomic) →
    isVoidOrAtomicTag t = true := by
  cases t <;> decide

/-- Exact heading level projection matching Rust `classify_semantic_element` & `PROJECTION_RUNTIME_JS`:
    `level = 0` is NOT a heading (`none`), while `level ≥ 1` clamps into `[1, 6]` (`h1`..`h6`). -/
def projectHeadingLevel (level : Nat) : Option Nat :=
  if level == 0 then none else some (min 6 level)

/-- Clamping positive heading levels into standard HTML `<h1>..<h6>` bounds `[1, 6]`. -/
def clampHeadingLevel (level : Nat) : Nat :=
  min 6 (max 1 level)

/-- Clamped heading levels always satisfy `1 ≤ clampHeadingLevel n ≤ 6` and are idempotent. -/
theorem heading_level_clamp_bounds_and_idempotent (n : Nat) :
    1 ≤ clampHeadingLevel n ∧ clampHeadingLevel n ≤ 6 ∧
    clampHeadingLevel (clampHeadingLevel n) = clampHeadingLevel n := by
  unfold clampHeadingLevel
  omega

/-- `projectHeadingLevel` ignores `0` (body text) and bounds all positive heading levels to `[1, 6]`. -/
theorem projected_heading_level_zero_ignored_and_clamped (n : Nat) :
    projectHeadingLevel 0 = none ∧
    (n ≥ 1 → ∃ h, projectHeadingLevel n = some h ∧ 1 ≤ h ∧ h ≤ 6) := by
  constructor
  · rfl
  · intro hn
    refine ⟨min 6 n, ?_, by omega, by omega⟩
    have hne : (n == 0) = false := by
      simp only [beq_eq_false_iff_ne]
      omega
    simp [projectHeadingLevel, hne]

end FerroLean.Src.FerroUIAutomation.CdpSemanticBridge
