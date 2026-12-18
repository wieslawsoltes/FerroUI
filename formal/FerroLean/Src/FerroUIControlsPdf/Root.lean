/-!
  # FerroLean.Src.FerroUIControlsPdf.Root
-/

namespace FerroLean.Src.FerroUIControlsPdf.Root

-- 17. src/FerroUI.Controls.Pdf (`document.rs:L148-173`)
def pdfCheckPageIndex (idx pageCount maxI32 : Nat) : Option Nat :=
  if idx ≤ maxI32 && idx < pageCount then some idx else none

theorem controls_pdf_page_index_in_bounds (idx pageCount maxI32 res : Nat)
    (h : pdfCheckPageIndex idx pageCount maxI32 = some res) :
    res ≤ maxI32 ∧ res < pageCount := by
  unfold pdfCheckPageIndex at h
  split at h
  · injection h with heq; subst heq
    rename_i hc; simp only [Bool.and_eq_true, decide_eq_true_eq] at hc; exact hc
  · contradiction

end FerroLean.Src.FerroUIControlsPdf.Root
