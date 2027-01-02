/-!
  # FerroUI.Controls.Presentation: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.FerroUIControlsPresentation.PublicItemsPart02

set_option maxRecDepth 20000 in
/-- `editor/mod.rs`: its 33 public items have different names. -/
theorem editor_mod_public_items : ([
    "EditorView", "EditorPane", "FormatSection", "FormatSection::title", "EditorRequest",
    "EditorRequest::handle", "PresentationEditor", "PresentationEditor::construct",
    "PresentationEditor::new", "PresentationEditor::is_read_only", "PresentationEditor::set_is_read_only",
    "PresentationEditor::session", "PresentationEditor::set_session", "PresentationEditor::slide_editor",
    "PresentationEditor::focus_slide", "PresentationEditor::slide_list", "PresentationEditor::slide_sorter",
    "PresentationEditor::notes_box", "PresentationEditor::outline_view", "PresentationEditor::search_bar",
    "PresentationEditor::view", "PresentationEditor::set_view", "PresentationEditor::shows_notes",
    "PresentationEditor::set_shows_notes", "PresentationEditor::aligns_to_slide",
    "PresentationEditor::set_aligns_to_slide", "PresentationEditor::pane", "PresentationEditor::show_pane",
    "PresentationEditor::show_format", "PresentationEditor::status", "PresentationEditor::status_changed",
    "PresentationEditor::command_requested", "PresentationEditor::execute"] : List String).Nodup := by
  decide

/-- `editor/preview.rs`: its 5 public items have different names. -/
theorem editor_preview_public_items : ([
    "PresentationEditor::play", "PresentationEditor::is_playing", "PresentationEditor::stop_preview",
    "PresentationEditor::show", "PresentationEditor::set_show_media"] : List String).Nodup := by
  decide

/-- `editor/protection.rs`: its 3 public items have different names. -/
theorem editor_protection_public_items : ([
    "Protection", "PresentationEditor::protection", "PresentationEditor::is_locked"] : List String).Nodup := by
  decide

/-- `editor/reuse.rs`: its 2 public items have different names. -/
theorem editor_reuse_public_items : ([
    "PresentationEditor::reuse_slides", "PresentationEditor::compare_with"] : List String).Nodup := by
  decide

/-- `editor/run.rs`: its 2 items for its own crate have different names. -/
theorem editor_run_public_items : ([
    "PresentationEditor::take_tool", "PresentationEditor::run"] : List String).Nodup := by
  decide

/-- `editor/status.rs`: its 12 public items have different names. -/
theorem editor_status_public_items : ([
    "EquationStatus", "ChartStatus", "DiagramStatus", "MediaStatus", "EditorStatus", "MasterStatus",
    "EditorStatus::has_pictures", "EditorStatus::has_chart", "EditorStatus::is_master",
    "EditorStatus::is_enabled", "EditorStatus::is_checked", "EditorStatus::is_toggle"] : List String).Nodup := by
  decide

/-- `flyouts/charts.rs`: its 9 items for its own crate have different names. -/
theorem flyouts_charts_public_items : ([
    "insert_gallery", "kind_gallery", "layout_gallery", "style_gallery", "color_gallery", "elements",
    "parts", "series_kinds", "chart_menu"] : List String).Nodup := by
  decide

/-- `flyouts/diagrams.rs`: its 8 items for its own crate have different names. -/
theorem flyouts_diagrams_public_items : ([
    "insert_gallery", "layout_gallery", "text_gallery", "style_gallery", "color_gallery", "nodes",
    "branches", "diagram_menu"] : List String).Nodup := by
  decide

/-- `flyouts/equations.rs`: it has one item for its own crate. -/
theorem flyouts_equations_public_items : ([
    "gallery"] : List String).Nodup := by
  decide

/-- `flyouts/gallery.rs`: its 22 public items have different names. -/
theorem flyouts_gallery_public_items : ([
    "Choice::new", "Gallery::new", "Gallery::part", "Gallery::labels", "Gallery::selected", "Gallery::rows",
    "Gallery::commands", "Gallery::row", "Gallery::after", "Gallery::without_preview", "Gallery::control",
    "FlyoutRow", "FlyoutChoices", "FlyoutChoices::groups", "FlyoutChoices::count",
    "FlyoutChoices::tile_size", "FlyoutChoices::labels", "FlyoutChoices::selected", "FlyoutChoices::rows",
    "FlyoutChoices::pick_row", "FlyoutChoices::preview", "FlyoutChoices::pick"] : List String).Nodup := by
  decide

/-- `flyouts/menus.rs`: its 2 public items have different names. -/
theorem flyouts_menus_public_items : ([
    "PresentationEditor::is_flyout_enabled", "EditorStatus::is_flyout_enabled"] : List String).Nodup := by
  decide

/-- `flyouts/mod.rs`: its 9 public items have different names. -/
theorem flyouts_mod_public_items : ([
    "EditorFlyout::from_name", "EditorFlyout::is_palette", "PresentationEditor::flyout_choices",
    "PresentationEditor::flyout_commands", "PresentationEditor::flyout_content",
    "PresentationEditor::flyout", "PresentationEditor::last_color", "PresentationEditor::last_color_shown",
    "PresentationEditor::apply_last_color"] : List String).Nodup := by
  decide

/-- `flyouts/motion.rs`: its 2 items for its own crate have different names. -/
theorem flyouts_motion_public_items : ([
    "effect_gallery", "effect_options"] : List String).Nodup := by
  decide

/-- `flyouts/sample.rs`: its 3 public items have different names. -/
theorem flyouts_sample_public_items : ([
    "Samples::new", "Samples::sheet", "Samples::tile"] : List String).Nodup := by
  decide

/-- `flyouts/shapes.rs`: its 15 items for its own crate have different names. -/
theorem flyouts_shapes_public_items : ([
    "shape_picker", "style_gallery", "effect_gallery", "set_fill_color", "set_line_color", "set_cell_color",
    "fill_palette", "cell_palette", "outline_flyout", "table_style_gallery", "table_picker",
    "picture_style_gallery", "correction_gallery", "recolor_gallery", "transparency_gallery"] : List String).Nodup := by
  decide

/-- `flyouts/slides.rs`: it has one public item. -/
theorem flyouts_slides_public_items : ([
    "slide_tile"] : List String).Nodup := by
  decide

/-- `flyouts/text.rs`: its 13 items for its own crate have different names. -/
theorem flyouts_text_public_items : ([
    "style_gallery", "insert_gallery", "effect_gallery", "transform_gallery", "set_text_color",
    "set_highlight", "set_text_outline", "color_palette", "outline_palette", "highlight_palette",
    "list_gallery", "symbol_gallery", "language_gallery"] : List String).Nodup := by
  decide

/-- `panes/accessibility.rs`: it has one public item. -/
theorem panes_accessibility_public_items : ([
    "AccessibilityPane::create"] : List String).Nodup := by
  decide

/-- `panes/animation.rs`: it has one public item. -/
theorem panes_animation_public_items : ([
    "AnimationPane::create"] : List String).Nodup := by
  decide

/-- `panes/comments.rs`: it has one public item. -/
theorem panes_comments_public_items : ([
    "CommentsPane::create"] : List String).Nodup := by
  decide

/-- `panes/compare.rs`: it has one public item. -/
theorem panes_compare_public_items : ([
    "ComparePane::create"] : List String).Nodup := by
  decide

/-- `panes/diagram.rs`: it has one public item. -/
theorem panes_diagram_public_items : ([
    "DiagramPane::create"] : List String).Nodup := by
  decide

/-- `panes/form.rs`: its 2 items for its own crate have different names. -/
theorem panes_form_public_items : ([
    "Form", "first"] : List String).Nodup := by
  decide

/-- `panes/format.rs`: it has one public item. -/
theorem panes_format_public_items : ([
    "FormatPane::create"] : List String).Nodup := by
  decide

/-- `panes/mod.rs`: its 4 items for its own crate have different names. -/
theorem panes_mod_public_items : ([
    "Pane", "create", "flat_button", "frame"] : List String).Nodup := by
  decide

/-- `panes/quiet.rs`: its 3 public items have different names. -/
theorem panes_quiet_public_items : ([
    "WhenQuiet::new", "WhenQuiet::changed", "WhenQuiet::stop"] : List String).Nodup := by
  decide

/-- `panes/reuse.rs`: it has one public item. -/
theorem panes_reuse_public_items : ([
    "ReusePane::create"] : List String).Nodup := by
  decide

/-- `panes/rows.rs`: its 3 public items have different names. -/
theorem panes_rows_public_items : ([
    "Rows::new", "Rows::item", "Rows::set"] : List String).Nodup := by
  decide

/-- `panes/selection.rs`: it has one public item. -/
theorem panes_selection_public_items : ([
    "SelectionPane::create"] : List String).Nodup := by
  decide

/-- `panes/spelling.rs`: it has one public item. -/
theorem panes_spelling_public_items : ([
    "SpellingPane::create"] : List String).Nodup := by
  decide

/-- `panes/text.rs`: its 3 items for its own crate have different names. -/
theorem panes_text_public_items : ([
    "add_characters", "add_bullets", "add_paragraph"] : List String).Nodup := by
  decide

/-- `show/host.rs`: its 3 public items have different names. -/
theorem show_host_public_items : ([
    "ShowHost::start", "ShowHost::session", "ShowHost::views"] : List String).Nodup := by
  decide

/-- `show/ink.rs`: its 5 public items have different names. -/
theorem show_ink_public_items : ([
    "InkStroke", "ShowInkLayer", "ShowInkLayer::construct", "ShowInkLayer::new", "ShowInkLayer::set_session"] : List String).Nodup := by
  decide

/-- `show/media.rs`: its 6 public items have different names. -/
theorem show_media_public_items : ([
    "ShowMediaFile", "ShowMediaFile::start", "ShowMediaFile::end", "ShowMediaFile::volume_at", "ShowMedia",
    "ShowPlayer"] : List String).Nodup := by
  decide

/-- `show/media_player.rs`: its 2 public items have different names. -/
theorem show_media_player_public_items : ([
    "MediaElementPlayers", "MediaElementPlayers::new"] : List String).Nodup := by
  decide

/-- `show/mod.rs`: its 9 items have different names. -/
theorem show_mod_public_items : ([
    "host", "ink", "media", "media_player", "presenter", "session", "surface", "tests", "view"] : List String).Nodup := by
  decide

/-- `show/presenter.rs`: its 8 public items have different names. -/
theorem show_presenter_public_items : ([
    "PresenterView", "PresenterView::construct", "PresenterView::new", "PresenterView::view",
    "PresenterView::notes", "PresenterView::counter", "PresenterView::set_swap_handler",
    "PresenterView::set_session"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `show/session.rs`: its 67 public items have different names. -/
theorem show_session_public_items : ([
    "ShowTool", "ShowChange", "ShowPreview", "OpenPlayer", "ShowSession", "ShowSession::new",
    "ShowSession::with_settings", "ShowSession::preview", "ShowSession::start",
    "ShowSession::begin_rehearsal", "ShowSession::is_rehearsing", "ShowSession::rehearsed",
    "ShowSession::set_clock", "ShowSession::renderer", "ShowSession::presentation", "ShowSession::read",
    "ShowSession::act", "ShowSession::tick", "ShowSession::changed", "ShowSession::link_opened",
    "ShowSession::look", "ShowSession::look_after_next", "ShowSession::slide", "ShowSession::slide_size",
    "ShowSession::is_over", "ShowSession::next", "ShowSession::previous", "ShowSession::go_to",
    "ShowSession::go_to_following", "ShowSession::go_to_first", "ShowSession::go_to_last",
    "ShowSession::end", "ShowSession::click", "ShowSession::hover", "ShowSession::link_at",
    "ShowSession::toggle_curtain", "ShowSession::toggle_paused", "ShowSession::elapsed",
    "ShowSession::is_timer_running", "ShowSession::set_is_timer_running", "ShowSession::restart_timer",
    "ShowSession::tool", "ShowSession::set_tool", "ShowSession::pen_color", "ShowSession::set_pen_color",
    "ShowSession::highlighter_color", "ShowSession::set_highlighter_color", "ShowSession::laser",
    "ShowSession::set_laser", "ShowSession::focused_link", "ShowSession::focus_link",
    "ShowSession::activate_link", "ShowSession::strokes", "ShowSession::all_strokes",
    "ShowSession::shows_ink", "ShowSession::set_shows_ink", "ShowSession::begin_stroke",
    "ShowSession::extend_stroke", "ShowSession::end_stroke", "ShowSession::erase", "ShowSession::clear_ink",
    "ShowSession::zoom", "ShowSession::set_zoom", "ShowSession::zoom_by", "ShowSession::set_media",
    "ShowSession::players", "ShowSession::toggle_media"] : List String).Nodup := by
  decide

/-- `show/surface.rs`: its 6 public items have different names. -/
theorem show_surface_public_items : ([
    "ShowSurface", "ShowSurface::construct", "ShowSurface::new", "ShowSurface::recorded",
    "ShowSurface::show", "ShowSurface::show_slide"] : List String).Nodup := by
  decide

/-- `show/view.rs`: its 15 public items have different names. -/
theorem show_view_public_items : ([
    "SlideShowView", "SlideShowView::construct", "SlideShowView::new", "SlideShowView::session",
    "SlideShowView::set_session", "SlideShowView::set_is_companion", "SlideShowView::set_has_buttons",
    "SlideShowView::recorded", "SlideShowView::to_slide", "SlideShowView::toggle_zoom",
    "SlideShowView::has_all_slides", "SlideShowView::show_all_slides", "SlideShowView::hide_all_slides",
    "SlideShowView::show_menu", "SlideShowView::link_at"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsPresentation.PublicItemsPart02
