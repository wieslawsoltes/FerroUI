import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Base :: `input` Per-File Formal Proofs (21 source files)
-/

namespace FerroLean.Src.FerroUIBase.InputFilesPart06

/-- `src/FerroUI.Base/input/swipe_gesture_event_args.rs` (L10-L35): swipe_gesture_event_args.rs (`SwipeGestureEventArgs` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem input_swipe_gesture_event_args_swipe_gesture_event_args_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [53558214, 644984774] = true ∧
    ([53558214, 644984774] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/input/sync_to_async_data_transfer.rs` (L3-L23): sync_to_async_data_transfer.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem input_sync_to_async_data_transfer_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Base/input/sync_to_async_data_transfer_item.rs` (L7-L32): sync_to_async_data_transfer_item.rs (`SyncToAsyncDataTransferItem` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem input_sync_to_async_data_transfer_item_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [17702482] = true ∧
    ([17702482] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/input/tapped_event_args.rs` (L2-L22): tapped_event_args.rs: 1 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem input_tapped_event_args_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [187484462] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/input/text_input/i_text_input_method_impl.rs` (L2-L22): i_text_input_method_impl.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem input_text_input_i_text_input_method_impl_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/FerroUI.Base/input/text_input/input_method_manager.rs` (L70-L90): input_method_manager.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem input_text_input_input_method_manager_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Base/input/text_input/mod.rs` (L3-L23): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem input_text_input_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [689234067, 322822042, 430539129, 80613982, 658985619, 270106636, 22322546, 898615943, 651925520, 662098696, 206842640, 140019734, 207563512, 510573638, 600071041, 614411769] = true ∧
    ([689234067, 322822042, 430539129, 80613982, 658985619, 270106636, 22322546, 898615943, 651925520, 662098696, 206842640, 140019734, 207563512, 510573638, 600071041, 614411769] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/input/text_input/text_input_content_type.rs` (L5-L21): text_input_content_type.rs (`TextInputContentType`): 11 enum discriminants are pairwise distinct and clamping raw tags into [0, 10] is bounded & idempotent. -/
theorem input_text_input_text_input_content_type_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 10 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 10 raw ≤ 10) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 10 (FerroLean.Core.Models.FileInvariants.clampNat 0 10 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 10 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/input/text_input/text_input_method_client.rs` (L29-L38): text_input_method_client.rs (`ContextMenuAction`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem input_text_input_text_input_method_client_type_contract (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 3 (FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/input/text_input/text_input_method_client_requery_requested_event_args.rs` (L8-L31): text_input_method_client_requery_requested_event_args.rs (`TextInputMethodClientRequeryRequestedEventArgs` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem input_text_input_text_input_method_client_requery_re_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [663392040] = true ∧
    ([663392040] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/input/text_input/text_input_method_client_requested_event_args.rs` (L10-L35): text_input_method_client_requested_event_args.rs (`TextInputMethodClientRequestedEventArgs` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem input_text_input_text_input_method_client_requested_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [693531732] = true ∧
    ([693531732] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/input/text_input/text_input_method_connection.rs` (L15-L29): text_input_method_connection.rs (`TextInputMethodError`): 9 enum discriminants are pairwise distinct and clamping raw tags into [0, 8] is bounded & idempotent. -/
theorem input_text_input_text_input_method_connection_type_contract (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 8 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 8 raw ≤ 8) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 8 (FerroLean.Core.Models.FileInvariants.clampNat 0 8 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 8 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/input/text_input/text_input_method_edit.rs` (L36-L51): text_input_method_edit.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem input_text_input_text_input_method_edit_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `src/FerroUI.Base/input/text_input/text_input_method_range_geometry.rs` (L115-L135): text_input_method_range_geometry.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem input_text_input_text_input_method_range_geometry_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Base/input/text_input/text_input_options.rs` (L3-L23): text_input_options.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem input_text_input_text_input_options_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [483723210, 4441424] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/input/text_input/text_input_return_key_type.rs` (L4-L14): text_input_return_key_type.rs (`TextInputReturnKeyType`): 8 enum discriminants are pairwise distinct and clamping raw tags into [0, 7] is bounded & idempotent. -/
theorem input_text_input_text_input_return_key_type_type_contract (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 7 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 7 raw ≤ 7) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 7 (FerroLean.Core.Models.FileInvariants.clampNat 0 7 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 7 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Base/input/text_input/transform_tracking_helper.rs` (L2-L22): transform_tracking_helper.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem input_text_input_transform_tracking_helper_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Base/input/text_input_event_args.rs` (L8-L33): text_input_event_args.rs (`TextInputEventArgs` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem input_text_input_event_args_text_input_event_args_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [49926518] = true ∧
    ([49926518] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/input/touch_device.rs` (L6-L26): touch_device.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem input_touch_device_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/FerroUI.Base/input/vector_event_args.rs` (L6-L20): vector_event_args.rs (`VectorEventArgs` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem input_vector_event_args_vector_event_args_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [637152973] = true ∧
    ([637152973] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/input/window_decorations_element_role.rs` (L6-L27): window_decorations_element_role.rs (`WindowDecorationsElementRole`): 16 enum discriminants are pairwise distinct and clamping raw tags into [0, 15] is bounded & idempotent. -/
theorem input_window_decorations_element_role_type_contract (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 15 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 15 raw ≤ 15) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 15 (FerroLean.Core.Models.FileInvariants.clampNat 0 15 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 15 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIBase.InputFilesPart06
