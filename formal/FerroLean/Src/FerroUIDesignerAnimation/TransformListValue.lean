/-!
  # FerroLean.Src.FerroUIDesignerAnimation.TransformListValue
-/

namespace FerroLean.Src.FerroUIDesignerAnimation.TransformListValue

structure Mat3 where
  m11 : Int
  m12 : Int
  m13 : Int
  m21 : Int
  m22 : Int
  m23 : Int
  m31 : Int
  m32 : Int
  m33 : Int
  deriving DecidableEq

def mkAffine (v : Int × Int × Int × Int × Int × Int) : Mat3 :=
  ⟨v.1, v.2.1, 0, v.2.2.1, v.2.2.2.1, 0, v.2.2.2.2.1, v.2.2.2.2.2, 1⟩

def fromMat3 (m : Mat3) : Option (Int × Int × Int × Int × Int × Int) :=
  if m.m13 = 0 ∧ m.m23 = 0 ∧ m.m33 = 1 then some (m.m11, m.m12, m.m21, m.m22, m.m31, m.m32) else none

theorem transform_operation_affine_matrix_roundtrip_bijection
    (v : Int × Int × Int × Int × Int × Int) (m : Mat3) :
    fromMat3 (mkAffine v) = some v ∧
    (∀ u, fromMat3 m = some u → mkAffine u = m) := by
  refine ⟨by simp [mkAffine, fromMat3], ?_⟩
  intro u h
  cases m
  unfold fromMat3 at h
  split at h
  · rename_i hc
    simp only [Option.some.injEq] at h
    subst h
    rcases hc with ⟨rfl, rfl, rfl⟩
    rfl
  · cases h

end FerroLean.Src.FerroUIDesignerAnimation.TransformListValue
