/-!
  # FerroLean.Core.Models.HitTestAndPointer
-/

namespace FerroLean.Input

/-- 1D affine transform `x ↦ s * x + t` represented as row-vector matrix `[[s, 0], [t, 1]]`.
    Under FerroUI's row-vector multiplication (`matrix.rs:355`),
    `(A * B).transform(x) = B.transform(A.transform(x))`! -/
structure Aff1D where
  s : Int -- scale (scaled by `1` or exact rational denominator)
  t : Int -- translation
  deriving Repr, DecidableEq

def Aff1D.id : Aff1D := ⟨1, 0⟩

def Aff1D.apply (m : Aff1D) (x : Int) : Int := m.s * x + m.t

end FerroLean.Input
