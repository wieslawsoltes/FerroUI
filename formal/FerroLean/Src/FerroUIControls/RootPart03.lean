import FerroLean.Src.FerroUIControls.RootPart02

/-!
  # FerroLean.Src.FerroUIControls.RootPart03
-/

namespace FerroLean.Src.FerroUIControls.RootPart03
open FerroLean.Src.FerroUIControls.RootPart02

/-- **Extended Viewport Containment & Constant-Window Redistribution Theorem**:
    For any valid viewport `0 ≤ vpStart ≤ vpEnd ≤ bounds` and `buffer ≥ 0`:
    1. `0 ≤ extStart ≤ vpStart ≤ vpEnd ≤ extEnd ≤ bounds`
    2. `extEnd - extStart = min bounds ((vpEnd - vpStart) + 2 * buffer)`! -/
theorem extended_viewport_containment_and_width
    (vpStart vpEnd bounds buffer : Int)
    (h0 : 0 ≤ vpStart) (h1 : vpStart ≤ vpEnd) (h2 : vpEnd ≤ bounds) (hb : 0 ≤ buffer) :
    let (extStart, extEnd) := extendedViewport vpStart vpEnd bounds buffer
    0 ≤ extStart ∧ extStart ≤ vpStart ∧ vpStart ≤ vpEnd ∧ vpEnd ≤ extEnd ∧ extEnd ≤ bounds ∧
    extEnd - extStart = min bounds ((vpEnd - vpStart) + 2 * buffer) := by
  simp only [extendedViewport]
  omega

/-- **BUG B7 (`virtualizing_stack_panel.rs:1399`)**:
    Initializing `u := anchorU` and immediately testing `u ≤ anchorU` is a tautology (`True`),
    whereas testing `u ≤ viewportUStart` is `False` whenever `anchorU > viewportUStart`! -/
theorem virtualizing_stack_anchor_tautology_vs_viewport (anchorU vpStart : Int) (h : anchorU > vpStart) :
    (anchorU ≤ anchorU) ∧ ¬ (anchorU ≤ vpStart) := by omega

/-- Model of `src/FerroUI.Controls/modal_surfaces.rs` (#2037):
    `open` removes any prior occurrence of `s` and pushes `s` onto the top of the stack;
    `close` removes all occurrences of `s` idempotently; empty stack yields no bounding surface. -/
def openModalSurface (stack : List Nat) (s : Nat) : List Nat :=
  (stack.filter (fun x => x != s)) ++ [s]

def closeModalSurface (stack : List Nat) (s : Nat) : List Nat :=
  stack.filter (fun x => x != s)

def topModalSurface (stack : List Nat) : Option Nat :=
  stack.getLast?

theorem modal_surfaces_stack_dedup_close_and_topmost (stack : List Nat) (s : Nat) :
    topModalSurface (openModalSurface stack s) = some s ∧
    closeModalSurface (openModalSurface stack s) s = closeModalSurface stack s ∧
    closeModalSurface (closeModalSurface stack s) s = closeModalSurface stack s ∧
    topModalSurface [] = none := by
  unfold openModalSurface closeModalSurface topModalSurface
  refine ⟨?_, ?_, ?_, rfl⟩
  · simp [List.getLast?_append]
  · simp [List.filter_append, List.filter_filter]
  · simp [List.filter_filter]

/-- `BackNavigation` (`back_navigation.rs`, #1824):
    a platform back request is consumed by a registered navigation control iff the application did
    not already handle `BackRequested`, `IsBackGestureEnabled` is true, and a target can go back;
    cancelling an interactive back gesture clears any in-flight gesture target idempotently. -/
def navControlTakesBack (appHandled isBackGestureEnabled hasTarget : Bool) : Bool :=
  !appHandled && isBackGestureEnabled && hasTarget

def cancelBackGesture (activeTarget : Option Nat) : Option Nat :=
  let _ := activeTarget
  none

theorem back_navigation_dispatch_priority_and_enable_guard
    (appHandled isBackGestureEnabled hasTarget : Bool) (activeTarget : Option Nat) :
    navControlTakesBack true isBackGestureEnabled hasTarget = false ∧
    navControlTakesBack appHandled false hasTarget = false ∧
    navControlTakesBack false true true = true ∧
    cancelBackGesture activeTarget = none ∧
    cancelBackGesture (cancelBackGesture activeTarget) = none := by
  cases appHandled <;> cases isBackGestureEnabled <;> cases hasTarget <;>
    simp [navControlTakesBack, cancelBackGesture]

end FerroLean.Src.FerroUIControls.RootPart03
