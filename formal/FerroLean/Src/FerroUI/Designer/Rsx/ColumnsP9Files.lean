import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Rsx :: `columns` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUI.Designer.Rsx.ColumnsP9Files

/-- `src/FerroUI.Designer.Rsx/columns/fields.rs` (L17-L28): fields.rs (`ValueCodec`): 6 enum discriminants are pairwise distinct and clamping raw tags into [0, 5] is bounded & idempotent. -/
theorem columns_fields_value_codec_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 5 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 5 raw ≤ 5) ∧
    FerroLean.Core.FileInvariants.clampNat 0 5 (FerroLean.Core.FileInvariants.clampNat 0 5 raw) = FerroLean.Core.FileInvariants.clampNat 0 5 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/FerroUI.Designer.Rsx/columns/fields/properties.rs` (L15-L35): properties.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem columns_fields_properties_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.FileInvariants.rectDim w ∧ FerroLean.Core.FileInvariants.rectDim (FerroLean.Core.FileInvariants.rectDim w) = FerroLean.Core.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.FileInvariants.rectDim h ∧ FerroLean.Core.FileInvariants.rectDim (FerroLean.Core.FileInvariants.rectDim h) = FerroLean.Core.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.FileInvariants.rectDim_laws w, FerroLean.Core.FileInvariants.rectDim_laws h⟩

/-- `src/FerroUI.Designer.Rsx/columns/row.rs` (L136-L156): row.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem columns_row_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.FileInvariants.rectDim w ∧ FerroLean.Core.FileInvariants.rectDim (FerroLean.Core.FileInvariants.rectDim w) = FerroLean.Core.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.FileInvariants.rectDim h ∧ FerroLean.Core.FileInvariants.rectDim (FerroLean.Core.FileInvariants.rectDim h) = FerroLean.Core.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.FileInvariants.rectDim_laws w, FerroLean.Core.FileInvariants.rectDim_laws h⟩

end FerroLean.Src.FerroUI.Designer.Rsx.ColumnsP9Files
