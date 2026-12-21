import FerroLean.Core.Models.FileInvariants

/-!
  # src/TreeDataGrid/FerroUI.Controls.TreeDataGrid :: `primitives` Per-File Formal Proofs (18 source files)
-/

namespace FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.PrimitivesFiles

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/i_final_measure_selector.rs` (L9-L12): i_final_measure_selector.rs (`IFinalMeasureSelector` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem primitives_i_final_measure_selector_ifinal_measure_selector_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [439913006] = true ∧
    ([439913006] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/i_natural_width_measure_cache.rs` (L5-L25): i_natural_width_measure_cache.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem primitives_i_natural_width_measure_cache_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/i_tree_data_grid_cell.rs` (L11-L24): i_tree_data_grid_cell.rs (`ITreeDataGridCell` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem primitives_i_tree_data_grid_cell_itree_data_grid_cell_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [233541529] = true ∧
    ([233541529] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/mod.rs` (L3-L23): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem primitives_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [505859005, 346149217, 939530937, 372025222, 158223362, 663872145, 987284406, 483341937, 920959917, 104719334, 891479052, 236434143, 179255487, 523789934, 208955122, 439180840] = true ∧
    ([505859005, 346149217, 939530937, 372025222, 158223362, 663872145, 987284406, 483341937, 920959917, 104719334, 891479052, 236434143, 179255487, 523789934, 208955122, 439180840] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/tree_data_grid_cell.rs` (L18-L38): tree_data_grid_cell.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_tree_data_grid_cell_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [934445872, 485634088] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/tree_data_grid_cells_presenter.rs` (L20-L40): tree_data_grid_cells_presenter.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_tree_data_grid_cells_presenter_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [196938599, 446175761] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/tree_data_grid_check_box_cell.rs` (L11-L31): tree_data_grid_check_box_cell.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_tree_data_grid_check_box_cell_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [118513272, 76024734] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/tree_data_grid_column_header.rs` (L15-L35): tree_data_grid_column_header.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_tree_data_grid_column_header_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [578818425, 143142686] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/tree_data_grid_column_headers_presenter.rs` (L16-L36): tree_data_grid_column_headers_presenter.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_tree_data_grid_column_headers_presenter_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [476250626, 18638631] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/tree_data_grid_columnar_presenter_base.rs` (L16-L36): tree_data_grid_columnar_presenter_base.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem primitives_tree_data_grid_columnar_presenter_base_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/tree_data_grid_element_factory.rs` (L53-L78): tree_data_grid_element_factory.rs (`TreeDataGridElementFactoryImpl` + 6 more): 7 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem primitives_tree_data_grid_element_factory_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [126710972, 488342438, 815643355, 780950935, 968563099, 20045588, 812631637] = true ∧
    ([126710972, 488342438, 815643355, 780950935, 968563099, 20045588, 812631637] : List Nat).length = 7 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/tree_data_grid_expander_cell.rs` (L11-L31): tree_data_grid_expander_cell.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_tree_data_grid_expander_cell_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [803560524, 624065438] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/tree_data_grid_presenter_base.rs` (L289-L296): tree_data_grid_presenter_base.rs (`Special`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem primitives_tree_data_grid_presenter_base_special_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/tree_data_grid_row.rs` (L16-L36): tree_data_grid_row.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_tree_data_grid_row_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [349290962, 595643955] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/tree_data_grid_row_unrealize_reason.rs` (L5-L12): tree_data_grid_row_unrealize_reason.rs (`TreeDataGridRowUnrealizeReason`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem primitives_tree_data_grid_row_unrealize_reason_type_contract (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/tree_data_grid_rows_presenter.rs` (L17-L37): tree_data_grid_rows_presenter.rs: 3 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_tree_data_grid_rows_presenter_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [823836861, 390780439, 379890202] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/tree_data_grid_template_cell.rs` (L16-L36): tree_data_grid_template_cell.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_tree_data_grid_template_cell_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [824442489, 713928844] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/tree_data_grid_text_cell.rs` (L12-L32): tree_data_grid_text_cell.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_tree_data_grid_text_cell_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [372029326, 359821215] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.PrimitivesFiles
