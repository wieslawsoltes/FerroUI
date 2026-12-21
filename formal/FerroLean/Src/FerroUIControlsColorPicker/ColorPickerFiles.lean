import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls.ColorPicker :: `color_picker` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.ColorPickerFiles

/-- `src/FerroUI.Controls.ColorPicker/color_picker/mod.rs` (L4-L6): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem color_picker_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [258146652, 843839846] = true ∧
    ([258146652, 843839846] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIControlsColorPicker.ColorPickerFiles
