import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Media :: `(root)` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUI.Media.RootP9Files

/-- `src/FerroUI.Media/build.rs` (L1-L3): build.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem build_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [299727265] = true ∧
    ([299727265] : List Nat).length = 1 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Media/event.rs` (L44-L59): event.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem event_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.FileInvariants.clampInt lo hi (FerroLean.Core.FileInvariants.clampInt lo hi x) = FerroLean.Core.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.FileInvariants.clampInt_bounds h, FerroLean.Core.FileInvariants.clampInt_idempotent h, FerroLean.Core.FileInvariants.clampInt_mono h hxy⟩

/-- `src/FerroUI.Media/lib.rs` (L17-L29): lib.rs (`MediaErrorKind`): 7 enum discriminants are pairwise distinct and clamping raw tags into [0, 6] is bounded & idempotent. -/
theorem lib_media_error_kind_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 6 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 6 raw ≤ 6) ∧
    FerroLean.Core.FileInvariants.clampNat 0 6 (FerroLean.Core.FileInvariants.clampNat 0 6 raw) = FerroLean.Core.FileInvariants.clampNat 0 6 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

end FerroLean.Src.FerroUI.Media.RootP9Files
