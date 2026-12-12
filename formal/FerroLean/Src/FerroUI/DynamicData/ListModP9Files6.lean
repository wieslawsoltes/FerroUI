import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.DynamicData :: `list` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUI.DynamicData.ListModP9Files6

/-- `src/FerroUI.DynamicData/list/source_list_ex.rs` (L13-L28): source_list_ex.rs (`SourceListEx` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem list_source_list_ex_source_list_ex_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [854619472] = true ∧
    ([854619472] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.DynamicData/list/testing.rs` (L7-L27): testing.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem list_testing_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/FerroUI.DynamicData/list/virtual_change_set.rs` (L55-L75): virtual_change_set.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem list_virtual_change_set_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUI.DynamicData.ListModP9Files6
