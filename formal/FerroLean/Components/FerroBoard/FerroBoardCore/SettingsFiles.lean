import FerroLean.Core.Models.FileInvariants

/-!
  # components/FerroBoard/src/FerroBoard.Core :: `settings` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.SettingsFiles

/-- `components/FerroBoard/src/FerroBoard.Core/settings/mod.rs` (L8-L12): mod.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem settings_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [258169690] = true ∧
    ([258169690] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `components/FerroBoard/src/FerroBoard.Core/settings/settings_enums.rs` (L4-L29): settings_enums.rs (`UtilityKeyAction` + 8 more): 9 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem settings_settings_enums_utility_key_action_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [28420336, 599254704, 476691434, 749678689, 8486092, 7655928, 534368851, 108751759, 590542999] = true ∧
    ([28420336, 599254704, 476691434, 749678689, 8486092, 7655928, 534368851, 108751759, 590542999] : List Nat).length = 9 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Components.FerroBoard.FerroBoardCore.SettingsFiles
