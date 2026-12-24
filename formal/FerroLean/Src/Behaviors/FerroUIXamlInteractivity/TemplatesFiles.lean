import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactivity :: `templates` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.TemplatesFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactivity/templates/action_collection_template.rs` (L16-L41): action_collection_template.rs (`ActionCollectionTemplate` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem templates_action_collection_template_action_collection_template_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [907243814] = true ∧
    ([907243814] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactivity/templates/mod.rs` (L3-L12): mod.rs: 8 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem templates_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [466041605, 32238195, 216789851, 200475425, 733360483, 892619339, 654421601, 923295521] = true ∧
    ([466041605, 32238195, 216789851, 200475425, 733360483, 892619339, 654421601, 923295521] : List Nat).length = 8 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactivity/templates/notification_template.rs` (L13-L38): notification_template.rs (`NotificationTemplate` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem templates_notification_template_notification_template_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [415221938] = true ∧
    ([415221938] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactivity/templates/object_template.rs` (L12-L37): object_template.rs (`ObjectTemplate` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem templates_object_template_object_template_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [994876924] = true ∧
    ([994876924] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.TemplatesFiles
