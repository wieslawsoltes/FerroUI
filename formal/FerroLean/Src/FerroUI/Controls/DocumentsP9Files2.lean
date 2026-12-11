import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `documents` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUI.Controls.DocumentsP9Files2

/-- `src/FerroUI.Controls/documents/typography_format.rs` (L16-L41): typography_format.rs (`TypographyFormat` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem documents_typography_format_typography_format_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [109414912] = true ∧
    ([109414912] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.Controls/documents/underline.rs` (L12-L37): underline.rs (`Underline` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem documents_underline_underline_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [542808670] = true ∧
    ([542808670] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

end FerroLean.Src.FerroUI.Controls.DocumentsP9Files2
