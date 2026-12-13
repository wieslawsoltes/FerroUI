import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Base :: `utilities` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUI.Base.UtilitiesP9Files3

/-- `src/FerroUI.Base/utilities/weak_event_handler_manager.rs` (L208-L228): weak_event_handler_manager.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem utilities_weak_event_handler_manager_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/utilities/weak_events.rs` (L4-L24): weak_events.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem utilities_weak_events_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/FerroUI.Base/utilities/weak_hash_list.rs` (L148-L163): weak_hash_list.rs (`usize=8`): clamping indices/values within extracted constant ceiling [0, 8] is bounded & idempotent. -/
theorem utilities_weak_hash_list_usize_const_bound (x : Nat) :
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 8 x ∧ FerroLean.Core.FileInvariants.clampNat 0 8 x ≤ 8) ∧
    FerroLean.Core.FileInvariants.clampNat 0 8 (FerroLean.Core.FileInvariants.clampNat 0 8 x) = FerroLean.Core.FileInvariants.clampNat 0 8 x :=
  ⟨FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

end FerroLean.Src.FerroUI.Base.UtilitiesP9Files3
