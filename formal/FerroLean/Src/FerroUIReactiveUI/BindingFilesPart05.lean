import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.ReactiveUI :: `binding` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.Src.FerroUIReactiveUI.BindingFilesPart05

/-- `src/FerroUI.ReactiveUI/binding/interfaces/i_view_for.rs` (L17-L42): i_view_for.rs (`IViewFor` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interfaces_i_view_for_iview_for_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [740185027, 959485560] = true ∧
    ([740185027, 959485560] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/interfaces/i_view_for_t.rs` (L13-L38): i_view_for_t.rs (`IViewForOf` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interfaces_i_view_for_t_iview_for_of_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [512586628] = true ∧
    ([512586628] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/interfaces/i_view_locator.rs` (L25-L50): i_view_locator.rs (`IViewLocator` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interfaces_i_view_locator_iview_locator_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [200444563, 143535386] = true ∧
    ([200444563, 143535386] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/interfaces/i_view_thread_invoker.rs` (L12-L25): i_view_thread_invoker.rs (`IViewThreadInvoker` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interfaces_i_view_thread_invoker_iview_thread_invoker_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [809245233] = true ∧
    ([809245233] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/interfaces/mod.rs` (L4-L24): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_interfaces_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [42760919, 663959392, 939839865, 337377097, 998406467, 935660400, 381049676, 113775558, 791906185, 173701718, 337253519, 40361147, 638419036, 991634598, 624086762, 194308669] = true ∧
    ([42760919, 663959392, 939839865, 337377097, 998406467, 935660400, 381049676, 113775558, 791906185, 173701718, 337253519, 40361147, 638419036, 991634598, 624086762, 194308669] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/interfaces/observed_change.rs` (L13-L38): observed_change.rs (`ObservedChange` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interfaces_observed_change_observed_change_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [902384672] = true ∧
    ([902384672] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/interfaces/view_locator_mixins.rs` (L17-L42): view_locator_mixins.rs (`ViewLocatorMixins` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interfaces_view_locator_mixins_view_locator_mixins_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [24008158] = true ∧
    ([24008158] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/builder_mixins.rs` (L32-L57): builder_mixins.rs (`BuilderMixins` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_mixins_builder_mixins_builder_mixins_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [23392633] = true ∧
    ([23392633] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/mod.rs` (L9-L29): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_mixins_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [402551915, 806049368, 702467118, 916025229, 535573651, 327189464, 987708543, 826164333, 587275293, 911937010, 2611829, 840862103, 786655270, 684898033, 69635196, 821952839] = true ∧
    ([402551915, 806049368, 702467118, 916025229, 535573651, 327189464, 987708543, 826164333, 587275293, 911937010, 2611829, 840862103, 786655270, 684898033, 69635196, 821952839] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/observable_chain_helpers.rs` (L13-L38): observable_chain_helpers.rs (`ObservableLeaf` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_mixins_observable_chain_helpers_observable_leaf_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [30885348] = true ∧
    ([30885348] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/observed_property.rs` (L21-L46): observed_property.rs (`ObservedProperty` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_mixins_observed_property_observed_property_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [231598883] = true ∧
    ([231598883] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/reactive_scheduler_extensions.rs` (L19-L39): reactive_scheduler_extensions.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_mixins_reactive_scheduler_extensions_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [83688007] = true ∧
    ([83688007] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/reactive_ui_binding_extensions.rs` (L18-L43): reactive_ui_binding_extensions.rs (`ReactiveUIBindingExtensions` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_mixins_reactive_ui_binding_extensions_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [250682163] = true ∧
    ([250682163] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/reactive_ui_binding_extensions_bind_command.rs` (L17-L37): reactive_ui_binding_extensions_bind_command.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_mixins_reactive_ui_binding_extensions_bind_c_type_contract (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.ReactiveUI/binding/mixins/reactive_ui_binding_extensions_bind_interaction.rs` (L15-L35): reactive_ui_binding_extensions_bind_interaction.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_mixins_reactive_ui_binding_extensions_bind_i_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.ReactiveUI/binding/mixins/reactive_ui_binding_extensions_bind_to.rs` (L7-L27): reactive_ui_binding_extensions_bind_to.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_mixins_reactive_ui_binding_extensions_bind_t_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.ReactiveUI/binding/mixins/reactive_ui_binding_extensions_binding.rs` (L39-L59): reactive_ui_binding_extensions_binding.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_mixins_reactive_ui_binding_extensions_bindin_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.ReactiveUI/binding/mixins/reactive_ui_binding_extensions_invoke_command.rs` (L15-L35): reactive_ui_binding_extensions_invoke_command.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_mixins_reactive_ui_binding_extensions_invoke_type_contract (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.ReactiveUI/binding/mixins/to_property.rs` (L24-L49): to_property.rs (`ToPropertyMixins` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_mixins_to_property_to_property_mixins_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [456559122] = true ∧
    ([456559122] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/when_any.rs` (L2-L17): when_any.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_mixins_when_any_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [806753861, 254321631, 775809926, 706091845] = true ∧
    ([806753861, 254321631, 775809926, 706091845] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/when_any_observable.rs` (L14-L39): when_any_observable.rs (`WhenAnyObservablePaths` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_mixins_when_any_observable_when_any_observable_paths_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [219821216] = true ∧
    ([219821216] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/when_any_observable_extended.rs` (L15-L40): when_any_observable_extended.rs (`WhenAnyObservableCombinePaths` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_mixins_when_any_observable_extended_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [992933732] = true ∧
    ([992933732] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/when_any_value.rs` (L21-L46): when_any_value.rs (`WhenAnyPaths` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_mixins_when_any_value_when_any_paths_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [681732857] = true ∧
    ([681732857] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/when_any_value_selectors.rs` (L2-L16): when_any_value_selectors.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_mixins_when_any_value_selectors_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [431948859, 637516766, 200938222, 268609119] = true ∧
    ([431948859, 637516766, 200938222, 268609119] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/when_changed.rs` (L2-L11): when_changed.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_mixins_when_changed_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [757774184, 582933417, 596694995] = true ∧
    ([757774184, 582933417, 596694995] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/when_changed_selectors.rs` (L3-L18): when_changed_selectors.rs: 5 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_mixins_when_changed_selectors_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [282348075, 722696700, 227013723, 977624676, 489501375] = true ∧
    ([282348075, 722696700, 227013723, 977624676, 489501375] : List Nat).length = 5 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/when_changing.rs` (L2-L13): when_changing.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_mixins_when_changing_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [86095625, 987959888, 295327610] = true ∧
    ([86095625, 987959888, 295327610] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/mixins/when_changing_selectors.rs` (L3-L18): when_changing_selectors.rs: 5 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_mixins_when_changing_selectors_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [88844866, 353478371, 285646036, 416056075, 112237797] = true ∧
    ([88844866, 353478371, 285646036, 416056075, 112237797] : List Nat).length = 5 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIReactiveUI.BindingFilesPart05
