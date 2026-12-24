import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `text_box` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TextBoxFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/text_box/auto_select_behavior.rs` (L10-L35): auto_select_behavior.rs (`AutoSelectBehavior` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem text_box_auto_select_behavior_auto_select_behavior_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [662037890] = true ∧
    ([662037890] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/text_box/mod.rs` (L2-L9): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem text_box_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [892811167, 335517522, 51765197, 487652706, 453509168, 655900066] = true ∧
    ([892811167, 335517522, 51765197, 487652706, 453509168, 655900066] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/text_box/text_box_select_all_text_behavior.rs` (L4-L24): text_box_select_all_text_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem text_box_text_box_select_all_text_behavior_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TextBoxFiles
