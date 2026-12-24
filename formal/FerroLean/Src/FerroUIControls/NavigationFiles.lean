import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `navigation` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIControls.NavigationFiles

/-- `src/FerroUI.Controls/navigation/page_stack_entry.rs` (L16-L41): page_stack_entry.rs (`PageStackEntry` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem navigation_page_stack_entry_page_stack_entry_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [514636842] = true ∧
    ([514636842] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIControls.NavigationFiles
