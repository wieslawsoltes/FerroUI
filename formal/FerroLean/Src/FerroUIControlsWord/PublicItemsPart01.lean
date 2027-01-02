/-!
  # FerroUI.Controls.Word: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.FerroUIControlsWord.PublicItemsPart01

/-- `assets.rs`: its 1 public item has a name. -/
theorem assets_public_items : ([
    "register"] : List String).Nodup := by
  decide

/-- `build.rs`: its 2 items have different names. -/
theorem build_items : ([
    "collect", "main"] : List String).Nodup := by
  decide

/-- `clipboard.rs`: its 10 public items have different names. -/
theorem clipboard_public_items : ([
    "PasteOption", "WordSession::picture_size", "WordSession::insert_picture", "WordSession::replace_picture",
    "WordSession::paste_fragment", "register_drops", "WordCanvas::keep", "WordCanvas::copy", "WordCanvas::cut",
    "WordCanvas::paste"] : List String).Nodup := by
  decide

/-- `colors.rs`: its 7 public items have different names. -/
theorem colors_public_items : ([
    "Colors", "Colors::of", "Colors::resolve", "Colors::to_model", "Colors::to_palette", "Colors::theme_fonts",
    "Colors::font"] : List String).Nodup := by
  decide

/-- `describe.rs`: its 2 public items have different names. -/
theorem describe_public_items : ([
    "describe_run", "describe_paragraph"] : List String).Nodup := by
  decide

/-- `equations.rs`: its 10 public items have different names. -/
theorem equations_public_items : ([
    "EquationContent", "EquationItem", "EquationGroup", "equation_structures", "equation_symbols",
    "known_equations", "EquationItem::math", "EquationItem::tile", "equation_tiles",
    "WordCanvas::insert_equation_item"] : List String).Nodup := by
  decide

/-- `files.rs`: its 6 public items have different names. -/
theorem files_public_items : ([
    "open_address", "read_document", "WordEditor::new_document", "WordEditor::open_file",
    "WordEditor::save_file", "WordEditor::choose_picture"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 21 items have different names. -/
theorem lib_items : ([
    "generated", "assets", "canvas", "clipboard", "colors", "commands", "describe", "dialogs", "equations",
    "files", "menus", "panes", "register_types", "ruler", "rust_paths", "scene_target", "session", "tests",
    "themes", "typing", "word_editor"] : List String).Nodup := by
  decide

/-- `menus.rs`: its 4 public items have different names. -/
theorem menus_public_items : ([
    "Entry", "WordEditor::connect_menus", "WordEditor::show_menu_over", "WordEditor::text_menu"] : List String).Nodup := by
  decide

/-- `register_types.rs`: its 2 public items have different names. -/
theorem register_types_public_items : ([
    "register_types", "register_classes"] : List String).Nodup := by
  decide

/-- `ruler.rs`: its 6 public items have different names. -/
theorem ruler_public_items : ([
    "WordRuler", "WordRuler::construct", "WordRuler::new", "WordRuler::attach", "WordRuler::tab_kind",
    "WordRuler::set_tab_kind"] : List String).Nodup := by
  decide

/-- `rust_paths.rs`: its 5 paths have different names. -/
theorem rust_paths_paths : ([
    "crate::WordCanvas", "crate::WordDialog", "crate::WordEditor", "crate::WordOverlay", "crate::WordRuler"] : List String).Nodup := by
  decide

/-- `scene_target.rs`: its 2 public items have different names. -/
theorem scene_target_public_items : ([
    "SceneTarget", "SceneTarget::new"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `session.rs`: its 41 public items have different names. -/
theorem session_public_items : ([
    "SessionChange", "SessionChange::and", "SessionChange::is_any", "PageFlow", "ViewOptions",
    "ViewOptions::is_pane_open", "ViewOptions::set_pane", "CopiedFormat", "WordSession", "WordSession::new",
    "WordSession::with_painter", "WordSession::read", "WordSession::edit", "WordSession::ask",
    "WordSession::changed", "WordSession::raise", "WordSession::open", "WordSession::path",
    "WordSession::saved_to", "WordSession::document", "WordSession::layout", "WordSession::locate",
    "WordSession::painter", "WordSession::line_height", "WordSession::page_of", "WordSession::clip",
    "WordSession::set_clip", "WordSession::copied_format", "WordSession::set_copied_format",
    "WordSession::correct_options", "WordSession::set_correct_options", "WordSession::view_options",
    "WordSession::set_view_options", "WordSession::markup", "WordSession::search", "WordSession::set_search",
    "WordSession::author", "WordSession::set_author", "WordSession::update_fields", "Source", "now"] : List String).Nodup := by
  decide

/-- `themes.rs`: its 4 public items have different names. -/
theorem themes_public_items : ([
    "name::construct", "name::new", "name::with_service_provider", "name::as_style"] : List String).Nodup := by
  decide

/-- `typing.rs`: its 2 public items have different names. -/
theorem typing_public_items : ([
    "type_text", "type_paragraph"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `word_editor.rs`: its 26 public items have different names. -/
theorem word_editor_public_items : ([
    "ZoomMode", "WordEditor", "WordEditor::zoom_factor_property", "WordEditor::is_read_only_property",
    "WordEditor::is_metric_property", "WordEditor::construct", "WordEditor::new", "WordEditor::canvas",
    "WordEditor::session", "WordEditor::set_session", "WordEditor::ask_for", "WordEditor::show_pane",
    "WordEditor::run", "WordEditor::zoom_factor", "WordEditor::set_zoom_factor", "WordEditor::zoom_mode",
    "WordEditor::set_zoom_mode", "WordEditor::is_read_only", "WordEditor::set_is_read_only",
    "WordEditor::is_metric", "WordEditor::set_is_metric", "WordEditor::scroll_viewer", "WordEditor::ruler",
    "WordEditor::zoom_at", "WordEditor::zoom_by", "WordEditor::to_viewport"] : List String).Nodup := by
  decide

/-- `canvas/caret.rs`: its 6 public items have different names. -/
theorem canvas_caret_public_items : ([
    "CaretView", "CaretView::construct", "CaretView::new", "CaretView::hide", "WordCanvas::caret_line",
    "WordCanvas::update_caret"] : List String).Nodup := by
  decide

/-- `canvas/controls.rs`: its 14 public items have different names. -/
theorem canvas_controls_public_items : ([
    "ControlFrame", "WordCanvas::control_frame", "WordCanvas::control_button", "WordCanvas::open_control",
    "WordCanvas::set_control_handler", "WordCanvas::toggle_check_at", "WordCanvas::open_edge",
    "WordCanvas::open_edge_at", "WordCanvas::is_edge_linked", "WordCanvas::link_edge", "WordCanvas::edge_label",
    "WordCanvas::list_format", "WordCanvas::request", "WordCanvas::set_request_handler"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `canvas/equation.rs`: its 31 public items have different names. -/
theorem canvas_equation_public_items : ([
    "EquationEdit", "WordCanvas::is_in_equation", "WordCanvas::equation", "WordCanvas::enter_equation",
    "WordCanvas::enter_beside", "WordCanvas::select_equation_beside", "WordCanvas::leave_equation",
    "WordCanvas::forget_equation", "WordCanvas::check_equation", "WordCanvas::insert_equation",
    "WordCanvas::insert_template", "WordCanvas::insert_sign", "WordCanvas::type_in_equation",
    "WordCanvas::equation_key", "WordCanvas::run_in_equation", "WordCanvas::on_whole_equation",
    "WordCanvas::letter_style", "WordCanvas::is_equation_text", "WordCanvas::set_alphabet",
    "WordCanvas::format_text", "WordCanvas::paste_in_equation", "WordCanvas::equation_place",
    "WordCanvas::equation_caret", "WordCanvas::equation_frames", "WordCanvas::equation_marks",
    "WordCanvas::press_equation", "WordCanvas::drag_in_equation", "WordCanvas::can_edit_equation",
    "WordCanvas::has_selected_equation", "WordCanvas::open_selected_equation", "WordCanvas::compose_in_equation"] : List String).Nodup := by
  decide

/-- `canvas/keyboard.rs`: its 7 public items have different names. -/
theorem canvas_keyboard_public_items : ([
    "platform_keys", "WordCanvas::key_down", "WordCanvas::type_text", "WordCanvas::apply", "WordCanvas::repeat",
    "WordCanvas::remember", "Repeated"] : List String).Nodup := by
  decide

/-- `canvas/marks.rs`: its 2 public items have different names. -/
theorem canvas_marks_public_items : ([
    "Known", "WordCanvas::update_marks"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `canvas/mod.rs`: its 30 public items have different names. -/
theorem canvas_mod_public_items : ([
    "WordCanvas", "WordCanvas::construct", "WordCanvas::new", "WordCanvas::session", "WordCanvas::set_session",
    "WordCanvas::moved", "WordCanvas::read", "WordCanvas::edit", "WordCanvas::viewport",
    "WordCanvas::is_in_edge", "WordCanvas::zoom", "WordCanvas::set_zoom", "WordCanvas::page_rect",
    "WordCanvas::to_canvas", "WordCanvas::to_canvas_rect", "WordCanvas::to_page", "WordCanvas::page_at",
    "WordCanvas::shown_pages", "WordCanvas::page_views", "WordCanvas::focus_page", "WordCanvas::current_page",
    "WordCanvas::show_page", "WordCanvas::go_to_page", "WordCanvas::show_range", "WordCanvas::is_read_only",
    "WordCanvas::set_is_read_only", "WordCanvas::set_menu_handler", "WordCanvas::set_link_handler",
    "WordCanvas::set_open_handler", "WordCanvas::edge_story"] : List String).Nodup := by
  decide

/-- `canvas/motion.rs`: its 5 public items have different names. -/
theorem canvas_motion_public_items : ([
    "Motion", "WordCanvas::move_caret", "WordCanvas::select_to", "WordCanvas::select_all",
    "WordCanvas::leave_edge"] : List String).Nodup := by
  decide

/-- `canvas/objects.rs`: its 14 public items have different names. -/
theorem canvas_objects_public_items : ([
    "ObjectDrag", "ObjectDrag::is_far", "WordCanvas::start_object", "WordCanvas::drag_object",
    "WordCanvas::nudge_object", "WordCanvas::order_object", "WordCanvas::object_wrap",
    "WordCanvas::wrap_object", "WordCanvas::turn_object", "WordCanvas::is_cropping", "WordCanvas::can_crop",
    "WordCanvas::toggle_crop", "WordCanvas::open_object_text", "WordCanvas::open_object"] : List String).Nodup := by
  decide

/-- `canvas/overlay.rs`: its 8 public items have different names. -/
theorem canvas_overlay_public_items : ([
    "brush", "pen", "WordOverlay", "WordOverlay::construct", "WordOverlay::new", "WordOverlay::set_canvas",
    "WordOverlay::drawn", "draw_symbol"] : List String).Nodup := by
  decide

/-- `canvas/page.rs`: its 15 public items have different names. -/
theorem canvas_page_public_items : ([
    "PageLayer", "PageLayer::construct", "PageLayer::new", "Marks", "MarkLayer", "MarkLayer::construct",
    "MarkLayer::new", "PageView", "PageView::construct", "PageView::new", "PageView::page",
    "PageView::recorded", "PageView::set_scale", "PageView::show", "PageView::set_marks"] : List String).Nodup := by
  decide

/-- `canvas/pointer.rs`: its 10 public items have different names. -/
theorem canvas_pointer_public_items : ([
    "Grain", "Drag", "Keys", "far", "WordCanvas::cancel_drag", "WordCanvas::open_menu_at_caret",
    "WordCanvas::follow_link", "WordCanvas::open_link_here", "WordCanvas::caret_at", "WordCanvas::update_cursor"] : List String).Nodup := by
  decide

/-- `canvas/tables.rs`: its 14 public items have different names. -/
theorem canvas_tables_public_items : ([
    "Hovered", "EdgeDrag", "EdgeDrag::is_far", "WordCanvas::update_hovered", "WordCanvas::table_handle",
    "WordCanvas::select_table", "WordCanvas::select_cells", "WordCanvas::select_rows",
    "WordCanvas::select_columns", "WordCanvas::select_table_part", "WordCanvas::distribute_rows",
    "WordCanvas::start_edge", "WordCanvas::drag_edge", "WordCanvas::edge_line"] : List String).Nodup := by
  decide

/-- `canvas/target.rs`: its 8 public items have different names. -/
theorem canvas_target_public_items : ([
    "Handle", "Target", "WordCanvas::selected_object", "WordCanvas::handles", "WordCanvas::reach",
    "WordCanvas::text_at", "WordCanvas::target_at", "WordCanvas::cursor_of"] : List String).Nodup := by
  decide

/-- `canvas/text_client.rs`: its 5 public items have different names. -/
theorem canvas_text_client_public_items : ([
    "WordTextClient", "WordTextClient::new", "WordCanvas::composed_range", "WordCanvas::end_composition",
    "WordCanvas::notify_text_client"] : List String).Nodup := by
  decide

/-- `canvas/tools.rs`: its 10 public items have different names. -/
theorem canvas_tools_public_items : ([
    "WordTool", "WordTool::cursor", "WordCanvas::tool", "WordCanvas::set_tool", "WordCanvas::tool_changed",
    "WordCanvas::draw", "WordCanvas::copy_format", "WordCanvas::paste_format", "WordCanvas::paint_format",
    "drawn_area"] : List String).Nodup := by
  decide

/-- `dialogs/borders.rs`: its 1 public item has a name. -/
theorem dialogs_borders_public_items : ([
    "open"] : List String).Nodup := by
  decide

/-- `dialogs/contents.rs`: its 4 public items have different names. -/
theorem dialogs_contents_public_items : ([
    "open", "open_index", "insert_and_update", "open_entry"] : List String).Nodup := by
  decide

/-- `dialogs/control.rs`: its 1 public item has a name. -/
theorem dialogs_control_public_items : ([
    "open"] : List String).Nodup := by
  decide

/-- `dialogs/document.rs`: its 5 public items have different names. -/
theorem dialogs_document_public_items : ([
    "open_properties", "open_count", "open_protect", "open_options", "open_background"] : List String).Nodup := by
  decide

/-- `dialogs/font.rs`: its 5 public items have different names. -/
theorem dialogs_font_public_items : ([
    "FontFields", "FontFields::new", "FontFields::settle", "FontFields::props", "open"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsWord.PublicItemsPart01
