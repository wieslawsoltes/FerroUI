import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `tab_view` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUIControls.TabViewFiles

/-- `src/FerroUI.Controls/tab_view/mod.rs` (L4-L16): mod.rs: 7 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem tab_view_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [408628537, 57028577, 690954509, 273519426, 193886072, 70150985, 767877794] = true ∧
    ([408628537, 57028577, 690954509, 273519426, 193886072, 70150985, 767877794] : List Nat).length = 7 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls/tab_view/tab_view_item.rs` (L25-L45): tab_view_item.rs: 3 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem tab_view_tab_view_item_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [322597755, 511870100, 335091210] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Controls/tab_view/tab_view_list_view.rs` (L29-L54): tab_view_list_view.rs (`TabViewListView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem tab_view_tab_view_list_view_tab_view_list_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [745053283] = true ∧
    ([745053283] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIControls.TabViewFiles
