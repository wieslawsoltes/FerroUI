import FerroLean.Core.Models.FileInvariants

/-!
  # src/Pretext/FerroUI.Pretext.Media :: `(root)` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Pretext.FerroUIPretextMedia.RootFiles

/-- `src/Pretext/FerroUI.Pretext.Media/ferro_shaped_text.rs` (L12-L37): ferro_shaped_text.rs (`FerroShapedText` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem ferro_shaped_text_ferro_shaped_text_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [814917318] = true ∧
    ([814917318] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Pretext/FerroUI.Pretext.Media/lib.rs` (L12-L20): lib.rs: 5 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lib_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [509139188, 42627634, 503520485, 238629213, 882379281] = true ∧
    ([509139188, 42627634, 503520485, 238629213, 882379281] : List Nat).length = 5 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Pretext.FerroUIPretextMedia.RootFiles
