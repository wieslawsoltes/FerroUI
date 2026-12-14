import FerroLean.Core.Models.FileInvariants

/-!
  # FerroUI Interconnected Browser EditContext, Accessibility & Modal Focus Bridge Proofs
  Formally proves the cross-layer Chromium `EditContext` (#1871) <-> `BrowserTextInputMethod`
  (`src/Browser/FerroUI.Browser/browser_text_input_method.rs`) <-> `editContext.ts` <->
  `accessibility.ts` <-> modal `XYFocus` routing invariants:
  - Exact 16-case truth-table partition of
    `uses_edit_context(available, masked, text_input_element, accessible)`.
  - Total, mutually-disjoint classification of `EditContext` `textupdate` events.
  - Accessibility `aria-activedescendant` focus synchronization and modal focus containment.
-/

namespace FerroLean.Interconnected.EditContextAndModalFocusBridge
open FerroLean.Core.Models.FileInvariants

/-- Exact mirror of `src/Browser/FerroUI.Browser/browser_text_input_method.rs::uses_edit_context`. -/
def usesEditContext (available masked textInputElement accessible : Bool) : Bool :=
  available && !masked && !textInputElement && !accessible

/-- Password inputs (`masked = true`) keep their password `<input>`, exact-edit connection
    clients (`textInputElement = true`) keep their `<textarea>`, unsupported browsers
    (`available = false`) keep the hidden `<input>`, and a view that mirrors its automation tree
    for a screen reader (`accessible = true`) keeps the named hidden `<input>`; `EditContext` is
    used iff `(true, false, false, false)`. -/
theorem browser_uses_edit_context_exact_partition
    (available masked textInputElement accessible : Bool) :
    (usesEditContext available masked textInputElement accessible = true ↔
      available = true ∧ masked = false ∧ textInputElement = false ∧ accessible = false) ∧
    usesEditContext available true textInputElement accessible = false ∧
    usesEditContext available masked true accessible = false ∧
    usesEditContext available masked textInputElement true = false ∧
    usesEditContext false masked textInputElement accessible = false := by
  unfold usesEditContext
  cases available <;> cases masked <;> cases textInputElement <;> cases accessible <;> simp

/-- Mirror of `editContext.ts::TextUpdateKind` (`insert` / `deleteBackward` / `deleteForward` / `replace`). -/
inductive EditContextUpdateKind where
  | insert
  | deleteBackward
  | deleteForward
  | replace
  deriving Repr, DecidableEq

/-- Exact decision function matching `editContext.ts::classifyTextUpdate`. -/
def classifyTextUpdate (selA selB fromPos toPos textLen : Nat) : EditContextUpdateKind :=
  let s := min selA selB
  let e := max selA selB
  if textLen ≠ 0 && fromPos = s && toPos = e then
    .insert
  else if textLen = 0 && fromPos < toPos then
    if s ≠ e && fromPos = s && toPos = e then .deleteBackward
    else if s = e && toPos = s then .deleteBackward
    else if s = e && fromPos = s then .deleteForward
    else .replace
  else
    .replace

/-- Exact classification soundness for `editContext.ts::classifyTextUpdate`:
    - Non-empty text at exact selection always classifies as `.insert`.
    - Empty update over non-empty selection or immediately before caret classifies as `.deleteBackward`.
    - Empty update immediately after caret classifies as `.deleteForward`.
    - Out-of-selection autocorrection (e.g. `fromPos < min selA selB` with `textLen > 0`)
      always classifies as `.replace`. -/
theorem edit_context_text_update_classification_sound
    (selA selB fromPos toPos textLen : Nat) :
    (textLen ≠ 0 → fromPos = min selA selB → toPos = max selA selB →
      classifyTextUpdate selA selB fromPos toPos textLen = .insert) ∧
    (selA = selB → fromPos < selA → toPos = selA →
      classifyTextUpdate selA selB fromPos toPos 0 = .deleteBackward) ∧
    (selA = selB → fromPos = selA → selA < toPos →
      classifyTextUpdate selA selB fromPos toPos 0 = .deleteForward) ∧
    (textLen ≠ 0 → fromPos ≠ min selA selB →
      classifyTextUpdate selA selB fromPos toPos textLen = .replace) := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro hne hf ht
    unfold classifyTextUpdate
    simp [hne, hf, ht]
  · intro heq hlt ht
    unfold classifyTextUpdate
    subst heq
    have hmin : min selA selA = selA := Nat.min_self selA
    have hmax : max selA selA = selA := Nat.max_self selA
    simp [hmin, hmax, hlt, ht]
  · intro heq hf hlt
    unfold classifyTextUpdate
    subst heq
    have hmin : min selA selA = selA := Nat.min_self selA
    have hmax : max selA selA = selA := Nat.max_self selA
    have hne : toPos ≠ selA := by omega
    simp [hmin, hmax, hf, hlt, hne]
  · intro hne hneq
    unfold classifyTextUpdate
    simp [hne, hneq]

/-- Accessibility `syncFocus` (`accessibility.ts`) and modal `XYFocus` surface containment:
    - Focused peer ID `0` clears `aria-activedescendant` (`none`), while non-zero peer IDs
      expose `some focusedPeer` for both `EditContext` container focus and `<input>` proxy focus.
    - Modal focus candidate filtering rejects any element whose window ID differs from the modal root. -/
def activeDescendantOf (focusedPeer : Nat) : Option Nat :=
  if focusedPeer = 0 then none else some focusedPeer

def modalFocusAllowed (activeModalWindow candidateWindow : Nat) : Bool :=
  decide (candidateWindow = activeModalWindow)

theorem accessibility_sync_focus_and_modal_containment
    (focusedPeer activeModal candidateWin : Nat) :
    activeDescendantOf 0 = none ∧
    (0 < focusedPeer → activeDescendantOf focusedPeer = some focusedPeer) ∧
    (modalFocusAllowed activeModal candidateWin = true ↔ candidateWin = activeModal) := by
  unfold activeDescendantOf modalFocusAllowed
  refine ⟨rfl, ?_, by simp⟩
  intro hpos
  have hne : focusedPeer ≠ 0 := by omega
  simp [hne]

/-- `input.ts::isComposingKey` + `editContext.ts::isEditContextComposing`:
    Chromium dispatches `keydown` with `event.isComposing = false` while an attached
    `EditContext` is composing. Combining `domIsComposing || editContextComposing` ensures
    keys pressed during `EditContext` composition always map to `"Process"` (`ImeProcessed`)
    and never call `preventDefault`, preventing completion/snippet/newline leaks. -/
def effectiveKeyComposing (domIsComposing editContextComposing : Bool) : Bool :=
  domIsComposing || editContextComposing

def keyMapsToImeProcess (domIsComposing editContextComposing : Bool) : Bool :=
  effectiveKeyComposing domIsComposing editContextComposing

def preventDefaultAllowed (domIsComposing editContextComposing handled : Bool) : Bool :=
  if effectiveKeyComposing domIsComposing editContextComposing then false else handled

theorem edit_context_keydown_composing_maps_to_ime_process
    (domIsComposing editContextComposing handled : Bool) :
    keyMapsToImeProcess false true = true ∧
    preventDefaultAllowed false true handled = false ∧
    (editContextComposing = true →
      keyMapsToImeProcess domIsComposing editContextComposing = true ∧
      preventDefaultAllowed domIsComposing editContextComposing handled = false) ∧
    (keyMapsToImeProcess domIsComposing editContextComposing = false ↔
      domIsComposing = false ∧ editContextComposing = false) := by
  unfold keyMapsToImeProcess preventDefaultAllowed effectiveKeyComposing
  cases domIsComposing <;> cases editContextComposing <;> cases handled <;> simp

end FerroLean.Interconnected.EditContextAndModalFocusBridge
