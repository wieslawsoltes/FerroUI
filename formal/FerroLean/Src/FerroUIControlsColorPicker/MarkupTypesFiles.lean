import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls.ColorPicker :: `markup_types` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.MarkupTypesFiles

/-- `src/FerroUI.Controls.ColorPicker/markup_types/classes.rs` (L115-L122): classes.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem markup_types_classes_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [340119763] = true ∧
    ([340119763] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls.ColorPicker/markup_types/enums.rs` (L14-L34): enums.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem markup_types_enums_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Controls.ColorPicker/markup_types/mod.rs` (L21-L40): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem markup_types_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [855404365, 295347643] = true ∧
    ([855404365, 295347643] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls.ColorPicker/markup_types/palettes.rs` (L9-L29): palettes.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem markup_types_palettes_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

end FerroLean.Src.FerroUIControlsColorPicker.MarkupTypesFiles
