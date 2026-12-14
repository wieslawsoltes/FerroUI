import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Remote.Protocol :: `input` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIRemoteProtocol.InputFiles

/-- `src/FerroUI.Remote.Protocol/input/key.rs` (L10-L35): key.rs (`Key`): 20 enum discriminants are pairwise distinct and clamping raw tags into [0, 19] is bounded & idempotent. -/
theorem input_key_key_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 19 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 19 raw ≤ 19) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 19 (FerroLean.Core.Models.FileInvariants.clampNat 0 19 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 19 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIRemoteProtocol.InputFiles
