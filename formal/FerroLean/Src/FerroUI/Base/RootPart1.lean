import FerroLean.Core.Models.GeometryAndTransforms
import FerroLean.Core.Models.Types

/-!
  # FerroLean.Src.FerroUI.Base.RootPart1
-/

namespace FerroLean.Architecture

/-- Parent map for a finite tree of node IDs (`parentOf u = some p` means `p` is parent of `u`). -/
abbrev ParentMap := Nat → Option Nat

/-- Bounded ancestor reachability in `fuel` steps (`isAncestor parentOf fuel a b` means
    `a` is equal to `b` or an ancestor of `b` within `fuel` hops). -/
def isAncestor (parentOf : ParentMap) : Nat → Nat → Nat → Bool
  | 0, a, b => a == b
  | fuel + 1, a, b =>
    if a == b then true
    else match parentOf b with
      | some p => isAncestor parentOf fuel a p
      | none   => false

/-- Setting `parentOf child := some parent` without an ancestor check (`visual.rs` current gap). -/
def setParentUnguarded (parentOf : ParentMap) (child parent : Nat) : ParentMap :=
  fun n => if n == child then some parent else parentOf n

/-- Guarded attach: requires `parentOf child = none` AND `¬ isAncestor parentOf fuel child parent`. -/
def attachGuarded (parentOf : ParentMap) (fuel child parent : Nat) : Option ParentMap :=
  if (parentOf child).isSome then none
  else if isAncestor parentOf fuel child parent then none
  else some (setParentUnguarded parentOf child parent)

/-- **Gap Witness (2-Node Cycle)**: Checking ONLY `parentOf child = none` allows attaching
    an unparented root `0` under its own child `1` (where `parentOf 1 = some 0`), creating
    the cycle `0 -> 1 -> 0`! -/
theorem unguarded_attach_allows_two_node_cycle :
    let p0 : ParentMap := fun n => if n == 1 then some 0 else none
    let p1 := setParentUnguarded p0 0 1
    p0 0 = none ∧ p1 0 = some 1 ∧ p1 1 = some 0 := by
  simp [setParentUnguarded]

/-- Guarded attach REJECTS the exact 2-node cycle witness! -/
theorem guarded_attach_rejects_two_node_cycle :
    let p0 : ParentMap := fun n => if n == 1 then some 0 else none
    attachGuarded p0 4 0 1 = none := by
  simp [attachGuarded, isAncestor]

/-- Guarded attach ALWAYS rejects self-parenting (`child = parent`). -/
theorem guarded_attach_rejects_self_parent (parentOf : ParentMap) (fuel u : Nat) :
    attachGuarded parentOf fuel u u = none := by
  unfold attachGuarded
  cases h : parentOf u with
  | some _ => simp
  | none =>
    cases fuel <;> simp [isAncestor]

/-- **Inductive Effective Visibility (`visual.rs:2880`)**:
    For any path `[root, ..., node]` with local `isVisible` flags,
    `effVis` equals the conjunction of all `isVisible` flags along the path (`List.all id`). -/
def computeEffVis : Bool → List Bool → Bool
  | parentEff, [] => parentEff
  | parentEff, v :: rest => computeEffVis (parentEff && v) rest

theorem computeEffVis_eq_and_all (parentEff : Bool) (path : List Bool) :
    computeEffVis parentEff path = (parentEff && path.all id) := by
  induction path generalizing parentEff with
  | nil => simp [computeEffVis]
  | cons v rest ih =>
    simp only [computeEffVis, List.all, id_eq]
    rw [ih (parentEff && v), Bool.and_assoc]

/-- Any hidden ancestor (`false ∈ path`) forces `computeEffVis = false`. -/
theorem hidden_ancestor_hides_descendant (parentEff : Bool) (path : List Bool)
    (h : false ∈ path) :
    computeEffVis parentEff path = false := by
  rw [computeEffVis_eq_and_all]
  have hall : path.all id = false := by
    induction path with
    | nil => simp at h
    | cons v rest ih =>
      rcases List.mem_cons.mp h with rfl | hmem
      · simp [List.all]
      · simp [List.all, ih hmem]
  simp [hall]

end FerroLean.Architecture

namespace FerroLean.FVal

/-- Exact mirror of `ferroui_base::ferro_property::value_equals` (`NaN == NaN`). -/
def valueEquals (a b : FVal) : Bool :=
  match a, b with
  | .nan, .nan       => true
  | .posInf, .posInf => true
  | .fin x, .fin y   => decide (x = y)
  | _, _             => false

theorem valueEquals_refl (a : FVal) : valueEquals a a = true := by
  cases a <;> simp [valueEquals]

theorem valueEquals_symm (a b : FVal) : valueEquals a b = valueEquals b a := by
  cases a <;> cases b <;> simp [valueEquals]
  rename_i x y
  by_cases h : x = y
  · subst h; simp
  · have hne : y ≠ x := Ne.symm h
    simp [h, hne]

theorem valueEquals_trans (a b c : FVal)
    (h1 : valueEquals a b = true) (h2 : valueEquals b c = true) :
    valueEquals a c = true := by
  cases a <;> cases b <;> cases c <;> simp [valueEquals] at h1 h2 ⊢
  exact Eq.trans h1 h2

theorem valueEquals_iff_eq (a b : FVal) : valueEquals a b = true ↔ a = b := by
  cases a <;> cases b <;> simp [valueEquals]

/-- Addition on non-NaN extended values. -/
def addF (a b : FVal) : FVal :=
  match a, b with
  | .nan, _ | _, .nan => .nan
  | .posInf, _ | _, .posInf => .posInf
  | .fin x, .fin y => .fin (x + y)

/-- Subtraction of a finite margin from a possibly-infinite available dimension. -/
def subFin (a : FVal) (m : Int) : FVal :=
  match a with
  | .nan    => .nan
  | .posInf => .posInf
  | .fin x  => .fin (x - m)

/-- Clamp `< 0` to `0` (used by `Size::deflate`). -/
def clampNonNeg : FVal → FVal
  | .nan    => .nan
  | .posInf => .posInf
  | .fin x  => .fin (if x < 0 then 0 else x)

end FerroLean.FVal

namespace FerroLean.Data

/-- `Rect::intersect` commutativity & containment (strictly positive overlap `newRight > newLeft`). -/
structure BaseRect where
  x : Int
  y : Int
  w : Int
  h : Int
  deriving DecidableEq, Repr

def BaseRect.intersect (a b : BaseRect) : BaseRect :=
  let x1 := max a.x b.x
  let y1 := max a.y b.y
  let x2 := min (a.x + a.w) (b.x + b.w)
  let y2 := min (a.y + a.h) (b.y + b.h)
  if x2 > x1 ∧ y2 > y1 then ⟨x1, y1, x2 - x1, y2 - y1⟩ else ⟨0, 0, 0, 0⟩

theorem base_rect_intersect_comm (a b : BaseRect) :
    a.intersect b = b.intersect a := by
  unfold BaseRect.intersect
  have h1 : max a.x b.x = max b.x a.x := Int.max_comm _ _
  have h2 : max a.y b.y = max b.y a.y := Int.max_comm _ _
  have h3 : min (a.x + a.w) (b.x + b.w) = min (b.x + b.w) (a.x + a.w) := Int.min_comm _ _
  have h4 : min (a.y + a.h) (b.y + b.h) = min (b.y + b.h) (a.y + a.h) := Int.min_comm _ _
  rw [h1, h2, h3, h4]

end FerroLean.Data

namespace FerroLean.Layout

def deflateAxis (avail : FVal) (m1 m2 : Int) : FVal :=
  FVal.clampNonNeg (FVal.subFin (FVal.subFin avail m1) m2)

theorem deflateAxis_nonNeg (avail : FVal) (m1 m2 : Int) (ha : avail.isNaN = false) :
    (deflateAxis avail m1 m2).isNonNeg = true := by
  cases avail <;> simp [FVal.isNaN, deflateAxis, FVal.subFin, FVal.clampNonNeg, FVal.isNonNeg] at ha ⊢
  split <;> omega

end FerroLean.Layout

namespace FerroLean.Media

def AffMat.id : AffMat := ⟨1, 0, 0, 1, 0, 0⟩

def AffMat.mul (a b : AffMat) : AffMat :=
  { m11 := a.m11 * b.m11 + a.m12 * b.m21
    m12 := a.m11 * b.m12 + a.m12 * b.m22
    m21 := a.m21 * b.m11 + a.m22 * b.m21
    m22 := a.m21 * b.m12 + a.m22 * b.m22
    m31 := a.m31 * b.m11 + a.m32 * b.m21 + b.m31
    m32 := a.m31 * b.m12 + a.m32 * b.m22 + b.m32 }

end FerroLean.Media
