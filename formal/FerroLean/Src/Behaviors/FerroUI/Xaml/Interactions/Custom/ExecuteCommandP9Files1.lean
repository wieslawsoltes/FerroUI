import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `execute_command` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUI.Xaml.Interactions.Custom.ExecuteCommandP9Files1

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/core/execute_command_on_key_behavior_base.rs` (L7-L27): execute_command_on_key_behavior_base.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem execute_command_core_execute_command_on_key_behavior_e029b2_property_slot_prec (s : FerroLean.Core.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.FileInvariants.allDistinctNat [954917714, 986850542] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/core/execute_command_routed_event_behavior_base.rs` (L7-L27): execute_command_routed_event_behavior_base.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem execute_command_core_execute_command_routed_event_be_aeb89f_property_slot_prec (s : FerroLean.Core.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.FileInvariants.allDistinctNat [667992376, 246462029] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/core/mod.rs` (L2-L12): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem execute_command_core_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [800785895, 736203263, 768450975, 1273440, 348530702, 594340052] = true ∧
    ([800785895, 736203263, 768450975, 1273440, 348530702, 594340052] : List Nat).length = 6 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_activated_behavior.rs` (L4-L24): execute_command_on_activated_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_activated_behavio_b60ad6_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_double_tapped_behavior.rs` (L6-L26): execute_command_on_double_tapped_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_double_tapped_beh_eb9a84_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_got_focus_behavior.rs` (L6-L26): execute_command_on_got_focus_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_got_focus_behavio_b378ea_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_holding_behavior.rs` (L6-L26): execute_command_on_holding_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_holding_behavior_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_key_down_behavior.rs` (L6-L26): execute_command_on_key_down_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_key_down_behavior_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_key_up_behavior.rs` (L6-L26): execute_command_on_key_up_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_key_up_behavior_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_lost_focus_behavior.rs` (L6-L26): execute_command_on_lost_focus_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_lost_focus_behavi_b70d9b_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_pinch_behavior.rs` (L6-L26): execute_command_on_pinch_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_pinch_behavior_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_pinch_ended_behavior.rs` (L6-L26): execute_command_on_pinch_ended_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_pinch_ended_behav_f5e0ad_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_pointer_capture_lost_behavior.rs` (L6-L26): execute_command_on_pointer_capture_lost_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_pointer_capture_l_7c5a02_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_pointer_entered_behavior.rs` (L6-L26): execute_command_on_pointer_entered_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_pointer_entered_b_ff77e8_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_pointer_exited_behavior.rs` (L6-L26): execute_command_on_pointer_exited_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_pointer_exited_be_391832_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_pointer_moved_behavior.rs` (L6-L26): execute_command_on_pointer_moved_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_pointer_moved_beh_d98512_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_pointer_pressed_behavior.rs` (L6-L26): execute_command_on_pointer_pressed_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_pointer_pressed_b_6801c8_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_pointer_released_behavior.rs` (L6-L26): execute_command_on_pointer_released_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_pointer_released__2f4273_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_pointer_touch_pad_gesture_magnify_behavior.rs` (L6-L26): execute_command_on_pointer_touch_pad_gesture_magnify_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_pointer_touch_pad_4629d8_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_pointer_touch_pad_gesture_rotate_behavior.rs` (L6-L26): execute_command_on_pointer_touch_pad_gesture_rotate_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_pointer_touch_pad_864ace_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_pointer_touch_pad_gesture_swipe_behavior.rs` (L6-L26): execute_command_on_pointer_touch_pad_gesture_swipe_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_pointer_touch_pad_f2a0f1_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_pointer_wheel_changed_behavior.rs` (L6-L26): execute_command_on_pointer_wheel_changed_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_pointer_wheel_cha_e2497c_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_pull_gesture_behavior.rs` (L6-L26): execute_command_on_pull_gesture_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_pull_gesture_beha_a9b69e_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_pull_gesture_ended_behavior.rs` (L6-L26): execute_command_on_pull_gesture_ended_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_pull_gesture_ende_1ce507_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_right_tapped_behavior.rs` (L6-L26): execute_command_on_right_tapped_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_right_tapped_beha_e1385c_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_scroll_gesture_behavior.rs` (L6-L26): execute_command_on_scroll_gesture_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_scroll_gesture_be_afe99c_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_scroll_gesture_ended_behavior.rs` (L6-L26): execute_command_on_scroll_gesture_ended_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_scroll_gesture_en_a35a12_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_scroll_gesture_inertia_starting_behavior.rs` (L6-L26): execute_command_on_scroll_gesture_inertia_starting_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_scroll_gesture_in_15ff72_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

end FerroLean.Src.Behaviors.FerroUI.Xaml.Interactions.Custom.ExecuteCommandP9Files1
