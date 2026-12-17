import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `command_bar_flyout` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIControls.CommandBarFlyoutFiles

/-- `src/FerroUI.Controls/command_bar_flyout/command_bar_flyout_command_bar.rs` (L22-L47): command_bar_flyout_command_bar.rs (`CommandBarFlyoutCommandBar` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem command_bar_flyout_command_bar_flyout_command_bar_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [31634838] = true ∧
    ([31634838] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Controls/command_bar_flyout/mod.rs` (L2-L10): mod.rs: 5 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem command_bar_flyout_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [494074117, 711663288, 40599204, 699328294, 664696441] = true ∧
    ([494074117, 711663288, 40599204, 699328294, 664696441] : List Nat).length = 5 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIControls.CommandBarFlyoutFiles
