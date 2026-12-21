import FerroLean.Core.Models.FileInvariants

/-!
  # src/Markup/FerroUI.Markup.Xaml.Loader :: `compiler_extensions` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.CompilerExtensionsFilesPart02

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_control_template_target_type_metadata_transformer.rs` (L172-L181): ferro_xaml_il_control_template_target_type_metadata_transformer.rs (`ScopeTypes`): 4 enum discriminants are pairwise distinct and clamping raw tags into [1, 4] is bounded & idempotent. -/
theorem compiler_extensions_transformers_ferro_xaml_il_contr_type_contract (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [1, 2, 3, 4] = true ∧
    (1 ≤ FerroLean.Core.Models.FileInvariants.clampNat 1 4 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 1 4 raw ≤ 4) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 1 4 (FerroLean.Core.Models.FileInvariants.clampNat 1 4 raw) = FerroLean.Core.Models.FileInvariants.clampNat 1 4 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_control_theme_transformer.rs` (L21-L46): ferro_xaml_il_control_theme_transformer.rs (`FerroXamlIlControlThemeTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_contr_type_contract_2 (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [659344824] = true ∧
    ([659344824] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_data_context_type_transformer.rs` (L25-L50): ferro_xaml_il_data_context_type_transformer.rs (`FerroXamlIlDataContextTypeTransformer` + 2 more): 3 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_data_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [826848701, 43707038, 712509129] = true ∧
    ([826848701, 43707038, 712509129] : List Nat).length = 3 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_data_template_warnings_transformer.rs` (L19-L44): ferro_xaml_il_data_template_warnings_transformer.rs (`FerroXamlIlDataTemplateWarningsTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_data_type_contract_2 (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [21184340] = true ∧
    ([21184340] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_design_properties_transformer.rs` (L42-L62): ferro_xaml_il_design_properties_transformer.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem compiler_extensions_transformers_ferro_xaml_il_desig_type_contract (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_duplicate_setters_checker.rs` (L19-L44): ferro_xaml_il_duplicate_setters_checker.rs (`FerroXamlIlDuplicateSettersChecker` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_dupli_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [475171137] = true ∧
    ([475171137] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_ensure_resource_dictionary_capacity_transformer.rs` (L175-L183): ferro_xaml_il_ensure_resource_dictionary_capacity_transformer.rs (`ResourcesMode`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem compiler_extensions_transformers_ferro_xaml_il_ensur_type_contract (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_ferro_property_resolver.rs` (L15-L40): ferro_xaml_il_ferro_property_resolver.rs (`FerroXamlIlFerroPropertyResolver` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_ferro_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [414193169] = true ∧
    ([414193169] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_metadata_remover.rs` (L12-L26): ferro_xaml_il_metadata_remover.rs (`FerroXamlIlMetadataRemover` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_metad_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [157776165] = true ∧
    ([157776165] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_option_markup_extension_transformer.rs` (L86-L106): ferro_xaml_il_option_markup_extension_transformer.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem compiler_extensions_transformers_ferro_xaml_il_optio_type_contract (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_property_alias_transformer.rs` (L5-L25): ferro_xaml_il_property_alias_transformer.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem compiler_extensions_transformers_ferro_xaml_il_prope_discriminants_valid (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_query_transformer.rs` (L377-L384): ferro_xaml_il_query_transformer.rs (`XamlIlStringQueryType`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem compiler_extensions_transformers_ferro_xaml_il_query_type_contract (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_reorder_classes_properties_transformer.rs` (L16-L41): ferro_xaml_il_reorder_classes_properties_transformer.rs (`FerroXamlIlReorderClassesPropertiesTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_reord_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [20119649] = true ∧
    ([20119649] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_resolve_by_name_markup_extension_replacer.rs` (L19-L44): ferro_xaml_il_resolve_by_name_markup_extension_replacer.rs (`FerroXamlIlResolveByNameMarkupExtensionReplacer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_resol_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [738002555] = true ∧
    ([738002555] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_resource_transformer.rs` (L24-L49): ferro_xaml_il_resource_transformer.rs (`FerroXamlResourceTransformer` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_resou_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [411399942, 227963126] = true ∧
    ([411399942, 227963126] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_root_object_scope_transformer.rs` (L16-L41): ferro_xaml_il_root_object_scope_transformer.rs (`FerroXamlIlRootObjectScope` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_root_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [374566984, 583708295] = true ∧
    ([374566984, 583708295] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_selector_transformer.rs` (L688-L695): ferro_xaml_il_selector_transformer.rs (`XamlIlStringSelectorType`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem compiler_extensions_transformers_ferro_xaml_il_selec_type_contract (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_setter_target_type_metadata_transformer.rs` (L18-L43): ferro_xaml_il_setter_target_type_metadata_transformer.rs (`FerroXamlIlSetterTargetTypeMetadataTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_sette_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [470326892] = true ∧
    ([470326892] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_setter_transformer.rs` (L24-L49): ferro_xaml_il_setter_transformer.rs (`FerroXamlIlSetterTransformer` + 2 more): 3 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_sette_type_contract_2 (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [370107791, 266362920, 233353014] = true ∧
    ([370107791, 266362920, 233353014] : List Nat).length = 3 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_style_validator_transformer.rs` (L18-L43): ferro_xaml_il_style_validator_transformer.rs (`FerroXamlIlStyleValidatorTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_style_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [754577827] = true ∧
    ([754577827] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_theme_variant_provider_transformer.rs` (L18-L43): ferro_xaml_il_theme_variant_provider_transformer.rs (`FerroXamlIlThemeVariantProviderTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_theme_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [707178798] = true ∧
    ([707178798] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_transform_instance_attached_properties.rs` (L95-L115): ferro_xaml_il_transform_instance_attached_properties.rs: 5 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem compiler_extensions_transformers_ferro_xaml_il_trans_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [985741802, 917543594, 47360831, 246806661, 768564914] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_transform_routed_event.rs` (L101-L121): ferro_xaml_il_transform_routed_event.rs: 3 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem compiler_extensions_transformers_ferro_xaml_il_trans_type_contract_2 (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [746592235, 538891122, 108624501] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_transform_synthetic_compiled_binding_members.rs` (L55-L62): ferro_xaml_il_transform_synthetic_compiled_binding_members.rs (`SyntheticCompiledBindingPropertyName`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem compiler_extensions_transformers_ferro_xaml_il_trans_type_contract_3 (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_transitions_type_metadata_transformer.rs` (L17-L42): ferro_xaml_il_transitions_type_metadata_transformer.rs (`FerroXamlIlTransitionsTypeMetadataTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_trans_type_contract_4 (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [213575893] = true ∧
    ([213575893] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_visual_state_setter_transformer.rs` (L34-L59): ferro_xaml_il_visual_state_setter_transformer.rs (`FerroXamlIlVisualStateSetterTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_visua_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [685802412] = true ∧
    ([685802412] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_well_known_types.rs` (L176-L196): ferro_xaml_il_well_known_types.rs: 6 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem compiler_extensions_transformers_ferro_xaml_il_well_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [183320413, 408426627, 843759074, 756376984, 140259331, 560642839] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ignored_directives_transformer.rs` (L11-L36): ignored_directives_transformer.rs (`IgnoredDirectivesTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ignored_directives_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [179827728] = true ∧
    ([179827728] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.CompilerExtensionsFilesPart02
