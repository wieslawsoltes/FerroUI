import FerroLean.Core.Types

/-!
  # FerroLean.Input.HitTestAndPointer

  Formal verification of FerroUI's Input, Hit-Testing, Visual Transforms,
  Pointer Capture & Keyboard Tab Navigation subsystems:
  - `src/FerroUI.Base/visual_tree/visual_extensions.rs` (`sort_by_z_index`, `transform_to_visual`)
  - `src/FerroUI.Base/rendering/managed_hit_tester.rs` (`hit_test_core`)
  - `src/FerroUI.Base/input/pointer.rs` (`capture_core`)
  - `src/FerroUI.Base/input/keyboard_navigation_mode.rs`
  - `src/FerroUI.Base/input/navigation/tab_navigation.rs` (`focused_element`)

  Includes **formal counterexamples and fix proofs** for two critical real bugs:
  1. **BUG B1 (`visual_extensions.rs:537`)**: `Visual::transform_to_visual` multiplies
     `that_offset_inverted * this_offset` (reversed order for row-vector matrices!) instead
     of `this_offset * that_offset_inverted`, breaking transform transitivity whenever scale/rotation exists!
  2. **BUG B4 (`tab_navigation.rs:200-208`)**: `TabNavigation::focused_element` requires
     `e.is_focus_scope() && !Self::is_focus_scope(e)` where `Self::is_focus_scope(e) = e.is_focus_scope() || parent.is_none()`
     — tautologically `False`!
-/

namespace FerroLean.Input

/-! ## 1. Z-Order Strict Total Order & Paint-Order Reverse Duality (`visual_extensions.rs:492-497`) -/

structure ZKey where
  zIndex : Int
  childIndex : Nat
  deriving Repr, DecidableEq

/-- Paint order: ascending `(zIndex, childIndex)`. -/
def paintLt (a b : ZKey) : Bool :=
  a.zIndex < b.zIndex || (a.zIndex == b.zIndex && a.childIndex < b.childIndex)

/-- Hit-test order (`visual_extensions.rs:495`): descending `(zIndex, childIndex)`. -/
def hitLt (a b : ZKey) : Bool :=
  b.zIndex < a.zIndex || (b.zIndex == a.zIndex && b.childIndex < a.childIndex)

/-- **Exact Paint/Hit-Test Duality**: Hit-test order is the EXACT reverse of paint order! -/
theorem hitLt_eq_paintLt_swap (a b : ZKey) : hitLt a b = paintLt b a := rfl

theorem paintLt_irrefl (a : ZKey) : paintLt a a = false := by
  unfold paintLt; simp

theorem paintLt_trans (a b c : ZKey) (h1 : paintLt a b = true) (h2 : paintLt b c = true) :
    paintLt a c = true := by
  unfold paintLt at *
  simp only [Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq, beq_iff_eq] at *
  omega

theorem paintLt_trichotomy (a b : ZKey) :
    paintLt a b = true ∨ a = b ∨ paintLt b a = true := by
  cases a with | mk za ia =>
  cases b with | mk zb ib =>
  unfold paintLt
  simp only [Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq, beq_iff_eq, ZKey.mk.injEq]
  omega

/-! ## 2. **CRITICAL BUG B1**: `Visual::transform_to_visual` Row-Vector Groupoid Laws (`visual_extensions.rs:537`) -/

/-- 1D affine transform `x ↦ s * x + t` represented as row-vector matrix `[[s, 0], [t, 1]]`.
    Under FerroUI's row-vector multiplication (`matrix.rs:355`),
    `(A * B).transform(x) = B.transform(A.transform(x))`! -/
structure Aff1D where
  s : Int -- scale (scaled by `1` or exact rational denominator)
  t : Int -- translation
  deriving Repr, DecidableEq

def Aff1D.id : Aff1D := ⟨1, 0⟩

/-- Row-vector composition `(A * B)`: first apply `A`, then apply `B` (`(sA*x + tA)*sB + tB`). -/
def Aff1D.mul (a b : Aff1D) : Aff1D :=
  ⟨a.s * b.s, a.t * b.s + b.t⟩

def Aff1D.apply (m : Aff1D) (x : Int) : Int := m.s * x + m.t

theorem aff1D_action_homomorphism (a b : Aff1D) (x : Int) :
    (a.mul b).apply x = b.apply (a.apply x) := by
  simp only [Aff1D.mul, Aff1D.apply]
  have h1 : a.s * b.s * x = b.s * (a.s * x) := by
    calc a.s * b.s * x = (a.s * x) * b.s := by rw [Int.mul_assoc, Int.mul_comm b.s x, ← Int.mul_assoc]
      _ = b.s * (a.s * x) := Int.mul_comm _ _
  have h2 : a.t * b.s = b.s * a.t := Int.mul_comm _ _
  rw [Int.mul_add, ← h1, ← h2]; omega

/-- **CRITICAL BUG B1 COUNTEREXAMPLE (`visual_extensions.rs:537`)**:
    Suppose `thisOffset = S(2) * T(10)` (`x ↦ 2x + 10` to common ancestor) and
    `thatOffset = S(3) * T(5)` (`y ↦ 3y + 5` to common ancestor), scaled by `3` so `thatInv` is integer:
    Let `thisOffset = ⟨2, 10⟩` (scale 2, trans 10), `thatOffset = ⟨1, 5⟩` or scale 2 (`⟨2, 6⟩`, inverse in half-units)!
    Even cleaner with pure integers (unit determinant `s = -1` — RTL mirror transform!!):
    - `thisOffset = ⟨-1, 100⟩` (RTL mirror inside 100px container: `x ↦ -x + 100`, self-inverse!)
    - `thatOffset = ⟨1, 20⟩` (offset 20px: `y ↦ y + 20`, inverse `thatInv = ⟨1, -20⟩`)
    Point `x = 10` in `self` maps to common `10 * (-1) + 100 = 90`.
    In `to`, `y` must satisfy `y + 20 = 90`, so TRUE `y = 70`!
    - **FIXED (`thisOffset * thatInv`)**: `(10 ↦ 90 ↦ 70)` → gives `70` (EXACT)!
    - **BUGGY (`thatInv * thisOffset`, `visual_extensions.rs:537`)**: `(10 ↦ -10 ↦ 110)` → gives **`110 ≠ 70`**! -/
theorem transform_to_visual_bug_counterexample :
    let thisOff : Aff1D := ⟨-1, 100⟩  -- RTL mirror in 100px box
    let thatOff : Aff1D := ⟨1, 20⟩    -- sibling shifted by +20px
    let thatInv : Aff1D := ⟨1, -20⟩   -- exact inverse of thatOff
    let pSelf : Int := 10
    let pBuggy := (thatInv.mul thisOff).apply pSelf
    let pFixed := (thisOff.mul thatInv).apply pSelf
    -- Fixed maps pFixed back to the EXACT same common-ancestor coordinate as pSelf!
    thatOff.apply pFixed = thisOff.apply pSelf ∧
    -- Buggy does NOT!
    thatOff.apply pBuggy ≠ thisOff.apply pSelf ∧
    pFixed = 70 ∧ pBuggy = 110 := by decide

/-- **Universal Correctness of Fixed `thisOffset * thatInv`**:
    Whenever `thatInv * thatOff = id` (i.e. `thatOff.apply (thatInv.apply c) = c`),
    `(thisOff.mul thatInv).apply x` maps `x` to the EXACT coordinate in `to` matching `common`! -/
theorem transform_to_visual_fixed_sound (thisOff thatOff thatInv : Aff1D) (x : Int)
    (hinv : thatInv.mul thatOff = Aff1D.id) :
    thatOff.apply ((thisOff.mul thatInv).apply x) = thisOff.apply x := by
  rw [← aff1D_action_homomorphism (thisOff.mul thatInv) thatOff x]
  have hassoc : (thisOff.mul thatInv).mul thatOff = thisOff.mul (thatInv.mul thatOff) := by
    cases thisOff; cases thatInv; cases thatOff
    simp only [Aff1D.mul, Aff1D.mk.injEq]
    constructor
    · exact Int.mul_assoc _ _ _
    · rw [Int.add_mul, Int.mul_assoc]; omega
  rw [hassoc, hinv]
  cases thisOff; simp [Aff1D.mul, Aff1D.id, Aff1D.apply]

/-! ## 3. `ManagedHitTester` Visibility, Clip & Singularity Soundness (`managed_hit_tester.rs:35-105`) -/

structure HitNode where
  id : Nat
  isVisible : Bool
  transformInvertible : Bool
  clipToBounds : Bool
  pointInBounds : Bool
  isHitTestVisible : Bool
  deriving Repr, DecidableEq

/-- Single-node hit-test gate matching `ManagedHitTester::hit_test_core`. -/
def canTraverseSubtree (n : HitNode) : Bool :=
  n.isVisible && n.transformInvertible && (!n.clipToBounds || n.pointInBounds)

def hitsSelf (n : HitNode) : Bool :=
  canTraverseSubtree n && n.isHitTestVisible && n.pointInBounds

theorem hitTest_invisible_blocks_all (n : HitNode) (h : n.isVisible = false) :
    canTraverseSubtree n = false ∧ hitsSelf n = false := by
  simp [canTraverseSubtree, hitsSelf, h]

theorem hitTest_singular_transform_blocks_all (n : HitNode) (h : n.transformInvertible = false) :
    canTraverseSubtree n = false ∧ hitsSelf n = false := by
  simp [canTraverseSubtree, hitsSelf, h]

theorem hitTest_clip_blocks_outside (n : HitNode)
    (hclip : n.clipToBounds = true) (hout : n.pointInBounds = false) :
    canTraverseSubtree n = false ∧ hitsSelf n = false := by
  simp [canTraverseSubtree, hitsSelf, hclip, hout]

/-! ## 4. `Pointer::capture_core` State Machine (`input/pointer.rs:130-282`) -/

structure PointerState where
  disposed : Bool
  captured : Option Nat
  deriving Repr, DecidableEq

def PointerState.WellFormed (s : PointerState) : Prop :=
  s.disposed = true → s.captured = none

def pointerCapture (s : PointerState) (target : Option Nat) (changingHandled : Bool) : PointerState :=
  if s.disposed then s
  else if changingHandled then s
  else { s with captured := target }

def pointerDispose (_s : PointerState) : PointerState :=
  { disposed := true, captured := none }

theorem pointerCapture_preserves_wf (s : PointerState) (target : Option Nat) (handled : Bool)
    (hwf : s.WellFormed) : (pointerCapture s target handled).WellFormed := by
  unfold PointerState.WellFormed pointerCapture at *
  split
  · exact hwf
  · split
    · exact hwf
    · intro hdis; contradiction

theorem pointerCapture_disposed_immutable (s : PointerState) (target : Option Nat) (handled : Bool)
    (hd : s.disposed = true) (hwf : s.WellFormed) :
    (pointerCapture s target handled).captured = none := by
  simp [pointerCapture, hd, hwf hd]

theorem pointerCapture_handled_preserves_state (s : PointerState) (target : Option Nat) :
    pointerCapture s target true = s := by
  unfold pointerCapture; split <;> simp

theorem pointerDispose_wf (s : PointerState) : (pointerDispose s).WellFormed := by
  cases s; simp [pointerDispose, PointerState.WellFormed]

/-! ## 5. `KeyboardNavigationMode` & **BUG B4** (`TabNavigation::focused_element`) -/

inductive KeyboardNavigationMode
  | continueMode | cycle | contained | once | noneMode | localMode
  deriving Repr, DecidableEq

def KeyboardNavigationMode.toNat : KeyboardNavigationMode → Nat
  | .continueMode => 0
  | .cycle        => 1
  | .contained    => 2
  | .once         => 3
  | .noneMode     => 4
  | .localMode    => 5

theorem keyboardNavMode_toNat_injective (a b : KeyboardNavigationMode)
    (h : a.toNat = b.toNat) : a = b := by
  cases a <;> cases b <;> simp [KeyboardNavigationMode.toNat] at h <;> rfl

/-- **BUG B4 PROOF (`tab_navigation.rs:200-208`)**:
    Line 200 requires `isScopeFlag = true`, and line 206 requires `!(isScopeFlag || isRoot) = true`.
    For ALL booleans `(isScopeFlag, isRoot)`, `p && !(p || q)` is tautologically `false`! -/
theorem tabNavigation_focused_element_dead_branch (isScopeFlag isRoot : Bool) :
    (isScopeFlag && !(isScopeFlag || isRoot)) = false := by
  cases isScopeFlag <;> cases isRoot <;> rfl

end FerroLean.Input
