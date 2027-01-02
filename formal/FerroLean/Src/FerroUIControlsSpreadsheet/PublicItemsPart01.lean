/-!
  # FerroUI.Controls.Spreadsheet: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart01

/-- `assets.rs`: it has one item for its own crate. -/
theorem assets_public_items : ([
    "register"] : List String).Nodup := by
  decide

/-- `automation.rs`: its 4 items for its own crate have different names. -/
theorem automation_public_items : ([
    "spoken_name", "grid_peer", "tabs_peer", "name_of_selection"] : List String).Nodup := by
  decide

/-- `border_box.rs`: its 3 public items have different names. -/
theorem border_box_public_items : ([
    "BorderBox", "BorderBox::construct", "BorderBox::new"] : List String).Nodup := by
  decide

/-- `build.rs`: its 2 own items have different names. -/
theorem build_public_items : ([
    "collect", "main"] : List String).Nodup := by
  decide

/-- `chart_data.rs`: its 10 public items have different names. -/
theorem chart_data_public_items : ([
    "ChartFiles", "ChartDataOwner", "ChartData", "ChartData::open", "ChartData::control",
    "ChartData::cells", "ChartData::session", "ChartData::is_writing", "ChartData::follow",
    "ChartData::use_selected_cells"] : List String).Nodup := by
  decide

/-- `charts.rs`: its 10 items for its own crate have different names. -/
theorem charts_public_items : ([
    "free_drawing_name", "object_of", "is_chart", "is_diagram", "is_slicer", "is_control", "is_picture",
    "chart_of", "with_chart_changed", "kind_of"] : List String).Nodup := by
  decide

/-- `colors.rs`: its 2 public items have different names. -/
theorem colors_public_items : ([
    "from_palette", "SpreadsheetSession::set_up_palette"] : List String).Nodup := by
  decide

/-- `commands.rs`: its 5 public items have different names. -/
theorem commands_public_items : ([
    "EditorCommand::from_name", "EditorCommand::icon", "EditorCommand::gestures", "EditorCommand::shortcut",
    "EditorCommand::for_keys"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `forms.rs`: its 36 public items have different names. -/
theorem forms_public_items : ([
    "Number::from", "Radio::index", "Radio::set_index", "Radio::buttons", "Radio::changed",
    "Checks::chosen", "Checks::set_all", "Checks::rename", "Picker::new", "Picker::forget", "Picker::end",
    "Form::new", "Form::with_picker", "Form::with_labels", "Form::part", "Form::panel", "Form::picker",
    "Form::add", "Form::beside", "Form::line", "Form::tabs", "Form::row", "Form::heading", "Form::note",
    "Form::text", "Form::lines", "Form::password", "Form::range", "Form::full_range", "Form::check",
    "Form::check_or", "Form::choice", "Form::radio", "Form::number", "Form::list", "Form::checks"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 23 items have different names. -/
theorem lib_public_items : ([
    "generated", "assets", "automation", "border_box", "chart_data", "charts", "colors", "commands",
    "editor", "flyouts", "forms", "grid", "objects", "pictures", "print", "register_types", "rust_paths",
    "search", "session", "tabs", "tests", "themes", "util"] : List String).Nodup := by
  decide

/-- `objects.rs`: its 10 items for its own crate have different names. -/
theorem objects_public_items : ([
    "Change", "each_shape", "markup_of", "is_picture", "change_drawing", "on_properties", "change_look",
    "on_look", "first_shape", "look_of"] : List String).Nodup := by
  decide

/-- `pictures.rs`: its 3 public items have different names. -/
theorem pictures_public_items : ([
    "FoundPicture::read", "FoundPicture::content", "FoundPicture::file"] : List String).Nodup := by
  decide

/-- `print.rs`: its 6 public items have different names. -/
theorem print_public_items : ([
    "PrintedCells", "SpreadsheetPrintOptions", "SpreadsheetSession::pages",
    "SpreadsheetSession::print_pages", "SpreadsheetSession::print_ticket", "SpreadsheetSession::pdf"] : List String).Nodup := by
  decide

/-- `register_types.rs`: its 2 public items have different names. -/
theorem register_types_public_items : ([
    "register_types", "register_classes"] : List String).Nodup := by
  decide

/-- `rust_paths.rs`: its 7 items have different names. -/
theorem rust_paths_public_items : ([
    "crate::BorderBox", "crate::GridOverlay", "crate::SearchBar", "crate::SheetSurface", "crate::SheetTabs",
    "crate::SpreadsheetEditor", "crate::SpreadsheetGrid"] : List String).Nodup := by
  decide

/-- `search.rs`: its 11 public items have different names. -/
theorem search_public_items : ([
    "SearchBar", "SearchBar::construct", "SearchBar::new", "SearchBar::open", "SearchBar::close",
    "SearchBar::set_text", "SearchBar::set_replacement", "SearchBar::result", "SearchBar::find",
    "SearchBar::find_all", "SearchBar::replace"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `session.rs`: its 54 public items have different names. -/
theorem session_public_items : ([
    "SessionChange", "SessionMessage", "CopiedCells", "CopiedFormat", "WorkbookFileError",
    "SpreadsheetSession", "SpreadsheetSession::new", "SpreadsheetSession::with",
    "SpreadsheetSession::text_context", "SpreadsheetSession::source", "SpreadsheetSession::read",
    "SpreadsheetSession::read_workbook", "SpreadsheetSession::read_sheet", "SpreadsheetSession::workbook",
    "SpreadsheetSession::environment", "SpreadsheetSession::active_sheet",
    "SpreadsheetSession::active_cell", "SpreadsheetSession::selection", "SpreadsheetSession::problem_rules",
    "SpreadsheetSession::set_problem_rules", "SpreadsheetSession::scale", "SpreadsheetSession::try_edit",
    "SpreadsheetSession::edit", "SpreadsheetSession::preview", "SpreadsheetSession::change_view",
    "SpreadsheetSession::change_views", "SpreadsheetSession::grouped_sheets",
    "SpreadsheetSession::group_sheets", "SpreadsheetSession::select", "SpreadsheetSession::activate",
    "SpreadsheetSession::undo", "SpreadsheetSession::redo", "SpreadsheetSession::calculate",
    "SpreadsheetSession::changed", "SpreadsheetSession::message_raised", "SpreadsheetSession::report",
    "SpreadsheetSession::tell", "SpreadsheetSession::open", "SpreadsheetSession::open_bytes",
    "SpreadsheetSession::open_protected", "SpreadsheetSession::has_password",
    "SpreadsheetSession::set_password", "SpreadsheetSession::to_bytes", "SpreadsheetSession::properties",
    "SpreadsheetSession::set_properties", "SpreadsheetSession::path", "SpreadsheetSession::saved_to",
    "SpreadsheetSession::copied_cells", "SpreadsheetSession::set_copied_cells",
    "SpreadsheetSession::copied_format", "SpreadsheetSession::set_copied_format",
    "SpreadsheetSession::author", "SpreadsheetSession::set_author", "SpreadsheetSession::active_style"] : List String).Nodup := by
  decide

/-- `tabs.rs`: its 16 public items have different names. -/
theorem tabs_public_items : ([
    "SheetTabs", "SheetTabs::construct", "SheetTabs::new", "SheetTabs::session", "SheetTabs::set_session",
    "SheetTabs::set_is_read_only", "SheetTabs::set_gate", "SheetTabs::menu_requested",
    "SheetTabs::select_to", "SheetTabs::toggle", "SheetTabs::select_all", "SheetTabs::select_next",
    "SheetTabs::choose", "SheetTabs::add_sheet", "SheetTabs::begin_rename", "SheetTabs::tab_rect"] : List String).Nodup := by
  decide

/-- `themes.rs`: it has one item. -/
theorem themes_public_items : ([
    "spreadsheet_theme"] : List String).Nodup := by
  decide

/-- `util.rs`: its 6 items for its own crate have different names. -/
theorem util_public_items : ([
    "subscribe", "handled", "dashed_pen", "pen", "brush", "open_address"] : List String).Nodup := by
  decide

/-- `editor/bar.rs`: its 6 public items have different names. -/
theorem editor_bar_public_items : ([
    "SpreadsheetEditor::selection_name", "SpreadsheetEditor::mode_text", "SpreadsheetEditor::summary",
    "SpreadsheetEditor::summary_changed", "SpreadsheetEditor::summary_text",
    "SpreadsheetEditor::listed_names"] : List String).Nodup := by
  decide

/-- `editor/dialogs/auditing.rs`: its 3 public items have different names. -/
theorem editor_dialogs_auditing_public_items : ([
    "SpreadsheetEditor::show_error_options", "SpreadsheetEditor::show_error_checking",
    "SpreadsheetEditor::show_evaluate_formula"] : List String).Nodup := by
  decide

/-- `editor/dialogs/cells.rs`: its 10 public items have different names. -/
theorem editor_dialogs_cells_public_items : ([
    "SpreadsheetEditor::show_paste_special", "SpreadsheetEditor::show_insert_cells",
    "SpreadsheetEditor::show_row_height", "SpreadsheetEditor::show_column_width",
    "SpreadsheetEditor::show_fill_across", "SpreadsheetEditor::show_series",
    "SpreadsheetEditor::show_go_to", "SpreadsheetEditor::go_to_place", "SpreadsheetEditor::show_special",
    "SpreadsheetEditor::show_group"] : List String).Nodup := by
  decide

/-- `editor/dialogs/charts.rs`: its 7 public items have different names. -/
theorem editor_dialogs_charts_public_items : ([
    "SpreadsheetEditor::show_insert_chart", "SpreadsheetEditor::show_chart_type",
    "SpreadsheetEditor::show_move_chart", "SpreadsheetEditor::show_chart_data",
    "SpreadsheetEditor::switch_chart_data", "SpreadsheetEditor::show_chart_title",
    "SpreadsheetEditor::show_axis_titles"] : List String).Nodup := by
  decide

/-- `editor/dialogs/conditional.rs`: its 2 public items have different names. -/
theorem editor_dialogs_conditional_public_items : ([
    "SpreadsheetEditor::show_rule", "SpreadsheetEditor::show_rules"] : List String).Nodup := by
  decide

/-- `editor/dialogs/controls.rs`: it has one public item. -/
theorem editor_dialogs_controls_public_items : ([
    "SpreadsheetEditor::show_format_control"] : List String).Nodup := by
  decide

/-- `editor/dialogs/data.rs`: its 8 public items have different names. -/
theorem editor_dialogs_data_public_items : ([
    "SpreadsheetEditor::show_custom_sort", "SpreadsheetEditor::show_remove_duplicates",
    "SpreadsheetEditor::show_text_to_columns", "SpreadsheetEditor::show_advanced_filter",
    "SpreadsheetEditor::show_consolidate", "SpreadsheetEditor::show_goal_seek",
    "SpreadsheetEditor::show_data_table", "SpreadsheetEditor::show_subtotal"] : List String).Nodup := by
  decide

/-- `editor/dialogs/format.rs`: its 3 public items have different names. -/
theorem editor_dialogs_format_public_items : ([
    "StyleForm::new", "StyleForm::change", "SpreadsheetEditor::show_format_cells"] : List String).Nodup := by
  decide

/-- `editor/dialogs/functions.rs`: it has one public item. -/
theorem editor_dialogs_functions_public_items : ([
    "SpreadsheetEditor::show_functions"] : List String).Nodup := by
  decide

/-- `editor/dialogs/insert.rs`: its 3 public items have different names. -/
theorem editor_dialogs_insert_public_items : ([
    "SpreadsheetEditor::show_link", "SpreadsheetEditor::show_sparklines",
    "SpreadsheetEditor::show_drawing_text"] : List String).Nodup := by
  decide

/-- `editor/dialogs/mod.rs`: its 7 public items have different names. -/
theorem editor_dialogs_mod_public_items : ([
    "Question::new", "Question::first", "Question::answer", "SpreadsheetEditor::accept_dialog",
    "SpreadsheetEditor::has_dialog", "SpreadsheetEditor::dialog_title", "SpreadsheetEditor::close_dialog"] : List String).Nodup := by
  decide

/-- `editor/dialogs/names.rs`: its 3 public items have different names. -/
theorem editor_dialogs_names_public_items : ([
    "SpreadsheetEditor::show_define_name", "SpreadsheetEditor::show_create_names",
    "SpreadsheetEditor::show_name_manager"] : List String).Nodup := by
  decide

/-- `editor/dialogs/page.rs`: it has one public item. -/
theorem editor_dialogs_page_public_items : ([
    "SpreadsheetEditor::show_page_setup"] : List String).Nodup := by
  decide

/-- `editor/dialogs/pivots.rs`: it has one public item. -/
theorem editor_dialogs_pivots_public_items : ([
    "SpreadsheetEditor::show_insert_pivot"] : List String).Nodup := by
  decide

/-- `editor/dialogs/quick_rules.rs`: it has one public item. -/
theorem editor_dialogs_quick_rules_public_items : ([
    "SpreadsheetEditor::show_cell_style"] : List String).Nodup := by
  decide

/-- `editor/dialogs/review.rs`: its 4 public items have different names. -/
theorem editor_dialogs_review_public_items : ([
    "SpreadsheetEditor::show_note", "SpreadsheetEditor::show_protect_sheet",
    "SpreadsheetEditor::show_protect_workbook", "SpreadsheetEditor::show_encrypt"] : List String).Nodup := by
  decide

/-- `editor/dialogs/scenarios.rs`: its 2 public items have different names. -/
theorem editor_dialogs_scenarios_public_items : ([
    "SpreadsheetEditor::show_scenario_manager", "SpreadsheetEditor::show_scenario_summary"] : List String).Nodup := by
  decide

/-- `editor/dialogs/sheets.rs`: its 2 public items have different names. -/
theorem editor_dialogs_sheets_public_items : ([
    "SpreadsheetEditor::show_move_sheet", "SpreadsheetEditor::show_unhide_sheet"] : List String).Nodup := by
  decide

/-- `editor/dialogs/spelling.rs`: its 2 public items have different names. -/
theorem editor_dialogs_spelling_public_items : ([
    "SpreadsheetEditor::show_spelling", "SpreadsheetEditor::show_statistics"] : List String).Nodup := by
  decide

/-- `editor/dialogs/tables.rs`: its 3 public items have different names. -/
theorem editor_dialogs_tables_public_items : ([
    "SpreadsheetEditor::show_insert_table", "SpreadsheetEditor::show_resize_table",
    "SpreadsheetEditor::show_rename_table"] : List String).Nodup := by
  decide

/-- `editor/dialogs/validation.rs`: it has one public item. -/
theorem editor_dialogs_validation_public_items : ([
    "SpreadsheetEditor::show_validation"] : List String).Nodup := by
  decide

/-- `editor/files.rs`: its 5 public items have different names. -/
theorem editor_files_public_items : ([
    "SpreadsheetEditor::leave", "SpreadsheetEditor::open_path", "SpreadsheetEditor::print_options",
    "SpreadsheetEditor::set_print_options", "SpreadsheetEditor::print"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart01
