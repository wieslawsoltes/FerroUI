/-!
  # FerroUI.Controls.Presentation: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.FerroUIControlsPresentation.PublicItemsPart02

/-- `canvas/tools.rs`: its 18 public items have different names. -/
theorem canvas_tools_public_items : ([
    "EditorTool", "EditorTool::cursor", "ink_shape", "SlideCanvas::tool", "SlideCanvas::set_tool",
    "SlideCanvas::notify_mode", "SlideCanvas::tool_changed", "SlideCanvas::stroke_look",
    "SlideCanvas::shows_sites", "SlideCanvas::visible_sites", "SlideCanvas::connector_end",
    "SlideCanvas::connector_end_from", "SlideCanvas::drawn_corner", "SlideCanvas::press_tool",
    "SlideCanvas::finish_shape", "SlideCanvas::finish_connector", "SlideCanvas::finish_stroke",
    "SlideCanvas::finish_path"] : List String).Nodup := by
  decide

/-- `editor/chart_data.rs`: its 7 public items have different names. -/
theorem editor_chart_data_public_items : ([
    "ChartData", "PresentationEditor::chart_data_editor", "PresentationEditor::chart_data_control",
    "PresentationEditor::toggle_chart_data", "PresentationEditor::open_chart_data",
    "PresentationEditor::close_chart_data", "PresentationEditor::follow_chart_data"] : List String).Nodup := by
  decide

/-- `editor/cleaning.rs`: its 2 public items have different names. -/
theorem editor_cleaning_public_items : ([
    "PresentationEditor::ask_to_inspect", "PresentationEditor::ask_to_compress"] : List String).Nodup := by
  decide

/-- `editor/comments.rs`: its 9 public items have different names. -/
theorem editor_comments_public_items : ([
    "PresentationEditor::current_comment", "PresentationEditor::set_current_comment",
    "PresentationEditor::written_comment", "PresentationEditor::set_written_comment",
    "PresentationEditor::comment_changed", "PresentationEditor::new_comment",
    "PresentationEditor::show_comment", "PresentationEditor::delete_comment",
    "PresentationEditor::go_to_comment"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `editor/dialogs.rs`: its 34 public items have different names. -/
theorem editor_dialogs_public_items : ([
    "Dialog", "ProgressCard", "ProgressCard::set", "Questions", "Questions::new", "Questions::add",
    "Questions::text", "Questions::check", "Questions::choice", "ZoomKind", "PresentationEditor::ask",
    "PresentationEditor::show_dialog", "PresentationEditor::accept_dialog", "PresentationEditor::has_dialog",
    "PresentationEditor::close_dialog", "PresentationEditor::leave", "PresentationEditor::tell",
    "PresentationEditor::ask_for_section", "PresentationEditor::ask_for_chart_title",
    "PresentationEditor::ask_for_layout_name", "PresentationEditor::ask_for_split",
    "PresentationEditor::add_bookmark", "PresentationEditor::ask_for_link",
    "PresentationEditor::ask_for_footers", "PresentationEditor::ask_for_slide_size",
    "PresentationEditor::ask_for_show_settings", "PresentationEditor::ask_for_zooms",
    "PresentationEditor::ask_for_album", "PresentationEditor::ask_for_film",
    "PresentationEditor::show_progress", "PresentationEditor::is_wanted", "PresentationEditor::end_progress",
    "PresentationEditor::ask_for_custom_shows", "PresentationEditor::ask_for_fonts"] : List String).Nodup := by
  decide

/-- `editor/embedded.rs`: its 14 public items have different names. -/
theorem editor_embedded_public_items : ([
    "Embedded", "frame_below", "PresentationEditor::add_object_editor", "PresentationEditor::can_edit_object",
    "PresentationEditor::object_picture", "PresentationEditor::object_editor",
    "PresentationEditor::object_control", "PresentationEditor::open_object",
    "PresentationEditor::insert_spreadsheet", "PresentationEditor::close_object",
    "PresentationEditor::object_changed", "PresentationEditor::finish_below",
    "PresentationEditor::write_object", "PresentationEditor::follow_object"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `editor/files.rs`: its 30 public items have different names. -/
theorem editor_files_public_items : ([
    "PresentationEditor::new_presentation", "PresentationEditor::open_path", "PresentationEditor::open_file",
    "PresentationEditor::browse_for_theme", "PresentationEditor::save_theme",
    "PresentationEditor::browse_for_slides", "PresentationEditor::browse_for_version",
    "PresentationEditor::browse_for_outline", "PresentationEditor::insert_outline",
    "PresentationEditor::export_outline", "PresentationEditor::save_file", "PresentationEditor::save_then",
    "PresentationEditor::export_film", "PresentationEditor::make_film", "PresentationEditor::export_pdf",
    "PresentationEditor::export_selection", "PresentationEditor::print_options",
    "PresentationEditor::set_print_options", "PresentationEditor::print", "PresentationEditor::export_pictures",
    "PresentationEditor::insert_picture_files", "PresentationEditor::choose_album_pictures",
    "PresentationEditor::ask_for_diagram_picture", "PresentationEditor::change_picture_file",
    "PresentationEditor::fill_with_picture_file", "PresentationEditor::insert_media_file",
    "PresentationEditor::choose_sound", "PresentationEditor::choose_object", "PresentationEditor::save_object",
    "PresentationEditor::open_link"] : List String).Nodup := by
  decide

/-- `editor/macros.rs`: its 12 public items have different names. -/
theorem editor_macros_public_items : ([
    "PresentationEditor::macros", "PresentationEditor::set_macros", "PresentationEditor::add_bar",
    "PresentationEditor::remove_bar", "PresentationEditor::start_show_from",
    "PresentationEditor::follow_macros", "PresentationEditor::run_macro", "PresentationEditor::macro_names",
    "PresentationEditor::run_for_macros", "PresentationEditor::macro_status", "PresentationEditor::ask_macros",
    "PresentationEditor::tell_macros"] : List String).Nodup := by
  decide

/-- `editor/menus.rs`: its 9 public items have different names. -/
theorem editor_menus_public_items : ([
    "Entry", "commands", "merge_menu", "paste_menu", "PresentationEditor::items",
    "PresentationEditor::canvas_menu", "PresentationEditor::show_canvas_menu", "PresentationEditor::list_menu",
    "PresentationEditor::show_list_menu"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `editor/mod.rs`: its 38 public items have different names. -/
theorem editor_mod_public_items : ([
    "EditorView", "EditorPane", "FormatSection", "FormatSection::title", "EditorRequest",
    "EditorRequest::handle", "PresentationEditor", "PresentationEditor::is_read_only_property",
    "PresentationEditor::construct", "PresentationEditor::new", "PresentationEditor::is_read_only",
    "PresentationEditor::set_is_read_only", "PresentationEditor::session", "PresentationEditor::set_session",
    "PresentationEditor::slide_editor", "PresentationEditor::canvas", "PresentationEditor::focus_slide",
    "PresentationEditor::last_colors", "PresentationEditor::slide_list", "PresentationEditor::slide_sorter",
    "PresentationEditor::notes_box", "PresentationEditor::outline_view", "PresentationEditor::search_bar",
    "PresentationEditor::view", "PresentationEditor::set_view", "PresentationEditor::shows_notes",
    "PresentationEditor::set_list_width", "PresentationEditor::set_shows_notes",
    "PresentationEditor::aligns_to_slide", "PresentationEditor::set_aligns_to_slide",
    "PresentationEditor::pane", "PresentationEditor::show_pane", "PresentationEditor::show_format",
    "PresentationEditor::status", "PresentationEditor::status_changed", "PresentationEditor::post_status",
    "PresentationEditor::command_requested", "PresentationEditor::execute"] : List String).Nodup := by
  decide

/-- `editor/preview.rs`: its 19 public items have different names. -/
theorem editor_preview_public_items : ([
    "Preview", "ShowWay", "PresentationEditor::preview_transition", "PresentationEditor::preview_animations",
    "PresentationEditor::can_play_media", "PresentationEditor::is_playing_media",
    "PresentationEditor::position_of_media", "PresentationEditor::play_media", "PresentationEditor::play",
    "PresentationEditor::is_playing", "PresentationEditor::stop_preview", "PresentationEditor::show",
    "PresentationEditor::show_started", "PresentationEditor::show_host", "PresentationEditor::set_show_media",
    "PresentationEditor::set_sound_decoder", "PresentationEditor::sound_decoder",
    "PresentationEditor::start_show", "PresentationEditor::start_show_at"] : List String).Nodup := by
  decide

/-- `editor/protection.rs`: its 17 public items have different names. -/
theorem editor_protection_public_items : ([
    "Protection", "Notice", "Notice::new", "Notice::add_to", "PresentationEditor::protection",
    "PresentationEditor::is_locked", "PresentationEditor::follow_protection", "PresentationEditor::follow_lock",
    "PresentationEditor::edit_anyway", "PresentationEditor::mark_as_final", "PresentationEditor::unlock",
    "PresentationEditor::ask_for_open_password", "PresentationEditor::ask_to_unlock",
    "PresentationEditor::ask_for_write_password", "text", "Questions::password", "Questions::error"] : List String).Nodup := by
  decide

/-- `editor/recovery.rs`: its 7 public items have different names. -/
theorem editor_recovery_public_items : ([
    "Recovery", "PresentationEditor::set_recovery", "PresentationEditor::has_recovery",
    "PresentationEditor::write_recovery", "PresentationEditor::follow_recovery",
    "PresentationEditor::show_recovered", "PresentationEditor::recover"] : List String).Nodup := by
  decide

/-- `editor/reuse.rs`: its 8 public items have different names. -/
theorem editor_reuse_public_items : ([
    "SlideSource", "PresentationEditor::reuse_slides", "PresentationEditor::compare_with",
    "PresentationEditor::compared_version", "PresentationEditor::slide_source",
    "PresentationEditor::source_changed", "PresentationEditor::insert_source_slides",
    "PresentationEditor::apply_source_design"] : List String).Nodup := by
  decide

/-- `editor/run.rs`: its 2 public items have different names. -/
theorem editor_run_public_items : ([
    "PresentationEditor::take_tool", "PresentationEditor::run"] : List String).Nodup := by
  decide

/-- `editor/status.rs`: its 13 public items have different names. -/
theorem editor_status_public_items : ([
    "EquationStatus", "ChartStatus", "DiagramStatus", "MediaStatus", "EditorStatus", "MasterStatus",
    "EditorStatus::new", "EditorStatus::has_pictures", "EditorStatus::has_chart", "EditorStatus::is_master",
    "EditorStatus::is_enabled", "EditorStatus::is_checked", "EditorStatus::is_toggle"] : List String).Nodup := by
  decide

/-- `flyouts/charts.rs`: its 9 public items have different names. -/
theorem flyouts_charts_public_items : ([
    "insert_gallery", "kind_gallery", "layout_gallery", "style_gallery", "color_gallery", "elements", "parts",
    "series_kinds", "chart_menu"] : List String).Nodup := by
  decide

/-- `flyouts/diagrams.rs`: its 8 public items have different names. -/
theorem flyouts_diagrams_public_items : ([
    "insert_gallery", "layout_gallery", "text_gallery", "style_gallery", "color_gallery", "nodes", "branches",
    "diagram_menu"] : List String).Nodup := by
  decide

/-- `flyouts/equations.rs`: its 1 public item has a name. -/
theorem flyouts_equations_public_items : ([
    "gallery"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `flyouts/gallery.rs`: its 31 public items have different names. -/
theorem flyouts_gallery_public_items : ([
    "Run", "Act", "Choice", "Choice::new", "Part", "Row", "Gallery", "Gallery::new", "Gallery::part",
    "Gallery::labels", "Gallery::selected", "Gallery::rows", "Gallery::commands", "Gallery::row",
    "Gallery::after", "Gallery::without_preview", "Gallery::control", "FlyoutRow", "FlyoutChoices",
    "FlyoutChoices::new", "FlyoutChoices::groups", "FlyoutChoices::count", "FlyoutChoices::tile_size",
    "FlyoutChoices::labels", "FlyoutChoices::selected", "FlyoutChoices::rows", "FlyoutChoices::pick_row",
    "FlyoutChoices::preview", "FlyoutChoices::pick", "add_rows", "palette"] : List String).Nodup := by
  decide

/-- `flyouts/menus.rs`: its 4 public items have different names. -/
theorem flyouts_menus_public_items : ([
    "media_starts", "PresentationEditor::flyout_menu", "PresentationEditor::is_flyout_enabled",
    "EditorStatus::is_flyout_enabled"] : List String).Nodup := by
  decide

/-- `flyouts/mod.rs`: its 13 public items have different names. -/
theorem flyouts_mod_public_items : ([
    "EditorFlyout", "EditorFlyout::name", "EditorFlyout::label", "EditorFlyout::icon",
    "EditorFlyout::from_name", "EditorFlyout::is_palette", "PresentationEditor::flyout_choices",
    "PresentationEditor::flyout_commands", "PresentationEditor::flyout_content", "PresentationEditor::flyout",
    "PresentationEditor::last_color", "PresentationEditor::last_color_shown",
    "PresentationEditor::apply_last_color"] : List String).Nodup := by
  decide

/-- `flyouts/motion.rs`: its 2 public items have different names. -/
theorem flyouts_motion_public_items : ([
    "effect_gallery", "effect_options"] : List String).Nodup := by
  decide

/-- `flyouts/sample.rs`: its 10 public items have different names. -/
theorem flyouts_sample_public_items : ([
    "fitted", "fill", "inside", "Samples", "Samples::new", "Samples::sheet", "Samples::tile", "centered",
    "sheet_tile", "scene_tile"] : List String).Nodup := by
  decide

/-- `flyouts/shapes.rs`: its 15 public items have different names. -/
theorem flyouts_shapes_public_items : ([
    "shape_picker", "style_gallery", "effect_gallery", "set_fill_color", "set_line_color", "set_cell_color",
    "fill_palette", "cell_palette", "outline_flyout", "table_style_gallery", "table_picker",
    "picture_style_gallery", "correction_gallery", "recolor_gallery", "transparency_gallery"] : List String).Nodup := by
  decide

/-- `flyouts/slides.rs`: its 11 public items have different names. -/
theorem flyouts_slides_public_items : ([
    "layout_gallery", "new_slide_gallery", "write", "slide_tile", "theme_gallery", "color_gallery",
    "font_gallery", "background_gallery", "transition_gallery", "transition_options", "has_transition_options"] : List String).Nodup := by
  decide

/-- `flyouts/text.rs`: its 13 public items have different names. -/
theorem flyouts_text_public_items : ([
    "style_gallery", "insert_gallery", "effect_gallery", "transform_gallery", "set_text_color", "set_highlight",
    "set_text_outline", "color_palette", "outline_palette", "highlight_palette", "list_gallery",
    "symbol_gallery", "language_gallery"] : List String).Nodup := by
  decide

/-- `macros/deck.rs`: its 9 public items have different names. -/
theorem macros_deck_public_items : ([
    "OpenDeck", "OpenDeck::new", "OpenDeck::admit", "OpenDeck::show_bar", "OpenDeck::has_problem",
    "OpenDeck::make_project", "OpenDeck::note_project", "OpenDeck::new_slides", "OpenDeck::editor"] : List String).Nodup := by
  decide

/-- `macros/events.rs`: its 9 public items have different names. -/
theorem macros_events_public_items : ([
    "ShowPlace", "PresentationMacros::tell_later", "PresentationMacros::tell_opened",
    "PresentationMacros::tell_activated", "PresentationMacros::session_changed",
    "PresentationMacros::ask_before", "PresentationMacros::tell_of", "PresentationMacros::follow_show",
    "PresentationMacros::is_shown"] : List String).Nodup := by
  decide

/-- `macros/host.rs`: its 2 public items have different names. -/
theorem macros_host_public_items : ([
    "text_of", "Link"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsPresentation.PublicItemsPart02
