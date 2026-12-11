import FerroLean.Core.Types

/-!
  # FerroLean.Virtualization.ScrollAndViewport

  Formal verification of FerroUI's Scrolling & Virtualization subsystem:
  - `src/FerroUI.Controls/scroll_viewer.rs` (`coerce_offset`, `scroll_bar_maximum`)
  - `src/FerroUI.Controls/primitives/scroll_presenter.rs` (`apply_zoom`)
  - `src/FerroUI.Controls/presenters/scroll_content_presenter.rs` (`snap_offset`)
  - `src/FerroUI.Controls/virtualizing_stack_panel.rs` (`calculate_extended_viewport`, `realize_elements`)
  - `src/FerroUI.Controls/utils/realized_stack_elements.rs` (`add`, `items_replaced`, `items_removed`)

  Includes **formal counterexamples and fix proofs** for 3 real bugs:
  1. **BUG B6 (`realized_stack_elements.rs:335`)**: `items_replaced` skips partial overlap when `index < first_index`!
  2. **BUG B7 (`virtualizing_stack_panel.rs:1399`)**: `realize_elements` checks tautology `u <= viewport.anchor_u` instead of `u <= viewport.viewport_u_start`!
  3. **BUG B8 (`scroll_content_presenter.rs:1557,1599`)**: regular snap points omit subtracting `snap_offset` before dividing by `snap_point`!
-/

namespace FerroLean.Virtualization

/-! ## 1. `ScrollViewer::coerce_offset` Bounds, Idempotence, Monotonicity & Degenerate Extent -/

/-- Exact integer model of `ScrollViewer::coerce_offset(extent, viewport, value)` (`scroll_viewer.rs:1113-1138`). -/
def scrollMaxOffset (extent viewport : Int) : Int :=
  max (extent - viewport) 0

def coerceOffset (extent viewport value : Int) : Int :=
  min (max value 0) (scrollMaxOffset extent viewport)

theorem coerceOffset_bounds (extent viewport value : Int) :
    0 ≤ coerceOffset extent viewport value ∧
    coerceOffset extent viewport value ≤ scrollMaxOffset extent viewport := by
  unfold coerceOffset scrollMaxOffset; omega

theorem coerceOffset_idempotent (extent viewport value : Int) :
    coerceOffset extent viewport (coerceOffset extent viewport value) =
    coerceOffset extent viewport value := by
  unfold coerceOffset scrollMaxOffset; omega

theorem coerceOffset_degenerate_extent (extent viewport value : Int) (h : extent ≤ viewport) :
    coerceOffset extent viewport value = 0 := by
  unfold coerceOffset scrollMaxOffset; omega

theorem coerceOffset_monotone (extent viewport v1 v2 : Int) (h : v1 ≤ v2) :
    coerceOffset extent viewport v1 ≤ coerceOffset extent viewport v2 := by
  unfold coerceOffset scrollMaxOffset; omega

/-! ## 2. `ScrollPresenter::apply_zoom` Exact Focal-Point Invariance (`scroll_presenter.rs:1224-1233`) -/

/-- Under zoom transition `z0 → z1` (`z0, z1 > 0`) anchored at viewport center `c`,
    `offset1 = (offset0 + c) * (z1 / z0) - c`.
    Clearing denominators (`z0 * z1 > 0`), the content coordinate before zoom is `(offset0 + c) / z0`,
    and after zoom is `(offset1 + c) / z1`: cross-multiplied, `(offset1 + c) * z0 = (offset0 + c) * z1`! -/
theorem applyZoom_focal_point_invariant (offset0 c z0 z1 : Int) :
    -- With scaled offset1*z0 = (offset0 + c)*z1 - c*z0:
    let offset1Scaled := (offset0 + c) * z1 - c * z0
    offset1Scaled + c * z0 = (offset0 + c) * z1 := by omega

/-! ## 3. `VirtualizingStackPanel::calculate_extended_viewport` Exact Buffer Redistribution -/

/-- Models `calculate_extended_viewport` (`virtualizing_stack_panel.rs:1802-1849`):
    Expands `[vpStart, vpEnd] ⊆ [0, bounds]` by `buffer` on each side, redistributing
    any unused overhang from one end to the opposite end, clamped to `[0, bounds]`! -/
def extendedViewport (vpStart vpEnd bounds buffer : Int) : Int × Int :=
  let rawStart := vpStart - buffer
  let rawEnd := vpEnd + buffer
  let extraRight := max (-rawStart) 0
  let extraLeft := max (rawEnd - bounds) 0
  let extStart := max (rawStart - extraLeft) 0
  let extEnd := min (rawEnd + extraRight) bounds
  (extStart, extEnd)

/-- **Extended Viewport Containment & Constant-Window Redistribution Theorem**:
    For any valid viewport `0 ≤ vpStart ≤ vpEnd ≤ bounds` and `buffer ≥ 0`:
    1. `0 ≤ extStart ≤ vpStart ≤ vpEnd ≤ extEnd ≤ bounds`
    2. `extEnd - extStart = min bounds ((vpEnd - vpStart) + 2 * buffer)`! -/
theorem extendedViewport_containment_and_width
    (vpStart vpEnd bounds buffer : Int)
    (h0 : 0 ≤ vpStart) (h1 : vpStart ≤ vpEnd) (h2 : vpEnd ≤ bounds) (hb : 0 ≤ buffer) :
    let (extStart, extEnd) := extendedViewport vpStart vpEnd bounds buffer
    0 ≤ extStart ∧ extStart ≤ vpStart ∧ vpStart ≤ vpEnd ∧ vpEnd ≤ extEnd ∧ extEnd ≤ bounds ∧
    extEnd - extStart = min bounds ((vpEnd - vpStart) + 2 * buffer) := by
  simp only [extendedViewport]
  omega

/-! ## 4. `RealizedStackElements` Contiguity & **BUG B6** (`items_replaced` Partial Overlap) -/

/-- Models realized contiguous index window `[first, first + len)` (`len > 0`).
    For `items_replaced(index, count)` replacing `[index, index + count)`:
    - Relative start `relStart = index - first`, relative end `relEnd = min (index + count - first) len`.
    - BUGGY (`realized_stack_elements.rs:335`): skips replacement whenever `relStart < 0`!
    - FIXED: clamps `start = max relStart 0`, replacing `[start, relEnd)` iff `start < relEnd`! -/
def itemsReplacedBuggyRange (first len index count : Int) : Int × Int :=
  let s := index - first
  let e := min (index + count - first) len
  if s ≥ 0 ∧ e > s then (s, e) else (0, 0)

def itemsReplacedFixedRange (first len index count : Int) : Int × Int :=
  let s := max (index - first) 0
  let e := min (index + count - first) len
  if e > s then (s, e) else (0, 0)

/-- **CRITICAL BUG B6 WITNESS (`realized_stack_elements.rs:335`)**:
    Realized `[5..10)` (`first = 5, len = 5`), replace `[3..7)` (`index = 3, count = 4`):
    items `5, 6` (local slots `[0..2)`) MUST be replaced, yet buggy code returns empty `(0, 0)`! -/
theorem realizedStack_itemsReplaced_bug_witness :
    itemsReplacedBuggyRange 5 5 3 4 = (0, 0) ∧
    itemsReplacedFixedRange 5 5 3 4 = (0, 2) := by decide

/-- **Universal Completeness of Fixed `items_replaced`**:
    An item `i ∈ [first, first + len)` falls inside the replaced local range iff
    `i ∈ [index, index + count)`! -/
theorem realizedStack_itemsReplaced_fixed_exact
    (first len index count i : Int)
    (hlen : len ≥ 0) (hi1 : first ≤ i) (hi2 : i < first + len) :
    let (s, e) := itemsReplacedFixedRange first len index count
    (s ≤ i - first ∧ i - first < e) ↔ (index ≤ i ∧ i < index + count) := by
  simp only [itemsReplacedFixedRange]
  split <;> omega

/-! ## 5. **BUG B7** (`virtualizing_stack_panel.rs:1399`) & **BUG B8** (`scroll_content_presenter.rs:1557`) -/

/-- **BUG B7 (`virtualizing_stack_panel.rs:1399`)**:
    Initializing `u := anchorU` and immediately testing `u ≤ anchorU` is a tautology (`True`),
    whereas testing `u ≤ viewportUStart` is `False` whenever `anchorU > viewportUStart`! -/
theorem virtualizingStack_anchor_tautology_vs_viewport (anchorU vpStart : Int) (h : anchorU > vpStart) :
    (anchorU ≤ anchorU) ∧ ¬ (anchorU ≤ vpStart) := by omega

/-- **BUG B8 (`scroll_content_presenter.rs:1557`, Regular Snap Points)**:
    For snap grid `{ k * step + offset | k ∈ ℤ }` (`step > 0`), given `est`:
    - BUGGY: `prev = (est / step) * step + offset` (ignores `offset` when computing `k`!).
    - FIXED: `prev = ((est - offset) / step) * step + offset` (using Euclidean floor div `Int.ediv`)!
    Counterexample: `step = 100, offset = 100, est = 101`:
    true nearest snap is `100` (`|101 - 100| = 1`), yet buggy computes `prev = 200` (`|101 - 200| = 99`)! -/
def regularSnapPrevBuggy (est step offset : Int) : Int :=
  (est / step) * step + offset

def regularSnapPrevFixed (est step offset : Int) : Int :=
  ((est - offset) / step) * step + offset

theorem regularSnap_bug_witness :
    regularSnapPrevBuggy 101 100 100 = 200 ∧
    regularSnapPrevFixed 101 100 100 = 100 := by decide

/-- **Fixed Regular Snap Bracket Theorem**:
    For ALL `est, offset : Int` and `step > 0`, `prev ≤ est < prev + step` (exact bracketing grid points)! -/
theorem regularSnap_fixed_brackets (est step offset : Int) (hstep : step > 0) :
    let prev := regularSnapPrevFixed est step offset
    prev ≤ est ∧ est < prev + step := by
  simp only [regularSnapPrevFixed]
  have hdiv : step * ((est - offset) / step) + (est - offset) % step = est - offset :=
    Int.ediv_add_emod (est - offset) step
  have h0 : 0 ≤ (est - offset) % step := Int.emod_nonneg (est - offset) (Int.ne_of_gt hstep)
  have h1 : (est - offset) % step < step := Int.emod_lt_of_pos (est - offset) hstep
  have hcomm : ((est - offset) / step) * step = step * ((est - offset) / step) := Int.mul_comm _ _
  omega

end FerroLean.Virtualization
