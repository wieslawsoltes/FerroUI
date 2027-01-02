/-!
  # FerroUI.Controls.Presentation: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.FerroUIControlsPresentation.PublicItemsPart01

/-- `assets.rs`: it has one item for its own crate. -/
theorem assets_public_items : ([
    "register"] : List String).Nodup := by
  decide

/-- `automation.rs`: its 5 items for its own crate have different names. -/
theorem automation_public_items : ([
    "sheet_name", "canvas_peer", "show_peer", "list_peer", "refresh"] : List String).Nodup := by
  decide

/-- `build.rs`: its 2 own items have different names. -/
theorem build_public_items : ([
    "collect", "main"] : List String).Nodup := by
  decide

/-- `clipboard.rs`: its 4 public items have different names. -/
theorem clipboard_public_items : ([
    "PasteOption", "SlideCanvas::copy", "SlideCanvas::cut", "SlideCanvas::paste"] : List String).Nodup := by
  decide

/-- `commands.rs`: its 6 public items have different names. -/
theorem commands_public_items : ([
    "EditorCommand::from_name", "EditorCommand::icon", "EditorCommand::gestures", "EditorCommand::shortcut",
    "EditorCommand::for_keys", "EditorCommand::is_global"] : List String).Nodup := by
  decide

/-- `export.rs`: its 7 public items have different names. -/
theorem export_public_items : ([
    "PictureFormat", "PictureFormat::extension", "ExportOptions", "PresentationSession::slide_png",
    "PresentationSession::slide_svg", "PresentationSession::slide_picture",
    "PresentationSession::selection_png"] : List String).Nodup := by
  decide

/-- `film.rs`: its 9 public items have different names. -/
theorem film_public_items : ([
    "FilmFormat", "FilmFormat::extension", "FilmExport", "FilmExport::new", "FilmWriter", "FilmWriter::new",
    "FilmWriter::progress", "FilmWriter::step", "FilmWriter::finish"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 27 items have different names. -/
theorem lib_public_items : ([
    "generated", "assets", "automation", "canvas", "clipboard", "commands", "editor", "export", "film",
    "flyouts", "outline", "panes", "print", "register_types", "ruler", "rust_paths", "search", "session",
    "show", "slide_editor", "slide_list", "slide_view", "spelling", "surface", "tests", "themes", "util"] : List String).Nodup := by
  decide

/-- `outline.rs`: its 6 public items have different names. -/
theorem outline_public_items : ([
    "OutlineView", "OutlineView::construct", "OutlineView::new", "OutlineView::session",
    "OutlineView::set_session", "OutlineView::inputs"] : List String).Nodup := by
  decide

/-- `print.rs`: its 6 public items have different names. -/
theorem print_public_items : ([
    "PrintLayout", "PresentationPrintOptions", "PresentationPrintOptions::new",
    "PresentationPrintOptions::ticket", "PresentationSession::print_pages", "PresentationSession::pdf"] : List String).Nodup := by
  decide

/-- `register_types.rs`: its 2 public items have different names. -/
theorem register_types_public_items : ([
    "register_types", "register_classes"] : List String).Nodup := by
  decide

/-- `ruler.rs`: its 3 public items have different names. -/
theorem ruler_public_items : ([
    "SlideRuler", "SlideRuler::construct", "SlideRuler::new"] : List String).Nodup := by
  decide

/-- `rust_paths.rs`: its 17 items have different names. -/
theorem rust_paths_public_items : ([
    "crate::OutlineView", "crate::PresentationEditor", "crate::PresentationSearchBar",
    "crate::PresenterView", "crate::ShowInkLayer", "crate::ShowSurface", "crate::SlideCanvas",
    "crate::SlideEditor", "crate::SlideList", "crate::SlideListItem", "crate::SlideListPanel",
    "crate::SlideOverlay", "crate::SlideRuler", "crate::SlideSectionHeader", "crate::SlideShowView",
    "crate::SlideSurface", "crate::SlideView"] : List String).Nodup := by
  decide

/-- `search.rs`: its 11 public items have different names. -/
theorem search_public_items : ([
    "PresentationSearchBar", "PresentationSearchBar::construct", "PresentationSearchBar::new",
    "PresentationSearchBar::set_session", "PresentationSearchBar::text_box",
    "PresentationSearchBar::replacement_box", "PresentationSearchBar::open", "PresentationSearchBar::close",
    "PresentationSearchBar::closed", "PresentationSearchBar::find", "PresentationSearchBar::replace"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `session.rs`: its 31 public items have different names. -/
theorem session_public_items : ([
    "SessionChange", "SessionChange::is_any", "ViewOptions", "PresentationSession",
    "PresentationSession::new", "PresentationSession::with_renderer", "PresentationSession::read",
    "PresentationSession::edit", "PresentationSession::preview", "PresentationSession::changed",
    "PresentationSession::open", "PresentationSession::path", "PresentationSession::saved_to",
    "PresentationSession::document", "PresentationSession::renderer", "PresentationSession::laid_at",
    "PresentationSession::laid_in", "PresentationSession::clip", "PresentationSession::set_clip",
    "PresentationSession::copied_format", "PresentationSession::set_copied_format",
    "PresentationSession::copied_effects", "PresentationSession::set_copied_effects",
    "PresentationSession::correct_options", "PresentationSession::set_correct_options",
    "PresentationSession::snap_options", "PresentationSession::set_snap_options",
    "PresentationSession::view_options", "PresentationSession::set_view_options",
    "PresentationSession::author", "PresentationSession::set_author"] : List String).Nodup := by
  decide

/-- `slide_editor.rs`: its 16 public items have different names. -/
theorem slide_editor_public_items : ([
    "SlideEditor", "SlideEditor::construct", "SlideEditor::new", "SlideEditor::canvas",
    "SlideEditor::session", "SlideEditor::set_session", "SlideEditor::zoom_factor",
    "SlideEditor::set_zoom_factor", "SlideEditor::is_zoom_to_fit", "SlideEditor::set_is_zoom_to_fit",
    "SlideEditor::is_read_only", "SlideEditor::set_is_read_only", "SlideEditor::is_metric",
    "SlideEditor::set_is_metric", "SlideEditor::zoom_by", "SlideEditor::show_next_slide"] : List String).Nodup := by
  decide

/-- `slide_list.rs`: its 28 public items have different names. -/
theorem slide_list_public_items : ([
    "SlideListItem", "SlideListItem::construct", "SlideListItem::new", "SlideListItem::slide",
    "SlideSectionHeader", "SlideSectionHeader::construct", "SlideSectionHeader::new", "SlideListPanel",
    "SlideListPanel::construct", "SlideListPanel::new", "SlideListPanel::place_of", "SlideListPanel::seen",
    "SlideDropLine", "SlideDropLine::construct", "SlideDropLine::new", "SlideList", "SlideList::construct",
    "SlideList::new", "SlideList::session", "SlideList::set_session", "SlideList::is_sorter",
    "SlideList::set_is_sorter", "SlideList::item_width", "SlideList::set_item_width", "SlideList::panel",
    "SlideList::items", "SlideList::collapse_sections", "SlideList::set_open_handler"] : List String).Nodup := by
  decide

/-- `slide_view.rs`: its 8 public items have different names. -/
theorem slide_view_public_items : ([
    "SlideView", "SlideView::construct", "SlideView::new", "SlideView::is_cached",
    "SlideView::set_is_cached", "SlideView::show", "SlideView::show_sheet", "SlideView::sheet"] : List String).Nodup := by
  decide

/-- `spelling.rs`: its 13 public items have different names. -/
theorem spelling_public_items : ([
    "Misspelling", "NextMisspelling", "PresentationSession::checks_spelling",
    "PresentationSession::misspelling_at_caret", "PresentationSession::next_misspelling",
    "PresentationSession::suggestions", "PresentationSession::is_still_there",
    "PresentationSession::select_misspelling", "PresentationSession::correct",
    "PresentationSession::correct_all", "PresentationSession::ignore_once",
    "PresentationSession::ignore_word", "PresentationSession::add_word"] : List String).Nodup := by
  decide

/-- `surface.rs`: its 12 public items have different names. -/
theorem surface_public_items : ([
    "SlideLayer", "SlideLayer::construct", "SlideLayer::new", "SlideSurface", "SlideSurface::construct",
    "SlideSurface::new", "SlideSurface::set_final", "SlideSurface::sheet", "SlideSurface::recorded",
    "SlideSurface::set_scale", "SlideSurface::scale", "SlideSurface::set_sheet"] : List String).Nodup := by
  decide

/-- `themes.rs`: it has one item. -/
theorem themes_public_items : ([
    "presentation_theme"] : List String).Nodup := by
  decide

/-- `util.rs`: its 3 items for its own crate have different names. -/
theorem util_public_items : ([
    "subscribe", "solid", "open_address"] : List String).Nodup := by
  decide

/-- `automation/text.rs`: its 2 items for its own crate have different names. -/
theorem automation_text_public_items : ([
    "Reading", "KeptReading"] : List String).Nodup := by
  decide

/-- `canvas/caret.rs`: its 3 public items have different names. -/
theorem canvas_caret_public_items : ([
    "CaretView", "CaretView::construct", "CaretView::new"] : List String).Nodup := by
  decide

/-- `canvas/chart.rs`: its 9 items for its own crate have different names. -/
theorem canvas_chart_public_items : ([
    "ChartPlace", "ChartDrag", "SlideCanvas::chart_handles", "SlideCanvas::press_chart_handle",
    "SlideCanvas::release_chart", "SlideCanvas::press_chart", "SlideCanvas::is_on_chart_part",
    "SlideCanvas::drag_chart", "SlideCanvas::draw_chart_part"] : List String).Nodup := by
  decide

/-- `canvas/crop.rs`: its 4 public items have different names. -/
theorem canvas_crop_public_items : ([
    "SlideCanvas::cropped", "SlideCanvas::toggle_crop", "SlideCanvas::crop_to_ratio",
    "SlideCanvas::crop_to_shape"] : List String).Nodup := by
  decide

/-- `canvas/dropper.rs`: it has one public item. -/
theorem canvas_dropper_public_items : ([
    "PresentationSession::is_picking_color"] : List String).Nodup := by
  decide

/-- `canvas/keyboard.rs`: its 3 items for its own crate have different names. -/
theorem canvas_keyboard_public_items : ([
    "platform_keys", "SlideCanvas::key_down", "SlideCanvas::type_text"] : List String).Nodup := by
  decide

/-- `canvas/mod.rs`: its 15 public items have different names. -/
theorem canvas_mod_public_items : ([
    "SlideCanvas", "SlideCanvas::construct", "SlideCanvas::new", "SlideCanvas::session",
    "SlideCanvas::set_session", "SlideCanvas::zoom", "SlideCanvas::origin", "SlideCanvas::to_sheet",
    "SlideCanvas::to_canvas", "SlideCanvas::is_read_only", "SlideCanvas::set_is_read_only",
    "SlideCanvas::overlay", "SlideCanvas::surface", "SlideCanvas::show_area", "SlideCanvas::show_selection"] : List String).Nodup := by
  decide

/-- `canvas/nodes.rs`: its 6 public items have different names. -/
theorem canvas_nodes_public_items : ([
    "NodeCommand", "NodeCommand::label", "SlideCanvas::edited_points", "SlideCanvas::toggle_points",
    "SlideCanvas::node_commands", "SlideCanvas::run_node_command"] : List String).Nodup := by
  decide

/-- `canvas/overlay.rs`: its 4 public items have different names. -/
theorem canvas_overlay_public_items : ([
    "SlideOverlay", "SlideOverlay::construct", "SlideOverlay::new", "SlideOverlay::drawn"] : List String).Nodup := by
  decide

/-- `canvas/pointer.rs`: its 9 items for its own crate have different names. -/
theorem canvas_pointer_public_items : ([
    "Grain", "Drag", "Keys", "SlideCanvas::start_drag", "SlideCanvas::cancel_drag",
    "SlideCanvas::end_gesture", "SlideCanvas::update_cursor", "to_emu", "default_size"] : List String).Nodup := by
  decide

/-- `canvas/target.rs`: its 7 items for its own crate have different names. -/
theorem canvas_target_public_items : ([
    "HandleKind", "Handle", "Target", "is_line", "SlideCanvas::handles", "SlideCanvas::comment_marks",
    "SlideCanvas::target_at"] : List String).Nodup := by
  decide

/-- `canvas/text_client.rs`: it has one public item. -/
theorem canvas_text_client_public_items : ([
    "SlideTextClient::new"] : List String).Nodup := by
  decide

/-- `canvas/tools.rs`: its 4 public items have different names. -/
theorem canvas_tools_public_items : ([
    "EditorTool", "SlideCanvas::tool", "SlideCanvas::set_tool", "SlideCanvas::tool_changed"] : List String).Nodup := by
  decide

/-- `editor/chart_data.rs`: it has one public item. -/
theorem editor_chart_data_public_items : ([
    "PresentationEditor::chart_data_editor"] : List String).Nodup := by
  decide

/-- `editor/cleaning.rs`: its 2 items for its own crate have different names. -/
theorem editor_cleaning_public_items : ([
    "PresentationEditor::ask_to_inspect", "PresentationEditor::ask_to_compress"] : List String).Nodup := by
  decide

/-- `editor/comments.rs`: its 2 public items have different names. -/
theorem editor_comments_public_items : ([
    "PresentationEditor::current_comment", "PresentationEditor::set_current_comment"] : List String).Nodup := by
  decide

/-- `editor/dialogs.rs`: its 7 public items have different names. -/
theorem editor_dialogs_public_items : ([
    "ProgressCard::set", "PresentationEditor::accept_dialog", "PresentationEditor::has_dialog",
    "PresentationEditor::close_dialog", "PresentationEditor::leave", "PresentationEditor::tell",
    "PresentationEditor::ask_for_album"] : List String).Nodup := by
  decide

/-- `editor/files.rs`: its 6 public items have different names. -/
theorem editor_files_public_items : ([
    "PresentationEditor::open_path", "PresentationEditor::browse_for_theme",
    "PresentationEditor::print_options", "PresentationEditor::set_print_options",
    "PresentationEditor::print", "PresentationEditor::fill_with_picture_file"] : List String).Nodup := by
  decide

/-- `editor/menus.rs`: its 9 items for its own crate have different names. -/
theorem editor_menus_public_items : ([
    "Entry", "commands", "merge_menu", "paste_menu", "PresentationEditor::items",
    "PresentationEditor::canvas_menu", "PresentationEditor::show_canvas_menu",
    "PresentationEditor::list_menu", "PresentationEditor::show_list_menu"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsPresentation.PublicItemsPart01
