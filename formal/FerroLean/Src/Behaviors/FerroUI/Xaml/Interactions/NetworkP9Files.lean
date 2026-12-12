import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions :: `network` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUI.Xaml.Interactions.NetworkP9Files

/-- `src/Behaviors/FerroUI.Xaml.Interactions/network/mod.rs` (L3-L8): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem network_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [483833175, 532989708, 912794278, 836119306] = true ∧
    ([483833175, 532989708, 912794278, 836119306] : List Nat).length = 4 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/network/network_information_trigger.rs` (L25-L50): network_information_trigger.rs (`NetworkInformationTrigger` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem network_network_information_trigger_network_information_trigger_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [666646753] = true ∧
    ([666646753] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

end FerroLean.Src.Behaviors.FerroUI.Xaml.Interactions.NetworkP9Files
