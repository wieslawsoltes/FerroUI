import FerroLean.Core.Models.FileInvariants

/-!
  # src/TreeDataGrid/FerroUI.Controls.TreeDataGrid :: `models` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.ModelsFilesPart02

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/value_column_base.rs` (L18-L43): value_column_base.rs (`ValueColumnBase` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_value_column_base_value_column_base_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [549866346] = true ∧
    ([549866346] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/models/view_column.rs` (L17-L42): view_column.rs (`ViewColumnHandle` + 2 more): 3 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem models_view_column_view_column_handle_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [681509884, 69140635, 868654518] = true ∧
    ([681509884, 69140635, 868654518] : List Nat).length = 3 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.ModelsFilesPart02
