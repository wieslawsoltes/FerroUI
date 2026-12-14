/-!
  # FerroLean.Src.FerroUIPdfiumSys.Root
-/

namespace FerroLean.Src.FerroUIPdfiumSys.Root

-- 25. src/FerroUI.Pdfium.Sys (`lib.rs:L91-106`)
structure FsMatrix where
  a : Int
  b : Int
  c : Int
  d : Int
  e : Int
  f : Int
  deriving Repr, DecidableEq

def fsMatrixIdentity : FsMatrix := ⟨1, 0, 0, 1, 0, 0⟩

def fsMatrixApply (m : FsMatrix) (x y : Int) : Int × Int :=
  (m.a * x + m.c * y + m.e, m.b * x + m.d * y + m.f)

theorem pdfium_sys_fs_matrix_identity_preserves_point (x y : Int) :
    fsMatrixApply fsMatrixIdentity x y = (x, y) := by
  unfold fsMatrixApply fsMatrixIdentity
  simp

end FerroLean.Src.FerroUIPdfiumSys.Root
