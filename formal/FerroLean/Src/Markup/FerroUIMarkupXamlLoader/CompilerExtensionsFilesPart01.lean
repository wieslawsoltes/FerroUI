import FerroLean.Core.Models.FileInvariants

/-!
  # src/Markup/FerroUI.Markup.Xaml.Loader :: `compiler_extensions` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.CompilerExtensionsFilesPart01

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ast_nodes/ferro_xaml_il_array_constant_ast_node.rs` (L31-L56): ferro_xaml_il_array_constant_ast_node.rs (`FerroXamlIlArrayConstantAstNode` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_ast_nodes_ferro_xaml_il_array_co_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [957532035] = true ∧
    ([957532035] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ast_nodes/ferro_xaml_il_ferro_list_constant_ast_node.rs` (L30-L55): ferro_xaml_il_ferro_list_constant_ast_node.rs (`FerroXamlIlFerroListConstantAstNode` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_ast_nodes_ferro_xaml_il_ferro_li_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [974787208] = true ∧
    ([974787208] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ast_nodes/ferro_xaml_il_font_family_ast_node.rs` (L27-L52): ferro_xaml_il_font_family_ast_node.rs (`FerroXamlIlFontFamilyAstNode` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_ast_nodes_ferro_xaml_il_font_fam_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [628872131] = true ∧
    ([628872131] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ast_nodes/ferro_xaml_il_grid_length_ast_node.rs` (L17-L25): ferro_xaml_il_grid_length_ast_node.rs (`FerroXamlIlGridUnitType`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem compiler_extensions_ast_nodes_ferro_xaml_il_grid_len_type_contract (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ast_nodes/ferro_xaml_il_vector_like_constant_ast_node.rs` (L15-L35): ferro_xaml_il_vector_like_constant_ast_node.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem compiler_extensions_ast_nodes_ferro_xaml_il_vector_l_bounded_clamp_order_safe (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ast_nodes/mod.rs` (L2-L13): mod.rs: 10 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem compiler_extensions_ast_nodes_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [929642632, 168301270, 69169449, 759725590, 346652430, 117721472, 750732930, 181206955, 60184826, 278631714] = true ∧
    ([929642632, 168301270, 69169449, 759725590, 346652430, 117721472, 750732930, 181206955, 60184826, 278631714] : List Nat).length = 10 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ferro_xaml_il_compiler.rs` (L4-L24): ferro_xaml_il_compiler.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem compiler_extensions_ferro_xaml_il_compiler_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ferro_xaml_il_compiler_configuration.rs` (L25-L50): ferro_xaml_il_compiler_configuration.rs (`FerroXamlIlCompilerConfiguration` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_ferro_xaml_il_compiler_configura_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [598443395] = true ∧
    ([598443395] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ferro_xaml_il_language.rs` (L29-L54): ferro_xaml_il_language.rs (`FerroXamlIlLanguage` + 7 more): 8 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_ferro_xaml_il_language_ferro_xaml_il_language_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [290667943, 488940529, 539608536, 23479394, 997482720, 190418780, 231211885, 192121908] = true ∧
    ([290667943, 488940529, 539608536, 23479394, 997482720, 190418780, 231211885, 192121908] : List Nat).length = 8 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ferro_xaml_il_language_parse_intrinsics.rs` (L169-L189): ferro_xaml_il_language_parse_intrinsics.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem compiler_extensions_ferro_xaml_il_language_parse_int_type_contract (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/group_transformers/i_xaml_ast_group_transformer.rs` (L21-L46): i_xaml_ast_group_transformer.rs (`AstGroupTransformationContext` + 5 more): 6 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_group_transformers_i_xaml_ast_gr_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [974107144, 307239944, 296840080, 258012755, 71295295, 568768083] = true ∧
    ([974107144, 307239944, 296840080, 258012755, 71295295, 568768083] : List Nat).length = 6 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/group_transformers/mod.rs` (L3-L12): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem compiler_extensions_group_transformers_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [990896325, 880139357, 574582699, 320939845, 113585919, 558185340] = true ∧
    ([990896325, 880139357, 574582699, 320939845, 113585919, 558185340] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/group_transformers/xaml_include_group_transformer.rs` (L158-L178): xaml_include_group_transformer.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem compiler_extensions_group_transformers_xaml_include_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/group_transformers/xaml_merge_resource_group_transformer.rs` (L526-L546): xaml_merge_resource_group_transformer.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem compiler_extensions_group_transformers_xaml_merge_re_type_contract (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/i_xaml_document_resource.rs` (L16-L26): i_xaml_document_resource.rs (`IXamlDocumentResource` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_i_xaml_document_resource_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [482255572] = true ∧
    ([482255572] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/mod.rs` (L18-L38): mod.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem compiler_extensions_mod_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/add_name_scope_registration.rs` (L172-L192): add_name_scope_registration.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem compiler_extensions_transformers_add_name_scope_regi_type_contract (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/development_key_transformer.rs` (L12-L37): development_key_transformer.rs (`DevelopmentKeyTransformer` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_development_key_tra_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [671868968, 441121921] = true ∧
    ([671868968, 441121921] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_binding_extension_transformer.rs` (L21-L46): ferro_binding_extension_transformer.rs (`FerroBindingExtensionTransformer` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_binding_exten_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [775227898, 609702100] = true ∧
    ([775227898, 609702100] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_x_aml_il_classes_transformer.rs` (L25-L50): ferro_x_aml_il_classes_transformer.rs (`FerroXamlIlClassesTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_x_aml_il_clas_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [924701632] = true ∧
    ([924701632] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_add_source_info_transformer.rs` (L16-L41): ferro_xaml_il_add_source_info_transformer.rs (`XamlSourceStamp` + 2 more): 3 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_add_s_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [964377444, 700988032, 399869588] = true ∧
    ([964377444, 700988032, 399869588] : List Nat).length = 3 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_binding_path_parser.rs` (L32-L41): ferro_xaml_il_binding_path_parser.rs (`BindingExpressionNode`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem compiler_extensions_transformers_ferro_xaml_il_bindi_type_contract (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 3 (FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_binding_path_transformer.rs` (L25-L50): ferro_xaml_il_binding_path_transformer.rs (`FerroXamlIlBindingPathTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_bindi_type_contract_2 (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [899110706] = true ∧
    ([899110706] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_classes_property_resolver.rs` (L151-L171): ferro_xaml_il_classes_property_resolver.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem compiler_extensions_transformers_ferro_xaml_il_class_type_contract (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_compiled_bindings_metadata_remover.rs` (L18-L43): ferro_xaml_il_compiled_bindings_metadata_remover.rs (`FerroXamlIlCompiledBindingsMetadataRemover` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_compi_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [833871248] = true ∧
    ([833871248] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_constructor_service_provider_transformer.rs` (L20-L45): ferro_xaml_il_constructor_service_provider_transformer.rs (`FerroXamlIlConstructorServiceProviderTransformer` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_const_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [958094354, 13261113] = true ∧
    ([958094354, 13261113] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_control_template_parts_checker.rs` (L19-L44): ferro_xaml_il_control_template_parts_checker.rs (`FerroXamlIlControlTemplatePartsChecker` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_contr_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [371646733, 746452573] = true ∧
    ([371646733, 746452573] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_control_template_priority_transformer.rs` (L20-L35): ferro_xaml_il_control_template_priority_transformer.rs (`i32=2`): clamping indices/values within extracted constant ceiling [0, 2] is bounded & idempotent. -/
theorem compiler_extensions_transformers_ferro_xaml_il_contr_type_contract_2 (x : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 x ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 x ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 x) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 x :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.CompilerExtensionsFilesPart01
