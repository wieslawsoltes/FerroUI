import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S5bControlsAndThemesPart1 : List LawEntry := [
  { theoremName := "FerroLean.Controls.Automation.text_span_rebase_preserves_length_and_weight_bounds"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/automation/provider/text_span_ops.rs"
    sourceLines := "L83-L118"
    summary     := "TextSpan rebase maps run inside request into [0, reqLen] preserving length and clamping FontWeight to [1,1000]." },
  { theoremName := "FerroLean.Controls.Platform.screen_from_rect_intersection_area_nonneg_and_bounded"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/platform/screen_helper.rs"
    sourceLines := "L17-L40"
    summary     := "screen_from_rect clamped intersection area is non-negative and zero when disjoint." },
  { theoremName := "FerroLean.Controls.Page.carousel_coerce_index_in_bounds_and_idempotent"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/page/carousel_page.rs"
    sourceLines := "L464-L475"
    summary     := "CarouselPage coerce_pre_template_selected_index maps into [0, count) for count > 0 and is idempotent." },
  { theoremName := "FerroLean.Controls.RichText.rich_edit_replace_end_preserves_order_and_delta"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/rich_text/rich_edit_text_range_operations.rs"
    sourceLines := "L121-L126"
    summary     := "RichEdit character-replacement endpoint update keeps degenerate ranges degenerate and preserves start <= new_end." },
  { theoremName := "FerroLean.Controls.Templates.data_template_selector_container_first_fallback"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/templates/data_template_selector.rs"
    sourceLines := "L85-L91"
    summary     := "select_data_template prefers container-specific template and falls back to item-only iff container query returns None." },
  { theoremName := "FerroLean.Controls.ApplicationLifetimes.classic_desktop_shutdown_force_overrides_cancel"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/application_lifetimes/classic_desktop_style_application_lifetime.rs"
    sourceLines := "L327-L376"
    summary     := "ClassicDesktopStyleApplicationLifetime::do_shutdown always succeeds on force=true and cancels on open windows when force=false." },
  { theoremName := "FerroLean.Controls.Animation.easing_curve_out_duality_and_endpoints"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/animation/storyboard/easing_functions.rs"
    sourceLines := "L114-L129"
    summary     := "Storyboard EasingMode EaseOut(t) = S - EaseIn(S - t) satisfies exact duality EaseOut(t) + EaseIn(S - t) = S and fixes 0, S." },
  { theoremName := "FerroLean.Controls.Converters.corner_radius_filter_none_annihilates_and_all_id"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/converters/corner_radius_filter_converter.rs"
    sourceLines := "L63-L72"
    summary     := "CornerRadiusFilterConverter annihilates all corners on filter=false, preserves all on (true,1), and composes mask intersection." },
  { theoremName := "FerroLean.Controls.PullToRefresh.refresh_visualizer_fsm_refreshing_absorbing_and_release"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/pull_to_refresh/refresh_visualizer.rs"
    sourceLines := "L602-L672"
    summary     := "RefreshVisualizer 5-state FSM keeps Refreshing absorbing and promotes Pending -> Refreshing on release while resetting others to Idle." },
  { theoremName := "FerroLean.Controls.VisualState.visual_transition_winui_score_priority_order"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/visual_state/transitions.rs"
    sourceLines := "L24-L53"
    summary     := "VisualState transition scoring (+1 From, +2 To) strictly prioritizes From+To (3) > To-only (2) > From-only (1) > Default (0)." },
  { theoremName := "FerroLean.Controls.CommandBar.command_bar_trim_separators_preserves_non_separators"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/command_bar/command_bar.rs"
    sourceLines := "L1263-L1324"
    summary     := "CommandBar orphan-separator trimming hides leading/trailing separators while preserving visibility of all non-separators." },
  { theoremName := "FerroLean.Controls.FlexPanel.flex_align_content_collapses_when_no_free_space"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/flex_panel/flex_panel.rs"
    sourceLines := "L247-L269"
    summary     := "FlexPanel determine_align_content is idempotent and collapses space-distributing modes when free_v <= 0." },
  { theoremName := "FerroLean.Controls.Notifications.reversible_stack_index_involution_in_bounds"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/notifications/reversible_stack_panel.rs"
    sourceLines := "L37-L78"
    summary     := "ReversibleStackPanel child index mapping is an in-bounds self-inverse bijection on [0, n)." },
  { theoremName := "FerroLean.Controls.Pivot.pivot_curve_parallax_offset_conservation"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/pivot/pivot_curve_generator.rs"
    sourceLines := "L53-L95"
    summary     := "PivotCurveGenerator header+curve-panel offset invariant is conserved across arbitrary left and right section transitions." },
  { theoremName := "FerroLean.Controls.Shapes.arc_angle_norm_in_period_and_idempotent"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/shapes/arc.rs"
    sourceLines := "L135-L188"
    summary     := "Arc modular angle wrap maps any integer angle into [0, P) and is idempotent and P-periodic." },
  { theoremName := "FerroLean.Controls.Chrome.resize_grip_8_regions_plus_client_exact_area"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/chrome/resize_grip_layer.rs"
    sourceLines := "L51-L85"
    summary     := "ResizeGripLayer 8 border/corner grips plus inner client rect sum to exact total area w*h." },
  { theoremName := "FerroLean.Controls.DateTimePickers.date_time_picker_viewport_pool_bounds"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/date_time_pickers/date_time_picker_panel.rs"
    sourceLines := "L770-L789"
    summary     := "DateTimePickerPanel looping pool 2k+1 is odd >= 1 and non-looping pool lies in [1, min(total, 2k+1)]." },
  { theoremName := "FerroLean.Controls.Flyouts.popup_flyout_generation_fence_invalidates_stale"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/flyouts/popup_flyout_base.rs"
    sourceLines := "L672-L692"
    summary     := "PopupFlyoutBase generation wrapping_add(1) mod 2^64 strictly invalidates the previous generation and enforces root match." },
  { theoremName := "FerroLean.Controls.ListView.grouped_items_prefix_sum_offset_in_group"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/list_view/grouping.rs"
    sourceLines := "L165-L211"
    summary     := "GroupedItemsView prefix-sum lookup starts[g] <= idx < starts[g+1] gives exact in-group offset < len_g without landing in empty group." },
  { theoremName := "FerroLean.Controls.MarkupTypes.transparency_level_5_tokens_injective"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/markup_types/values.rs"
    sourceLines := "L42-L57"
    summary     := "parse_transparency_level maps the 5 WindowTransparencyLevel tokens injectively and rejects unknown strings." },
  { theoremName := "FerroLean.Controls.PresentationSource.chrome_role_chain_returns_first_non_none"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/presentation_source/presentation_source.rs"
    sourceLines := "L246-L259"
    summary     := "get_chrome_role_from_visual skips Role::None (0) ancestors and returns the closest non-None role." },
  { theoremName := "FerroLean.Controls.Remote.remote_framebuffer_bpp_even_and_stride_zero_iff"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/remote/server/remote_server_top_level_impl_framebuffer.rs"
    sourceLines := "L65-L93"
    summary     := "RemoteServerTopLevelImpl framebuffer uses even bpp in {2,4} and normalizes stride to 0 iff width=0 or height=0." },
  { theoremName := "FerroLean.Controls.AutoCompleteBox.autocomplete_14_filter_modes_partition_12_vs_2"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/auto_complete_box/auto_complete_box.rs"
    sourceLines := "L2263-L2303"
    summary     := "AutoCompleteSearch::get_filter partitions all 14 filter modes into 12 built-in predicates (0..11) and 2 None modes (None, Custom)." },
  { theoremName := "FerroLean.Controls.Diagnostics.column_template_member_names_injective"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/diagnostics/column_templates.rs"
    sourceLines := "L7-L69"
    summary     := "ColumnTemplateMember::name maps Display and Editing injectively onto distinct template property names." },
  { theoremName := "FerroLean.Controls.Embedding.embeddable_root_measure_override_client_size_latch"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/embedding/embeddable_control_root.rs"
    sourceLines := "L56-L77"
    summary     := "EmbeddableControlRoot::measure_override returns client_size when enforce_client_size=true and parent result otherwise." },
  { theoremName := "FerroLean.Controls.Media.reveal_brush_luminance_to_alpha_unity_10000"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/media/reveal_brush.rs"
    sourceLines := "L72-L97"
    summary     := "RevealBrush LUMINANCE_TO_ALPHA_MATRIX RGB weights (2125, 7154, 721) sum to exact unity 10000." },
  { theoremName := "FerroLean.Controls.SplitView.split_view_display_modes_overlay_vs_compact_exact"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/split_view/split_view.rs"
    sourceLines := "L468-L543"
    summary     := "SplitViewDisplayMode assigns Pixel column for overlay modes, Auto for inline, and compact_pane_length iff compact." },
  { theoremName := "FerroLean.Controls.UiCommand.standard_ui_command_17_kinds_and_16_non_none"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/ui_command/standard_ui_command.rs"
    sourceLines := "L19-L91"
    summary     := "StandardUICommandKind has 17 contiguous discriminants 0..16 with properties present iff kind != 0 (16 distinct commands)." },
  { theoremName := "FerroLean.Controls.BreadcrumbBar.breadcrumb_ellipsis_focus_jump_roundtrip"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/breadcrumb_bar/breadcrumb_bar.rs"
    sourceLines := "L546-L565"
    summary     := "BreadcrumbBar focus navigation jumps 0 -> firstShown and firstShown -> 0 as exact inverse steps when ellipsis is rendered." },
  { theoremName := "FerroLean.Controls.CalendarDatePicker.format_without_arguments_escaped_braces_len_le"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/calendar_date_picker/calendar_date_picker.rs"
    sourceLines := "L84-L100"
    summary     := "format_without_arguments rejects unpaired braces and halves doubled brace pairs, never increasing string length." },
  { theoremName := "FerroLean.Controls.PipsPager.pips_pager_wrap_next_prev_mutual_inverse"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/pips_pager/pips_pager.rs"
    sourceLines := "L477-L662"
    summary     := "PipsPager next_page and prev_page stay in [0, n) and are mutual inverses under Wrap mode while clamping endpoints otherwise." },
  { theoremName := "FerroLean.Controls.ScrollView.scroll_bar_controller_clamp_and_small_change_ge_1"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/scroll_view/scroll_bar_controller.rs"
    sourceLines := "L133-L145"
    summary     := "ScrollBarController clamps offset into [min, max(max,min)] and floors small_change at >= 1." },
  { theoremName := "FerroLean.Controls.SemanticZoom.semantic_zoom_reciprocal_scale_product_unity"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/semantic_zoom/semantic_zoom_transition.rs"
    sourceLines := "L27-L103"
    summary     := "SemanticZoomTransition reciprocal scale endpoints (1/2 and 2) satisfy src_to * dst_from = 1 and increment generation on finish." },
  { theoremName := "FerroLean.Controls.TabView.tab_view_equal_width_clamp_within_min_max"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/tab_view/tab_view.rs"
    sourceLines := "L119-L120"
    summary     := "TabView default width bounds satisfy 48 <= 200 and Equal-mode tab width clamps strictly into [minW, maxW]." },
  { theoremName := "FerroLean.Controls.AnnotatedScrollBar.annotated_scrollbar_label_oob_hidden_and_first_priority"
    subsystem   := "Controls"
    sourceFile  := "src/FerroUI.Controls/annotated_scroll_bar/annotated_scroll_bar.rs"
    sourceLines := "L597-L629"
    summary     := "AnnotatedScrollBar hides any label outside [0, gridHeight] and lets label 0 preempt non-last neighbors without preempting last." }
]

end FerroLean.Registry
