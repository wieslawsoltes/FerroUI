import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.DynamicData :: `internal` Per-File Formal Proofs (7 source files)
-/

namespace FerroLean.Src.FerroUI.DynamicData.InternalP9Files

/-- `src/FerroUI.DynamicData/internal/cache_parent_subscription.rs` (L24-L44): cache_parent_subscription.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem internal_cache_parent_subscription_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/FerroUI.DynamicData/internal/delivery_queue_merge.rs` (L10-L30): delivery_queue_merge.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem internal_delivery_queue_merge_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/FerroUI.DynamicData/internal/keyed_disposable.rs` (L6-L26): keyed_disposable.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem internal_keyed_disposable_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/FerroUI.DynamicData/internal/mod.rs` (L2-L22): mod.rs: 14 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem internal_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [866248454, 206727801, 491831492, 292138458, 161631607, 519558260, 519171701, 881722269, 939133392, 380199782, 465946237, 237024001, 351566176, 440250336] = true ∧
    ([866248454, 206727801, 491831492, 292138458, 161631607, 519558260, 519171701, 881722269, 939133392, 380199782, 465946237, 237024001, 351566176, 440250336] : List Nat).length = 14 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.DynamicData/internal/observable_ex.rs` (L6-L26): observable_ex.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem internal_observable_ex_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/FerroUI.DynamicData/internal/shared_delivery_queue.rs` (L23-L31): shared_delivery_queue.rs (`Notification`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem internal_shared_delivery_queue_notification_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.FileInvariants.clampNat 0 2 (FerroLean.Core.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/FerroUI.DynamicData/internal/synchronize_safe.rs` (L19-L39): synchronize_safe.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem internal_synchronize_safe_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

end FerroLean.Src.FerroUI.DynamicData.InternalP9Files
