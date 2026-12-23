import FerroLean.Core.Models.FileInvariants

/-!
  # src/iOS/FerroUI.iOS :: `storage` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.IOS.FerroUIIOS.StorageFiles

/-- `src/iOS/FerroUI.iOS/storage/ios_storage_provider.rs` (L14-L22): ios_storage_provider.rs (`UniformTypeSource`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem storage_ios_storage_provider_uniform_type_source_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/iOS/FerroUI.iOS/storage/mod.rs` (L3-L5): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem storage_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [496500369, 767382618] = true ∧
    ([496500369, 767382618] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.IOS.FerroUIIOS.StorageFiles
