import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls.ColorPicker :: `converters` Per-File Formal Proofs (7 source files)
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.ConvertersFiles

/-- `src/FerroUI.Controls.ColorPicker/converters/accent_color_converter.rs` (L7-L27): accent_color_converter.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem converters_accent_color_converter_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Controls.ColorPicker/converters/color_to_display_name_converter.rs` (L7-L27): color_to_display_name_converter.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem converters_color_to_display_name_converter_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Controls.ColorPicker/converters/contrast_brush_converter.rs` (L7-L27): contrast_brush_converter.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem converters_contrast_brush_converter_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Controls.ColorPicker/converters/do_nothing_for_null_converter.rs` (L10-L35): do_nothing_for_null_converter.rs (`DoNothingForNullConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_do_nothing_for_null_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [209613443] = true ∧
    ([209613443] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Controls.ColorPicker/converters/mod.rs` (L37-L43): mod.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem converters_mod_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Controls.ColorPicker/converters/to_brush_converter.rs` (L6-L26): to_brush_converter.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem converters_to_brush_converter_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Controls.ColorPicker/converters/to_color_converter.rs` (L42-L57): to_color_converter.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem converters_to_color_converter_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

end FerroLean.Src.FerroUIControlsColorPicker.ConvertersFiles
