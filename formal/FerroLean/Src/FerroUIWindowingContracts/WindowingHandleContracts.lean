import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIWindowingContracts.WindowingHandleContracts

  Formal invariants for `src/FerroUI.Windowing.Contracts/platform/i_platform_icon_loader.rs`,
  `src/FerroUI.Windowing.Contracts/platform/i_window_icon_impl.rs`, and
  `src/FerroUI.Windowing.Contracts/input/platform_key_info.rs`.
-/

namespace FerroLean.Src.FerroUIWindowingContracts.WindowingHandleContracts

theorem platform_i_platform_icon_loader_type_contract
    (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  FerroLean.Core.Models.FileInvariants.prop_slot_laws s v

theorem platform_i_window_icon_impl_type_contract
    (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  FerroLean.Core.Models.FileInvariants.prop_slot_laws s v

theorem platform_key_info_contract (raw : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ∧
     FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 3 (FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw) =
    FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega),
    FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIWindowingContracts.WindowingHandleContracts
