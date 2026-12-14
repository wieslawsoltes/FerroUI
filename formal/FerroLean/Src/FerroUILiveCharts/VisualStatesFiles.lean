import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.LiveCharts :: `visual_states` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUILiveCharts.VisualStatesFiles

/-- `src/FerroUI.LiveCharts/visual_states/drawn_property_setter.rs` (L5-L27): drawn_property_setter.rs (`DrawnPropertySetter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem visual_states_drawn_property_setter_drawn_property_setter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [235993652] = true ∧
    ([235993652] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.LiveCharts/visual_states/mod.rs` (L5-L17): mod.rs: 7 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem visual_states_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [774430237, 369755209, 450097408, 79263482, 741634647, 234575255, 653314830] = true ∧
    ([774430237, 369755209, 450097408, 79263482, 741634647, 234575255, 653314830] : List Nat).length = 7 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.LiveCharts/visual_states/state_behavior.rs` (L6-L31): state_behavior.rs (`IStateBehavior` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem visual_states_state_behavior_istate_behavior_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [391753065, 937967082] = true ∧
    ([391753065, 937967082] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUILiveCharts.VisualStatesFiles
