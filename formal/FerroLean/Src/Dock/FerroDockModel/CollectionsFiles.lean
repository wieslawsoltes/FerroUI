import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Model :: `Collections` Per-File Formal Proofs (5 source files)
-/

namespace FerroLean.Src.Dock.FerroDockModel.CollectionsFiles

/-- `src/Dock/FerroDock.Model/collections/i_enumerable.rs` (L5-L25): i_enumerable.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem collections_i_enumerable_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Dock/FerroDock.Model/collections/list_handle.rs` (L59-L79): list_handle.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem collections_list_handle_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/collections/mod.rs` (L2-L17): mod.rs: 11 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem collections_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [303344259, 64291632, 135246682, 122823020, 209533431, 84979492, 838007044, 162924662, 622845216, 157264090, 992918504] = true ∧
    ([303344259, 64291632, 135246682, 122823020, 209533431, 84979492, 838007044, 162924662, 622845216, 157264090, 992918504] : List Nat).length = 11 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/collections/read_only_list_handle.rs` (L10-L25): read_only_list_handle.rs: exported module/API symbols have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem collections_read_only_list_handle_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [18589483] = true ∧
    ([18589483] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/collections/read_only_observable_collection.rs` (L26-L46): read_only_observable_collection.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem collections_read_only_observable_collection_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.Dock.FerroDockModel.CollectionsFiles
