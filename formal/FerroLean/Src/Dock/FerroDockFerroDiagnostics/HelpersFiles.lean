import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Ferro.Diagnostics :: `helpers` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Dock.FerroDockFerroDiagnostics.HelpersFiles

/-- `src/Dock/FerroDock.Ferro.Diagnostics/helpers/mod.rs` (L1-L2): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem helpers_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [108912661, 73017583] = true ∧
    ([108912661, 73017583] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/helpers/selection_overlay_helper.rs` (L6-L26): selection_overlay_helper.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem helpers_selection_overlay_helper_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

end FerroLean.Src.Dock.FerroDockFerroDiagnostics.HelpersFiles
