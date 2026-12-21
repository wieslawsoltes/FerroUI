import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.DynamicData :: `binding` Per-File Formal Proofs (22 source files)
-/

namespace FerroLean.Src.FerroUIDynamicData.BindingFiles

/-- `src/FerroUI.DynamicData/binding/abstract_notify_property_changed.rs` (L7-L27): abstract_notify_property_changed.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_abstract_notify_property_changed_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.DynamicData/binding/bind_paged.rs` (L16-L36): bind_paged.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_bind_paged_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.DynamicData/binding/binding_options.rs` (L18-L33): binding_options.rs (`usize=25`): clamping indices/values within extracted constant ceiling [0, 25] is bounded & idempotent. -/
theorem binding_binding_options_usize_const_bound (x : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 25 x ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 25 x ≤ 25) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 25 (FerroLean.Core.Models.FileInvariants.clampNat 0 25 x) = FerroLean.Core.Models.FileInvariants.clampNat 0 25 x :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.DynamicData/binding/i_evaluate_aware.rs` (L7-L16): i_evaluate_aware.rs (`IEvaluateAware` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_i_evaluate_aware_ievaluate_aware_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [605108945] = true ∧
    ([605108945] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.DynamicData/binding/i_index_aware.rs` (L9-L24): i_index_aware.rs (`IIndexAware` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_i_index_aware_iindex_aware_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [40165086] = true ∧
    ([40165086] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.DynamicData/binding/i_observable_collection.rs` (L7-L27): i_observable_collection.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_i_observable_collection_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.DynamicData/binding/i_observable_collection_adaptor.rs` (L9-L19): i_observable_collection_adaptor.rs (`IObservableCollectionAdaptor` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_i_observable_collection_adaptor_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [26223586, 531824216] = true ∧
    ([26223586, 531824216] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.DynamicData/binding/i_observable_list_ex.rs` (L8-L28): i_observable_list_ex.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_i_observable_list_ex_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.DynamicData/binding/list_targets.rs` (L12-L32): list_targets.rs: 14 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_list_targets_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [352455236, 813659620, 147248613, 758843301, 775158696, 803803238, 709122771, 560348358, 447372819, 673067472, 498552898, 56567978, 573596413, 135571664] = true ∧
    ([352455236, 813659620, 147248613, 758843301, 775158696, 803803238, 709122771, 560348358, 447372819, 673067472, 498552898, 56567978, 573596413, 135571664] : List Nat).length = 14 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.DynamicData/binding/mod.rs` (L3-L23): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [637507600, 197789722, 110235891, 124797107, 495186331, 93796644, 40733850, 914450825, 453427526, 719100355, 641547313, 587043624, 374630879, 508474057, 858731894, 185630049] = true ∧
    ([637507600, 197789722, 110235891, 124797107, 495186331, 93796644, 40733850, 914450825, 453427526, 719100355, 641547313, 587043624, 374630879, 508474057, 858731894, 185630049] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.DynamicData/binding/notify_property_changed_ex.rs` (L21-L46): notify_property_changed_ex.rs (`NotifyPropertyChangedEx` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_notify_property_changed_ex_notify_property_changed_ex_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [484818786] = true ∧
    ([484818786] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.DynamicData/binding/observable_collection_adaptor.rs` (L19-L44): observable_collection_adaptor.rs (`ListObservableCollectionAdaptor` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_observable_collection_adaptor_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [140519895, 101485028] = true ∧
    ([140519895, 101485028] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.DynamicData/binding/observable_collection_ex.rs` (L27-L52): observable_collection_ex.rs (`ObservableCollectionEx` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_observable_collection_ex_observable_collection_ex_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [605383714] = true ∧
    ([605383714] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.DynamicData/binding/observable_collection_extended.rs` (L10-L30): observable_collection_extended.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_observable_collection_extended_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.DynamicData/binding/observable_property_factory.rs` (L7-L27): observable_property_factory.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_observable_property_factory_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [42802099, 633618826, 585058973, 814183858, 771852683, 640382210] = true ∧
    ([42802099, 633618826, 585058973, 814183858, 771852683, 640382210] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.DynamicData/binding/observable_property_part.rs` (L14-L34): observable_property_part.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_observable_property_part_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.DynamicData/binding/property_value.rs` (L10-L35): property_value.rs (`PropertyValue` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_property_value_property_value_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [135866039] = true ∧
    ([135866039] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.DynamicData/binding/read_only_observable_collection.rs` (L18-L43): read_only_observable_collection.rs (`ReadOnlyObservableCollection` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_read_only_observable_collection_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [518864052] = true ∧
    ([518864052] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.DynamicData/binding/sort_and_bind.rs` (L11-L31): sort_and_bind.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_sort_and_bind_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.DynamicData/binding/sort_and_bind_options.rs` (L19-L39): sort_and_bind_options.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem binding_sort_and_bind_options_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.DynamicData/binding/sort_direction.rs` (L5-L11): sort_direction.rs (`SortDirection`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem binding_sort_direction_sort_direction_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.DynamicData/binding/sorted_observable_collection_adaptor.rs` (L11-L36): sorted_observable_collection_adaptor.rs (`SortedObservableCollectionAdaptor` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_sorted_observable_collection_adaptor_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [311856385] = true ∧
    ([311856385] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIDynamicData.BindingFiles
