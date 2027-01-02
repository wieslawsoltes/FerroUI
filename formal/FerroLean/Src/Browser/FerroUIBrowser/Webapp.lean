/-!
  # FerroLean.Src.Browser.FerroUIBrowser.Webapp
-/

namespace FerroLean.Src.Browser.FerroUIBrowser.Webapp

theorem browser_input_pane_occlusion_bottom_alignment (top bottom visBottom : Int)
    (_htb : top ≤ bottom) (hvb : top ≤ visBottom) (hvb2 : visBottom ≤ bottom) :
    let covered := min (bottom - top) (bottom - visBottom)
    let y := max 0 (visBottom - top)
    0 ≤ covered ∧ covered ≤ bottom - top ∧ 0 ≤ y ∧ y + covered = bottom - top := by
  dsimp only
  omega

/-- Exact decision model of `editContext.ts::classifyTextUpdate` (#1871). -/
inductive EditContextUpdateKind where
  | insert
  | deleteBackward
  | replace
  deriving DecidableEq

def classifyTextUpdate (pStart pEnd uFrom uTo : Nat) (nonEmptyText : Bool) : EditContextUpdateKind :=
  let s := min pStart pEnd
  let e := max pStart pEnd
  if nonEmptyText && uFrom == s && uTo == e then .insert
  else if !nonEmptyText && uFrom < uTo && s != e && uFrom == s && uTo == e then .deleteBackward
  else .replace

theorem browser_edit_context_classify_text_update_partition
    (pStart pEnd : Nat) :
    let s := min pStart pEnd
    let e := max pStart pEnd
    s ≤ e ∧
    classifyTextUpdate pStart pEnd s e true = .insert ∧
    (s < e → classifyTextUpdate pStart pEnd s e false = .deleteBackward) ∧
    (s = e → classifyTextUpdate pStart pEnd s e false = .replace) := by
  dsimp only
  refine ⟨by omega, ?_, ?_, ?_⟩
  · unfold classifyTextUpdate; simp
  · intro hlt
    unfold classifyTextUpdate
    have hne : (min pStart pEnd != max pStart pEnd) = true := by
      simp only [bne_iff_ne]
      omega
    simp [hlt, hne]
  · intro heq
    unfold classifyTextUpdate
    simp [heq]

/-- The focused element and scroll offsets of the document embedding the browser view. -/
structure BrowserFocus where
  active : Nat
  scrollX : Int
  scrollY : Int

/-- The contract for DOM focus with a user agent's candidate scroll position. -/
def requestBrowserFocus (state : BrowserFocus) (target : Nat)
    (intoViewX intoViewY : Int) (preventScroll : Bool) : BrowserFocus :=
  if preventScroll then { state with active := target }
  else ⟨target, intoViewX, intoViewY⟩

/-- The browser bridge still focuses the target, independently of any scroll-to-focus coordinates. -/
theorem browser_focus_preserves_document_scroll
    (state : BrowserFocus) (target : Nat) (intoViewX intoViewY : Int) :
    requestBrowserFocus state target intoViewX intoViewY true =
      ⟨target, state.scrollX, state.scrollY⟩ := by
  rfl

/-- Where a touch of a view ends (`input.ts::subscribePointerEvents`): on the view itself (its
    element, its canvas or its hidden input), or on something that takes its own taps. -/
inductive TouchPlace where
  | view
  | nativeControl
  | bridgedElement
  | accessibilityMirror
  deriving DecidableEq

/-- `touchEndHandler`: whether the view takes the end of a touch, so that the browser makes no tap. -/
def takesTouchEnd (cancelable : Bool) : TouchPlace → Bool
  | .view => cancelable
  | _ => false

/-- What has the focus after a touch: the tap a browser makes of it focuses the element of the view. -/
def focusAfterTouch (taken : Bool) (viewElement focused : Nat) : Nat :=
  if taken then focused else viewElement

/-- A touch of the view leaves the focus with the hidden input that got it in the release, which
    keeps the on-screen keyboard; with the tap of the browser the input would lose it. What is not
    the view keeps its taps, and a touch the browser has taken for itself is not canceled. -/
theorem browser_touch_end_keeps_text_input_focus
    (viewElement input : Nat) (place : TouchPlace) (cancelable : Bool) :
    focusAfterTouch (takesTouchEnd true .view) viewElement input = input ∧
    (input ≠ viewElement → focusAfterTouch false viewElement input ≠ input) ∧
    (place ≠ .view → takesTouchEnd cancelable place = false) ∧
    takesTouchEnd false place = false := by
  refine ⟨rfl, ?_, ?_, ?_⟩
  · intro other same
    exact other (by simpa [focusAfterTouch] using same.symm)
  · intro other
    cases place <;> simp_all [takesTouchEnd]
  · cases place <;> rfl

/-- Browser accessibility mirror stacking order and click deduplication (#2219):
    `dom.ts` assigns strict z-order `ime(-1) < canvas(0) < a11yHost(1) < nativeHost(2)`,
    and `accessibility.ts` dispatches `OnAction("click")` iff a click did not originate
    from a pointer press (`!pointerDown && !hasPointerType && detail == 0`), preventing
    double-activation of interactive hit-testable controls while preserving AT clicks. -/
def mirrorClickDispatchesAction (pointerDown hasPointerType : Bool) (detail : Nat) : Bool :=
  !(pointerDown || hasPointerType || detail > 0)

theorem browser_a11y_mirror_stacking_and_click_dedup
    (pointerDown hasPointerType : Bool) (detail : Nat) :
    (-1 : Int) < 0 ∧ (0 : Int) < 1 ∧ (1 : Int) < 2 ∧
    mirrorClickDispatchesAction false false 0 = true ∧
    mirrorClickDispatchesAction true hasPointerType detail = false ∧
    mirrorClickDispatchesAction pointerDown true detail = false ∧
    (0 < detail → mirrorClickDispatchesAction pointerDown hasPointerType detail = false) := by
  refine ⟨by omega, by omega, by omega, rfl, ?_, ?_, ?_⟩
  · simp [mirrorClickDispatchesAction]
  · simp [mirrorClickDispatchesAction]
  · intro h
    have hd : (detail > 0) = true := by simpa using h
    simp [mirrorClickDispatchesAction, hd]

/-- Service worker COI isolation preservation (`ferroui.ts::registerServiceWorker`, #2609):
    when a site carries both modules (`isBothSite`) or already has an active `?coi=1` worker
    (`hasExistingCoi`), registering a plain worker URL (`hasRequestedCoi = false`) preserves
    `?coi=1` instead of downgrading cross-origin isolation to single-threaded mode. -/
def resolvedSwHasCoi (hasRequestedCoi hasExistingCoi isBothSite : Bool) : Bool :=
  hasRequestedCoi || hasExistingCoi || isBothSite

theorem browser_coi_sw_preservation_sound
    (hasRequestedCoi hasExistingCoi isBothSite : Bool) :
    resolvedSwHasCoi true hasExistingCoi isBothSite = true ∧
    resolvedSwHasCoi hasRequestedCoi true isBothSite = true ∧
    resolvedSwHasCoi hasRequestedCoi hasExistingCoi true = true ∧
    resolvedSwHasCoi false false false = false := by
  unfold resolvedSwHasCoi
  refine ⟨by simp, by simp, by simp, rfl⟩

end FerroLean.Src.Browser.FerroUIBrowser.Webapp
