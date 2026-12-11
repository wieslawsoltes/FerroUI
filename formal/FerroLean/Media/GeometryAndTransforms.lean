import FerroLean.Core.Types

/-!
  # FerroLean.Media.GeometryAndTransforms

  Formal verification of FerroUI's Media Geometry, 2D Affine Transforms, RoundedRect,
  WinUI Corner Keypoints, ColorMatrix & DrawingContext Stack Discipline:
  - `src/FerroUI.Base/matrix.rs`
  - `src/FerroUI.Base/rounded_rect.rs`
  - `src/FerroUI.Base/media/geometry_builder.rs`
  - `src/FerroUI.Base/media/color_matrix.rs`
  - `src/FerroUI.Base/media/drawing_context.rs`
-/

namespace FerroLean.Media

/-! ## 1. 2D Row-Vector Affine `Matrix` Ring, Determinant, Adjugate Inverse & Action Homomorphism -/

/-- Exact 2D affine row-vector matrix `[[m11, m12, 0], [m21, m22, 0], [m31, m32, 1]]`
    matching `src/FerroUI.Base/matrix.rs`. -/
structure AffMat where
  m11 : Int
  m12 : Int
  m21 : Int
  m22 : Int
  m31 : Int
  m32 : Int
  deriving Repr, DecidableEq

def AffMat.id : AffMat := ⟨1, 0, 0, 1, 0, 0⟩

def AffMat.mul (a b : AffMat) : AffMat :=
  { m11 := a.m11 * b.m11 + a.m12 * b.m21
    m12 := a.m11 * b.m12 + a.m12 * b.m22
    m21 := a.m21 * b.m11 + a.m22 * b.m21
    m22 := a.m21 * b.m12 + a.m22 * b.m22
    m31 := a.m31 * b.m11 + a.m32 * b.m21 + b.m31
    m32 := a.m31 * b.m12 + a.m32 * b.m22 + b.m32 }

def AffMat.det (a : AffMat) : Int := a.m11 * a.m22 - a.m12 * a.m21

/-- Classical adjugate matrix satisfying `M * adj(M) = det(M) • I` (over `ℤ`, clearing `/ det`!). -/
def AffMat.adj (a : AffMat) : AffMat :=
  { m11 := a.m22
    m12 := -a.m12
    m21 := -a.m21
    m22 := a.m11
    m31 := a.m21 * a.m32 - a.m22 * a.m31
    m32 := a.m12 * a.m31 - a.m11 * a.m32 }

def AffMat.transform (m : AffMat) (p : Int × Int) : Int × Int :=
  (p.1 * m.m11 + p.2 * m.m21 + m.m31, p.1 * m.m12 + p.2 * m.m22 + m.m32)

/-- Helper tactic-free integer polynomial identities for 2D matrix algebra. -/
theorem affMat_mul_id_left (a : AffMat) : AffMat.id.mul a = a := by
  cases a; simp [AffMat.id, AffMat.mul]

theorem affMat_mul_id_right (a : AffMat) : a.mul AffMat.id = a := by
  cases a; simp [AffMat.id, AffMat.mul]

/-- **2D Affine Matrix Associativity `(A * B) * C = A * (B * C)`**. -/
theorem affMat_mul_assoc (a b c : AffMat) : (a.mul b).mul c = a.mul (b.mul c) := by
  cases a with | mk a11 a12 a21 a22 a31 a32 =>
  cases b with | mk b11 b12 b21 b22 b31 b32 =>
  cases c with | mk c11 c12 c21 c22 c31 c32 =>
  simp only [AffMat.mul, AffMat.mk.injEq]
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩ <;>
    simp only [Int.add_mul, Int.mul_add, Int.mul_assoc] <;> omega

/-- **Determinant Multiplicativity `det(A * B) = det(A) * det(B)`** (`matrix.rs:190-195`). -/
theorem affMat_det_mul (a b : AffMat) : (a.mul b).det = a.det * b.det := by
  cases a with | mk a11 a12 a21 a22 a31 a32 =>
  cases b with | mk b11 b12 b21 b22 b31 b32 =>
  simp only [AffMat.mul, AffMat.det]
  have h1 : (a11 * b11 + a12 * b21) * (a21 * b12 + a22 * b22) =
      a11 * b11 * (a21 * b12) + a11 * b11 * (a22 * b22) +
      a12 * b21 * (a21 * b12) + a12 * b21 * (a22 * b22) := by
    rw [Int.add_mul, Int.mul_add, Int.mul_add]; omega
  have h2 : (a11 * b12 + a12 * b22) * (a21 * b11 + a22 * b21) =
      a11 * b12 * (a21 * b11) + a11 * b12 * (a22 * b21) +
      a12 * b22 * (a21 * b11) + a12 * b22 * (a22 * b21) := by
    rw [Int.add_mul, Int.mul_add, Int.mul_add]; omega
  have h3 : (a11 * a22 - a12 * a21) * (b11 * b22 - b12 * b21) =
      a11 * a22 * (b11 * b22) - a11 * a22 * (b12 * b21) -
      (a12 * a21 * (b11 * b22) - a12 * a21 * (b12 * b21)) := by
    rw [Int.sub_mul, Int.mul_sub, Int.mul_sub]
  have c1 : a11 * b11 * (a21 * b12) = a11 * b12 * (a21 * b11) := by
    calc a11 * b11 * (a21 * b12) = a11 * (b11 * (a21 * b12)) := Int.mul_assoc _ _ _
      _ = a11 * (a21 * (b11 * b12)) := by rw [← Int.mul_assoc b11 a21, Int.mul_comm b11 a21, Int.mul_assoc]
      _ = a11 * (a21 * (b12 * b11)) := by rw [Int.mul_comm b11 b12]
      _ = a11 * (b12 * (a21 * b11)) := by rw [← Int.mul_assoc a21 b12, Int.mul_comm a21 b12, Int.mul_assoc]
      _ = a11 * b12 * (a21 * b11) := (Int.mul_assoc _ _ _).symm
  have c2 : a12 * b21 * (a22 * b22) = a12 * b22 * (a22 * b21) := by
    calc a12 * b21 * (a22 * b22) = a12 * (b21 * (a22 * b22)) := Int.mul_assoc _ _ _
      _ = a12 * (a22 * (b21 * b22)) := by rw [← Int.mul_assoc b21 a22, Int.mul_comm b21 a22, Int.mul_assoc]
      _ = a12 * (a22 * (b22 * b21)) := by rw [Int.mul_comm b21 b22]
      _ = a12 * (b22 * (a22 * b21)) := by rw [← Int.mul_assoc a22 b22, Int.mul_comm a22 b22, Int.mul_assoc]
      _ = a12 * b22 * (a22 * b21) := (Int.mul_assoc _ _ _).symm
  have c3 : a11 * b11 * (a22 * b22) = a11 * a22 * (b11 * b22) := by
    calc a11 * b11 * (a22 * b22) = a11 * (b11 * (a22 * b22)) := Int.mul_assoc _ _ _
      _ = a11 * (a22 * (b11 * b22)) := by rw [← Int.mul_assoc b11 a22, Int.mul_comm b11 a22, Int.mul_assoc]
      _ = a11 * a22 * (b11 * b22) := (Int.mul_assoc _ _ _).symm
  have c4 : a12 * b21 * (a21 * b12) = a12 * a21 * (b12 * b21) := by
    calc a12 * b21 * (a21 * b12) = a12 * (b21 * (a21 * b12)) := Int.mul_assoc _ _ _
      _ = a12 * (a21 * (b21 * b12)) := by rw [← Int.mul_assoc b21 a21, Int.mul_comm b21 a21, Int.mul_assoc]
      _ = a12 * (a21 * (b12 * b21)) := by rw [Int.mul_comm b21 b12]
      _ = a12 * a21 * (b12 * b21) := (Int.mul_assoc _ _ _).symm
  have c5 : a11 * b12 * (a22 * b21) = a11 * a22 * (b12 * b21) := by
    calc a11 * b12 * (a22 * b21) = a11 * (b12 * (a22 * b21)) := Int.mul_assoc _ _ _
      _ = a11 * (a22 * (b12 * b21)) := by rw [← Int.mul_assoc b12 a22, Int.mul_comm b12 a22, Int.mul_assoc]
      _ = a11 * a22 * (b12 * b21) := (Int.mul_assoc _ _ _).symm
  have c6 : a12 * b22 * (a21 * b11) = a12 * a21 * (b11 * b22) := by
    calc a12 * b22 * (a21 * b11) = a12 * (b22 * (a21 * b11)) := Int.mul_assoc _ _ _
      _ = a12 * (a21 * (b22 * b11)) := by rw [← Int.mul_assoc b22 a21, Int.mul_comm b22 a21, Int.mul_assoc]
      _ = a12 * (a21 * (b11 * b22)) := by rw [Int.mul_comm b22 b11]
      _ = a12 * a21 * (b11 * b22) := (Int.mul_assoc _ _ _).symm
  omega

/-- **Exact Adjugate Inverse Identity (`matrix.rs:237-257`)**:
    `M * adj(M)` equals `det(M) • I` (linear part `[[d, 0], [0, d]]`, translation `(0, 0)`),
    proving `M * (adj(M) / det(M)) = I` for EVERY invertible 2D affine matrix (`det(M) ≠ 0`)! -/
theorem affMat_mul_adj_exact (a : AffMat) :
    a.mul a.adj = ⟨a.det, 0, 0, a.det, 0, 0⟩ := by
  cases a with | mk a11 a12 a21 a22 a31 a32 =>
  simp only [AffMat.mul, AffMat.adj, AffMat.det, AffMat.mk.injEq]
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · rw [Int.mul_neg, Int.mul_comm a12 a21]; omega
  · rw [Int.mul_neg, Int.mul_comm a12 a11]; omega
  · rw [Int.mul_neg, Int.mul_comm a21 a22]; omega
  · rw [Int.mul_neg, Int.mul_comm a21 a12, Int.mul_comm a22 a11]; omega
  · rw [Int.mul_neg, Int.mul_comm a31 a22, Int.mul_comm a32 a21]; omega
  · rw [Int.mul_neg, Int.mul_comm a31 a12, Int.mul_comm a32 a11]; omega

/-- **Row-Vector Action Homomorphism (`matrix.rs:215, 355`)**:
    `(A * B).transform(p) = B.transform(A.transform(p))` for ALL 2D affine matrices and points! -/
theorem affMat_action_homomorphism (a b : AffMat) (p : Int × Int) :
    (a.mul b).transform p = b.transform (a.transform p) := by
  cases a with | mk a11 a12 a21 a22 a31 a32 =>
  cases b with | mk b11 b12 b21 b22 b31 b32 =>
  cases p with | mk x y =>
  simp only [AffMat.mul, AffMat.transform, Prod.mk.injEq]
  constructor <;> simp only [Int.add_mul, Int.mul_add, Int.mul_assoc] <;> omega

/-! ## 2. `RoundedRect` CSS Proportional Scaling & `GeometryBuilder` WinUI Keypoints -/

/-- WinUI adjacent corner keypoint split on an edge of length `L ≥ 0` (`geometry_builder.rs:341-363`):
    If `r1 + r2 ≤ L`, keypoints are `(r1, L - r2)`;
    otherwise (`r1 + r2 > L`, so `r1 + r2 > 0` — div-by-0 impossible!),
    `split = (r1 * L) / (r1 + r2)` and keypoints meet at `(split, split)`! -/
def winuiEdgeKeypoints (L r1 r2 : Nat) : Nat × Nat :=
  if r1 + r2 ≤ L then (r1, L - r2)
  else
    let s := (r1 * L) / (r1 + r2)
    (s, s)

/-- **WinUI Corner Keypoint Ordering & Non-Overlap Invariant (`geometry_builder.rs:313-381`)**:
    For ALL `L, r1, r2 : Nat`, `0 ≤ k1 ≤ k2 ≤ L` and `r1 + r2 > 0` whenever division occurs! -/
theorem winuiEdgeKeypoints_ordered (L r1 r2 : Nat) :
    let (k1, k2) := winuiEdgeKeypoints L r1 r2
    k1 ≤ k2 ∧ k2 ≤ L := by
  simp only [winuiEdgeKeypoints]
  split
  · omega
  · rename_i hgt
    have hpos : r1 + r2 > 0 := by omega
    have hle : r1 * L ≤ (r1 + r2) * L := Nat.mul_le_mul_right L (by omega)
    have hdiv : (r1 * L) / (r1 + r2) ≤ L := Nat.div_le_of_le_mul hle
    exact ⟨Nat.le_refl _, hdiv⟩

/-- CSS `RoundedRect` proportional radius shrink (`rounded_rect.rs:193-211`):
    scaling radii by `s = min(1, w / (tl + tr))` guarantees `(tl + tr) * s ≤ w`! -/
theorem roundedRect_css_scale_fits (w tl tr : Nat) (hsum : tl + tr > 0) :
    let sNum := min (tl + tr) w
    -- Scaled sum `(tl + tr) * sNum / (tl + tr) = sNum ≤ w`:
    ((tl + tr) * sNum) / (tl + tr) ≤ w := by
  simp only
  rw [Nat.mul_div_cancel_left _ hsum]
  exact Nat.min_le_right _ _

/-! ## 3. `ColorMatrix` Premultiplied Closure & Luminance Weights (`media/color_matrix.rs`) -/

/-- `ColorMatrix::LUMINANCE_WEIGHTS` (`0.2125 + 0.7154 + 0.0721 = 1.0`),
    `saturation(0)` weights (`0.213 + 0.715 + 0.072 = 1.0`),
    `grayscale` weights (`0.299 + 0.587 + 0.114 = 1.0`). -/
theorem colorMatrix_weights_sum_unity :
    2125 + 7154 + 721 = 10000 ∧
    213 + 715 + 72 = 1000 ∧
    299 + 587 + 114 = 1000 := by decide

/-- `ColorMatrix::apply_premultiplied`: clamping `r,g,b,a` to `[0, 255]` and then `min(rgb, a)`
    universally guarantees `0 ≤ r,g,b ≤ a ≤ 255`! -/
def colorMatrixApplyPremul (r g b a : Nat) : Nat × Nat × Nat × Nat :=
  let a' := min a 255
  (min (min r 255) a', min (min g 255) a', min (min b 255) a', a')

theorem colorMatrix_applyPremul_valid (r g b a : Nat) :
    let (r', g', b', a') := colorMatrixApplyPremul r g b a
    r' ≤ a' ∧ g' ≤ a' ∧ b' ≤ a' ∧ a' ≤ 255 := by
  simp only [colorMatrixApplyPremul]; omega

/-! ## 4. `DrawingContext` LIFO PushedState Stack Discipline (`media/drawing_context.rs:436-472`) -/

def dcPush (depth : Nat) : Nat × Nat := (depth + 1, depth + 1) -- (newDepth, tokenLevel)
def dcPop (depth tokenLevel : Nat) : Option Nat :=
  if tokenLevel == depth ∧ depth > 0 then some (depth - 1) else none

theorem drawingContext_push_pop_roundtrip (depth : Nat) :
    let (d1, tok) := dcPush depth
    dcPop d1 tok = some depth := by
  simp [dcPush, dcPop]

theorem drawingContext_out_of_order_pop_rejected (depth : Nat) :
    let (d1, tok1) := dcPush depth
    let (d2, _tok2) := dcPush d1
    dcPop d2 tok1 = none := by
  simp only [dcPush, dcPop]
  have hne : (depth + 1 == depth + 1 + 1) = false := beq_false_of_ne (by omega)
  simp [hne]

end FerroLean.Media
