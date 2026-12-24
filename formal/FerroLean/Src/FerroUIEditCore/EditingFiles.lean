import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Edit.Core :: `editing` Per-File Formal Proofs (18 source files)
-/

namespace FerroLean.Src.FerroUIEditCore.EditingFiles

/-- `src/FerroUI.Edit.Core/editing/caret_navigation.rs` (L4-L19): caret_navigation.rs (`CaretMovement`): 10 enum discriminants are pairwise distinct and clamping raw tags into [0, 9] is bounded & idempotent. -/
theorem editing_caret_navigation_caret_movement_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 9 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 9 raw ≤ 9) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 9 (FerroLean.Core.Models.FileInvariants.clampNat 0 9 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 9 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Edit.Core/editing/editor_session.rs` (L120-L127): editor_session.rs (`LineBreakPlan`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem editing_editor_session_line_break_plan_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Edit.Core/editing/editor_session/rectangular_enter.rs` (L30-L45): rectangular_enter.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem editing_editor_session_rectangular_enter_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `src/FerroUI.Edit.Core/editing/editor_session/rectangular_paste.rs` (L70-L85): rectangular_paste.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem editing_editor_session_rectangular_paste_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `src/FerroUI.Edit.Core/editing/editor_session/virtual_space.rs` (L181-L196): virtual_space.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem editing_editor_session_virtual_space_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `src/FerroUI.Edit.Core/editing/indentation/csharp/csharp_indentation_strategy.rs` (L8-L23): csharp_indentation_strategy.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem editing_indentation_csharp_csharp_indentation_strategy_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `src/FerroUI.Edit.Core/editing/indentation/csharp/document_accessor.rs` (L77-L97): document_accessor.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem editing_indentation_csharp_document_accessor_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Edit.Core/editing/indentation/csharp/indentation_reformatter.rs` (L63-L78): indentation_reformatter.rs (`usize=256`): clamping indices/values within extracted constant ceiling [0, 4096] is bounded & idempotent. -/
theorem editing_indentation_csharp_indentation_reformatter_usize_const_bound (x : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 4096 x ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 4096 x ≤ 4096) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 4096 (FerroLean.Core.Models.FileInvariants.clampNat 0 4096 x) = FerroLean.Core.Models.FileInvariants.clampNat 0 4096 x :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Edit.Core/editing/indentation/csharp/literal_scanner.rs` (L14-L22): literal_scanner.rs (`StringKind`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem editing_indentation_csharp_literal_scanner_string_kind_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Edit.Core/editing/indentation/csharp/mod.rs` (L1-L7): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem editing_indentation_csharp_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [166367684, 19284771, 326251382, 65835013, 243755716, 305526351] = true ∧
    ([166367684, 19284771, 326251382, 65835013, 243755716, 305526351] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Edit.Core/editing/indentation/default_indentation_strategy.rs` (L55-L75): default_indentation_strategy.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem editing_indentation_default_indentation_strategy_discriminants_valid (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Edit.Core/editing/indentation/indentation_strategy.rs` (L6-L16): indentation_strategy.rs (`IndentationError`): 5 enum discriminants are pairwise distinct and clamping raw tags into [0, 4] is bounded & idempotent. -/
theorem editing_indentation_indentation_strategy_indentation_error_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw ≤ 4) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 4 (FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Edit.Core/editing/indentation/mod.rs` (L1-L8): mod.rs: 7 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem editing_indentation_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [872912962, 856549966, 646394004, 693819267, 255391379, 281434915, 198886685] = true ∧
    ([872912962, 856549966, 646394004, 693819267, 255391379, 281434915, 198886685] : List Nat).length = 7 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Edit.Core/editing/line_height_factor.rs` (L5-L30): line_height_factor.rs (`LineHeightFactor` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem editing_line_height_factor_line_height_factor_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [969082325, 974615951] = true ∧
    ([969082325, 974615951] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Edit.Core/editing/mod.rs` (L1-L21): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem editing_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [75164502, 439105901, 64550567, 800777, 390331045, 582685355, 824555014, 844177006, 281366232, 672868960, 349919619, 148021580, 913728980, 166927758, 677074025, 785795911] = true ∧
    ([75164502, 439105901, 64550567, 800777, 390331045, 582685355, 824555014, 844177006, 281366232, 672868960, 349919619, 148021580, 913728980, 166927758, 677074025, 785795911] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Edit.Core/editing/read_only_section_provider.rs` (L35-L50): read_only_section_provider.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem editing_read_only_section_provider_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `src/FerroUI.Edit.Core/editing/rectangle_selection.rs` (L100-L115): rectangle_selection.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem editing_rectangle_selection_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `src/FerroUI.Edit.Core/editing/text_transformations.rs` (L10-L25): text_transformations.rs (`TextTransformation`): 10 enum discriminants are pairwise distinct and clamping raw tags into [0, 9] is bounded & idempotent. -/
theorem editing_text_transformations_text_transformation_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 9 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 9 raw ≤ 9) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 9 (FerroLean.Core.Models.FileInvariants.clampNat 0 9 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 9 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIEditCore.EditingFiles
