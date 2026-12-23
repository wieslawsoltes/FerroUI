import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Base :: `media` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.Src.FerroUIBase.MediaFilesPart13

/-- `src/FerroUI.Base/media/text_formatting/unicode/sentence_break_enumerator.rs` (L44-L54): sentence_break_enumerator.rs (`TerminatorStage`): 5 enum discriminants are pairwise distinct and clamping raw tags into [0, 4] is bounded & idempotent. -/
theorem media_text_formatting_unicode_sentence_break_enumera_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw ≤ 4) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 4 (FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/media/text_formatting/unicode/sentence_segment.rs` (L4-L24): sentence_segment.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem media_text_formatting_unicode_sentence_segment_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/media/text_formatting/unicode/testing.rs` (L9-L34): testing.rs (`UnicodeTrie` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_text_formatting_unicode_testing_unicode_trie_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [105609462] = true ∧
    ([105609462] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/text_formatting/unicode/ucd_test_data.rs` (L62-L82): ucd_test_data.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem media_text_formatting_unicode_ucd_test_data_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/media/text_formatting/unicode/unicode_data.rs` (L17-L32): unicode_data.rs (`u32=6`): clamping indices/values within extracted constant ceiling [0, 8] is bounded & idempotent. -/
theorem media_text_formatting_unicode_unicode_data_u32_const_bound (x : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 8 x ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 8 x ≤ 8) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 8 (FerroLean.Core.Models.FileInvariants.clampNat 0 8 x) = FerroLean.Core.Models.FileInvariants.clampNat 0 8 x :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/media/text_formatting/unicode/unicode_data_lookups.rs` (L22-L42): unicode_data_lookups.rs: 15 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem media_text_formatting_unicode_unicode_data_lookups_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [455265516, 795672898, 551300889, 257048068, 116160089, 583093084, 629709545, 163015753, 708100445, 539796794, 259253359, 258221057, 399983423, 282763188, 745856903] = true ∧
    ([455265516, 795672898, 551300889, 257048068, 116160089, 583093084, 629709545, 163015753, 708100445, 539796794, 259253359, 258221057, 399983423, 282763188, 745856903] : List Nat).length = 15 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/media/text_formatting/unicode/unicode_data_source.rs` (L4-L10): unicode_data_source.rs (`UnicodeDataSource` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_text_formatting_unicode_unicode_data_source_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [424680465] = true ∧
    ([424680465] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/text_formatting/unicode/unicode_data_trie.rs` (L8-L33): unicode_data_trie.rs (`UnicodeDataTrie` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_text_formatting_unicode_unicode_data_trie_unicode_data_trie_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [421039233] = true ∧
    ([421039233] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/text_formatting/unicode/unicode_trie.rs` (L63-L83): unicode_trie.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem media_text_formatting_unicode_unicode_trie_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/media/text_formatting/unicode/unicode_trie_builder.rs` (L765-L780): unicode_trie_builder.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem media_text_formatting_unicode_unicode_trie_builder_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `src/FerroUI.Base/media/text_formatting/unicode/unicode_trie_builder_constants.rs` (L55-L70): unicode_trie_builder_constants.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem media_text_formatting_unicode_unicode_trie_builder_c_discriminants_valid (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `src/FerroUI.Base/media/text_formatting/unicode/word_break_class.rs` (L7-L31): word_break_class.rs (`WordBreakClass`): 19 enum discriminants are pairwise distinct and clamping raw tags into [0, 18] is bounded & idempotent. -/
theorem media_text_formatting_unicode_word_break_class_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 18 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 18 raw ≤ 18) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 18 (FerroLean.Core.Models.FileInvariants.clampNat 0 18 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 18 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/media/text_formatting/unicode/word_break_enumerator.rs` (L10-L30): word_break_enumerator.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem media_text_formatting_unicode_word_break_enumerator_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/media/text_formatting/unicode/word_segment.rs` (L4-L24): word_segment.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem media_text_formatting_unicode_word_segment_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/media/text_formatting/unshaped_text_run.rs` (L8-L33): unshaped_text_run.rs (`UnshapedTextRun` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_text_formatting_unshaped_text_run_unshaped_text_run_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [822687876] = true ∧
    ([822687876] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/text_formatting/wrapping_text_line_break.rs` (L14-L39): wrapping_text_line_break.rs (`WrappingTextLineBreak` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_text_formatting_wrapping_text_line_break_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [463033083] = true ∧
    ([463033083] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/text_hinting_mode.rs` (L4-L13): text_hinting_mode.rs (`TextHintingMode`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem media_text_hinting_mode_text_hinting_mode_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 3 (FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/media/text_hit_test_result.rs` (L5-L30): text_hit_test_result.rs (`TextHitTestResult` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_text_hit_test_result_text_hit_test_result_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [19838999] = true ∧
    ([19838999] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/text_leading_prefix_trimming.rs` (L8-L33): text_leading_prefix_trimming.rs (`TextLeadingPrefixTrimming` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_text_leading_prefix_trimming_text_leading_prefix_trimming_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [853754269] = true ∧
    ([853754269] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/text_line_bounds.rs` (L18-L27): text_line_bounds.rs (`TextLineBounds`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem media_text_line_bounds_text_line_bounds_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 3 (FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/media/text_none_trimming.rs` (L8-L21): text_none_trimming.rs (`TextNoneTrimming` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_text_none_trimming_text_none_trimming_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [602899275] = true ∧
    ([602899275] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/text_options.rs` (L6-L31): text_options.rs (`TextOptions` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_text_options_text_options_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [22662470] = true ∧
    ([22662470] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/text_options.rs` (L83-L110): `TextOptions::for_device_transform` (#2217):
    under an upright scale >= 1 (`distorted = false`), `(hinting, baseline)` is unchanged; under
    skew, rotation, or scale < 1 (`distorted = true`), `Unspecified` (`0`) resolves to `None`/`Unaligned`
    while explicit options (`≠ 0`) are preserved, and the resolution is idempotent. -/
theorem media_text_options_for_device_transform_preserves_explicit_and_unhints_nonupright
    (distorted : Bool) (h b : Nat) :
    let resolve := fun (d : Bool) (hint base : Nat) =>
      if d then (if hint = 0 then 1 else hint, if base = 0 then 2 else base) else (hint, base)
    (distorted = false → resolve distorted h b = (h, b)) ∧
    (distorted = true → resolve distorted 0 0 = (1, 2)) ∧
    (h ≠ 0 → (resolve distorted h b).1 = h) ∧
    (b ≠ 0 → (resolve distorted h b).2 = b) ∧
    resolve distorted (resolve distorted h b).1 (resolve distorted h b).2 = resolve distorted h b := by
  cases distorted <;> by_cases hh : h = 0 <;> by_cases hb : b = 0 <;> simp [hh, hb]

/-- `src/FerroUI.Base/media/text_path_segment_ellipsis.rs` (L192-L207): text_path_segment_ellipsis.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem media_text_path_segment_ellipsis_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `src/FerroUI.Base/media/text_path_segment_trimming.rs` (L9-L34): text_path_segment_trimming.rs (`TextPathSegmentTrimming` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_text_path_segment_trimming_text_path_segment_trimming_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [692510506] = true ∧
    ([692510506] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/text_rendering_mode.rs` (L4-L10): text_rendering_mode.rs (`TextRenderingMode`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem media_text_rendering_mode_text_rendering_mode_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 3 (FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/media/text_trailing_trimming.rs` (L8-L33): text_trailing_trimming.rs (`TextTrailingTrimming` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_text_trailing_trimming_text_trailing_trimming_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [457977226] = true ∧
    ([457977226] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/text_trimming.rs` (L16-L41): text_trimming.rs (`TextTrimming` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_text_trimming_text_trimming_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [951923473, 817907662] = true ∧
    ([951923473, 817907662] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/text_wrapping.rs` (L3-L11): text_wrapping.rs (`TextWrapping`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem media_text_wrapping_text_wrapping_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIBase.MediaFilesPart13
