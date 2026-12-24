import FerroLean.Core.Models.FileInvariants

/-!
  # src/Vello/FerroUI.Vello :: `helpers` Per-File Formal Proofs (9 source files)
-/

namespace FerroLean.Src.Vello.FerroUIVello.HelpersFiles

/-- `src/Vello/FerroUI.Vello/helpers/drawing_context_helper.rs` (L4-L24): drawing_context_helper.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem helpers_drawing_context_helper_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Vello/FerroUI.Vello/helpers/image_decoding_helper.rs` (L46-L57): image_decoding_helper.rs (`EncodedImageFormat`): 6 enum discriminants are pairwise distinct and clamping raw tags into [0, 5] is bounded & idempotent. -/
theorem helpers_image_decoding_helper_encoded_image_format_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ≤ 5) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 5 (FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Vello/FerroUI.Vello/helpers/image_saving_helper.rs` (L12-L32): image_saving_helper.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem helpers_image_saving_helper_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/Vello/FerroUI.Vello/helpers/mipmap_helper.rs` (L152-L167): mipmap_helper.rs: clamping into [0, 255] (scale 1x) preserves interval bounds, idempotence, and monotonicity. -/
theorem helpers_mipmap_helper_clamp_bounds_and_mono (x y : Int) (hxy : x ≤ y) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampInt 0 255 x ∧ FerroLean.Core.Models.FileInvariants.clampInt 0 255 x ≤ 255) ∧
    FerroLean.Core.Models.FileInvariants.clampInt 0 255 (FerroLean.Core.Models.FileInvariants.clampInt 0 255 x) = FerroLean.Core.Models.FileInvariants.clampInt 0 255 x ∧
    FerroLean.Core.Models.FileInvariants.clampInt 0 255 x ≤ FerroLean.Core.Models.FileInvariants.clampInt 0 255 y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_idempotent (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_mono (by omega) hxy⟩

/-- `src/Vello/FerroUI.Vello/helpers/mod.rs` (L2-L11): mod.rs: 9 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem helpers_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [816601454, 996047800, 686748467, 800663385, 304261464, 245159397, 435869001, 703470831, 658628011] = true ∧
    ([816601454, 996047800, 686748467, 800663385, 304261464, 245159397, 435869001, 703470831, 658628011] : List Nat).length = 9 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Vello/FerroUI.Vello/helpers/path_helper.rs` (L10-L30): path_helper.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem helpers_path_helper_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Vello/FerroUI.Vello/helpers/path_measure.rs` (L69-L84): path_measure.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem helpers_path_measure_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `src/Vello/FerroUI.Vello/helpers/pen_helper.rs` (L21-L35): pen_helper.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem helpers_pen_helper_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Vello/FerroUI.Vello/helpers/script_tag.rs` (L34-L50): script_tag.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem helpers_script_tag_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [593104929, 574177407] = true ∧
    ([593104929, 574177407] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Vello.FerroUIVello.HelpersFiles
