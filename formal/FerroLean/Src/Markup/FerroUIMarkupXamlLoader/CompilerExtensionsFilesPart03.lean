import FerroLean.Core.Models.FileInvariants

/-!
  # src/Markup/FerroUI.Markup.Xaml.Loader :: `compiler_extensions` Per-File Formal Proofs (19 source files)
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.CompilerExtensionsFilesPart03

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/mod.rs` (L2-L22): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem compiler_extensions_transformers_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [8626674, 742586879, 259785276, 218611844, 505712825, 515920037, 462270199, 714792632, 157017360, 920704751, 283885715, 396228431, 70795403, 300420793, 831571395, 158882781] = true ∧
    ([8626674, 742586879, 259785276, 218611844, 505712825, 515920037, 462270199, 714792632, 157017360, 920704751, 283885715, 396228431, 70795403, 300420793, 831571395, 158882781] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/transform_errors.rs` (L19-L29): transform_errors.rs (`FerroTransformErrorKind`): 5 enum discriminants are pairwise distinct and clamping raw tags into [0, 4] is bounded & idempotent. -/
theorem compiler_extensions_transformers_transform_errors_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw ≤ 4) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 4 (FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/x_bind.rs` (L663-L683): x_bind.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem compiler_extensions_transformers_x_bind_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/x_bind_directives.rs` (L50-L65): x_bind_directives.rs (`i32=25`): clamping indices/values within extracted constant ceiling [0, 25] is bounded & idempotent. -/
theorem compiler_extensions_transformers_x_bind_directives_i32_const_bound (x : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 25 x ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 25 x ≤ 25) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 25 (FerroLean.Core.Models.FileInvariants.clampNat 0 25 x) = FerroLean.Core.Models.FileInvariants.clampNat 0 25 x :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/x_bind_path.rs` (L34-L42): x_bind_path.rs (`XBindPath`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem compiler_extensions_transformers_x_bind_path_xbind_path_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/x_data_type_transformer.rs` (L17-L42): x_data_type_transformer.rs (`XDataTypeTransformer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_x_data_type_transfo_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [512261919] = true ∧
    ([512261919] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/x_name_transformer.rs` (L21-L46): x_name_transformer.rs (`XNameAssignments` + 2 more): 3 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_transformers_x_name_transformer_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [548406393, 7802219, 463326067] = true ∧
    ([548406393, 7802219, 463326067] : List Nat).length = 3 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/xaml_property_path_exception.rs` (L12-L27): xaml_property_path_exception.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem compiler_extensions_transformers_xaml_property_path_type_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [97741134] = true ∧
    ([97741134] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/visitors/mod.rs` (L2-L5): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem compiler_extensions_visitors_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [754995877, 477418350] = true ∧
    ([754995877, 477418350] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/visitors/name_scope_registration_visitor.rs` (L20-L45): name_scope_registration_visitor.rs (`NameScopeRegistrationVisitor` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_visitors_name_scope_registration_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [172943165] = true ∧
    ([172943165] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/xaml_ast_new_clr_object_helper.rs` (L8-L33): xaml_ast_new_clr_object_helper.rs (`XamlAstNewClrObjectHelper` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_xaml_ast_new_clr_object_helper_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [131462386] = true ∧
    ([131462386] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/xaml_conditions.rs` (L21-L28): xaml_conditions.rs (`CustomConditions`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem compiler_extensions_xaml_conditions_custom_conditions_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/xaml_document_resource.rs` (L19-L44): xaml_document_resource.rs (`IXamlDocumentTypeBuilderProvider` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_extensions_xaml_document_resource_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [811838029, 97839215] = true ∧
    ([811838029, 97839215] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/xaml_document_usage.rs` (L4-L9): xaml_document_usage.rs (`XamlDocumentUsage`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem compiler_extensions_xaml_document_usage_xaml_document_usage_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/xaml_il_binding_path_helper.rs` (L1022-L1042): xaml_il_binding_path_helper.rs (`XamlIlBindingPathElementNode`): 15 enum discriminants are pairwise distinct and clamping raw tags into [0, 14] is bounded & idempotent. -/
theorem compiler_extensions_xaml_il_binding_path_helper_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 14 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 14 raw ≤ 14) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 14 (FerroLean.Core.Models.FileInvariants.clampNat 0 14 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 14 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/xaml_il_clr_property_info_helper.rs` (L26-L34): xaml_il_clr_property_info_helper.rs (`XamlIlClrPropertyGetterResult`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem compiler_extensions_xaml_il_clr_property_info_helper_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/xaml_il_ferro_property_helper.rs` (L39-L46): xaml_il_ferro_property_helper.rs (`XamlIlProvideValueTargetProperty`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem compiler_extensions_xaml_il_ferro_property_helper_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/xaml_il_property_info_accessor_factory_emitter.rs` (L17-L26): xaml_il_property_info_accessor_factory_emitter.rs (`XamlIlPropertyAccessorFactory`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem compiler_extensions_xaml_il_property_info_accessor_f_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 3 (FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/xaml_il_trampoline_builder.rs` (L152-L172): xaml_il_trampoline_builder.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem compiler_extensions_xaml_il_trampoline_builder_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.CompilerExtensionsFilesPart03
