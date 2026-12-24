import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Tools :: `table_columns` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIDesignerTools.TableColumnsFiles

/-- `src/FerroUI.Designer.Tools/table_columns/source.rs` (L252-L272): source.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem table_columns_source_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

end FerroLean.Src.FerroUIDesignerTools.TableColumnsFiles
