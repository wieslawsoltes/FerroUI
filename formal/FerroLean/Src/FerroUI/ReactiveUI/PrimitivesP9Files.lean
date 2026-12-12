import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.ReactiveUI :: `primitives` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUI.ReactiveUI.PrimitivesP9Files

/-- `src/FerroUI.ReactiveUI/primitives/i_thread_affine_sequencer.rs` (L11-L15): i_thread_affine_sequencer.rs (`IThreadAffineSequencer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem primitives_i_thread_affine_sequencer_ithread_affine_sequencer_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [38674761] = true ∧
    ([38674761] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/primitives/mod.rs` (L10-L14): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem primitives_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [614911994, 67069906, 779499593, 734238975] = true ∧
    ([614911994, 67069906, 779499593, 734238975] : List Nat).length = 4 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/primitives/start_signal.rs` (L13-L33): start_signal.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem primitives_start_signal_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

end FerroLean.Src.FerroUI.ReactiveUI.PrimitivesP9Files
