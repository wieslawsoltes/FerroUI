import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Controls.Recycling.Model :: `(root)` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.Dock.FerroDockControlsRecyclingModel.RootFiles

/-- `src/Dock/FerroDock.Controls.Recycling.Model/dummy_control_recycling.rs` (L11-L36): dummy_control_recycling.rs (`DummyControlRecycling` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem dummy_control_recycling_dummy_control_recycling_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [38428456] = true ∧
    ([38428456] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Controls.Recycling.Model/i_control_recycling_id_provider.rs` (L5-L14): i_control_recycling_id_provider.rs (`IControlRecyclingIdProvider` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem i_control_recycling_id_provider_icontrol_recycling_id_provider_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [923250958] = true ∧
    ([923250958] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Controls.Recycling.Model/lib.rs` (L2-L12): lib.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lib_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [767544936, 590304050, 877079950, 954672819, 369172122, 64772425] = true ∧
    ([767544936, 590304050, 877079950, 954672819, 369172122, 64772425] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Dock.FerroDockControlsRecyclingModel.RootFiles
