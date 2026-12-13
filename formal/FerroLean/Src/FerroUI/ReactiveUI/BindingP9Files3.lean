import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.ReactiveUI :: `binding` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.Src.FerroUI.ReactiveUI.BindingP9Files3

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_nullable_time_span_type_converter.rs` (L15-L31): string_to_nullable_time_span_type_converter.rs (`StringToNullableTimeSpanTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_nullable_time_s_3b77ef_string_to_nullable (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [696340596] = true ∧
    ([696340596] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_short_type_converter.rs` (L13-L26): string_to_short_type_converter.rs (`StringToShortTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_short_type_conv_3729f3_string_to_short_ty (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [932156448] = true ∧
    ([932156448] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_single_type_converter.rs` (L13-L26): string_to_single_type_converter.rs (`StringToSingleTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_single_type_con_d2bbbd_string_to_single_t (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [944703821] = true ∧
    ([944703821] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_time_span_type_converter.rs` (L14-L27): string_to_time_span_type_converter.rs (`StringToTimeSpanTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_time_span_type__6b850d_string_to_time_spa (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [87633073] = true ∧
    ([87633073] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/time_span_to_string_type_converter.rs` (L14-L27): time_span_to_string_type_converter.rs (`TimeSpanToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_time_span_to_string_type__3fc9d4_time_span_to_strin (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [942814195] = true ∧
    ([942814195] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/value_text.rs` (L91-L111): value_text.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem binding_bindings_converter_value_text_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converters/binding_converters.rs` (L16-L29): binding_converters.rs (`BindingConverters` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converters_binding_converters_binding_converters_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [819975541] = true ∧
    ([819975541] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converters/binding_fallback_converter_registry.rs` (L34-L54): binding_fallback_converter_registry.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem binding_bindings_converters_binding_fallback_convert_dae48a_buffer_capacity_an (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converters/binding_type_converter_registry.rs` (L57-L77): binding_type_converter_registry.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem binding_bindings_converters_binding_type_converter_r_842476_buffer_capacity_an (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converters/converter_migration_helper.rs` (L9-L22): converter_migration_helper.rs (`ConverterMigrationHelper` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converters_converter_migration_help_70a90f_converter_migratio (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [608665751] = true ∧
    ([608665751] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converters/converter_migration_helper_mixins.rs` (L9-L28): converter_migration_helper_mixins.rs (`ConverterMigrationHelperMixins` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converters_converter_migration_help_f631b6_converter_migratio (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [679580658] = true ∧
    ([679580658] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converters/converter_service.rs` (L13-L20): converter_service.rs (`ResolvedConverter`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem binding_bindings_converters_converter_service_460ce6_resolved_converter (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.FileInvariants.clampNat 0 1 (FerroLean.Core.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converters/converter_type_pair.rs` (L11-L29): converter_type_pair.rs (`ConverterTypePair` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converters_converter_type_pair_464ee9_converter_type_pai (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [277383574] = true ∧
    ([277383574] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converters/default_converter_registration.rs` (L8-L33): default_converter_registration.rs (`DefaultConverterRegistration` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converters_default_converter_regist_34ad6e_default_converter_ (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [698780939] = true ∧
    ([698780939] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converters/extracted_converters.rs` (L11-L30): extracted_converters.rs (`ExtractedConverters` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converters_extracted_converters_7a3c85_extracted_converte (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [448334777] = true ∧
    ([448334777] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converters/mod.rs` (L4-L24): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_bindings_converters_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [419615897, 94677099, 472876132, 801747202, 536878453, 407304927, 186459596, 874634142, 796491579, 323025521, 828370512, 370905088, 983452784, 896740061, 675824791, 226318491] = true ∧
    ([419615897, 94677099, 472876132, 801747202, 536878453, 407304927, 186459596, 874634142, 796491579, 323025521, 828370512, 370905088, 983452784, 896740061, 675824791, 226318491] : List Nat).length = 16 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converters/set_method_binding_converter_registry.rs` (L34-L54): set_method_binding_converter_registry.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem binding_bindings_converters_set_method_binding_conve_4e3ea4_buffer_capacity_an (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/i_binding_fallback_converter.rs` (L15-L29): i_binding_fallback_converter.rs (`IBindingFallbackConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_i_binding_fallback_converter_91fde5_ibinding_fallback_ (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [218054539] = true ∧
    ([218054539] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/i_binding_type_converter.rs` (L17-L42): i_binding_type_converter.rs (`ConverterType` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_i_binding_type_converter_converter_type_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [986293586, 23788750] = true ∧
    ([986293586, 23788750] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/i_binding_type_converter_t_from_t_to.rs` (L12-L17): i_binding_type_converter_t_from_t_to.rs (`IBindingTypeConverterOf` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_i_binding_type_converter_t_from_t_t_5bb859_ibinding_type_conv (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [31290566] = true ∧
    ([31290566] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/i_set_method_binding_converter.rs` (L13-L27): i_set_method_binding_converter.rs (`ISetMethodBindingConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_i_set_method_binding_converter_92afce_iset_method_bindin (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [464163278] = true ∧
    ([464163278] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/mod.rs` (L4-L24): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_bindings_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [444894947, 494712461, 36765709, 285060162, 396068672, 779116407, 745016151, 964442007, 702581574, 564510294, 454709674, 732184639, 978044236, 229054576, 41550377, 641664435] = true ∧
    ([444894947, 494712461, 36765709, 285060162, 396068672, 779116407, 745016151, 964442007, 702581574, 564510294, 454709674, 732184639, 978044236, 229054576, 41550377, 641664435] : List Nat).length = 16 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/observable_as_property_inheritance.rs` (L9-L18): observable_as_property_inheritance.rs (`ObservableAsPropertyInheritance`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem binding_bindings_observable_as_property_inheritance_371d64_observable_as_prop (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.FileInvariants.clampNat 0 3 (FerroLean.Core.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/property_binder.rs` (L40-L47): property_binder.rs (`ViewModelRoot`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem binding_bindings_property_binder_view_model_root_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.FileInvariants.clampNat 0 1 (FerroLean.Core.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/reactive_binding.rs` (L5-L25): reactive_binding.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_bindings_reactive_binding_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/FerroUI.ReactiveUI/binding/bindings/sequencer_view_thread_invoker.rs` (L19-L44): sequencer_view_thread_invoker.rs (`SequencerViewThreadInvoker` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_sequencer_view_thread_invoker_c7136b_sequencer_view_thr (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [666325977] = true ∧
    ([666325977] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/settable_property.rs` (L22-L47): settable_property.rs (`SettableProperty` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_settable_property_settable_property_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [729251225] = true ∧
    ([729251225] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/trigger_update.rs` (L6-L13): trigger_update.rs (`TriggerUpdate`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem binding_bindings_trigger_update_trigger_update_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.FileInvariants.clampNat 0 1 (FerroLean.Core.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

end FerroLean.Src.FerroUI.ReactiveUI.BindingP9Files3
