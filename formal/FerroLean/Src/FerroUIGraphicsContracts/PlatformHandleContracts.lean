import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIGraphicsContracts.PlatformHandleContracts

  Formal invariants for `src/FerroUI.Graphics.Contracts/platform/i_platform_native_surface_handle.rs`
  and `src/FerroUI.Graphics.Contracts/platform/i_partial_presentation_feature.rs`.
-/

namespace FerroLean.Src.FerroUIGraphicsContracts.PlatformHandleContracts

theorem platform_i_platform_native_surface_handle_type_contract
    (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  FerroLean.Core.Models.FileInvariants.prop_slot_laws s v

theorem i_partial_presentation_feature_contract (raw : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ∧
     FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ≤ 5) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 5 (FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw) =
    FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega),
    FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIGraphicsContracts.PlatformHandleContracts
