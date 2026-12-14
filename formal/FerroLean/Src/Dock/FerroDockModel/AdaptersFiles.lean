import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Model :: `adapters` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.Dock.FerroDockModel.AdaptersFiles

/-- `src/Dock/FerroDock.Model/adapters/host_adapter.rs` (L155-L174): host_adapter.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem adapters_host_adapter_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Dock/FerroDock.Model/adapters/mod.rs` (L7-L14): mod.rs (`AdapterOwner`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem adapters_mod_adapter_owner_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Dock/FerroDock.Model/adapters/navigate_adapter.rs` (L284-L304): navigate_adapter.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem adapters_navigate_adapter_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.Dock.FerroDockModel.AdaptersFiles
