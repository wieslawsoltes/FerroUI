/-!
  # FerroUI.Controls.Presentation: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.FerroUIControlsPresentation.PublicItemsPart01

/-- `assets.rs`: its 1 public item has a name. -/
theorem assets_public_items : ([
    "register"] : List String).Nodup := by
  decide

/-- `automation.rs`: its 5 public items have different names. -/
theorem automation_public_items : ([
    "sheet_name", "canvas_peer", "show_peer", "list_peer", "refresh"] : List String).Nodup := by
  decide

/-- `build.rs`: its 2 items have different names. -/
theorem build_items : ([
    "collect", "main"] : List String).Nodup := by
  decide

/-- `clipboard.rs`: its 9 public items have different names. -/
theorem clipboard_public_items : ([
    "PasteOption", "keep", "paste_clip", "paste", "SlideCanvas::copy", "SlideCanvas::cut", "SlideCanvas::paste",
    "SlideCanvas::accepts", "SlideCanvas::drop_data"] : List String).Nodup := by
  decide

/-- `export.rs`: its 12 public items have different names. -/
theorem export_public_items : ([
    "PictureFormat", "PictureFormat::extension", "ExportOptions", "png_of", "pixels_of", "exported_slides",
    "PresentationSession::slide_png", "PresentationSession::slide_svg", "PresentationSession::slide_picture",
    "PresentationSession::selection_png", "clip_png", "poster"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `lib.rs`: its 26 items have different names. -/
theorem lib_items : ([
    "generated", "assets", "automation", "canvas", "clipboard", "commands", "editor", "export", "flyouts",
    "outline", "panes", "print", "register_types", "ruler", "rust_paths", "search", "session", "show",
    "slide_editor", "slide_list", "slide_view", "spelling", "surface", "tests", "themes", "util"] : List String).Nodup := by
  decide

/-- `outline.rs`: its 6 public items have different names. -/
theorem outline_public_items : ([
    "OutlineView", "OutlineView::construct", "OutlineView::new", "OutlineView::session",
    "OutlineView::set_session", "OutlineView::inputs"] : List String).Nodup := by
  decide

/-- `register_types.rs`: its 2 public items have different names. -/
theorem register_types_public_items : ([
    "register_types", "register_classes"] : List String).Nodup := by
  decide

/-- `ruler.rs`: its 4 public items have different names. -/
theorem ruler_public_items : ([
    "SlideRuler", "SlideRuler::construct", "SlideRuler::new", "SlideRuler::attach"] : List String).Nodup := by
  decide

/-- `rust_paths.rs`: its 17 paths have different names. -/
theorem rust_paths_paths : ([
    "crate::OutlineView", "crate::PresentationEditor", "crate::PresentationSearchBar", "crate::PresenterView",
    "crate::ShowInkLayer", "crate::ShowSurface", "crate::SlideCanvas", "crate::SlideEditor", "crate::SlideList",
    "crate::SlideListItem", "crate::SlideListPanel", "crate::SlideOverlay", "crate::SlideRuler",
    "crate::SlideSectionHeader", "crate::SlideShowView", "crate::SlideSurface", "crate::SlideView"] : List String).Nodup := by
  decide

/-- `search.rs`: its 11 public items have different names. -/
theorem search_public_items : ([
    "PresentationSearchBar", "PresentationSearchBar::construct", "PresentationSearchBar::new",
    "PresentationSearchBar::set_session", "PresentationSearchBar::text_box",
    "PresentationSearchBar::replacement_box", "PresentationSearchBar::open", "PresentationSearchBar::close",
    "PresentationSearchBar::closed", "PresentationSearchBar::find", "PresentationSearchBar::replace"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `session.rs`: its 36 public items have different names. -/
theorem session_public_items : ([
    "SessionChange", "SessionChange::is_any", "ViewOptions", "PresentationSession", "PresentationSession::new",
    "PresentationSession::with_renderer", "PresentationSession::read", "PresentationSession::edit",
    "PresentationSession::preview", "PresentationSession::changed", "PresentationSession::spelling",
    "PresentationSession::downgrade", "PresentationSession::raise", "PresentationSession::color_picker",
    "PresentationSession::raise_options", "PresentationSession::open", "PresentationSession::path",
    "PresentationSession::saved_to", "PresentationSession::document", "PresentationSession::renderer",
    "PresentationSession::laid_at", "PresentationSession::clip", "PresentationSession::set_clip",
    "PresentationSession::copied_format", "PresentationSession::set_copied_format",
    "PresentationSession::copied_effects", "PresentationSession::set_copied_effects",
    "PresentationSession::correct_options", "PresentationSession::set_correct_options",
    "PresentationSession::snap_options", "PresentationSession::set_snap_options",
    "PresentationSession::view_options", "PresentationSession::set_view_options", "PresentationSession::author",
    "PresentationSession::set_author", "now"] : List String).Nodup := by
  decide

/-- `slide_editor.rs`: its 22 public items have different names. -/
theorem slide_editor_public_items : ([
    "SlideEditor", "SlideEditor::zoom_factor_property", "SlideEditor::is_zoom_to_fit_property",
    "SlideEditor::is_read_only_property", "SlideEditor::is_metric_property", "SlideEditor::construct",
    "SlideEditor::new", "SlideEditor::canvas", "SlideEditor::session", "SlideEditor::set_session",
    "SlideEditor::zoom_factor", "SlideEditor::set_zoom_factor", "SlideEditor::is_zoom_to_fit",
    "SlideEditor::set_is_zoom_to_fit", "SlideEditor::is_read_only", "SlideEditor::set_is_read_only",
    "SlideEditor::is_metric", "SlideEditor::set_is_metric", "SlideEditor::zoom_at", "SlideEditor::zoom_by",
    "SlideEditor::to_viewport", "SlideEditor::show_next_slide"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `slide_list.rs`: its 35 public items have different names. -/
theorem slide_list_public_items : ([
    "SlideListItem", "SlideListItem::construct", "SlideListItem::new", "SlideListItem::slide",
    "SlideSectionHeader", "SlideSectionHeader::construct", "SlideSectionHeader::new", "ListTarget",
    "SlideListPanel", "SlideListPanel::construct", "SlideListPanel::new", "SlideListPanel::session",
    "SlideListPanel::places", "SlideListPanel::place_of", "SlideListPanel::seen", "SlideDropLine",
    "SlideDropLine::construct", "SlideDropLine::new", "SlideList", "SlideList::is_sorter_property",
    "SlideList::item_width_property", "SlideList::construct", "SlideList::new", "SlideList::session",
    "SlideList::set_session", "SlideList::is_sorter", "SlideList::set_is_sorter", "SlideList::item_width",
    "SlideList::set_item_width", "SlideList::panel", "SlideList::items", "SlideList::collapse_sections",
    "SlideList::set_is_chooser", "SlideList::set_menu_handler", "SlideList::set_open_handler"] : List String).Nodup := by
  decide

/-- `slide_view.rs`: its 10 public items have different names. -/
theorem slide_view_public_items : ([
    "SlideView", "SlideView::is_cached_property", "fit", "SlideView::construct", "SlideView::new",
    "SlideView::is_cached", "SlideView::set_is_cached", "SlideView::show", "SlideView::show_sheet",
    "SlideView::sheet"] : List String).Nodup := by
  decide

/-- `spelling.rs`: its 16 public items have different names. -/
theorem spelling_public_items : ([
    "Misspelling", "NextMisspelling", "Spelling", "PresentationSession::checks_spelling",
    "PresentationSession::spelling_changed", "PresentationSession::visit_mistakes",
    "PresentationSession::misspelling_at_caret", "PresentationSession::next_misspelling",
    "PresentationSession::suggestions", "PresentationSession::is_still_there",
    "PresentationSession::select_misspelling", "PresentationSession::correct",
    "PresentationSession::correct_all", "PresentationSession::ignore_once", "PresentationSession::ignore_word",
    "PresentationSession::add_word"] : List String).Nodup := by
  decide

/-- `surface.rs`: its 16 public items have different names. -/
theorem surface_public_items : ([
    "Content", "SlideLayer", "SlideLayer::construct", "SlideLayer::new", "SlideLayer::of_show",
    "SlideLayer::set", "SlideSurface", "SlideSurface::construct", "SlideSurface::new",
    "SlideSurface::set_final", "SlideSurface::sheet", "SlideSurface::recorded", "SlideSurface::set_scale",
    "SlideSurface::set_scales", "SlideSurface::scale", "SlideSurface::set_sheet"] : List String).Nodup := by
  decide

/-- `themes.rs`: its 4 public items have different names. -/
theorem themes_public_items : ([
    "name::construct", "name::new", "name::with_service_provider", "name::as_style"] : List String).Nodup := by
  decide

/-- `util.rs`: its 3 public items have different names. -/
theorem util_public_items : ([
    "subscribe", "solid", "open_address"] : List String).Nodup := by
  decide

/-- `automation/text.rs`: its 2 public items have different names. -/
theorem automation_text_public_items : ([
    "Reading", "KeptReading"] : List String).Nodup := by
  decide

/-- `canvas/caret.rs`: its 5 public items have different names. -/
theorem canvas_caret_public_items : ([
    "CaretView", "CaretView::construct", "CaretView::new", "SlideCanvas::caret_line",
    "SlideCanvas::update_caret"] : List String).Nodup := by
  decide

/-- `canvas/chart.rs`: its 9 public items have different names. -/
theorem canvas_chart_public_items : ([
    "ChartPlace", "ChartDrag", "SlideCanvas::chart_handles", "SlideCanvas::press_chart_handle",
    "SlideCanvas::release_chart", "SlideCanvas::press_chart", "SlideCanvas::is_on_chart_part",
    "SlideCanvas::drag_chart", "SlideCanvas::draw_chart_part"] : List String).Nodup := by
  decide

/-- `canvas/crop.rs`: its 10 public items have different names. -/
theorem canvas_crop_public_items : ([
    "CropFrame", "CropDrag", "SlideCanvas::cropped", "SlideCanvas::toggle_crop", "SlideCanvas::crop_frame",
    "SlideCanvas::crop_target", "SlideCanvas::press_crop", "SlideCanvas::drag_crop",
    "SlideCanvas::crop_to_ratio", "SlideCanvas::crop_to_shape"] : List String).Nodup := by
  decide

/-- `canvas/dropper.rs`: its 11 public items have different names. -/
theorem canvas_dropper_public_items : ([
    "Pixels", "TakeColor", "PresentationSession::pick_color", "PresentationSession::is_picking_color",
    "PresentationSession::finish_color", "SlideCanvas::is_picking_color", "SlideCanvas::color_at",
    "SlideCanvas::take_color", "SlideCanvas::stop_picking_color", "SlideCanvas::forget_pixels",
    "SlideCanvas::draw_dropper"] : List String).Nodup := by
  decide

/-- `canvas/keyboard.rs`: its 3 public items have different names. -/
theorem canvas_keyboard_public_items : ([
    "platform_keys", "SlideCanvas::key_down", "SlideCanvas::type_text"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `canvas/mod.rs`: its 26 public items have different names. -/
theorem canvas_mod_public_items : ([
    "SlideCanvas", "SlideCanvas::construct", "SlideCanvas::new", "SlideCanvas::session",
    "SlideCanvas::set_session", "SlideCanvas::changed", "SlideCanvas::laid", "SlideCanvas::set_preview",
    "SlideCanvas::zoom", "SlideCanvas::set_zoom", "SlideCanvas::origin", "SlideCanvas::to_sheet",
    "SlideCanvas::to_canvas", "SlideCanvas::to_canvas_rect", "SlideCanvas::is_read_only",
    "SlideCanvas::set_is_read_only", "SlideCanvas::overlay", "SlideCanvas::surface",
    "SlideCanvas::set_menu_handler", "SlideCanvas::set_pointer_handler", "SlideCanvas::pointer_on_sheet",
    "SlideCanvas::set_open_handler", "SlideCanvas::set_comment_handler", "SlideCanvas::show_area",
    "SlideCanvas::show_selection", "register"] : List String).Nodup := by
  decide

/-- `canvas/nodes.rs`: its 17 public items have different names. -/
theorem canvas_nodes_public_items : ([
    "NodePart", "NodeCommand", "NodeCommand::label", "NodeDrag", "NodeState", "SlideCanvas::edited_points",
    "SlideCanvas::toggle_points", "SlideCanvas::leave_points", "SlideCanvas::node_target",
    "SlideCanvas::press_node", "SlideCanvas::drag_node", "SlideCanvas::release_node",
    "SlideCanvas::delete_node", "SlideCanvas::press_node_menu", "SlideCanvas::node_commands",
    "SlideCanvas::run_node_command", "SlideCanvas::draw_nodes"] : List String).Nodup := by
  decide

/-- `canvas/overlay.rs`: its 11 public items have different names. -/
theorem canvas_overlay_public_items : ([
    "brush", "pen", "SlideOverlay", "SlideOverlay::construct", "SlideOverlay::new", "SlideOverlay::set_canvas",
    "SlideOverlay::drawn", "polygon", "circle", "SlideCanvas::mistakes", "rect_of"] : List String).Nodup := by
  decide

/-- `canvas/pointer.rs`: its 9 public items have different names. -/
theorem canvas_pointer_public_items : ([
    "Grain", "Drag", "Keys", "SlideCanvas::start_drag", "SlideCanvas::cancel_drag", "SlideCanvas::end_gesture",
    "SlideCanvas::update_cursor", "to_emu", "default_size"] : List String).Nodup := by
  decide

/-- `canvas/target.rs`: its 7 public items have different names. -/
theorem canvas_target_public_items : ([
    "HandleKind", "Handle", "Target", "is_line", "SlideCanvas::handles", "SlideCanvas::comment_marks",
    "SlideCanvas::target_at"] : List String).Nodup := by
  decide

/-- `canvas/text_client.rs`: its 6 public items have different names. -/
theorem canvas_text_client_public_items : ([
    "SlideTextClient", "SlideTextClient::new", "SlideCanvas::text_client", "SlideCanvas::composed_range",
    "SlideCanvas::end_composition", "SlideCanvas::notify_text_client"] : List String).Nodup := by
  decide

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

end FerroLean.Src.FerroUIControlsPresentation.PublicItemsPart01
