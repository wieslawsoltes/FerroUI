/-!
  # FerroLean.Core.Models.GeometryAndTransforms
-/

namespace FerroLean.Media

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

/-- Classical adjugate matrix satisfying `M * adj(M) = det(M) • I` (over `ℤ`, clearing `/ det`!). -/
def AffMat.adj (a : AffMat) : AffMat :=
  { m11 := a.m22
    m12 := -a.m12
    m21 := -a.m21
    m22 := a.m11
    m31 := a.m21 * a.m32 - a.m22 * a.m31
    m32 := a.m12 * a.m31 - a.m11 * a.m32 }

end FerroLean.Media
