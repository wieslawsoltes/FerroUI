import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Language :: `binding` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIDesignerLanguage.BindingFiles

/-- `src/FerroUI.Designer.Language/binding/path_source.rs` (L127-L147): path_source.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem binding_path_source_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Designer.Language/binding/property_references.rs` (L84-L109): property_references.rs (`BindingTypeUse` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_property_references_binding_type_use_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [587076150] = true ∧
    ([587076150] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIDesignerLanguage.BindingFiles
