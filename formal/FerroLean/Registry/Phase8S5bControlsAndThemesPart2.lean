import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S5bControlsAndThemesPart2 : List LawEntry := [
  { theoremName := "FerroLean.Controls.CommandBarFlyout.command_bar_flyout_secondary_auto_close_predicate"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/command_bar_flyout/command_bar_flyout.rs"
    sourceLines := "L127-L132"
    summary     := "CommandBarFlyout auto-closes secondary items iff item is a flyout-free button or toggle button." },
  { theoremName := "FerroLean.Controls.Metadata.template_part_attribute_optional_vs_required_disjoint"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/metadata/template_part_attribute.rs"
    sourceLines := "L8-L29"
    summary     := "TemplatePartAttribute::new and ::required preserve (name, type_) and partition is_required cleanly." },
  { theoremName := "FerroLean.Controls.Mixins.pressed_mixin_release_and_capture_lost_clear_idempotent"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/mixins/pressed_mixin.rs"
    sourceLines := "L32-L40"
    summary     := "PressedMixin sets :pressed on left-button press and clears :pressed idempotently on release or capture loss." },
  { theoremName := "FerroLean.Controls.NumericUpDown.numeric_up_down_clamp_and_wrap_in_bounds"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/numeric_up_down/numeric_up_down.rs"
    sourceLines := "L996-L1005"
    summary     := "NumericUpDown clamp and wrap operations both always land within [min, max] whenever min <= max." },
  { theoremName := "FerroLean.Controls.SplitButton.toggle_split_button_involution_fixpoint_free"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/split_button/toggle_split_button.rs"
    sourceLines := "L69-L77"
    summary     := "ToggleSplitButton::toggle (!b) is a fixpoint-free involution." },
  { theoremName := "FerroLean.Controls.SwipeControl.swipe_items_execute_mode_cardinality_le_1"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/swipe_control/swipe_items.rs"
    sourceLines := "L319-L334"
    summary     := "SwipeItems try_set_mode and try_add preserve the Execute-mode invariant (isExecute -> count <= 1)." },
  { theoremName := "FerroLean.Controls.VariableSizedWrapGrid.occupancy_map_tag_nonzero_and_span_swap_involution"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/variable_sized_wrap_grid/occupancy_map.rs"
    sourceLines := "L93-L95"
    summary     := "VariableSizedWrapGrid OccupancyMap 1-based cell tag (idx+1) is always nonzero with exact -1 inverse, and span swap is an involution." },
  { theoremName := "FerroLean.Controls.Generators.recycle_key_unique_ids_ge_2pow63_injective"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/generators/item_container_generator.rs"
    sourceLines := "L9-L36"
    summary     := "RecycleKey::new_unique starts at 2^63, staying disjoint from user IDs < 2^63 and strictly increasing." },
  { theoremName := "FerroLean.Controls.Hosting.element_composition_manipulation_negates_offset_uniform_scale"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/hosting/element_composition_preview.rs"
    sourceLines := "L164-L172"
    summary     := "ElementCompositionPreview::write_manipulation sets Pan=Translation=(-ox,-oy,0) and uniform XY scale (zoom,zoom,1)." },
  { theoremName := "FerroLean.Controls.Navigation.navigation_transition_reversed_involution_antisymmetric_x"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/navigation/navigation_transition_info.rs"
    sourceLines := "L18-L59"
    summary     := "NavigationTransitionInfo::reversed is an involution across all 6 variants that negates X offset while preserving Y." },
  { theoremName := "FerroLean.Controls.SelectionIndicator.selection_indicator_cross_depth_scale_complement"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/selection_indicator_animation.rs"
    sourceLines := "L281-L295"
    summary     := "SelectionIndicatorAnimation play_cross_depth uses complementary scale endpoints (1->0 vs 0->1) summing to 1." }
]

end FerroLean.Registry
