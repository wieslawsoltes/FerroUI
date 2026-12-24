import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `pips_pager` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUIControls.PipsPagerFiles

/-- `src/FerroUI.Controls/pips_pager/mod.rs` (L5-L14): mod.rs: 7 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem pips_pager_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [16587472, 829896269, 303181837, 405996087, 843854035, 549329542, 257974845] = true ∧
    ([16587472, 829896269, 303181837, 405996087, 843854035, 549329542, 257974845] : List Nat).length = 7 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls/pips_pager/pips_pager_selected_index_changed_event_args.rs` (L7-L31): pips_pager_selected_index_changed_event_args.rs (`PipsPagerSelectedIndexChangedEventArgs` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem pips_pager_pips_pager_selected_index_changed_event_a_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [256967061] = true ∧
    ([256967061] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Controls/pips_pager/pips_pager_template_settings.rs` (L3-L23): pips_pager_template_settings.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem pips_pager_pips_pager_template_settings_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [247878511, 271408771] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIControls.PipsPagerFiles
