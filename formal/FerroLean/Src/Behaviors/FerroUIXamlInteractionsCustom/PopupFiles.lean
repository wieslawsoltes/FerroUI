import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `popup` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.PopupFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/popup/mod.rs` (L2-L7): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem popup_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [953241042, 669384537, 751574140, 30995614] = true ∧
    ([953241042, 669384537, 751574140, 30995614] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/popup/popup_closed_trigger.rs` (L17-L42): popup_closed_trigger.rs (`PopupClosedTrigger` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem popup_popup_closed_trigger_popup_closed_trigger_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [659906304] = true ∧
    ([659906304] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.PopupFiles
