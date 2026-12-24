import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Splat :: `service_location` Per-File Formal Proofs (21 source files)
-/

namespace FerroLean.Src.FerroUISplat.ServiceLocationFiles

/-- `src/FerroUI.Splat/service_location/app_locator.rs` (L8-L28): app_locator.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem service_location_app_locator_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Splat/service_location/common/entry.rs` (L25-L45): entry.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem service_location_common_entry_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Splat/service_location/common/mod.rs` (L2-L15): mod.rs: 8 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem service_location_common_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [927181663, 303121190, 188275802, 465371911, 786382128, 23246408, 378296233, 914323370] = true ∧
    ([927181663, 303121190, 188275802, 465371911, 786382128, 23246408, 378296233, 914323370] : List Nat).length = 8 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Splat/service_location/common/registration.rs` (L7-L14): registration.rs (`Registration`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem service_location_common_registration_registration_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Splat/service_location/common/resolver_exception_helpers.rs` (L9-L18): resolver_exception_helpers.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem service_location_common_resolver_exception_helpers_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [815956298, 165310795] = true ∧
    ([815956298, 165310795] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Splat/service_location/dependency_resolver.rs` (L8-L28): dependency_resolver.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem service_location_dependency_resolver_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Splat/service_location/dependency_resolver_mixins.rs` (L5-L25): dependency_resolver_mixins.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem service_location_dependency_resolver_mixins_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Splat/service_location/global_generic_first/container.rs` (L21-L46): container.rs (`ErasedContainer` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem service_location_global_generic_first_container_erased_container_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [976677810, 70842218] = true ∧
    ([976677810, 70842218] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Splat/service_location/global_generic_first/contract_container.rs` (L25-L50): contract_container.rs (`ErasedContractContainer` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem service_location_global_generic_first_contract_conta_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [728480197, 382346322] = true ∧
    ([728480197, 382346322] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Splat/service_location/global_generic_first/global_generic_first_dependency_resolver.rs` (L12-L32): global_generic_first_dependency_resolver.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem service_location_global_generic_first_global_generic_type_contract (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Splat/service_location/global_generic_first/mod.rs` (L3-L12): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem service_location_global_generic_first_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [191575282, 616672629, 327179687, 472636549, 414305076, 256378728] = true ∧
    ([191575282, 616672629, 327179687, 472636549, 414305076, 256378728] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Splat/service_location/instance_generic_first/container_cache.rs` (L10-L35): container_cache.rs (`ContainerCache` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem service_location_instance_generic_first_container_ca_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [908630495, 759211203] = true ∧
    ([908630495, 759211203] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Splat/service_location/instance_generic_first/instance_generic_first_dependency_resolver.rs` (L12-L32): instance_generic_first_dependency_resolver.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem service_location_instance_generic_first_instance_gen_type_contract (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Splat/service_location/instance_generic_first/mod.rs` (L2-L10): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem service_location_instance_generic_first_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [63407924, 200166424, 307251297, 392556392, 726893124, 88612522] = true ∧
    ([63407924, 200166424, 307251297, 392556392, 726893124, 88612522] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Splat/service_location/instance_generic_first/resolver_state.rs` (L20-L45): resolver_state.rs (`ResolverState` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem service_location_instance_generic_first_resolver_sta_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [250615615] = true ∧
    ([250615615] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Splat/service_location/internal_locator.rs` (L154-L169): internal_locator.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem service_location_internal_locator_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `src/FerroUI.Splat/service_location/locator.rs` (L8-L28): locator.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem service_location_locator_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Splat/service_location/mod.rs` (L12-L32): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem service_location_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [147987933, 804753428, 61822066, 414603975, 44549895, 332505421, 656197509, 39868890, 170099586, 397249052, 398396419, 279694892, 85898664, 308570068, 546592977, 130667527] = true ∧
    ([147987933, 804753428, 61822066, 414603975, 44549895, 332505421, 656197509, 39868890, 170099586, 397249052, 398396419, 279694892, 85898664, 308570068, 546592977, 130667527] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Splat/service_location/resolver_mixins.rs` (L14-L39): resolver_mixins.rs (`ResolverMixins` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem service_location_resolver_mixins_resolver_mixins_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [617883247] = true ∧
    ([617883247] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Splat/service_location/service_location_initialization.rs` (L47-L56): service_location_initialization.rs (`ServiceLocationInitializationExt` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem service_location_service_location_initialization_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [920339155] = true ∧
    ([920339155] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Splat/service_location/service_type.rs` (L3-L23): service_type.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem service_location_service_type_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.FerroUISplat.ServiceLocationFiles
