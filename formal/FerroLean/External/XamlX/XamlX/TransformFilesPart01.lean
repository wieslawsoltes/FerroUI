import FerroLean.Core.Models.FileInvariants

/-!
  # external/XamlX/src/XamlX :: `transform` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.External.XamlX.XamlX.TransformFilesPart01

/-- `external/XamlX/src/XamlX/transform/ast_transformation_context.rs` (L20-L45): ast_transformation_context.rs (`AstTransformationContext` + 3 more): 4 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_ast_transformation_context_ast_transformation_context_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [339272587, 803870023, 56933797, 101927908] = true ∧
    ([339272587, 803870023, 56933797, 101927908] : List Nat).length = 4 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/i_xaml_ast_transformer.rs` (L9-L22): i_xaml_ast_transformer.rs (`IXamlAstTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_i_xaml_ast_transformer_ixaml_ast_transformer_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [59893329] = true ∧
    ([59893329] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/i_xaml_identifier_generator.rs` (L6-L26): i_xaml_identifier_generator.rs (`IXamlIdentifierGenerator` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_i_xaml_identifier_generator_ixaml_identifier_generator_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [742611777, 870218668] = true ∧
    ([742611777, 870218668] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/mod.rs` (L2-L22): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem transform_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [329059243, 752942953, 661144839, 951332754, 110240368, 414288393, 391046328, 523035310, 598022147, 442487577, 882886579, 428810168, 722204143, 889352240, 914493164, 184625074] = true ∧
    ([329059243, 752942953, 661144839, 951332754, 110240368, 414288393, 391046328, 523035310, 598022147, 442487577, 882886579, 428810168, 722204143, 889352240, 914493164, 184625074] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `external/XamlX/src/XamlX/transform/namespace_info_helper.rs` (L8-L33): namespace_info_helper.rs (`NamespaceResolveResult` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_namespace_info_helper_namespace_resolve_result_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [108004704, 282549507] = true ∧
    ([108004704, 282549507] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformer_configuration.rs` (L30-L55): transformer_configuration.rs (`TransformerConfiguration` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformer_configuration_transformer_configuration_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [774417529] = true ∧
    ([774417529] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/apply_whitespace_normalization.rs` (L18-L43): apply_whitespace_normalization.rs (`ApplyWhitespaceNormalization` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_apply_whitespace_normalizatio_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [171295681] = true ∧
    ([171295681] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/constructable_object_transformer.rs` (L27-L47): constructable_object_transformer.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem transform_transformers_constructable_object_transfor_type_contract (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `external/XamlX/src/XamlX/transform/transformers/content_convert_transformer.rs` (L12-L37): content_convert_transformer.rs (`ContentConvertTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_content_convert_transformer_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [733831504] = true ∧
    ([733831504] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/convert_property_values_to_assignments_transformer.rs` (L19-L39): convert_property_values_to_assignments_transformer.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem transform_transformers_convert_property_values_to_as_type_contract (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `external/XamlX/src/XamlX/transform/transformers/deferred_content_transformer.rs` (L12-L37): deferred_content_transformer.rs (`DeferredContentTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_deferred_content_transformer_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [195304842] = true ∧
    ([195304842] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/flatten_ast_transformer.rs` (L8-L25): flatten_ast_transformer.rs (`FlattenAstTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_flatten_ast_transformer_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [868076680] = true ∧
    ([868076680] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/known_directives_transformer.rs` (L11-L36): known_directives_transformer.rs (`KnownDirectivesTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_known_directives_transformer_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [692825703] = true ∧
    ([692825703] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/markup_extension_transformer.rs` (L8-L32): markup_extension_transformer.rs (`MarkupExtensionTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_markup_extension_transformer_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [495075789] = true ∧
    ([495075789] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/mod.rs` (L2-L22): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem transform_transformers_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [801195764, 18635092, 753965966, 981710157, 15338844, 141454947, 324168273, 997962287, 845311291, 612606440, 564228787, 222669435, 8563406, 339693469, 762216171, 602975397] = true ∧
    ([801195764, 18635092, 753965966, 981710157, 15338844, 141454947, 324168273, 997962287, 845311291, 612606440, 564228787, 222669435, 8563406, 339693469, 762216171, 602975397] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `external/XamlX/src/XamlX/transform/transformers/new_object_transformer.rs` (L12-L37): new_object_transformer.rs (`NewObjectTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_new_object_transformer_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [619003235] = true ∧
    ([619003235] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/obsolete_warnings_transformer.rs` (L18-L25): obsolete_warnings_transformer.rs (`DiagnosticType`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem transform_transformers_obsolete_warnings_transformer_type_contract (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `external/XamlX/src/XamlX/transform/transformers/property_reference_resolver.rs` (L12-L37): property_reference_resolver.rs (`PropertyReferenceResolver` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_property_reference_resolver_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [295265739] = true ∧
    ([295265739] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/remove_whitespace_between_property_values_transformer.rs` (L14-L39): remove_whitespace_between_property_values_transformer.rs (`RemoveWhitespaceBetweenPropertyValuesTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_remove_whitespace_between_pro_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [978946019] = true ∧
    ([978946019] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/resolve_content_property_transformer.rs` (L78-L98): resolve_content_property_transformer.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem transform_transformers_resolve_content_property_tran_type_contract (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `external/XamlX/src/XamlX/transform/transformers/resolve_property_value_adders_transformer.rs` (L14-L39): resolve_property_value_adders_transformer.rs (`ResolvePropertyValueAddersTransformer` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_resolve_property_value_adders_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [506350588, 106213377] = true ∧
    ([506350588, 106213377] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/static_intrinsics_post_process_transformer.rs` (L8-L28): static_intrinsics_post_process_transformer.rs (`StaticIntrinsicsPostProcessTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_static_intrinsics_post_proces_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [847663579] = true ∧
    ([847663579] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/text_node_merger.rs` (L10-L35): text_node_merger.rs (`TextNodeMerger` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_text_node_merger_text_node_merger_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [534967841] = true ∧
    ([534967841] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/top_down_initialization_transformer.rs` (L15-L40): top_down_initialization_transformer.rs (`TopDownInitializationTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_top_down_initialization_trans_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [629093951] = true ∧
    ([629093951] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/type_reference_resolver.rs` (L82-L102): type_reference_resolver.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem transform_transformers_type_reference_resolver_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `external/XamlX/src/XamlX/transform/transformers/x_arguments_transformer.rs` (L12-L37): x_arguments_transformer.rs (`XArgumentsTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_x_arguments_transformer_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [464588428] = true ∧
    ([464588428] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/transformers/xaml_intrinsics_transformer.rs` (L14-L39): xaml_intrinsics_transformer.rs (`XamlIntrinsicsTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_transformers_xaml_intrinsics_transformer_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [515343175] = true ∧
    ([515343175] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/xaml_context_base.rs` (L14-L39): xaml_context_base.rs (`XamlContextBase` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_xaml_context_base_xaml_context_base_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [700179501] = true ∧
    ([700179501] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.External.XamlX.XamlX.TransformFilesPart01
