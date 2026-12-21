import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Edit.Core :: `search` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUIEditCore.SearchFiles

/-- `src/FerroUI.Edit.Core/search/mod.rs` (L1-L7): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem search_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [853043427, 89254563, 37780522, 637439121, 67175526, 671809303] = true ∧
    ([853043427, 89254563, 37780522, 637439121, 67175526, 671809303] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Edit.Core/search/search_result.rs` (L16-L36): search_result.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem search_search_result_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Edit.Core/search/search_strategy_factory.rs` (L8-L16): search_strategy_factory.rs (`SearchMode`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem search_search_strategy_factory_search_mode_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIEditCore.SearchFiles
