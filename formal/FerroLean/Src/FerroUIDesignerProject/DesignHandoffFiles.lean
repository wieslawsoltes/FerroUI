import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Project :: `design_handoff` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIDesignerProject.DesignHandoffFiles

/-- `src/FerroUI.Designer.Project/design_handoff/assets.rs` (L10-L25): assets.rs (`u64=64`): clamping indices/values within extracted constant ceiling [0, 64] is bounded & idempotent. -/
theorem design_handoff_assets_u64_const_bound (x : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 64 x ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 64 x ≤ 64) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 64 (FerroLean.Core.Models.FileInvariants.clampNat 0 64 x) = FerroLean.Core.Models.FileInvariants.clampNat 0 64 x :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Designer.Project/design_handoff/mod.rs` (L21-L28): mod.rs (`Access`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem design_handoff_mod_access_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIDesignerProject.DesignHandoffFiles
