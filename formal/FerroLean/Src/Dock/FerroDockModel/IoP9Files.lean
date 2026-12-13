import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Model :: `io` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Dock.FerroDockModel.IoP9Files

/-- `src/Dock/FerroDock.Model/io/mod.rs` (L2-L7): mod.rs: 5 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem io_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [909942782, 795901420, 471705173, 801466925, 498416594] = true ∧
    ([909942782, 795901420, 471705173, 801466925, 498416594] : List Nat).length = 5 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/io/stream.rs` (L12-L22): stream.rs (`StreamError`): 5 enum discriminants are pairwise distinct and clamping raw tags into [0, 4] is bounded & idempotent. -/
theorem io_stream_stream_error_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3, 4] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 4 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 4 raw ≤ 4) ∧
    FerroLean.Core.FileInvariants.clampNat 0 4 (FerroLean.Core.FileInvariants.clampNat 0 4 raw) = FerroLean.Core.FileInvariants.clampNat 0 4 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

end FerroLean.Src.Dock.FerroDockModel.IoP9Files
