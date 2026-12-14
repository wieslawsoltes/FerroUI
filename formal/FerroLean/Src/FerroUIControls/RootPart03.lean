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

/-- `NavigationView` overlaying pane shadow and title bar padding (`navigation_view_pane_shadow.rs`,
    `navigation_view.rs`, #1394):
    settling to `overlaying` yields opacity `1` (or `0` when closing) and clears a pending shadow
    removal iff closing; title bar `TopPadding` is non-zero only when auto-padding is enabled, the
    window extends into decorations, is not full screen, and the view sits at the top. -/
def paneShadowSettle (overlaying clearPending : Bool) : Nat × Bool × Bool :=
  let opacity := if overlaying then 1 else 0
  let clearsShadow := !overlaying && clearPending
  let nextClearPending := if !overlaying then false else clearPending
  (opacity, clearsShadow, nextClearPending)

def titleBarTopPadding (autoEnabled extended fullScreen atTop : Bool) (marginTop : Nat) : Nat :=
  if autoEnabled && extended && !fullScreen && atTop then marginTop else 0

theorem navigation_view_pane_shadow_and_title_bar_padding_postconditions
    (overlaying clearPending autoEnabled extended fullScreen atTop : Bool) (marginTop : Nat) :
    (paneShadowSettle true clearPending).1 = 1 ∧
    (paneShadowSettle true clearPending).2.1 = false ∧
    (paneShadowSettle false clearPending).1 = 0 ∧
    (paneShadowSettle false true).2.1 = true ∧
    (paneShadowSettle false clearPending).2.2 = false ∧
    (paneShadowSettle overlaying clearPending).1 ≤ 1 ∧
    titleBarTopPadding false extended fullScreen atTop marginTop = 0 ∧
    titleBarTopPadding autoEnabled false fullScreen atTop marginTop = 0 ∧
    titleBarTopPadding autoEnabled extended true atTop marginTop = 0 ∧
    titleBarTopPadding autoEnabled extended fullScreen false marginTop = 0 ∧
    titleBarTopPadding autoEnabled extended fullScreen atTop marginTop ≤ marginTop := by
  cases overlaying <;> cases clearPending <;> cases autoEnabled <;> cases extended <;>
    cases fullScreen <;> cases atTop <;>
    simp [paneShadowSettle, titleBarTopPadding]

end FerroLean.Src.FerroUIControls.RootPart03
