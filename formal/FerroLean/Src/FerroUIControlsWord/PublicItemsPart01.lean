/-!
  # FerroUI.Controls.Word: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.FerroUIControlsWord.PublicItemsPart01

/-- `assets.rs`: it has one item for its own crate. -/
theorem assets_public_items : ([
    "register"] : List String).Nodup := by
  decide

/-- `automation.rs`: its 2 items for its own crate have different names. -/
theorem automation_public_items : ([
    "canvas_peer", "refresh"] : List String).Nodup := by
  decide

/-- `build.rs`: its 2 own items have different names. -/
theorem build_public_items : ([
    "collect", "main"] : List String).Nodup := by
  decide

/-- `characters.rs`: its 7 items for its own crate have different names. -/
theorem characters_public_items : ([
    "insert_sign", "format", "format_text", "toggle", "grow", "clear", "is_text"] : List String).Nodup := by
  decide

/-- `charts.rs`: its 15 public items have different names. -/
theorem charts_public_items : ([
    "WordSession::selected_chart", "WordSession::chart_part", "WordSession::select_chart_part",
    "WordSession::change_chart", "WordSession::chart_kind", "WordSession::has_chart",
    "WordSession::chart_workbook", "WordSession::set_chart_data", "WordSession::chart_parts",
    "WordSession::step_chart_part", "WordSession::delete_chart_part", "WordSession::chart_title",
    "WordSession::set_chart_title", "WordSession::chart_series_kind", "WordSession::set_chart_series_kind"] : List String).Nodup := by
  decide

/-- `clipboard.rs`: its 11 public items have different names. -/
theorem clipboard_public_items : ([
    "PasteOption", "WordSession::object_pictures", "WordSession::object_picture",
    "WordSession::insert_picture", "WordSession::replace_picture", "WordSession::set_node_picture",
    "WordSession::fill_with_picture", "WordSession::paste_fragment", "WordCanvas::copy", "WordCanvas::cut",
    "WordCanvas::paste"] : List String).Nodup := by
  decide

/-- `colors.rs`: its 8 public items have different names. -/
theorem colors_public_items : ([
    "Colors::of", "Colors::of_document", "Colors::resolve", "Colors::rgba", "Colors::to_model",
    "Colors::to_palette", "Colors::theme_fonts", "Colors::font"] : List String).Nodup := by
  decide

/-- `commands.rs`: its 12 public items have different names. -/
theorem commands_public_items : ([
    "CommandState", "WordCommand::from_id", "WordCommand::menu_name", "WordCommand::icon",
    "WordCommand::gesture", "WordCommand::of_keys", "WordCommand::keys_text", "WordCommand::opens_pane",
    "WordCommand::is_option", "WordCanvas::run", "WordCanvas::state", "WordCanvas::format"] : List String).Nodup := by
  decide

/-- `describe.rs`: its 2 items for its own crate have different names. -/
theorem describe_public_items : ([
    "describe_run", "describe_paragraph"] : List String).Nodup := by
  decide

/-- `diagrams.rs`: its 7 public items have different names. -/
theorem diagrams_public_items : ([
    "DiagramLook", "WordSession::has_diagram", "WordSession::selected_diagram", "WordSession::diagram_look",
    "WordSession::diagram_node", "WordSession::select_diagram_node", "WordSession::change_diagram"] : List String).Nodup := by
  decide

/-- `equations.rs`: its 2 public items have different names. -/
theorem equations_public_items : ([
    "equation_tiles", "WordCanvas::insert_equation_item"] : List String).Nodup := by
  decide

/-- `exchange.rs`: its 4 items for its own crate have different names. -/
theorem exchange_public_items : ([
    "offer", "is_offered", "pasted", "dropped"] : List String).Nodup := by
  decide

/-- `files.rs`: its 3 public items have different names. -/
theorem files_public_items : ([
    "WordSession::file_data", "WordEditor::open_path", "WordEditor::print"] : List String).Nodup := by
  decide

/-- `languages.rs`: it has one public item. -/
theorem languages_public_items : ([
    "Letters::of"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `lib.rs`: its 35 items have different names. -/
theorem lib_public_items : ([
    "generated", "assets", "automation", "canvas", "characters", "charts", "clipboard", "colors",
    "commands", "describe", "diagrams", "dialogs", "equations", "exchange", "files", "flyouts", "languages",
    "look", "mailing", "menus", "mini_bar", "numbers", "panes", "pdf", "print", "register_types",
    "rich_text", "ruler", "rust_paths", "session", "spelling", "tests", "themes", "typing", "word_editor"] : List String).Nodup := by
  decide

/-- `look.rs`: its 2 public items have different names. -/
theorem look_public_items : ([
    "Kept::attach", "Kept::of"] : List String).Nodup := by
  decide

/-- `mailing.rs`: its 12 public items have different names. -/
theorem mailing_public_items : ([
    "WordSession::merge_kind", "WordSession::set_merge_kind", "WordSession::recipients",
    "WordSession::set_recipients", "WordSession::recipients_path", "WordSession::letter",
    "WordSession::is_letter_shown", "WordSession::show_letter", "WordSession::highlights_merge_fields",
    "WordSession::set_highlights_merge_fields", "WordSession::merged", "WordSession::merged_with"] : List String).Nodup := by
  decide

/-- `menus.rs`: its 6 items for its own crate have different names. -/
theorem menus_public_items : ([
    "Entry", "commands", "WordEditor::connect_menus", "WordEditor::items", "WordEditor::show_menu_over",
    "WordEditor::text_menu"] : List String).Nodup := by
  decide

/-- `mini_bar.rs`: its 5 items for its own crate have different names. -/
theorem mini_bar_public_items : ([
    "MiniBar", "WordEditor::connect_mini_bar", "WordEditor::hide_mini_bar",
    "WordEditor::show_mini_bar_with", "WordEditor::update_mini_bar"] : List String).Nodup := by
  decide

/-- `numbers.rs`: its 10 public items have different names. -/
theorem numbers_public_items : ([
    "WordContext", "WordNumber", "WordNumber::label", "WordNumber::icon", "WordNumber::unit",
    "WordNumber::step", "WordNumber::range", "WordCanvas::contexts", "WordEditor::number",
    "WordEditor::set_number"] : List String).Nodup := by
  decide

/-- `pdf.rs`: it has one public item. -/
theorem pdf_public_items : ([
    "WordSession::pdf"] : List String).Nodup := by
  decide

/-- `print.rs`: its 5 public items have different names. -/
theorem print_public_items : ([
    "PaperFit", "WordPrintOptions", "WordPrintOptions::ticket", "WordPages::layout",
    "WordSession::print_pages"] : List String).Nodup := by
  decide

/-- `register_types.rs`: its 2 public items have different names. -/
theorem register_types_public_items : ([
    "register_types", "register_classes"] : List String).Nodup := by
  decide

/-- `ruler.rs`: its 5 public items have different names. -/
theorem ruler_public_items : ([
    "WordRuler", "WordRuler::construct", "WordRuler::new", "WordRuler::tab_kind", "WordRuler::set_tab_kind"] : List String).Nodup := by
  decide

/-- `rust_paths.rs`: its 5 items have different names. -/
theorem rust_paths_public_items : ([
    "crate::WordCanvas", "crate::WordDialog", "crate::WordEditor", "crate::WordOverlay", "crate::WordRuler"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `session.rs`: its 45 public items have different names. -/
theorem session_public_items : ([
    "SessionChange", "SessionChange::and", "SessionChange::is_any", "WordView", "PageFlow", "ViewOptions",
    "ViewOptions::panes", "ViewOptions::is_pane_open", "ViewOptions::set_pane", "CopiedFormat",
    "WordSession", "WordSession::new", "WordSession::with_painter", "WordSession::read",
    "WordSession::edit", "WordSession::preview", "WordSession::ask", "WordSession::changed",
    "WordSession::open", "WordSession::path", "WordSession::saved_to", "WordSession::password",
    "WordSession::set_password", "WordSession::document", "WordSession::document_for_file",
    "WordSession::depict", "WordSession::layout", "WordSession::locate", "WordSession::painter",
    "WordSession::printed", "WordSession::page_of", "WordSession::clip", "WordSession::set_clip",
    "WordSession::copied_format", "WordSession::set_copied_format", "WordSession::correct_options",
    "WordSession::set_correct_options", "WordSession::view_options", "WordSession::set_view_options",
    "WordSession::markup", "WordSession::search", "WordSession::set_search", "WordSession::author",
    "WordSession::set_author", "WordSession::update_fields"] : List String).Nodup := by
  decide

/-- `spelling.rs`: its 12 public items have different names. -/
theorem spelling_public_items : ([
    "Misspelling", "NextMisspelling", "WordSession::checks_spelling", "WordSession::misspellings",
    "WordSession::misspelling_at", "WordSession::next_misspelling", "WordSession::suggestions",
    "WordSession::correct", "WordSession::correct_all", "WordSession::ignore_once",
    "WordSession::ignore_word", "WordSession::add_word"] : List String).Nodup := by
  decide

/-- `themes.rs`: it has one item. -/
theorem themes_public_items : ([
    "word_theme"] : List String).Nodup := by
  decide

/-- `typing.rs`: its 2 items for its own crate have different names. -/
theorem typing_public_items : ([
    "type_text", "type_paragraph"] : List String).Nodup := by
  decide

/-- `word_editor.rs`: its 30 public items have different names. -/
theorem word_editor_public_items : ([
    "ZoomMode", "WordEditor", "WordEditor::construct", "WordEditor::new", "WordEditor::status_changed",
    "WordEditor::print_options", "WordEditor::set_print_options", "WordEditor::has_dialog",
    "WordEditor::canvas", "WordEditor::session", "WordEditor::set_session", "WordEditor::show_pane",
    "WordEditor::chart_data_editor", "WordEditor::run", "WordEditor::zoom_factor",
    "WordEditor::set_zoom_factor", "WordEditor::zoom_mode", "WordEditor::set_zoom_mode",
    "WordEditor::restore_zoom", "WordEditor::is_read_only", "WordEditor::set_is_read_only",
    "WordEditor::is_metric", "WordEditor::set_is_metric", "WordEditor::shows_mini_bar",
    "WordEditor::set_shows_mini_bar", "WordEditor::set_font", "WordEditor::set_font_size",
    "WordEditor::scroll_viewer", "WordEditor::ruler", "WordEditor::zoom_by"] : List String).Nodup := by
  decide

/-- `canvas/caret.rs`: its 3 public items have different names. -/
theorem canvas_caret_public_items : ([
    "CaretView", "CaretView::construct", "CaretView::new"] : List String).Nodup := by
  decide

/-- `canvas/chart.rs`: it has one public item. -/
theorem canvas_chart_public_items : ([
    "ChartDrag::is_far"] : List String).Nodup := by
  decide

/-- `canvas/controls.rs`: its 3 public items have different names. -/
theorem canvas_controls_public_items : ([
    "WordCanvas::open_control", "WordCanvas::open_edge", "WordCanvas::set_request_handler"] : List String).Nodup := by
  decide

/-- `canvas/diagram.rs`: its 6 items for its own crate have different names. -/
theorem canvas_diagram_public_items : ([
    "WordCanvas::press_diagram", "WordCanvas::is_on_node", "WordCanvas::type_in_node",
    "WordCanvas::delete_in_node", "WordCanvas::split_node", "WordCanvas::draw_node"] : List String).Nodup := by
  decide

/-- `canvas/draw_table.rs`: its 4 items for its own crate have different names. -/
theorem canvas_draw_table_public_items : ([
    "Stroke", "WordCanvas::stroke", "WordCanvas::draw_in_table", "WordCanvas::erase"] : List String).Nodup := by
  decide

/-- `canvas/equation.rs`: its 10 public items have different names. -/
theorem canvas_equation_public_items : ([
    "WordCanvas::is_in_equation", "WordCanvas::equation", "WordCanvas::enter_equation",
    "WordCanvas::leave_equation", "WordCanvas::insert_equation", "WordCanvas::insert_template",
    "WordCanvas::insert_sign", "WordCanvas::letter_style", "WordCanvas::set_alphabet",
    "WordCanvas::format_text"] : List String).Nodup := by
  decide

/-- `canvas/keyboard.rs`: its 2 public items have different names. -/
theorem canvas_keyboard_public_items : ([
    "WordCanvas::type_text", "WordCanvas::apply"] : List String).Nodup := by
  decide

/-- `canvas/marks.rs`: its 2 items for its own crate have different names. -/
theorem canvas_marks_public_items : ([
    "Known", "WordCanvas::update_marks"] : List String).Nodup := by
  decide

/-- `canvas/mod.rs`: its 23 public items have different names. -/
theorem canvas_mod_public_items : ([
    "WordCanvas", "WordCanvas::construct", "WordCanvas::new", "WordCanvas::session",
    "WordCanvas::set_session", "WordCanvas::moved", "WordCanvas::viewport", "WordCanvas::zoom",
    "WordCanvas::page_rect", "WordCanvas::to_canvas", "WordCanvas::to_canvas_rect", "WordCanvas::to_page",
    "WordCanvas::page_at", "WordCanvas::page_views", "WordCanvas::focus_page", "WordCanvas::current_page",
    "WordCanvas::show_page", "WordCanvas::go_to_page", "WordCanvas::show_range", "WordCanvas::is_read_only",
    "WordCanvas::set_is_read_only", "WordCanvas::set_link_handler", "WordCanvas::set_open_handler"] : List String).Nodup := by
  decide

/-- `canvas/motion.rs`: its 4 public items have different names. -/
theorem canvas_motion_public_items : ([
    "Motion", "WordCanvas::move_caret", "WordCanvas::select_all", "WordCanvas::leave_edge"] : List String).Nodup := by
  decide

/-- `canvas/objects.rs`: its 4 public items have different names. -/
theorem canvas_objects_public_items : ([
    "ObjectDrag::is_far", "ObjectDrag::moves", "WordCanvas::is_cropping", "WordCanvas::toggle_crop"] : List String).Nodup := by
  decide

/-- `canvas/outline.rs`: its 4 public items have different names. -/
theorem canvas_outline_public_items : ([
    "WordCanvas::fold", "WordCanvas::fold_all", "WordCanvas::show_level", "WordCanvas::set_outlining"] : List String).Nodup := by
  decide

/-- `canvas/overlay.rs`: its 4 public items have different names. -/
theorem canvas_overlay_public_items : ([
    "WordOverlay", "WordOverlay::construct", "WordOverlay::new", "WordOverlay::drawn"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsWord.PublicItemsPart01
