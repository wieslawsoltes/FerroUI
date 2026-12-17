/-!
  # FerroLean.Core.Models.GeometryAndTransforms
-/

namespace FerroLean.Core.Models.GeometryAndTransforms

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

def AffMat.transform (m : AffMat) (p : Int × Int) : Int × Int :=
  (p.1 * m.m11 + p.2 * m.m21 + m.m31, p.1 * m.m12 + p.2 * m.m22 + m.m32)

/-- Classical adjugate matrix satisfying `M * adj(M) = det(M) • I` (over `ℤ`, clearing `/ det`!). -/
def AffMat.adj (a : AffMat) : AffMat :=
  { m11 := a.m22
    m12 := -a.m12
    m21 := -a.m21
    m22 := a.m11
    m31 := a.m21 * a.m32 - a.m22 * a.m31
    m32 := a.m12 * a.m31 - a.m11 * a.m32 }

end FerroLean.Core.Models.GeometryAndTransforms
