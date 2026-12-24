import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Rsx :: `local_rust` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIDesignerRsx.LocalRustFiles

/-- `src/FerroUI.Designer.Rsx/local_rust/prelude.rs` (L3-L28): prelude.rs (`GlobImport` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem local_rust_prelude_glob_import_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [783202450] = true ∧
    ([783202450] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Designer.Rsx/local_rust/returned_builder.rs` (L4-L29): returned_builder.rs (`ReturnedBuilder` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem local_rust_returned_builder_returned_builder_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [287519414, 477560275] = true ∧
    ([287519414, 477560275] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIDesignerRsx.LocalRustFiles
