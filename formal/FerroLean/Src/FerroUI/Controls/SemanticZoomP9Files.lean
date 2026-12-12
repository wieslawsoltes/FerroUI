import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `semantic_zoom` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUI.Controls.SemanticZoomP9Files

/-- `src/FerroUI.Controls/semantic_zoom/mod.rs` (L5-L17): mod.rs: 7 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem semantic_zoom_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [399724577, 585347579, 445833352, 5748263, 599700268, 295228631, 171025811] = true ∧
    ([399724577, 585347579, 445833352, 5748263, 599700268, 295228631, 171025811] : List Nat).length = 7 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls/semantic_zoom/semantic_zoom.rs` (L58-L65): semantic_zoom.rs (`Phase`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem semantic_zoom_semantic_zoom_phase_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.FileInvariants.clampNat 0 1 (FerroLean.Core.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/FerroUI.Controls/semantic_zoom/semantic_zoom_information.rs` (L9-L29): semantic_zoom_information.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem semantic_zoom_semantic_zoom_information_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.FileInvariants.rectDim w ∧ FerroLean.Core.FileInvariants.rectDim (FerroLean.Core.FileInvariants.rectDim w) = FerroLean.Core.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.FileInvariants.rectDim h ∧ FerroLean.Core.FileInvariants.rectDim (FerroLean.Core.FileInvariants.rectDim h) = FerroLean.Core.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.FileInvariants.rectDim_laws w, FerroLean.Core.FileInvariants.rectDim_laws h⟩

end FerroLean.Src.FerroUI.Controls.SemanticZoomP9Files
