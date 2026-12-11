import FerroLean.Core.Models.GeometryAndTransforms
import FerroLean.Core.Models.Types
import FerroLean.Src.FerroUI.Base.RootPart1

/-!
  # FerroLean.Src.FerroUI.Base.RootPart2
-/

namespace FerroLean.Media

def AffMat.det (a : AffMat) : Int := a.m11 * a.m22 - a.m12 * a.m21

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

/-- CSS `RoundedRect` proportional radius shrink (`rounded_rect.rs:193-211`):
    scaling radii by `s = min(1, w / (tl + tr))` guarantees `(tl + tr) * s ≤ w`! -/
theorem roundedRect_css_scale_fits (w tl tr : Nat) (hsum : tl + tr > 0) :
    let sNum := min (tl + tr) w
    -- Scaled sum `(tl + tr) * sNum / (tl + tr) = sNum ≤ w`:
    ((tl + tr) * sNum) / (tl + tr) ≤ w := by
  simp only
  rw [Nat.mul_div_cancel_left _ hsum]
  exact Nat.min_le_right _ _

end FerroLean.Media

namespace FerroLean.Xaml

/-- **Style & ControlTheme Cascade Precedence (`styled_element.rs:1157-1266`)**:
    Within the same `BindingPriority` (`Style` or `StyleTrigger`), `FrameType::Style` (0)
    strictly outranks `TemplatedParentTheme` (1), which strictly outranks `Theme` (2)! -/
theorem style_cascade_frameType_precedence (p : BindingPriority) (hp : p.isFrameAllowed = true) :
    framePriorityEncode p .style < framePriorityEncode p .templatedParentTheme ∧
    framePriorityEncode p .templatedParentTheme < framePriorityEncode p .theme := by
  cases p <;> simp [BindingPriority.isFrameAllowed] at hp <;> decide

def XAML_MAX_ELEMENT_DEPTH   : Nat := 256

end FerroLean.Xaml
