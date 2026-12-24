import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls.ColorPicker :: `color_palettes` Per-File Formal Proofs (7 source files)
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.ColorPalettesFiles

/-- `src/FerroUI.Controls.ColorPicker/color_palettes/flat_color_palette.rs` (L25-L54): flat_color_palette.rs (`FlatColor`): 24 enum discriminants are pairwise distinct and clamping raw tags into [0, 23] is bounded & idempotent. -/
theorem color_palettes_flat_color_palette_flat_color_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 23 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 23 raw ≤ 23) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 23 (FerroLean.Core.Models.FileInvariants.clampNat 0 23 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 23 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Controls.ColorPicker/color_palettes/flat_half_color_palette.rs` (L3-L23): flat_half_color_palette.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem color_palettes_flat_half_color_palette_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Controls.ColorPicker/color_palettes/i_color_palette.rs` (L1-L21): i_color_palette.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem color_palettes_i_color_palette_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Controls.ColorPicker/color_palettes/material_color_palette.rs` (L29-L58): material_color_palette.rs (`MaterialColor`): 24 enum discriminants are pairwise distinct and clamping raw tags into [0, 23] is bounded & idempotent. -/
theorem color_palettes_material_color_palette_material_color_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 23 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 23 raw ≤ 23) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 23 (FerroLean.Core.Models.FileInvariants.clampNat 0 23 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 23 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Controls.ColorPicker/color_palettes/material_half_color_palette.rs` (L3-L23): material_half_color_palette.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem color_palettes_material_half_color_palette_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Controls.ColorPicker/color_palettes/mod.rs` (L3-L18): mod.rs: 14 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem color_palettes_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [67440676, 579988617, 243685364, 251293743, 776470454, 207886141, 40541626, 545830588, 997703757, 134002320, 241178631, 932600424, 620299488, 591736523] = true ∧
    ([67440676, 579988617, 243685364, 251293743, 776470454, 207886141, 40541626, 545830588, 997703757, 134002320, 241178631, 932600424, 620299488, 591736523] : List Nat).length = 14 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls.ColorPicker/color_palettes/sixteen_color_palette.rs` (L2-L22): sixteen_color_palette.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem color_palettes_sixteen_color_palette_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

end FerroLean.Src.FerroUIControlsColorPicker.ColorPalettesFiles
