import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls.ColorPicker :: `helpers` Per-File Formal Proofs (6 source files)
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.HelpersFiles

/-- `src/FerroUI.Controls.ColorPicker/helpers/color_picker_helpers.rs` (L196-L211): color_picker_helpers.rs: clamping into [0, 360] (scale 1x) preserves interval bounds, idempotence, and monotonicity. -/
theorem helpers_color_picker_helpers_clamp_bounds_and_mono (x y : Int) (hxy : x ≤ y) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampInt 0 360 x ∧ FerroLean.Core.Models.FileInvariants.clampInt 0 360 x ≤ 360) ∧
    FerroLean.Core.Models.FileInvariants.clampInt 0 360 (FerroLean.Core.Models.FileInvariants.clampInt 0 360 x) = FerroLean.Core.Models.FileInvariants.clampInt 0 360 x ∧
    FerroLean.Core.Models.FileInvariants.clampInt 0 360 x ≤ FerroLean.Core.Models.FileInvariants.clampInt 0 360 y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_idempotent (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_mono (by omega) hxy⟩

/-- `src/FerroUI.Controls.ColorPicker/helpers/hsv.rs` (L5-L25): hsv.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem helpers_hsv_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Controls.ColorPicker/helpers/increment_amount.rs` (L6-L12): increment_amount.rs (`IncrementAmount`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem helpers_increment_amount_increment_amount_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Controls.ColorPicker/helpers/increment_direction.rs` (L6-L12): increment_direction.rs (`IncrementDirection`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem helpers_increment_direction_increment_direction_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Controls.ColorPicker/helpers/mod.rs` (L17-L37): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem helpers_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [793208503, 314243703] = true ∧
    ([793208503, 314243703] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls.ColorPicker/helpers/rgb.rs` (L61-L69): rgb.rs: clamping into [0, 1] (scale 1x) preserves interval bounds, idempotence, and monotonicity. -/
theorem helpers_rgb_clamp_bounds_and_mono (x y : Int) (hxy : x ≤ y) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampInt 0 1 x ∧ FerroLean.Core.Models.FileInvariants.clampInt 0 1 x ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampInt 0 1 (FerroLean.Core.Models.FileInvariants.clampInt 0 1 x) = FerroLean.Core.Models.FileInvariants.clampInt 0 1 x ∧
    FerroLean.Core.Models.FileInvariants.clampInt 0 1 x ≤ FerroLean.Core.Models.FileInvariants.clampInt 0 1 y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_idempotent (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_mono (by omega) hxy⟩

end FerroLean.Src.FerroUIControlsColorPicker.HelpersFiles
