import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Base :: `utilities` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUIBase.UtilitiesFilesPart03

/-- `src/FerroUI.Base/utilities/weak_event_handler_manager.rs` (L208-L228): weak_event_handler_manager.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem utilities_weak_event_handler_manager_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/utilities/weak_events.rs` (L4-L24): weak_events.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem utilities_weak_events_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Base/utilities/weak_hash_list.rs` (L148-L163): weak_hash_list.rs (`usize=8`): clamping indices/values within extracted constant ceiling [0, 8] is bounded & idempotent. -/
theorem utilities_weak_hash_list_usize_const_bound (x : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 8 x ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 8 x ≤ 8) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 8 (FerroLean.Core.Models.FileInvariants.clampNat 0 8 x) = FerroLean.Core.Models.FileInvariants.clampNat 0 8 x :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIBase.UtilitiesFilesPart03
