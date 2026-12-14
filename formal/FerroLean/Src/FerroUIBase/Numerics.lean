/-!
  # FerroLean.Src.FerroUIBase.Numerics
-/

namespace FerroLean.Src.FerroUIBase.Numerics

structure Mat2x2 where
  m11 : Int
  m12 : Int
  m21 : Int
  m22 : Int
  deriving DecidableEq, Repr

def Mat2x2.det (m : Mat2x2) : Int := m.m11 * m.m22 - m.m21 * m.m12
def Mat2x2.id : Mat2x2 := ⟨1, 0, 0, 1⟩
def Mat2x2.mul (a b : Mat2x2) : Mat2x2 :=
  ⟨a.m11 * b.m11 + a.m12 * b.m21, a.m11 * b.m12 + a.m12 * b.m22,
   a.m21 * b.m11 + a.m22 * b.m21, a.m21 * b.m12 + a.m22 * b.m22⟩

theorem matrix3x2_identity_det_and_multiplicative (a : Mat2x2) :
    Mat2x2.id.det = 1 ∧ Mat2x2.mul Mat2x2.id a = a ∧ Mat2x2.mul a Mat2x2.id = a := by
  cases a; simp [Mat2x2.det, Mat2x2.id, Mat2x2.mul]

end FerroLean.Src.FerroUIBase.Numerics
