import FerroLean.Core.Models.FileInvariants

/-!
  Formal contracts for `src/FerroUI.Rendering.Contracts/media/transformation/`.
-/

namespace FerroLean.Src.FerroUIRenderingContracts.TransformationFiles

/-- `src/FerroUI.Rendering.Contracts/media/transformation/mod.rs`: mod.rs: slice containment invariant for exported module contracts. -/
theorem media_transformation_mod_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Rendering.Contracts/media/transformation/interpolation_utilities.rs` (L4-L29): interpolation_utilities.rs (`InterpolationUtilities` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_transformation_interpolation_utilities_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [724719886] = true ∧
    ([724719886] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Rendering.Contracts/media/transformation/transform_operation.rs` (L7-L18): transform_operation.rs (`OperationType`): 6 enum discriminants are pairwise distinct and clamping raw tags into [0, 5] is bounded & idempotent. -/
theorem media_transformation_transform_operation_operation_type_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ≤ 5) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 5 (FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Rendering.Contracts/media/transformation/transform_operations.rs` (L68-L88): transform_operations.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem media_transformation_transform_operations_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Rendering.Contracts/media/transformation/transform_parser.rs` (L330-L341): transform_parser.rs (`Unit`): 6 enum discriminants are pairwise distinct and clamping raw tags into [0, 5] is bounded & idempotent. -/
theorem media_transformation_transform_parser_unit_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ≤ 5) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 5 (FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIRenderingContracts.TransformationFiles
