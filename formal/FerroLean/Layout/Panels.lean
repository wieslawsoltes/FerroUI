import FerroLean.Core.Types
import FerroLean.Layout.Core

/-!
  # FerroLean.Layout.Panels

  Formal verification of FerroUI's Panel & Grid Layout Engines:
  - `src/FerroUI.Controls/stack_panel.rs` (`StackPanel`)
  - `src/FerroUI.Controls/dock_panel.rs` (`DockPanel`)
  - `src/FerroUI.Controls/grid.rs` (`Grid`: span clamping, 4-group cell partition,
    span distribution conservation, and WPF 4.7 star distribution conservation & bounds)
-/

namespace FerroLean.Layout.Panels

/-! ## 1. `StackPanel` (`src/FerroUI.Controls/stack_panel.rs`) -/

structure StackChild where
  visible : Bool
  main    : Nat
  cross   : Nat
  deriving Repr, DecidableEq

/-- Exact mirror of `StackPanel::measure_override` (sums visible `main` + `(k-1)*spacing`,
    takes max of visible `cross`). -/
def stackMeasure (spacing : Nat) (children : List StackChild) : Nat × Nat :=
  let vis := children.filter (·.visible)
  let sumMain := vis.foldl (fun acc c => acc + c.main) 0
  let totalMain := if vis.length ≤ 1 then sumMain else sumMain + (vis.length - 1) * spacing
  let maxCross := vis.foldl (fun acc c => max acc c.cross) 0
  (totalMain, maxCross)

private theorem foldl_add_ge_init (init : Nat) (xs : List StackChild) :
    init ≤ xs.foldl (fun acc c => acc + c.main) init := by
  induction xs generalizing init with
  | nil => exact Nat.le_refl _
  | cons x xs ih =>
    simp only [List.foldl]
    exact Nat.le_trans (Nat.le_add_right init x.main) (ih (init + x.main))

private theorem foldl_max_ge_init (init : Nat) (xs : List StackChild) :
    init ≤ xs.foldl (fun acc c => max acc c.cross) init := by
  induction xs generalizing init with
  | nil => exact Nat.le_refl _
  | cons x xs ih =>
    simp only [List.foldl]
    exact Nat.le_trans (Nat.le_max_left init x.cross) (ih (max init x.cross))

private theorem foldl_max_ge_elem (init : Nat) (xs : List StackChild) (c : StackChild) (hc : c ∈ xs) :
    c.cross ≤ xs.foldl (fun acc x => max acc x.cross) init := by
  induction xs generalizing init with
  | nil => simp at hc
  | cons x xs ih =>
    simp only [List.foldl]
    rcases List.mem_cons.mp hc with rfl | hmem
    · exact Nat.le_trans (Nat.le_max_right init c.cross) (foldl_max_ge_init _ xs)
    · exact ih (max init x.cross) hmem

/-- `StackPanel` cross size is at least every visible child's cross size. -/
theorem stackMeasure_cross_ge_visible (spacing : Nat) (children : List StackChild)
    (c : StackChild) (hc : c ∈ children) (hv : c.visible = true) :
    c.cross ≤ (stackMeasure spacing children).2 := by
  unfold stackMeasure
  exact foldl_max_ge_elem 0 (children.filter (·.visible)) c (List.mem_filter.mpr ⟨hc, hv⟩)

/-- Adding an invisible child leaves `StackPanel` measurement completely unchanged. -/
theorem stackMeasure_invisible_transparent (spacing : Nat) (c : StackChild)
    (children : List StackChild) (hv : c.visible = false) :
    stackMeasure spacing (c :: children) = stackMeasure spacing children := by
  simp [stackMeasure, List.filter, hv]

/-! ## 2. `DockPanel` (`src/FerroUI.Controls/dock_panel.rs`) -/

inductive Dock where
  | left | bottom | right | top
  deriving Repr, DecidableEq

structure DockChild where
  dock    : Dock
  visible : Bool
  w       : Nat
  h       : Nat
  deriving Repr, DecidableEq

/-- Remaining available rectangle `(remW, remH)` after docking one child. -/
def dockStep (remW remH : Nat) (c : DockChild) : Nat × Nat :=
  if !c.visible then (remW, remH)
  else
    match c.dock with
    | .left | .right => (remW - min remW c.w, remH)
    | .top | .bottom => (remW, remH - min remH c.h)

def dockRemaining (availW availH : Nat) (children : List DockChild) : Nat × Nat :=
  children.foldl (fun (rw, rh) c => dockStep rw rh c) (availW, availH)

theorem dockStep_monotone_shrink (remW remH : Nat) (c : DockChild) :
    (dockStep remW remH c).1 ≤ remW ∧ (dockStep remW remH c).2 ≤ remH := by
  unfold dockStep
  cases c.visible <;> cases c.dock <;> simp <;> omega

/-- **DockPanel Monotonic Shrinkage**: Remaining width and height monotonically decrease
    across any sequence of docked children (never exceed initial available space). -/
theorem dockRemaining_le_initial (availW availH : Nat) (children : List DockChild) :
    (dockRemaining availW availH children).1 ≤ availW ∧
    (dockRemaining availW availH children).2 ≤ availH := by
  unfold dockRemaining
  induction children generalizing availW availH with
  | nil => exact ⟨Nat.le_refl _, Nat.le_refl _⟩
  | cons c cs ih =>
    simp only [List.foldl]
    have hstep := dockStep_monotone_shrink availW availH c
    have hrest := ih (dockStep availW availH c).1 (dockStep availW availH c).2
    exact ⟨Nat.le_trans hrest.1 hstep.1, Nat.le_trans hrest.2 hstep.2⟩

/-! ## 3. `Grid` Cell Clamping & 4-Group Classification (`src/FerroUI.Controls/grid.rs`) -/

/-- Exact mirror of `Grid::validate_cells_core` index & span clamping (`grid.rs:1233`). -/
def clampGridIndex (idx count : Nat) : Nat :=
  if count == 0 then 0 else min idx (count - 1)

def clampGridSpan (idx span count : Nat) : Nat :=
  if count == 0 then 1
  else
    let cIdx := clampGridIndex idx count
    max 1 (min span (count - cIdx))

/-- Clamped cell spans always satisfy `index < count`, `1 ≤ span`, and `index + span ≤ count`
    for any non-empty definition table (`count > 0`). -/
theorem clampGridSpan_in_bounds (idx span count : Nat) (hc : count > 0) :
    let ci := clampGridIndex idx count
    let cs := clampGridSpan idx span count
    ci < count ∧ 1 ≤ cs ∧ ci + cs ≤ count := by
  have hne : (count == 0) = false := by simp; omega
  simp [clampGridIndex, clampGridSpan, hne]
  omega

/-- Exact 4-group cell classification predicates from `grid.rs:1265-1310`:
    - Group 1: `!starV && !starU`
    - Group 2: `starV && autoU && !starU`
    - Group 3: `!starV && starU`
    - Group 4: `starV && (starU || !autoU)` -/
inductive GridCellGroup where
  | group1 | group2 | group3 | group4
  deriving Repr, DecidableEq

def classifyGridCell (starU autoU starV : Bool) : GridCellGroup :=
  if !starV && !starU then .group1
  else if starV && autoU && !starU then .group2
  else if !starV && starU then .group3
  else .group4

def inGroup1 (starU _autoU starV : Bool) : Bool := !starV && !starU
def inGroup2 (starU autoU starV : Bool) : Bool := starV && autoU && !starU
def inGroup3 (starU _autoU starV : Bool) : Bool := !starV && starU
def inGroup4 (starU autoU starV : Bool) : Bool := starV && (starU || !autoU)

/-- **Grid 4-Group Complete Disjoint Partition Theorem**:
    For ALL boolean combinations `(starU, autoU, starV)`, EVERY grid cell satisfies
    EXACTLY ONE of Group 1, Group 2, Group 3, or Group 4, and `classifyGridCell`
    matches that unique group! -/
theorem grid_four_group_partition (starU autoU starV : Bool) :
    (inGroup1 starU autoU starV = true ↔ classifyGridCell starU autoU starV = .group1) ∧
    (inGroup2 starU autoU starV = true ↔ classifyGridCell starU autoU starV = .group2) ∧
    (inGroup3 starU autoU starV = true ↔ classifyGridCell starU autoU starV = .group3) ∧
    (inGroup4 starU autoU starV = true ↔ classifyGridCell starU autoU starV = .group4) := by
  cases starU <;> cases autoU <;> cases starV <;> decide

/-! ## 4. `Grid` Span Distribution & WPF 4.7 Star Allocation Conservation (`grid.rs`) -/

/-- Exact integer model of distributing `delta` across a list of `(size, cap)` slots
    (each slot `i` has capacity headroom `cap_i - size_i`), returning `(updated, remainder)`. -/
def distributeSpan : List (Nat × Nat) → Nat → List (Nat × Nat) × Nat
  | [], rem => ([], rem)
  | (sz, cap) :: rest, rem =>
    let room := cap - sz
    let take := min rem room
    let (rest', rem') := distributeSpan rest (rem - take)
    ((sz + take, cap) :: rest', rem')

def sumSizes (xs : List (Nat × Nat)) : Nat :=
  xs.foldl (fun acc p => acc + p.1) 0

def sumHeadroom (xs : List (Nat × Nat)) : Nat :=
  xs.foldl (fun acc p => acc + (p.2 - p.1)) 0

private theorem foldl_add_shift (init : Nat) (xs : List (Nat × Nat)) (f : Nat × Nat → Nat) :
    xs.foldl (fun acc p => acc + f p) init = init + xs.foldl (fun acc p => acc + f p) 0 := by
  induction xs generalizing init with
  | nil => simp
  | cons x xs ih =>
    simp only [List.foldl]
    rw [ih (init + f x), ih (0 + f x)]
    omega

/-- **Span Distribution Exact Conservation Theorem**:
    `sumSizes updated + remainder = sumSizes xs + delta`! No pixels are ever created or lost! -/
theorem distributeSpan_conserves_total (xs : List (Nat × Nat)) (delta : Nat) :
    let res := distributeSpan xs delta
    sumSizes res.1 + res.2 = sumSizes xs + delta := by
  induction xs generalizing delta with
  | nil => simp [distributeSpan, sumSizes]
  | cons p rest ih =>
    rcases p with ⟨sz, cap⟩
    simp only [distributeSpan, sumSizes, List.foldl]
    rw [foldl_add_shift (0 + (sz + min delta (cap - sz))) _ _,
        foldl_add_shift (0 + sz) rest _]
    have hrec := ih (delta - min delta (cap - sz))
    simp only [sumSizes] at hrec
    omega

/-- When total headroom covers `delta`, `distributeSpan` leaves ZERO remainder
    (proving `debug_assert!(is_zero(size_to_distribute))` in `grid.rs:1765`!). -/
theorem distributeSpan_zero_remainder (xs : List (Nat × Nat)) (delta : Nat)
    (hcap : delta ≤ sumHeadroom xs) :
    (distributeSpan xs delta).2 = 0 := by
  induction xs generalizing delta with
  | nil =>
    simp [sumHeadroom] at hcap
    simp [distributeSpan, hcap]
  | cons p rest ih =>
    rcases p with ⟨sz, cap⟩
    simp only [distributeSpan]
    simp only [sumHeadroom, List.foldl] at hcap
    rw [foldl_add_shift (0 + (cap - sz)) rest _] at hcap
    apply ih
    simp only [sumHeadroom]
    omega

/-- **Exact Integer Proportional Star Allocation** (models Phase 4 of WPF 4.7
    `resolve_star_max_discrepancy` / `set_final_size_max_discrepancy` in `grid.rs:2160-2215`):
    allocates `avail` proportionally across weights `ws` using running remainder
    `alloc_i = (remAvail * w_i) / remWeight`, guaranteeing exact budget conservation! -/
def allocateStarsAux : List Nat → Nat → Nat → List Nat
  | [], _, _ => []
  | w :: ws, remAvail, remWeight =>
    let alloc := if remWeight == 0 then 0 else (remAvail * w) / remWeight
    alloc :: allocateStarsAux ws (remAvail - alloc) (remWeight - w)

def listSum : List Nat → Nat
  | [] => 0
  | x :: xs => x + listSum xs

def allocateStars (ws : List Nat) (avail : Nat) : List Nat :=
  allocateStarsAux ws avail (listSum ws)

private theorem div_mul_le_self (a b c : Nat) (h : b ≤ c) (_hc : 0 < c) :
    (a * b) / c ≤ a := by
  have h1 : a * b ≤ c * a := by
    rw [Nat.mul_comm c a]
    exact Nat.mul_le_mul_left a h
  exact Nat.div_le_of_le_mul h1

private theorem allocateStarsAux_sum (ws : List Nat) (remAvail : Nat)
    (hpos : 0 < listSum ws) :
    listSum (allocateStarsAux ws remAvail (listSum ws)) = remAvail := by
  induction ws generalizing remAvail with
  | nil => simp [listSum] at hpos
  | cons w ws ih =>
    simp only [allocateStarsAux, listSum]
    have hsum_pos : 0 < w + listSum ws := by simpa [listSum] using hpos
    have hne : (w + listSum ws == 0) = false := by simp; omega
    simp only [hne, Bool.false_eq_true, ↓reduceIte]
    have hle : (remAvail * w) / (w + listSum ws) ≤ remAvail :=
      div_mul_le_self remAvail w (w + listSum ws) (Nat.le_add_right w _) hsum_pos
    have hsub : w + listSum ws - w = listSum ws := by omega
    rw [hsub]
    by_cases hws_zero : listSum ws = 0
    · have hw_pos : 0 < w := by omega
      have hdiv : (remAvail * w) / (w + listSum ws) = remAvail := by
        rw [hws_zero, Nat.add_zero, Nat.mul_div_cancel _ hw_pos]
      have hall_zero : ∀ l : List Nat, listSum l = 0 → ∀ a, listSum (allocateStarsAux l a 0) = 0 := by
        intro l hl a
        induction l generalizing a with
        | nil => rfl
        | cons x xs ihx =>
          simp only [listSum] at hl
          simp only [allocateStarsAux, beq_self_eq_true, ↓reduceIte, listSum, Nat.zero_add,
                     Nat.sub_zero, Nat.zero_sub]
          exact ihx (by omega) a
      rw [hdiv, hws_zero, hall_zero ws hws_zero]
      omega
    · have hpos' : 0 < listSum ws := by omega
      have hrec := ih (remAvail - (remAvail * w) / (w + listSum ws)) hpos'
      rw [hrec]
      omega

/-- **WPF 4.7 Star Allocation Exact Budget Conservation Theorem**:
    Whenever the total star weight is positive (`0 < listSum ws`), the sum of all
    star allocations equals `avail` EXACTLY (zero pixel loss, zero overflow)! -/
theorem allocateStars_conserves_budget (ws : List Nat) (avail : Nat) (hpos : 0 < listSum ws) :
    listSum (allocateStars ws avail) = avail :=
  allocateStarsAux_sum ws avail hpos

/-- `allocateStars` preserves exact column/row count. -/
theorem allocateStars_length (ws : List Nat) (avail : Nat) :
    (allocateStars ws avail).length = ws.length := by
  unfold allocateStars
  suffices ∀ (l : List Nat) (a r : Nat), (allocateStarsAux l a r).length = l.length from this ws avail _
  intro l
  induction l with
  | nil => intro a r; rfl
  | cons w ws ih => intro a r; simp [allocateStarsAux, ih]

end FerroLean.Layout.Panels
