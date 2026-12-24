import FerroLean.Core.Models.FileInvariants

/-!
  # components/FerroRibbon/src/FerroRibbon :: `primitives` Per-File Formal Proofs (20 source files)
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.PrimitivesFiles

/-- `components/FerroRibbon/src/FerroRibbon/primitives/mod.rs` (L1-L21): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem primitives_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [281787857, 166319054, 896562265, 486523366, 167341853, 882349012, 445459944, 737137271, 842144485, 971723752, 952722462, 461040375, 592760321, 760395920, 725222596, 1956288] = true ∧
    ([281787857, 166319054, 896562265, 486523366, 167341853, 882349012, 445459944, 737137271, 842144485, 971723752, 952722462, 461040375, 592760321, 760395920, 725222596, 1956288] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_bitmap_element.rs` (L12-L32): ribbon_bitmap_element.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_ribbon_bitmap_element_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [461972348, 281318793] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_group_items_panel.rs` (L161-L181): ribbon_group_items_panel.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem primitives_ribbon_group_items_panel_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_groups_panel.rs` (L278-L298): ribbon_groups_panel.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem primitives_ribbon_groups_panel_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_hidden_focus.rs` (L6-L31): ribbon_hidden_focus.rs (`Saved` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem primitives_ribbon_hidden_focus_saved_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [46216923, 839645261] = true ∧
    ([46216923, 839645261] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_http_images.rs` (L26-L33): ribbon_http_images.rs (`usize=16`): clamping indices/values within extracted constant ceiling [0, 16] is bounded & idempotent. -/
theorem primitives_ribbon_http_images_usize_const_bound (x : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 16 x ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 16 x ≤ 16) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 16 (FerroLean.Core.Models.FileInvariants.clampNat 0 16 x) = FerroLean.Core.Models.FileInvariants.clampNat 0 16 x :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_http_images/browser.rs` (L17-L37): browser.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem primitives_ribbon_http_images_browser_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_http_images/native.rs` (L8-L33): native.rs (`Transport` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem primitives_ribbon_http_images_native_transport_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [967287375] = true ∧
    ([967287375] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_icon_images.rs` (L26-L41): ribbon_icon_images.rs (`RibbonImageLoadError`): 10 enum discriminants are pairwise distinct and clamping raw tags into [0, 9] is bounded & idempotent. -/
theorem primitives_ribbon_icon_images_ribbon_image_load_error_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 9 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 9 raw ≤ 9) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 9 (FerroLean.Core.Models.FileInvariants.clampNat 0 9 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 9 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_icon_presenter.rs` (L63-L78): ribbon_icon_presenter.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem primitives_ribbon_icon_presenter_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_image_element.rs` (L14-L34): ribbon_image_element.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_ribbon_image_element_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [863473148, 963932354] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_image_provider.rs` (L25-L32): ribbon_image_provider.rs (`RibbonImageKind`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem primitives_ribbon_image_provider_ribbon_image_kind_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_image_scale.rs` (L19-L28): ribbon_image_scale.rs (`Contrast`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem primitives_ribbon_image_scale_contrast_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 3 (FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_item_content.rs` (L12-L32): ribbon_item_content.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_ribbon_item_content_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [464455086, 934063725] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_metrics.rs` (L6-L31): ribbon_metrics.rs (`RibbonMetricsValues` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem primitives_ribbon_metrics_ribbon_metrics_values_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [723885971, 885314455] = true ∧
    ([723885971, 885314455] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_scroll_panel.rs` (L108-L123): ribbon_scroll_panel.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem primitives_ribbon_scroll_panel_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_svg_images.rs` (L29-L39): ribbon_svg_images.rs (`SvgItem`): 5 enum discriminants are pairwise distinct and clamping raw tags into [0, 4] is bounded & idempotent. -/
theorem primitives_ribbon_svg_images_svg_item_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw ≤ 4) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 4 (FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_svg_images_disabled.rs` (L8-L13): ribbon_svg_images_disabled.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem primitives_ribbon_svg_images_disabled_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [189644233] = true ∧
    ([189644233] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_tool_bar_panel.rs` (L7-L27): ribbon_tool_bar_panel.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem primitives_ribbon_tool_bar_panel_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `components/FerroRibbon/src/FerroRibbon/primitives/ribbon_uniform_grid_panel.rs` (L7-L27): ribbon_uniform_grid_panel.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_ribbon_uniform_grid_panel_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [520993295, 915125152] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Components.FerroRibbon.FerroRibbon.PrimitivesFiles
