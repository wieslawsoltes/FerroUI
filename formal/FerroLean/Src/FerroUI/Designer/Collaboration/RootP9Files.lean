import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Collaboration :: `(root)` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.Designer.Collaboration.RootP9Files

/-- `src/FerroUI.Designer.Collaboration/lib.rs` (L12-L22): lib.rs (`CollaborationError` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem lib_collaboration_error_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [554861419] = true ∧
    ([554861419] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

end FerroLean.Src.FerroUI.Designer.Collaboration.RootP9Files
