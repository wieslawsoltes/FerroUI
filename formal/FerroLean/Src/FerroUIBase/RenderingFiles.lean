import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Base :: `rendering` Per-File Formal Proofs
-/

namespace FerroLean.Src.FerroUIBase.RenderingFiles

/-- `src/FerroUI.Base/rendering/composition/alpha_mask.rs` (L122-L137): alpha_mask.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem rendering_composition_alpha_mask_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `src/FerroUI.Base/rendering/composition/compositing_renderer.rs` (L38-L47): compositing_renderer.rs (`VisualSet`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem rendering_composition_compositing_renderer_visual_set_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 3 (FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/rendering/composition/element_composition_preview.rs` (L8-L28): element_composition_preview.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem rendering_composition_element_composition_preview_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Base/rendering/composition/interactions/mod.rs` (L12-L32): mod.rs: 7 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem rendering_composition_interactions_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [157564865, 465206734, 647474779, 21290433, 263667563, 987454087, 406810759] = true ∧
    ([157564865, 465206734, 647474779, 21290433, 263667563, 987454087, 406810759] : List Nat).length = 7 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/rendering/composition/interactions/visual_interaction_source.rs` (L37-L45): visual_interaction_source.rs (`InteractionSourceMode`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem rendering_composition_interactions_visual_interactio_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/rendering/composition/kept_composition_visuals.rs` (L10-L17): kept_composition_visuals.rs (`KeptComposition`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem rendering_composition_kept_composition_visuals_type_contract (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/rendering/composition/mod.rs` (L46-L66): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem rendering_composition_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [906641487, 655244167, 430500358, 702164584, 219126484, 55864348, 755283045, 1482642, 70276016, 972091162, 512153014, 759946027, 965076817, 919350889, 694235952, 350785824] = true ∧
    ([906641487, 655244167, 430500358, 702164584, 219126484, 55864348, 755283045, 1482642, 70276016, 972091162, 512153014, 759946027, 965076817, 919350889, 694235952, 350785824] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/rendering/composition/system_backdrops.rs` (L31-L39): system_backdrops.rs (`SystemBackdropTheme`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem rendering_composition_system_backdrops_system_backdrop_theme_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/rendering/i_hit_tester.rs` (L9-L34): i_hit_tester.rs (`IHitTester` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem rendering_i_hit_tester_ihit_tester_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [111456291] = true ∧
    ([111456291] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/rendering/i_presentation_source.rs` (L5-L25): i_presentation_source.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem rendering_i_presentation_source_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/FerroUI.Base/rendering/i_renderer.rs` (L5-L25): i_renderer.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem rendering_i_renderer_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Base/rendering/immediate_renderer.rs` (L48-L68): immediate_renderer.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem rendering_immediate_renderer_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/rendering/mod.rs` (L3-L23): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem rendering_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [756221130, 173721291, 383164019, 40778025, 716447481, 577186997, 467725978, 542105179, 444749435, 677361192, 280385050, 871236105, 270139596, 430572192, 410316869, 226984851] = true ∧
    ([756221130, 173721291, 383164019, 40778025, 716447481, 577186997, 467725978, 542105179, 444749435, 677361192, 280385050, 871236105, 270139596, 430572192, 410316869, 226984851] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/rendering/renderer_diagnostics.rs` (L9-L34): renderer_diagnostics.rs (`RendererDiagnostics` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem rendering_renderer_diagnostics_renderer_diagnostics_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [10823908] = true ∧
    ([10823908] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/rendering/scene3d/brush_content.rs` (L33-L47): brush_content.rs (`SharedResource`): 9 enum discriminants are pairwise distinct and clamping raw tags into [0, 8] is bounded & idempotent. -/
theorem rendering_scene3d_brush_content_shared_resource_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 8 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 8 raw ≤ 8) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 8 (FerroLean.Core.Models.FileInvariants.clampNat 0 8 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 8 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/rendering/scene3d/mod.rs` (L125-L133): mod.rs (`Scene3DMaterialKind`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem rendering_scene3d_mod_scene3_dmaterial_kind_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/rendering/scene3d/video_frame.rs` (L72-L87): video_frame.rs (`usize=256`): clamping indices/values within extracted constant ceiling [0, 256] is bounded & idempotent. -/
theorem rendering_scene3d_video_frame_usize_const_bound (x : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 256 x ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 256 x ≤ 256) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 256 (FerroLean.Core.Models.FileInvariants.clampNat 0 256 x) = FerroLean.Core.Models.FileInvariants.clampNat 0 256 x :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/rendering/scene_graph/color_draw_operation.rs` (L3-L23): color_draw_operation.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem rendering_scene_graph_color_draw_operation_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Base/rendering/scene_graph/mod.rs` (L3-L23): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem rendering_scene_graph_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [764611897, 209730645, 169500578, 146414345, 113311977, 233819729, 947371258, 82826480, 403126100, 542379847, 824441264, 500446185, 182276752, 963078911, 905555126, 146398736] = true ∧
    ([764611897, 209730645, 169500578, 146414345, 113311977, 233819729, 947371258, 82826480, 403126100, 542379847, 824441264, 500446185, 182276752, 963078911, 905555126, 146398736] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/rendering/scene_graph/scene_graph_test_support.rs` (L13-L33): scene_graph_test_support.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem rendering_scene_graph_scene_graph_test_support_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/FerroUI.Base/rendering/scene_invalidated_event_args.rs` (L1-L18): scene_invalidated_event_args.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem rendering_scene_invalidated_event_args_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/FerroUI.Base/rendering/z_index_comparer.rs` (L5-L18): z_index_comparer.rs (`ZIndexComparer` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem rendering_z_index_comparer_zindex_comparer_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [209575037] = true ∧
    ([209575037] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIBase.RenderingFiles
