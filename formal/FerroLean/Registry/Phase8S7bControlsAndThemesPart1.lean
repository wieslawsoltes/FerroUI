import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S7bControlsAndThemesPart1 : List LawEntry := [
  { theoremName := "FerroLean.InteractionsCustom.Core.if_else_trigger_branch_exclusivity_and_flip"
    subsystem   := "Interactions.Custom IfElseTrigger"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/core/if_else_trigger.rs"
    sourceLines := "L138-L150"
    summary     := "IfElseTrigger executes neither branch when disabled/unattached and exclusively IfBranch vs ElseBranch otherwise." },
  { theoremName := "FerroLean.InteractionsCustom.ExecuteCommand.execute_command_six_conjunct_gate_sound"
    subsystem   := "Interactions.Custom ExecuteCommand"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/core/execute_command_behavior_base.rs"
    sourceLines := "L60-L106"
    summary     := "ExecuteCommandBehaviorBase runs iff all 6 gates hold (enabled, hasObj, visible, objEnabled, hasCmd, canExec)." },
  { theoremName := "FerroLean.InteractionsCustom.InputElement.click_event_trigger_press_release_fires_at_most_once"
    subsystem   := "Interactions.Custom ClickEventTrigger"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/input_element/triggers/click_event_trigger.rs"
    sourceLines := "L280-L336"
    summary     := "ClickEventTrigger press+release cycle fires click at most once across Press/Release/Hover modes and restores idle state." },
  { theoremName := "FerroLean.InteractionsCustom.Actions.toggle_class_action_gated_involution"
    subsystem   := "Interactions.Custom ToggleClassAction"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/actions/toggle_class_action.rs"
    sourceLines := "L49-L71"
    summary     := "ToggleClassAction preserves membership when gated off and acts as a fixpoint-free involution when active." },
  { theoremName := "FerroLean.InteractionsCustom.Gestures.gesture_triggers_all_fourteen_override_bubble_routing"
    subsystem   := "Interactions.Custom Gesture Triggers"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/gestures/pinch_gesture_trigger.rs"
    sourceLines := "L26-L39"
    summary     := "All 14 gesture triggers map bijectively to distinct InputElement events and override routing strategy to BUBBLE." },
  { theoremName := "FerroLean.InteractionsCustom.ItemsControl.move_item_target_normalization_and_empty_guard"
    subsystem   := "Interactions.Custom MoveItemAction"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/items_control/move_item_in_items_control_action.rs"
    sourceLines := "L125-L141"
    summary     := "MoveItemInItemsControlAction normalizes negative to_index to count - 1 and rejects empty lists and out-of-bounds indices." },
  { theoremName := "FerroLean.InteractionsCustom.Focus.focus_navigation_contained_traps_and_cycle_wraps"
    subsystem   := "Interactions.Custom FocusNavigation"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/focus/focus_navigation_helper.rs"
    sourceLines := "L80-L132"
    summary     := "FocusNavigationHelper ignores modes outside {Cycle, Contained} and traps Contained focus on current when no neighbor exists." },
  { theoremName := "FerroLean.InteractionsCustom.Control.drag_control_pointer_moves_telescope_path_independent"
    subsystem   := "Interactions.Custom DragControl"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/control/drag_control_behavior.rs"
    sourceLines := "L172-L186"
    summary     := "DragControlBehavior incremental pointer moves telescope to tx0 + xn - px0 independent of intermediate waypoints." },
  { theoremName := "FerroLean.InteractionsCustom.Animations.animation_completed_trigger_runs_iff_attached_and_enabled"
    subsystem   := "Interactions.Custom AnimationCompleted"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/animations/animation_completed_trigger.rs"
    sourceLines := "L35-L83"
    summary     := "AnimationCompletedTrigger executes actions iff associated_object is present and is_enabled holds across all paths." },
  { theoremName := "FerroLean.InteractionsCustom.RenderTarget.render_target_stopwatch_latch_once_and_monotone"
    subsystem   := "Interactions.Custom RenderTargetBitmap"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/render_target/render_target_bitmap_behavior.rs"
    sourceLines := "L173-L206"
    summary     := "RenderTargetBitmapBehavior::elapsed latches start once (returning 0 on first call) and is monotone for t0 <= t1 <= t2." },
  { theoremName := "FerroLean.InteractionsCustom.WriteableBitmap.writeable_bitmap_timer_nonneg_clamp_and_idempotent"
    subsystem   := "Interactions.Custom WriteableBitmapTimer"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/writeable_bitmap/writeable_bitmap_timer_trigger.rs"
    sourceLines := "L95-L128"
    summary     := "WriteableBitmapTimerTrigger clamps ms >= 0 and enforces idempotent start/stop keeping active timer count in {0, 1}." },
  { theoremName := "FerroLean.InteractionsCustom.Automation.automation_name_behavior_sync_and_detach_clears"
    subsystem   := "Interactions.Custom AutomationName"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/automation/behaviors/automation_name_behavior.rs"
    sourceLines := "L33-L91"
    summary     := "AutomationNameBehavior syncs control.automation_name on attach/property match and unconditionally clears to None on detach." },
  { theoremName := "FerroLean.InteractionsCustom.Cursor.pointer_over_cursor_enter_exit_restores_none"
    subsystem   := "Interactions.Custom PointerOverCursor"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/cursor/pointer_over_cursor_behavior.rs"
    sourceLines := "L37-L116"
    summary     := "PointerOverCursorBehavior sets cursor on enter when Some and clears to None on exit so enter->exit restores None idempotently." },
  { theoremName := "FerroLean.InteractionsCustom.Notifications.notification_manager_host_priority_and_dispose_clears"
    subsystem   := "Interactions.Custom NotificationManager"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/notifications/notification_manager_behavior.rs"
    sourceLines := "L39-L59"
    summary     := "NotificationManagerBehavior prioritizes direct TopLevel over visual root and dispose idempotently clears manager to None." },
  { theoremName := "FerroLean.InteractionsCustom.SplitView.split_view_trigger_combinator_and_cmp_duality"
    subsystem   := "Interactions.Custom SplitViewState"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/split_view/split_view_state_behavior.rs"
    sourceLines := "L201-L259"
    summary     := "SplitViewStateBehavior trigger combinator never fires vacuously (ws=false, hs=false) and 6-operator comparisons obey exact negation duality." },
  { theoremName := "FerroLean.InteractionsCustom.Root.interactions_custom_register_types_once_idempotent"
    subsystem   := "Interactions.Custom RegisterTypes"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/register_types.rs"
    sourceLines := "L11-L61"
    summary     := "Interactions.Custom register_types executes its registration body exactly once across n >= 1 calls via std::sync::Once." },
  { theoremName := "FerroLean.InteractionsCustom.Button.button_click_modifier_latch_and_gate"
    subsystem   := "Interactions.Custom ButtonClickTrigger"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/button/button_click_event_trigger_behavior.rs"
    sourceLines := "L126-L159"
    summary     := "ButtonClickEventTriggerBehavior fires iff enabled && attached && requiredModifiers == savedModifiers (reset to 0 on keyUp)." },
  { theoremName := "FerroLean.InteractionsCustom.Window.center_window_containment_and_balanced_margins"
    subsystem   := "Interactions.Custom CenterWindow"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/window/center_window_behavior.rs"
    sourceLines := "L72-L93"
    summary     := "CenterWindowBehavior centers (ww, wh) inside (rx, ry, rw, rh) keeping window fully contained with left/right margins differing by <= 1." },
  { theoremName := "FerroLean.InteractionsCustom.Collections.remove_range_length_bounds_and_self_clear"
    subsystem   := "Interactions.Custom RemoveRangeAction"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/collections/remove_range_action.rs"
    sourceLines := "L89-L108"
    summary     := "RemoveRangeAction removes at most 1 occurrence per item, bounding target.len - items.len <= out.len <= target.len and emptying on self-removal." },
  { theoremName := "FerroLean.InteractionsCustom.ContextDialogs.context_dialog_opened_closed_mutual_exclusion"
    subsystem   := "Interactions.Custom ContextDialog"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/context_dialogs/context_dialog_behavior.rs"
    sourceLines := "L234-L253"
    summary     := "ContextDialogBehavior raises neither event without popup and raises exclusively Opened vs Closed when popup exists." },
  { theoremName := "FerroLean.InteractionsCustom.Logic.switch_case_first_match_wins_and_default_exclusive"
    subsystem   := "Interactions.Custom SwitchCaseAction"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/logic/switch_case_action.rs"
    sourceLines := "L124-L142"
    summary     := "SwitchCaseAction executes solely the first matching case, falls back to default iff none match, and ignores trailing duplicate cases." },
  { theoremName := "FerroLean.InteractionsCustom.ScrollViewer.viewport_four_corners_fully_implies_in_viewport"
    subsystem   := "Interactions.Custom ViewportBehavior"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/scroll_viewer/viewport_behavior.rs"
    sourceLines := "L263-L307"
    summary     := "ViewportBehavior 4-corner containment guarantees is_fully_in_viewport -> is_in_viewport unconditionally." },
  { theoremName := "FerroLean.InteractionsCustom.ToolTips.show_tooltip_target_priority_and_idempotent"
    subsystem   := "Interactions.Custom ShowToolTipAction"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/tool_tips/show_tool_tip_action.rs"
    sourceLines := "L43-L55"
    summary     := "ShowToolTipAction prioritizes target over sender, no-ops when disabled or unresolved, and sets is_open=true idempotently." },
  { theoremName := "FerroLean.InteractionsCustom.Transitions.transitions_behavior_save_restore_exact_roundtrip"
    subsystem   := "Interactions.Custom TransitionsBehavior"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/transitions/transitions_behavior.rs"
    sourceLines := "L43-L62"
    summary     := "TransitionsBehavior saves initial transitions on attach and restores exact initial transitions on dispose idempotently." },
  { theoremName := "FerroLean.InteractionsCustom.ViewModel.increment_vm_property_additive_group_and_gate"
    subsystem   := "Interactions.Custom IncrementVMProperty"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/view_model/increment_view_model_property_action.rs"
    sourceLines := "L72-L124"
    summary     := "IncrementViewModelPropertyAction preserves value when gated off and obeys additive composition, zero identity, and inverse when active." },
  { theoremName := "FerroLean.InteractionsCustom.AutoCompleteBox.clear_autocomplete_selection_idempotent_and_gated"
    subsystem   := "Interactions.Custom AutoCompleteBox"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/auto_complete_box/clear_auto_complete_box_selection_action.rs"
    sourceLines := "L44-L60"
    summary     := "ClearAutoCompleteBoxSelectionAction gates on is_enabled and target resolution, and clears (selected, text) idempotently." },
  { theoremName := "FerroLean.InteractionsCustom.Carousel.carousel_key_nav_orientation_keys_disjoint"
    subsystem   := "Interactions.Custom CarouselNav"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/carousel/carousel_key_navigation_behavior.rs"
    sourceLines := "L88-L108"
    summary     := "CarouselKeyNavigationBehavior maps Horizontal->(Right,Left) and Vertical->(Down,Up) with pairwise disjoint navigation keys." },
  { theoremName := "FerroLean.InteractionsCustom.Debugging.log_action_format_padding_exact_max_and_symm"
    subsystem   := "Interactions.Custom LogAction Format"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/debugging/log_action.rs"
    sourceLines := "L203-L216"
    summary     := "LogAction::format_message pads to exact length max(|width|, len), symmetric under width sign flip." },
  { theoremName := "FerroLean.InteractionsCustom.FileUpload.upload_file_six_gate_conjunction_sound"
    subsystem   := "Interactions.Custom UploadFile"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/file_upload/upload_file_behavior_base.rs"
    sourceLines := "L78-L103"
    summary     := "UploadFileBehaviorBase passes upload preconditions iff all 6 gates hold and short-circuits on any single false gate." },
  { theoremName := "FerroLean.InteractionsCustom.Input.inactivity_trigger_tick_stops_timer_oneshot"
    subsystem   := "Interactions.Custom InactivityTrigger"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/input/inactivity_trigger.rs"
    sourceLines := "L144-L166"
    summary     := "InactivityTrigger::timer_tick unconditionally stops the timer (running=false) and increments fired, preventing double-fire." },
  { theoremName := "FerroLean.InteractionsCustom.Screen.screens_changed_single_subscription_conservation"
    subsystem   := "Interactions.Custom ScreensChanged"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/screen/screens_changed_trigger.rs"
    sourceLines := "L104-L124"
    summary     := "ScreensChangedTrigger::subscribe preserves single-subscription accounting created = disposed + (if sub.isSome then 1 else 0)." },
  { theoremName := "FerroLean.InteractionsCustom.Show.show_behavior_monotone_and_second_call_false"
    subsystem   := "Interactions.Custom ShowBehavior"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/show/show_behavior_base.rs"
    sourceLines := "L87-L107"
    summary     := "ShowBehaviorBase::show transitions Some false -> Some true once returning true, and returns false on repeated calls." },
  { theoremName := "FerroLean.InteractionsCustom.TabControl.tab_control_index_clamp_bounds_and_interior_inverse"
    subsystem   := "Interactions.Custom TabControlKeyNav"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/tab_control/tab_control_key_navigation_behavior.rs"
    sourceLines := "L88-L110"
    summary     := "TabControlKeyNavigationBehavior clamps next/prev into [0, n-1], fixes endpoints, and satisfies interior round-trip inverses." },
  { theoremName := "FerroLean.InteractionsCustom.TreeView.tree_view_filter_expanded_implies_visible_and_empty_norm"
    subsystem   := "Interactions.Custom TreeViewFilter"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/tree_view/tree_view_filter_helper.rs"
    sourceLines := "L26-L44"
    summary     := "TreeViewFilterHelper guarantees expanded -> visible at every node and empty query makes all nodes visible and collapsed." },
  { theoremName := "FerroLean.InteractionsCustom.Composition.orbit_effect_drag_delta_telescopes_and_release_freezes"
    subsystem   := "Interactions.Custom OrbitEffect"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Custom/composition/orbit_effect_behavior.rs"
    sourceLines := "L142-L176"
    summary     := "OrbitEffectBehavior drag moves telescope totalDelta = finalPos - p0 path-independently and moves after release add zero delta." }
]

end FerroLean.Registry
