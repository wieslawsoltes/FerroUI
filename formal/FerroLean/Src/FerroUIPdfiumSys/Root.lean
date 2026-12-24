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

/-- `src/FerroUI.Pdfium.Sys/lib.rs` (L228-L230): `FPDF_MATCHCASE` (1), `FPDF_MATCHWHOLEWORD` (2),
    and `FPDF_CONSECUTIVE` (4) are pairwise disjoint single-bit search flags. -/
def fpdfMatchCase : Nat := 1
def fpdfMatchWholeWord : Nat := 2
def fpdfConsecutive : Nat := 4

theorem pdfium_sys_search_flag_bits_disjoint :
    (fpdfMatchCase &&& fpdfMatchWholeWord) = 0 ∧
    (fpdfMatchCase &&& fpdfConsecutive) = 0 ∧
    (fpdfMatchWholeWord &&& fpdfConsecutive) = 0 ∧
    (fpdfMatchCase ||| fpdfMatchWholeWord ||| fpdfConsecutive) = 7 := by
  decide

end FerroLean.Src.FerroUIPdfiumSys.Root
