import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Animation :: `property_transitions` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.Designer.Animation.PropertyTransitionsP9Files

/-- `src/FerroUI.Designer.Animation/property_transitions/collection.rs` (L23-L31): collection.rs (`PropertyTransitionCollectionEdit`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem property_transitions_collection_108523_property_transitio (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.FileInvariants.clampNat 0 2 (FerroLean.Core.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

end FerroLean.Src.FerroUI.Designer.Animation.PropertyTransitionsP9Files
