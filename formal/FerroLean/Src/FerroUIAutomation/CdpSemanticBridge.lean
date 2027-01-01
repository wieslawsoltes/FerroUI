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

/-- Canonical CDP domain/method categories handled by the Semantic CDP Projection Bridge. -/
inductive CdpMethodClass
  | ferroUiDomain
  | inputDispatch
  | captureScreenshot
  | bringToFront
  | navigateFerroUi
  | emulationOverride
  | domRuntimeInspect
  | targetLifecycle
  deriving DecidableEq, Repr

def routeForMethod : CdpMethodClass → CdpRouteKind
  | .ferroUiDomain     => .ferroUiOnly
  | .inputDispatch     => .ferroUiOnly
  | .captureScreenshot => .ferroUiOnly
  | .bringToFront      => .ferroUiOnly
  | .navigateFerroUi   => .ferroUiOnly
  | .emulationOverride => .dualRoute
  | .domRuntimeInspect => .chromiumSynced
  | .targetLifecycle   => .chromiumPassthrough

/-- Native input, screenshots, and `FerroUI.*` commands route exclusively to FerroUI, while
    emulation commands dual-route to both FerroUI and Chromium. -/
theorem cdp_bridge_routing_sound (m : CdpMethodClass) :
    (m = .ferroUiDomain ∨ m = .inputDispatch ∨ m = .captureScreenshot →
      routeForMethod m = .ferroUiOnly) ∧
    (m = .emulationOverride → routeForMethod m = .dualRoute) ∧
    (m = .domRuntimeInspect → routeForMethod m = .chromiumSynced) := by
  cases m <;> decide

/-- Canonical HTML tag families emitted by `classify_semantic_element`. -/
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
  | divContainer
  deriving DecidableEq, Repr

def isVoidOrAtomicTag : ProjectedTagKind → Bool
  | .inputCheckbox | .inputRadio | .inputText | .inputPassword
  | .inputRange | .inputNumber | .textarea | .heading | .span => true
  | .button | .anchor | .divContainer => false

/-- Every HTML `<input>` and `<textarea>` projection is marked atomic so internal FerroUI control
    templates never attach invalid child nodes inside HTML void/input elements. -/
theorem projected_inputs_always_atomic (t : ProjectedTagKind) :
    (t = .inputCheckbox ∨ t = .inputRadio ∨ t = .inputText ∨
      t = .inputPassword ∨ t = .inputRange ∨ t = .inputNumber ∨ t = .textarea) →
    isVoidOrAtomicTag t = true := by
  cases t <;> decide

/-- Clamping arbitrary heading levels into standard HTML `<h1>..<h6>` bounds `[1, 6]`. -/
def clampHeadingLevel (level : Nat) : Nat :=
  min 6 (max 1 level)

/-- Clamped heading levels always satisfy `1 ≤ clampHeadingLevel n ≤ 6` and are idempotent. -/
theorem heading_level_clamp_bounds_and_idempotent (n : Nat) :
    1 ≤ clampHeadingLevel n ∧ clampHeadingLevel n ≤ 6 ∧
    clampHeadingLevel (clampHeadingLevel n) = clampHeadingLevel n := by
  unfold clampHeadingLevel
  omega

end FerroLean.Src.FerroUIAutomation.CdpSemanticBridge
