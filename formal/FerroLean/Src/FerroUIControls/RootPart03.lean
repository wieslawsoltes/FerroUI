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

/-- `src/FerroUI.Controls/density_style.rs` (`DensityStyle`, #1330):
    `Normal = 0` and `Compact = 1` are distinct discriminants and clamping raw tags
    into `[0, 1]` is bounded and idempotent. -/
def clampDensityStyleTag (raw : Int) : Int :=
  if raw ≤ 0 then 0 else 1

theorem density_style_discriminants_valid (raw : Int) :
    (0 : Int) ≠ 1 ∧
    0 ≤ clampDensityStyleTag raw ∧
    clampDensityStyleTag raw ≤ 1 ∧
    clampDensityStyleTag (clampDensityStyleTag raw) = clampDensityStyleTag raw := by
  unfold clampDensityStyleTag
  split <;> omega

end FerroLean.Src.FerroUIControls.RootPart03
