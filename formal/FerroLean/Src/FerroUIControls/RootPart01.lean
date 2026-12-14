import FerroLean.Core.Models.Types
import FerroLean.Core.Models.ValueStore

/-!
  # FerroLean.Src.FerroUIControls.RootPart01
-/

namespace FerroLean.Src.FerroUIControls.RootPart01
open FerroLean.Core.Models.Types
open FerroLean.Core.Models.ValueStore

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
theorem stack_measure_cross_ge_visible (spacing : Nat) (children : List StackChild)
    (c : StackChild) (hc : c ∈ children) (hv : c.visible = true) :
    c.cross ≤ (stackMeasure spacing children).2 := by
  unfold stackMeasure
  exact foldl_max_ge_elem 0 (children.filter (·.visible)) c (List.mem_filter.mpr ⟨hc, hv⟩)

/-- Adding an invisible child leaves `StackPanel` measurement completely unchanged. -/
theorem stack_measure_invisible_transparent (spacing : Nat) (c : StackChild)
    (children : List StackChild) (hv : c.visible = false) :
    stackMeasure spacing (c :: children) = stackMeasure spacing children := by
  simp [stackMeasure, List.filter, hv]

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

theorem dock_step_monotone_shrink (remW remH : Nat) (c : DockChild) :
    (dockStep remW remH c).1 ≤ remW ∧ (dockStep remW remH c).2 ≤ remH := by
  unfold dockStep
  cases c.visible <;> cases c.dock <;> simp <;> omega

/-- **DockPanel Monotonic Shrinkage**: Remaining width and height monotonically decrease
    across any sequence of docked children (never exceed initial available space). -/
theorem dock_remaining_le_initial (availW availH : Nat) (children : List DockChild) :
    (dockRemaining availW availH children).1 ≤ availW ∧
    (dockRemaining availW availH children).2 ≤ availH := by
  unfold dockRemaining
  induction children generalizing availW availH with
  | nil => exact ⟨Nat.le_refl _, Nat.le_refl _⟩
  | cons c cs ih =>
    simp only [List.foldl]
    have hstep := dock_step_monotone_shrink availW availH c
    have hrest := ih (dockStep availW availH c).1 (dockStep availW availH c).2
    exact ⟨Nat.le_trans hrest.1 hstep.1, Nat.le_trans hrest.2 hstep.2⟩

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
theorem clamp_grid_span_in_bounds (idx span count : Nat) (hc : count > 0) :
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

end FerroLean.Src.FerroUIControls.RootPart01
