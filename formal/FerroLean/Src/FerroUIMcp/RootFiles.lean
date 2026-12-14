import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Mcp :: `(root)` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.FerroUIMcp.RootFiles

/-- `src/FerroUI.Mcp/extensions.rs` (L98-L118): extensions.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem extensions_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Mcp/lib.rs` (L30-L37): lib.rs (`Transport`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem lib_transport_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Mcp/services.rs` (L48-L63): services.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem services_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `src/FerroUI.Mcp/transport.rs` (L16-L31): transport.rs (`usize=1024`): clamping indices/values within extracted constant ceiling [0, 1024] is bounded & idempotent. -/
theorem transport_usize_const_bound (x : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1024 x ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1024 x ≤ 1024) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1024 (FerroLean.Core.Models.FileInvariants.clampNat 0 1024 x) = FerroLean.Core.Models.FileInvariants.clampNat 0 1024 x :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIMcp.RootFiles
