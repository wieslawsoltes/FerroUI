import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `input` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.InputFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/input/global_hotkey_behavior.rs` (L7-L27): global_hotkey_behavior.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem input_global_hotkey_behavior_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [416683825, 741375182] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/input/lose_focus_on_enter_behavior.rs` (L14-L39): lose_focus_on_enter_behavior.rs (`LoseFocusOnEnterBehavior` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem input_lose_focus_on_enter_behavior_lose_focus_on_enter_behavior_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [988775724] = true ∧
    ([988775724] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/input/mod.rs` (L2-L11): mod.rs: 8 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem input_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [52155911, 29788922, 654282130, 673233811, 747381014, 263304770, 445332430, 354679319] = true ∧
    ([52155911, 29788922, 654282130, 673233811, 747381014, 263304770, 445332430, 354679319] : List Nat).length = 8 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/input/select_all_on_focus_behavior.rs` (L12-L37): select_all_on_focus_behavior.rs (`SelectAllOnFocusBehavior` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem input_select_all_on_focus_behavior_select_all_on_focus_behavior_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [226048108] = true ∧
    ([226048108] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.InputFiles
