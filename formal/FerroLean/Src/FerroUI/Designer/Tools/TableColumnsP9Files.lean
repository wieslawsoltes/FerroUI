import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Tools :: `table_columns` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.Designer.Tools.TableColumnsP9Files

/-- `src/FerroUI.Designer.Tools/table_columns/source.rs` (L252-L272): source.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem table_columns_source_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.FileInvariants.rectDim w ∧ FerroLean.Core.FileInvariants.rectDim (FerroLean.Core.FileInvariants.rectDim w) = FerroLean.Core.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.FileInvariants.rectDim h ∧ FerroLean.Core.FileInvariants.rectDim (FerroLean.Core.FileInvariants.rectDim h) = FerroLean.Core.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.FileInvariants.rectDim_laws w, FerroLean.Core.FileInvariants.rectDim_laws h⟩

end FerroLean.Src.FerroUI.Designer.Tools.TableColumnsP9Files
