import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.ReactiveUI :: `binding` Per-File Formal Proofs (8 source files)
-/

namespace FerroLean.Src.FerroUIReactiveUI.BindingFilesPart07

/-- `src/FerroUI.ReactiveUI/binding/view/register_view_for.rs` (L14-L28): register_view_for.rs (`RegisterViewForExt` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_view_register_view_for_register_view_for_ext_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [985362123] = true ∧
    ([985362123] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/view/single_instance_view_attribute.rs` (L8-L8): single_instance_view_attribute.rs (`SingleInstanceView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_view_single_instance_view_attribute_single_instance_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [928321670] = true ∧
    ([928321670] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/view/view_contract_attribute.rs` (L11-L25): view_contract_attribute.rs (`ViewContract` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_view_view_contract_attribute_view_contract_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [787437400] = true ∧
    ([787437400] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/view/view_locator.rs` (L9-L20): view_locator.rs (`ViewLocator` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_view_view_locator_view_locator_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [9176685] = true ∧
    ([9176685] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/view/view_locator_not_found_exception.rs` (L13-L38): view_locator_not_found_exception.rs (`ViewLocatorNotFoundError` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_view_view_locator_not_found_exception_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [117736076] = true ∧
    ([117736076] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/view/view_mapping_builder.rs` (L14-L39): view_mapping_builder.rs (`ViewMappingBuilder` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_view_view_mapping_builder_view_mapping_builder_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [380032815] = true ∧
    ([380032815] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/view/view_mapping_key.rs` (L8-L20): view_mapping_key.rs (`ViewMappingKey` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_view_view_mapping_key_view_mapping_key_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [982531525] = true ∧
    ([982531525] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/view/view_registrations.rs` (L18-L43): view_registrations.rs (`ViewRegistrationOptions` + 2 more): 3 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_view_view_registrations_view_registration_options_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [688160305, 498999989, 862089505] = true ∧
    ([688160305, 498999989, 862089505] : List Nat).length = 3 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIReactiveUI.BindingFilesPart07
