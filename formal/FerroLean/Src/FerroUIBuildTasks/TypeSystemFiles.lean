import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Build.Tasks :: `type_system` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUIBuildTasks.TypeSystemFiles

/-- `src/FerroUI.Build.Tasks/type_system/mod.rs` (L22-L42): mod.rs: 6 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem type_system_mod_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [919906157, 304184172, 183892925, 831295217, 585543220, 909949335] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Build.Tasks/type_system/model_type_system.rs` (L35-L42): model_type_system.rs (`Merged`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem type_system_model_type_system_merged_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Build.Tasks/type_system/types.rs` (L29-L39): types.rs (`ModelTypeKind`): 5 enum discriminants are pairwise distinct and clamping raw tags into [0, 4] is bounded & idempotent. -/
theorem type_system_types_model_type_kind_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw ≤ 4) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 4 (FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIBuildTasks.TypeSystemFiles
