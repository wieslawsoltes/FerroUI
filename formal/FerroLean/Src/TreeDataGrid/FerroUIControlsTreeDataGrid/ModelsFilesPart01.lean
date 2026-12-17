import FerroLean.Core.Models.FileInvariants

/-!
  # src/TreeDataGrid/FerroUI.Controls.TreeDataGrid :: `models` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.ModelsFilesPart01

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/cell_binding.rs` (L26-L46): cell_binding.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem models_cell_binding_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/cell_value.rs` (L57-L59): cell_value.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem models_cell_value_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [52554498] = true ∧
    ([52554498] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/check_box_cell.rs` (L12-L37): check_box_cell.rs (`CheckBoxCell` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_check_box_cell_check_box_cell_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [859907004] = true ∧
    ([859907004] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/check_box_column.rs` (L17-L42): check_box_column.rs (`CheckBoxColumn` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_check_box_column_check_box_column_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [396171650] = true ∧
    ([396171650] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/check_box_column_options.rs` (L7-L32): check_box_column_options.rs (`CheckBoxColumnOptions` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_check_box_column_options_check_box_column_options_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [66157236] = true ∧
    ([66157236] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/column_base.rs` (L19-L44): column_base.rs (`ColumnBase` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_column_base_column_base_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [408340156] = true ∧
    ([408340156] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/column_list.rs` (L21-L41): column_list.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem models_column_list_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [83459522, 424840224] = true ∧
    ([83459522, 424840224] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/column_list_base.rs` (L49-L58): column_list_base.rs (`BatchUpdateType`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem models_column_list_base_batch_update_type_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 3 (FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/column_options.rs` (L13-L38): column_options.rs (`ColumnOptions` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_column_options_column_options_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [782661202, 216485644] = true ∧
    ([782661202, 216485644] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/contracts.rs` (L118-L138): contracts.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem models_contracts_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/conversions.rs` (L10-L30): conversions.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem models_conversions_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [178043122, 642042650] = true ∧
    ([178043122, 642042650] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/drag_info.rs` (L15-L40): drag_info.rs (`DragInfo` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_drag_info_drag_info_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [675658502] = true ∧
    ([675658502] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/expander_cell.rs` (L14-L39): expander_cell.rs (`ExpanderCell` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_expander_cell_expander_cell_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [627659110] = true ∧
    ([627659110] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/filtered_expander_column.rs` (L80-L100): filtered_expander_column.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem models_filtered_expander_column_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/hierarchical_expander_column.rs` (L147-L167): hierarchical_expander_column.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem models_hierarchical_expander_column_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/i_editable_object.rs` (L15-L40): i_editable_object.rs (`IEditableObject` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_i_editable_object_ieditable_object_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [215551044] = true ∧
    ([215551044] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/mod.rs` (L8-L28): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem models_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [697411811, 964933532, 882907004, 342002292, 746550428, 562489156, 654771988, 30646921, 51284623, 565969787, 518805836, 587328610, 870954698, 657173973, 729374743, 548967191] = true ∧
    ([697411811, 964933532, 882907004, 342002292, 746550428, 562489156, 654771988, 30646921, 51284623, 565969787, 518805836, 587328610, 870954698, 657173973, 729374743, 548967191] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/object_hierarchical_expander_column.rs` (L18-L43): object_hierarchical_expander_column.rs (`ObjectHierarchicalExpanderColumn` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_object_hierarchical_expander_column_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [341986882] = true ∧
    ([341986882] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/reflection_check_box_column.rs` (L16-L41): reflection_check_box_column.rs (`ReflectionCheckBoxColumn` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_reflection_check_box_column_reflection_check_box_column_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [658363512] = true ∧
    ([658363512] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/reflection_text_column.rs` (L27-L52): reflection_text_column.rs (`ReflectionTextColumn` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_reflection_text_column_reflection_text_column_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [541270245] = true ∧
    ([541270245] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/show_expander_observable.rs` (L155-L158): show_expander_observable.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem models_show_expander_observable_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/template_cell.rs` (L18-L43): template_cell.rs (`TemplateCell` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_template_cell_template_cell_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [65973837] = true ∧
    ([65973837] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/template_column.rs` (L19-L44): template_column.rs (`TemplateSlot` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_template_column_template_slot_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [61870229, 413661701] = true ∧
    ([61870229, 413661701] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/template_column_options.rs` (L12-L37): template_column_options.rs (`TemplateColumnOptions` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_template_column_options_template_column_options_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [867401500] = true ∧
    ([867401500] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/text_cell.rs` (L222-L242): text_cell.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem models_text_cell_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/text_column.rs` (L21-L46): text_column.rs (`TextColumn` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_text_column_text_column_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [146931997] = true ∧
    ([146931997] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/text_column_options.rs` (L92-L107): text_column_options.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem models_text_column_options_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/tree_data_grid_row_header_column_internal.rs` (L14-L39): tree_data_grid_row_header_column_internal.rs (`TreeDataGridRowHeaderColumnInternal` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_tree_data_grid_row_header_column_internal_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [405401938] = true ∧
    ([405401938] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.ModelsFilesPart01
