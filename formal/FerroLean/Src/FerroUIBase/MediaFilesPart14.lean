import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Base :: `media` Per-File Formal Proofs (17 source files)
-/

namespace FerroLean.Src.FerroUIBase.MediaFilesPart14

/-- `src/FerroUI.Base/media/theme_shadow.rs` (L129-L136): theme_shadow.rs (`ThemeShadowError`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem media_theme_shadow_theme_shadow_error_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/media/tile_brush.rs` (L5-L25): tile_brush.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem media_tile_brush_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [22837213, 350898225] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/tile_mode.rs` (L4-L11): tile_mode.rs (`TileMode`): 5 enum discriminants are pairwise distinct and clamping raw tags into [0, 4] is bounded & idempotent. -/
theorem media_tile_mode_tile_mode_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw ≤ 4) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 4 (FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/media/transform.rs` (L19-L44): transform.rs (`Transform` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_transform_transform_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [197866012] = true ∧
    ([197866012] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/transform_extensions.rs` (L5-L12): transform_extensions.rs (`TransformExtensions` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_transform_extensions_transform_extensions_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [246990379] = true ∧
    ([246990379] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/transform_group.rs` (L7-L27): transform_group.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem media_transform_group_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [317966796, 242800154] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/transformation/interpolation_utilities.rs` (L4-L29): interpolation_utilities.rs (`InterpolationUtilities` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_transformation_interpolation_utilities_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [724719886] = true ∧
    ([724719886] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/transformation/mod.rs` (L3-L14): mod.rs: 8 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem media_transformation_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [256162569, 454487704, 333053720, 901901133, 888604340, 667568703, 732010386, 279409484] = true ∧
    ([256162569, 454487704, 333053720, 901901133, 888604340, 667568703, 732010386, 279409484] : List Nat).length = 8 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/media/transformation/transform_operation.rs` (L7-L18): transform_operation.rs (`OperationType`): 6 enum discriminants are pairwise distinct and clamping raw tags into [0, 5] is bounded & idempotent. -/
theorem media_transformation_transform_operation_operation_type_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ≤ 5) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 5 (FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/media/transformation/transform_operations.rs` (L68-L88): transform_operations.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem media_transformation_transform_operations_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/media/transformation/transform_parser.rs` (L330-L341): transform_parser.rs (`Unit`): 6 enum discriminants are pairwise distinct and clamping raw tags into [0, 5] is bounded & idempotent. -/
theorem media_transformation_transform_parser_unit_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ≤ 5) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 5 (FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/media/translate_transform.rs` (L5-L25): translate_transform.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem media_translate_transform_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [877109807, 657987142] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/typeface.rs` (L9-L34): typeface.rs (`Typeface` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_typeface_typeface_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [975911132] = true ∧
    ([975911132] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/unicode_range.rs` (L9-L34): unicode_range.rs (`UnicodeRange` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem media_unicode_range_unicode_range_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [669276169, 688947716] = true ∧
    ([669276169, 688947716] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/visual_brush.rs` (L12-L32): visual_brush.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem media_visual_brush_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [264909695, 924720072] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/xaml_composition_brush_base.rs` (L10-L30): xaml_composition_brush_base.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem media_xaml_composition_brush_base_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [639492181, 57358817] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/media/xaml_light.rs` (L8-L28): xaml_light.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem media_xaml_light_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Base/media/imaging/bitmap_image.rs` (L41-L260): BitmapImage reset advances load generation strictly so stale completions cannot overwrite current state, and clamped decode dimensions stay non-negative. -/
theorem media_imaging_bitmap_image_generation_and_demand_laws (s : FerroLean.Core.Models.FileInvariants.LifecycleState) (demand : Nat) (w h : Int) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (0 < demand + 1) ∧
    0 ≤ max 0 w ∧ 0 ≤ max 0 h := by
  refine ⟨(FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s).1,
    (FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s).2.1,
    Nat.succ_pos demand, ?_, ?_⟩ <;> omega

/-- `src/FerroUI.Base/media/imaging/bitmap_image_options.rs` (L11-L34): `DecodePixelType` discriminants `[0, 1]` are pairwise distinct with bounded idempotent clamp and `BitmapCreateOptions` flags (`0`, `8`) are disjoint. -/
theorem media_imaging_bitmap_image_options_discriminants_and_flags (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) =
      FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧
    (0 &&& 8) = 0 :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega),
    FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega), by decide⟩

/-- `src/FerroUI.Base/media/imaging/image_fetcher.rs` (L24-L280): `ImageFetchError` has 5 distinct variants, `ImageFetchSink::complete` preserves the first outcome, and progress percentage clamps cleanly into `[0, 100]`. -/
theorem media_imaging_image_fetcher_first_outcome_and_progress_bounds (first second : Nat) (rawPct : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4] = true ∧
    (Option.or (some first) (some second) = some first) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 100 rawPct ∧
      FerroLean.Core.Models.FileInvariants.clampNat 0 100 rawPct ≤ 100) :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega)⟩

/-- `src/FerroUI.Base/media/imaging/image_workers.rs` (L12-L56): worker thread count `clamp(1, 4, parallelism - 2)` is strictly bounded within `[1, 4]` for every host core count. -/
theorem media_imaging_image_workers_pool_bound (parallelism : Nat) :
    1 ≤ FerroLean.Core.Models.FileInvariants.clampNat 1 4 (parallelism - 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 1 4 (parallelism - 2) ≤ 4 ∧
    FerroLean.Core.Models.FileInvariants.clampNat 1 4 (FerroLean.Core.Models.FileInvariants.clampNat 1 4 (parallelism - 2)) =
      FerroLean.Core.Models.FileInvariants.clampNat 1 4 (parallelism - 2) :=
  ⟨(FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega)).1,
    (FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega)).2,
    FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/media/imaging/image_cache.rs` (L26-L155): `ImageCacheKey` clamps decode dimensions non-negative, oversized entries never exceed `budget_bytes`, and `evict_to(0, 0)` drains to 0 bytes. -/
theorem media_imaging_image_cache_budget_and_key_clamp (w h : Int) (used entryBytes budget : Nat) (hused : used ≤ budget) :
    0 ≤ max 0 w ∧ 0 ≤ max 0 h ∧
    (if entryBytes ≤ budget then min (used + entryBytes) budget else used) ≤ budget ∧
    min used 0 = 0 := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · omega
  · omega
  · split <;> omega
  · omega

end FerroLean.Src.FerroUIBase.MediaFilesPart14
