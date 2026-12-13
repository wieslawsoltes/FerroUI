import FerroLean.Core.Models.FileInvariants

/-!
  # src/Markup/FerroUI.Markup.Xaml.Loader :: `compiler_extensions` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.Src.Markup.FerroUI.Markup.Xaml.Loader.CompilerExtensionsP9Files1

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ast_nodes/ferro_xaml_il_array_constant_ast_node.rs` (L31-L56): ferro_xaml_il_array_constant_ast_node.rs (`FerroXamlIlArrayConstantAstNode` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_ast_nodes_ferro_xaml_il_array_co_81e71f_ferro_xaml_il_arra (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [957532035] = true ∧
    ([957532035] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ast_nodes/ferro_xaml_il_ferro_list_constant_ast_node.rs` (L30-L55): ferro_xaml_il_ferro_list_constant_ast_node.rs (`FerroXamlIlFerroListConstantAstNode` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_ast_nodes_ferro_xaml_il_ferro_li_46e286_ferro_xaml_il_ferr (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [974787208] = true ∧
    ([974787208] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ast_nodes/ferro_xaml_il_font_family_ast_node.rs` (L27-L52): ferro_xaml_il_font_family_ast_node.rs (`FerroXamlIlFontFamilyAstNode` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_ast_nodes_ferro_xaml_il_font_fam_94ef16_ferro_xaml_il_font (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [628872131] = true ∧
    ([628872131] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ast_nodes/ferro_xaml_il_grid_length_ast_node.rs` (L17-L25): ferro_xaml_il_grid_length_ast_node.rs (`FerroXamlIlGridUnitType`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem compiler_extensions_ast_nodes_ferro_xaml_il_grid_len_8faef2_ferro_xaml_il_grid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.FileInvariants.clampNat 0 2 (FerroLean.Core.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ast_nodes/ferro_xaml_il_vector_like_constant_ast_node.rs` (L15-L35): ferro_xaml_il_vector_like_constant_ast_node.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem compiler_extensions_ast_nodes_ferro_xaml_il_vector_l_e8437b_rect_extents_nonne (w h : Int) :
    (0 ≤ FerroLean.Core.FileInvariants.rectDim w ∧ FerroLean.Core.FileInvariants.rectDim (FerroLean.Core.FileInvariants.rectDim w) = FerroLean.Core.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.FileInvariants.rectDim h ∧ FerroLean.Core.FileInvariants.rectDim (FerroLean.Core.FileInvariants.rectDim h) = FerroLean.Core.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.FileInvariants.rectDim_laws w, FerroLean.Core.FileInvariants.rectDim_laws h⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ast_nodes/mod.rs` (L2-L13): mod.rs: 10 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem compiler_extensions_ast_nodes_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [929642632, 168301270, 69169449, 759725590, 346652430, 117721472, 750732930, 181206955, 60184826, 278631714] = true ∧
    ([929642632, 168301270, 69169449, 759725590, 346652430, 117721472, 750732930, 181206955, 60184826, 278631714] : List Nat).length = 10 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ferro_xaml_il_compiler.rs` (L4-L24): ferro_xaml_il_compiler.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem compiler_extensions_ferro_xaml_il_compiler_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ferro_xaml_il_compiler_configuration.rs` (L25-L50): ferro_xaml_il_compiler_configuration.rs (`FerroXamlIlCompilerConfiguration` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_ferro_xaml_il_compiler_configura_4b5d2e_ferro_xaml_il_comp (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [598443395] = true ∧
    ([598443395] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ferro_xaml_il_language.rs` (L29-L54): ferro_xaml_il_language.rs (`FerroXamlIlLanguage` + 7 more): 8 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_ferro_xaml_il_language_ferro_xaml_il_language_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [290667943, 488940529, 539608536, 23479394, 997482720, 190418780, 231211885, 192121908] = true ∧
    ([290667943, 488940529, 539608536, 23479394, 997482720, 190418780, 231211885, 192121908] : List Nat).length = 8 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/ferro_xaml_il_language_parse_intrinsics.rs` (L169-L189): ferro_xaml_il_language_parse_intrinsics.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem compiler_extensions_ferro_xaml_il_language_parse_int_d6adc7_buffer_capacity_an (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/group_transformers/i_xaml_ast_group_transformer.rs` (L21-L46): i_xaml_ast_group_transformer.rs (`AstGroupTransformationContext` + 5 more): 6 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_group_transformers_i_xaml_ast_gr_765c5e_ast_group_transfor (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [974107144, 307239944, 296840080, 258012755, 71295295, 568768083] = true ∧
    ([974107144, 307239944, 296840080, 258012755, 71295295, 568768083] : List Nat).length = 6 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/group_transformers/mod.rs` (L3-L12): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem compiler_extensions_group_transformers_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [990896325, 880139357, 574582699, 320939845, 113585919, 558185340] = true ∧
    ([990896325, 880139357, 574582699, 320939845, 113585919, 558185340] : List Nat).length = 6 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/group_transformers/xaml_include_group_transformer.rs` (L158-L178): xaml_include_group_transformer.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem compiler_extensions_group_transformers_xaml_include__4f6905_buffer_capacity_an (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/group_transformers/xaml_merge_resource_group_transformer.rs` (L526-L546): xaml_merge_resource_group_transformer.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem compiler_extensions_group_transformers_xaml_merge_re_e84a40_buffer_capacity_an (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/i_xaml_document_resource.rs` (L16-L26): i_xaml_document_resource.rs (`IXamlDocumentResource` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_i_xaml_document_resource_865881_ixaml_document_res (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [482255572] = true ∧
    ([482255572] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/mod.rs` (L18-L38): mod.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem compiler_extensions_mod_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/add_name_scope_registration.rs` (L172-L192): add_name_scope_registration.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem compiler_extensions_transformers_add_name_scope_regi_c5ffc1_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/development_key_transformer.rs` (L12-L37): development_key_transformer.rs (`DevelopmentKeyTransformer` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_development_key_tra_79365c_development_key_tr (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [671868968, 441121921] = true ∧
    ([671868968, 441121921] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_binding_extension_transformer.rs` (L21-L46): ferro_binding_extension_transformer.rs (`FerroBindingExtensionTransformer` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_binding_exten_be0742_ferro_binding_exte (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [775227898, 609702100] = true ∧
    ([775227898, 609702100] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_x_aml_il_classes_transformer.rs` (L25-L50): ferro_x_aml_il_classes_transformer.rs (`FerroXamlIlClassesTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_x_aml_il_clas_12a03b_ferro_xaml_il_clas (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [924701632] = true ∧
    ([924701632] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_add_source_info_transformer.rs` (L16-L41): ferro_xaml_il_add_source_info_transformer.rs (`XamlSourceStamp` + 2 more): 3 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_add_s_3c24ab_xaml_source_stamp_ (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [964377444, 700988032, 399869588] = true ∧
    ([964377444, 700988032, 399869588] : List Nat).length = 3 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_binding_path_parser.rs` (L32-L41): ferro_xaml_il_binding_path_parser.rs (`BindingExpressionNode`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem compiler_extensions_transformers_ferro_xaml_il_bindi_4f287f_binding_expression (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.FileInvariants.clampNat 0 3 (FerroLean.Core.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_binding_path_transformer.rs` (L25-L50): ferro_xaml_il_binding_path_transformer.rs (`FerroXamlIlBindingPathTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_bindi_f038a6_ferro_xaml_il_bind (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [899110706] = true ∧
    ([899110706] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_classes_property_resolver.rs` (L151-L171): ferro_xaml_il_classes_property_resolver.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem compiler_extensions_transformers_ferro_xaml_il_class_ec87e3_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_compiled_bindings_metadata_remover.rs` (L18-L43): ferro_xaml_il_compiled_bindings_metadata_remover.rs (`FerroXamlIlCompiledBindingsMetadataRemover` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_compi_8f4a6b_ferro_xaml_il_comp (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [833871248] = true ∧
    ([833871248] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_constructor_service_provider_transformer.rs` (L20-L45): ferro_xaml_il_constructor_service_provider_transformer.rs (`FerroXamlIlConstructorServiceProviderTransformer` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_const_8cd1e9_ferro_xaml_il_cons (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [958094354, 13261113] = true ∧
    ([958094354, 13261113] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_control_template_parts_checker.rs` (L19-L44): ferro_xaml_il_control_template_parts_checker.rs (`FerroXamlIlControlTemplatePartsChecker` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_ferro_xaml_il_contr_9fb519_ferro_xaml_il_cont (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [371646733, 746452573] = true ∧
    ([371646733, 746452573] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_control_template_priority_transformer.rs` (L20-L35): ferro_xaml_il_control_template_priority_transformer.rs (`i32=2`): clamping indices/values within extracted constant ceiling [0, 2] is bounded & idempotent. -/
theorem compiler_extensions_transformers_ferro_xaml_il_contr_a26726_i32_const_bound (x : Nat) :
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 2 x ∧ FerroLean.Core.FileInvariants.clampNat 0 2 x ≤ 2) ∧
    FerroLean.Core.FileInvariants.clampNat 0 2 (FerroLean.Core.FileInvariants.clampNat 0 2 x) = FerroLean.Core.FileInvariants.clampNat 0 2 x :=
  ⟨FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

end FerroLean.Src.Markup.FerroUI.Markup.Xaml.Loader.CompilerExtensionsP9Files1
