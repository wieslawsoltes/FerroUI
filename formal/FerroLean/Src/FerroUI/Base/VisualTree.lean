import FerroLean.Core.Models.HitTestAndPointer

/-!
  # FerroLean.Src.FerroUI.Base.VisualTree
-/

namespace FerroLean.Input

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

/-- Row-vector composition `(A * B)`: first apply `A`, then apply `B` (`(sA*x + tA)*sB + tB`). -/
def Aff1D.mul (a b : Aff1D) : Aff1D :=
  ⟨a.s * b.s, a.t * b.s + b.t⟩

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

end FerroLean.Input
