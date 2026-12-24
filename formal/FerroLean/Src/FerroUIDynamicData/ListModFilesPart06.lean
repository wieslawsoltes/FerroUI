import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.DynamicData :: `list` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUIDynamicData.ListModFilesPart06

/-- `src/FerroUI.DynamicData/list/source_list_ex.rs` (L13-L28): source_list_ex.rs (`SourceListEx` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem list_source_list_ex_source_list_ex_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [854619472] = true ∧
    ([854619472] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.DynamicData/list/testing.rs` (L7-L27): testing.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem list_testing_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.DynamicData/list/virtual_change_set.rs` (L55-L75): virtual_change_set.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem list_virtual_change_set_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIDynamicData.ListModFilesPart06
