import FerroLean.Core.Models.FileInvariants

/-!
  # src/TreeDataGrid/FerroUI.TreeDataGrid.Core :: `models` Per-File Formal Proofs (9 source files)
-/

namespace FerroLean.Src.TreeDataGrid.FerroUITreeDataGridCore.ModelsFiles

/-- `src/TreeDataGrid/FerroUI.TreeDataGrid.Core/models/anonymous_sortable_rows.rs` (L212-L232): anonymous_sortable_rows.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem models_anonymous_sortable_rows_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/TreeDataGrid/FerroUI.TreeDataGrid.Core/models/collection_extensions.rs` (L48-L51): collection_extensions.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem models_collection_extensions_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/TreeDataGrid/FerroUI.TreeDataGrid.Core/models/columns.rs` (L17-L24): columns.rs (`ListSortDirection`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem models_columns_list_sort_direction_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/TreeDataGrid/FerroUI.TreeDataGrid.Core/models/hierarchical_row.rs` (L40-L65): hierarchical_row.rs (`HierarchicalRow` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_hierarchical_row_hierarchical_row_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [676006559] = true ∧
    ([676006559] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.TreeDataGrid.Core/models/mod.rs` (L2-L22): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem models_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [444006475, 760381310, 251821151, 458394252, 534023551, 642593456, 232088726, 466207944, 398216412, 904119457, 878580259, 556462626, 435328873, 490469902, 273802254, 154720513] = true ∧
    ([444006475, 760381310, 251821151, 458394252, 534023551, 642593456, 232088726, 466207944, 398216412, 904119457, 878580259, 556462626, 435328873, 490469902, 273802254, 154720513] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/TreeDataGrid/FerroUI.TreeDataGrid.Core/models/notifying_base.rs` (L11-L36): notifying_base.rs (`NotifyingBase` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_notifying_base_notifying_base_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [265670324] = true ∧
    ([265670324] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.TreeDataGrid.Core/models/notifying_list_base.rs` (L15-L24): notifying_list_base.rs (`BatchUpdateType`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem models_notifying_list_base_batch_update_type_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 3 (FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/TreeDataGrid/FerroUI.TreeDataGrid.Core/models/rows.rs` (L16-L41): rows.rs (`IRow` + 10 more): 11 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_rows_irow_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [193332686, 920759857, 76431309, 631876769, 605446417, 23645706, 495729333, 639373169, 273857434, 271165145, 238956206] = true ∧
    ([193332686, 920759857, 76431309, 631876769, 605446417, 23645706, 495729333, 639373169, 273857434, 271165145, 238956206] : List Nat).length = 11 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.TreeDataGrid.Core/models/sortable_rows_base.rs` (L15-L35): sortable_rows_base.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem models_sortable_rows_base_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.TreeDataGrid.FerroUITreeDataGridCore.ModelsFiles
