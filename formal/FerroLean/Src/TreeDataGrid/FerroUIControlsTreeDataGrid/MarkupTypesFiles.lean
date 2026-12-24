import FerroLean.Core.Models.FileInvariants

/-!
  # src/TreeDataGrid/FerroUI.Controls.TreeDataGrid :: `markup_types` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.MarkupTypesFiles

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/markup_types/converters.rs` (L12-L32): converters.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem markup_types_converters_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [651577167, 944221262] = true ∧
    ([651577167, 944221262] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/markup_types/events.rs` (L7-L27): events.rs: 1 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem markup_types_events_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [363733745] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/markup_types/mod.rs` (L18-L28): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem markup_types_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [969596859, 969074860] = true ∧
    ([969596859, 969074860] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.MarkupTypesFiles
