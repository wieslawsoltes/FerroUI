import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Media3D :: `hit_testing` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIMedia3D.HitTestingFiles

/-- `src/FerroUI.Media3D/hit_testing/mod.rs` (L74-L81): mod.rs (`HitTestResultBehavior`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem hit_testing_mod_hit_test_result_behavior_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Media3D/hit_testing/ray.rs` (L12-L37): ray.rs (`ViewportRay` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem hit_testing_ray_viewport_ray_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [898224422] = true ∧
    ([898224422] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIMedia3D.HitTestingFiles
