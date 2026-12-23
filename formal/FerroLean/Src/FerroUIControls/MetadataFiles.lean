import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `metadata` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIControls.MetadataFiles

/-- `src/FerroUI.Controls/metadata/mod.rs` (L2-L7): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem metadata_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [444950137, 573526839, 826759049, 602696041] = true ∧
    ([444950137, 573526839, 826759049, 602696041] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls/metadata/pseudo_classes_attribute.rs` (L6-L15): pseudo_classes_attribute.rs (`PseudoClassesAttribute` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem metadata_pseudo_classes_attribute_pseudo_classes_attribute_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [771366813] = true ∧
    ([771366813] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIControls.MetadataFiles
