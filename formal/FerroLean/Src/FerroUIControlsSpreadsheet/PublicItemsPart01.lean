/-!
  # FerroUI.Controls.Spreadsheet: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart01

/-- `assets.rs`: its 1 public item has a name. -/
theorem assets_public_items : ([
    "register"] : List String).Nodup := by
  decide

/-- `border_box.rs`: its 14 public items have different names. -/
theorem border_box_public_items : ([
    "Edge", "BorderBox", "border_pen", "draw_border", "BorderBox::construct", "BorderBox::new",
    "BorderBox::set_inner", "BorderBox::set_colors", "BorderBox::lines", "BorderBox::set_lines",
    "BorderBox::set_line", "BorderBox::set_edge", "BorderBox::toggle", "BorderBox::change_from"] : List String).Nodup := by
  decide

/-- `build.rs`: its 2 items have different names. -/
theorem build_items : ([
    "collect", "main"] : List String).Nodup := by
  decide

/-- `chart_data.rs`: its 10 public items have different names. -/
theorem chart_data_public_items : ([
    "ChartFiles", "ChartDataOwner", "ChartData", "ChartData::open", "ChartData::control", "ChartData::cells",
    "ChartData::session", "ChartData::is_writing", "ChartData::follow", "ChartData::use_selected_cells"] : List String).Nodup := by
  decide

/-- `charts.rs`: its 7 public items have different names. -/
theorem charts_public_items : ([
    "free_drawing_name", "object_of", "is_chart", "is_picture", "chart_of", "with_chart_changed", "kind_of"] : List String).Nodup := by
  decide

/-- `colors.rs`: its 4 public items have different names. -/
theorem colors_public_items : ([
    "to_palette", "from_palette", "SpreadsheetSession::set_up_palette", "SpreadsheetSession::color_button"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `forms.rs`: its 58 public items have different names. -/
theorem forms_public_items : ([
    "Number", "Number::from", "label", "button", "check_box", "boxed", "value_of", "index_of", "is_on",
    "text_of", "Radio", "Radio::index", "Radio::set_index", "Radio::buttons", "Radio::changed", "Checks",
    "Checks::chosen", "Checks::set_all", "Checks::rename", "Picker", "Picker::new", "Picker::forget",
    "Picker::end", "SpreadsheetSession::reference_text", "SpreadsheetSession::text_of_range",
    "SpreadsheetSession::range_named", "SpreadsheetSession::ranges_named", "Form", "rename_row", "Form::new",
    "Form::with_picker", "Form::with_labels", "Form::part", "Form::panel", "Form::picker", "Form::add",
    "Form::beside", "Form::line", "Form::tabs", "Form::row", "Form::heading", "Form::note", "Form::text",
    "Form::lines", "Form::password", "Form::range", "Form::full_range", "Form::check", "Form::check_or",
    "Form::choice", "Form::radio", "Form::number", "Form::list", "Form::checks", "number_input", "set_items",
    "set_choices", "chosen"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 20 items have different names. -/
theorem lib_items : ([
    "generated", "assets", "border_box", "chart_data", "charts", "colors", "commands", "editor", "flyouts",
    "forms", "grid", "print", "register_types", "rust_paths", "search", "session", "tabs", "tests", "themes",
    "util"] : List String).Nodup := by
  decide

/-- `print.rs`: its 7 public items have different names. -/
theorem print_public_items : ([
    "PrintedCells", "SpreadsheetPrintOptions", "SpreadsheetSession::title", "SpreadsheetSession::pages",
    "SpreadsheetSession::print_pages", "SpreadsheetSession::print_ticket", "SpreadsheetSession::pdf"] : List String).Nodup := by
  decide

/-- `register_types.rs`: its 2 public items have different names. -/
theorem register_types_public_items : ([
    "register_types", "register_classes"] : List String).Nodup := by
  decide

/-- `rust_paths.rs`: its 7 paths have different names. -/
theorem rust_paths_paths : ([
    "crate::BorderBox", "crate::GridOverlay", "crate::SearchBar", "crate::SheetSurface", "crate::SheetTabs",
    "crate::SpreadsheetEditor", "crate::SpreadsheetGrid"] : List String).Nodup := by
  decide

/-- `search.rs`: its 14 public items have different names. -/
theorem search_public_items : ([
    "SearchBar", "SearchBar::construct", "SearchBar::new", "SearchBar::set_grid", "SearchBar::set_session",
    "SearchBar::open", "SearchBar::close", "SearchBar::set_text", "SearchBar::set_replacement",
    "SearchBar::result", "SearchBar::find", "SearchBar::find_next", "SearchBar::find_all", "SearchBar::replace"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `session.rs`: its 54 public items have different names. -/
theorem session_public_items : ([
    "SessionChange", "SessionMessage", "CopiedCells", "CopiedFormat", "WorkbookFileError", "SpreadsheetSession",
    "SpreadsheetSession::new", "SpreadsheetSession::with", "SpreadsheetSession::text_context",
    "SpreadsheetSession::source", "SpreadsheetSession::read", "SpreadsheetSession::read_workbook",
    "SpreadsheetSession::read_sheet", "SpreadsheetSession::workbook", "SpreadsheetSession::environment",
    "SpreadsheetSession::active_sheet", "SpreadsheetSession::active_cell", "SpreadsheetSession::selection",
    "SpreadsheetSession::scale", "SpreadsheetSession::fitter", "SpreadsheetSession::try_edit",
    "SpreadsheetSession::edit", "SpreadsheetSession::preview", "SpreadsheetSession::change_view",
    "SpreadsheetSession::keep_top_left", "SpreadsheetSession::select", "SpreadsheetSession::activate",
    "SpreadsheetSession::undo", "SpreadsheetSession::redo", "SpreadsheetSession::calculate",
    "SpreadsheetSession::changed", "SpreadsheetSession::message_raised", "SpreadsheetSession::raise_options",
    "SpreadsheetSession::report", "SpreadsheetSession::tell", "SpreadsheetSession::open",
    "SpreadsheetSession::open_bytes", "SpreadsheetSession::open_protected", "SpreadsheetSession::has_password",
    "SpreadsheetSession::set_password", "SpreadsheetSession::to_bytes", "SpreadsheetSession::properties",
    "SpreadsheetSession::set_properties", "SpreadsheetSession::path", "SpreadsheetSession::saved_to",
    "SpreadsheetSession::copied_cells", "SpreadsheetSession::set_copied_cells",
    "SpreadsheetSession::copied_format", "SpreadsheetSession::set_copied_format", "SpreadsheetSession::author",
    "SpreadsheetSession::set_author", "SpreadsheetSession::active_style", "this_year", "now"] : List String).Nodup := by
  decide

/-- `tabs.rs`: its 17 public items have different names. -/
theorem tabs_public_items : ([
    "SheetTabs", "SheetTabs::foreground_property", "SheetTabs::active_background_property",
    "SheetTabs::hover_background_property", "SheetTabs::line_brush_property",
    "SheetTabs::accent_brush_property", "SheetTabs::construct", "SheetTabs::new", "SheetTabs::session",
    "SheetTabs::set_session", "SheetTabs::set_is_read_only", "SheetTabs::set_gate", "SheetTabs::menu_requested",
    "SheetTabs::choose", "SheetTabs::add_sheet", "SheetTabs::begin_rename", "SheetTabs::tab_rect"] : List String).Nodup := by
  decide

/-- `themes.rs`: its 4 public items have different names. -/
theorem themes_public_items : ([
    "name::construct", "name::new", "name::with_service_provider", "name::as_style"] : List String).Nodup := by
  decide

/-- `util.rs`: its 6 public items have different names. -/
theorem util_public_items : ([
    "subscribe", "handled", "dashed_pen", "pen", "brush", "open_address"] : List String).Nodup := by
  decide

/-- `editor/bar.rs`: its 12 public items have different names. -/
theorem editor_bar_public_items : ([
    "Summaries", "SpreadsheetEditor::connect_bar", "SpreadsheetEditor::post_bar",
    "SpreadsheetEditor::selection_name", "SpreadsheetEditor::update_bar", "SpreadsheetEditor::mode_text",
    "SpreadsheetEditor::post_summary", "SpreadsheetEditor::summary", "SpreadsheetEditor::summary_changed",
    "SpreadsheetEditor::summary_text", "SpreadsheetEditor::listed_names", "SpreadsheetEditor::define_name"] : List String).Nodup := by
  decide

/-- `editor/dialogs/cells.rs`: its 9 public items have different names. -/
theorem editor_dialogs_cells_public_items : ([
    "SpreadsheetEditor::show_paste_special", "SpreadsheetEditor::show_insert_cells",
    "SpreadsheetEditor::show_row_height", "SpreadsheetEditor::show_column_width",
    "SpreadsheetEditor::show_series", "SpreadsheetEditor::show_go_to", "SpreadsheetEditor::go_to_place",
    "SpreadsheetEditor::show_special", "SpreadsheetEditor::show_group"] : List String).Nodup := by
  decide

/-- `editor/dialogs/charts.rs`: its 6 public items have different names. -/
theorem editor_dialogs_charts_public_items : ([
    "SpreadsheetEditor::show_insert_chart", "SpreadsheetEditor::show_chart_type",
    "SpreadsheetEditor::show_chart_data", "SpreadsheetEditor::switch_chart_data",
    "SpreadsheetEditor::show_chart_title", "SpreadsheetEditor::show_axis_titles"] : List String).Nodup := by
  decide

/-- `editor/dialogs/conditional.rs`: its 4 public items have different names. -/
theorem editor_dialogs_conditional_public_items : ([
    "usual_icons", "usual_look", "SpreadsheetEditor::show_rule", "SpreadsheetEditor::show_rules"] : List String).Nodup := by
  decide

/-- `editor/dialogs/data.rs`: its 8 public items have different names. -/
theorem editor_dialogs_data_public_items : ([
    "SpreadsheetEditor::show_custom_sort", "SpreadsheetEditor::edit_rows",
    "SpreadsheetEditor::show_remove_duplicates", "SpreadsheetEditor::show_text_to_columns",
    "SpreadsheetEditor::show_consolidate", "SpreadsheetEditor::show_goal_seek",
    "SpreadsheetEditor::show_data_table", "SpreadsheetEditor::show_subtotal"] : List String).Nodup := by
  decide

/-- `editor/dialogs/format.rs`: its 10 public items have different names. -/
theorem editor_dialogs_format_public_items : ([
    "StyleForm", "StyleForm::new", "StyleForm::change", "Part", "number", "parent_row", "pick", "picked",
    "borders_of", "SpreadsheetEditor::show_format_cells"] : List String).Nodup := by
  decide

/-- `editor/dialogs/functions.rs`: its 2 public items have different names. -/
theorem editor_dialogs_functions_public_items : ([
    "SpreadsheetEditor::show_functions", "SpreadsheetEditor::show_arguments"] : List String).Nodup := by
  decide

/-- `editor/dialogs/insert.rs`: its 3 public items have different names. -/
theorem editor_dialogs_insert_public_items : ([
    "SpreadsheetEditor::show_link", "SpreadsheetEditor::show_sparklines", "SpreadsheetEditor::show_drawing_text"] : List String).Nodup := by
  decide

/-- `editor/dialogs/mod.rs`: its 17 public items have different names. -/
theorem editor_dialogs_mod_public_items : ([
    "Accept", "Dialog", "Question", "Question::new", "Question::first", "Question::answer", "IntoInput",
    "SpreadsheetEditor::ask", "SpreadsheetEditor::close_dialogs", "SpreadsheetEditor::ask_above",
    "SpreadsheetEditor::accept_dialog", "SpreadsheetEditor::has_dialog", "SpreadsheetEditor::dialog_title",
    "SpreadsheetEditor::close_dialog", "SpreadsheetEditor::tell", "SpreadsheetEditor::confirm",
    "SpreadsheetEditor::ask_about_entry"] : List String).Nodup := by
  decide

/-- `editor/dialogs/names.rs`: its 3 public items have different names. -/
theorem editor_dialogs_names_public_items : ([
    "SpreadsheetEditor::show_define_name", "SpreadsheetEditor::show_create_names",
    "SpreadsheetEditor::show_name_manager"] : List String).Nodup := by
  decide

/-- `editor/dialogs/page.rs`: its 3 public items have different names. -/
theorem editor_dialogs_page_public_items : ([
    "parts_of", "joined", "SpreadsheetEditor::show_page_setup"] : List String).Nodup := by
  decide

/-- `editor/dialogs/pivots.rs`: its 11 public items have different names. -/
theorem editor_dialogs_pivots_public_items : ([
    "SpreadsheetEditor::show_insert_pivot", "SpreadsheetEditor::show_pivot_source",
    "SpreadsheetEditor::show_move_pivot", "SpreadsheetEditor::show_field_settings",
    "SpreadsheetEditor::show_value_settings", "SpreadsheetEditor::show_value_format",
    "SpreadsheetEditor::show_base_question", "SpreadsheetEditor::show_pivot_sort",
    "SpreadsheetEditor::show_pivot_group", "SpreadsheetEditor::show_calculated_field",
    "SpreadsheetEditor::show_pivot_options"] : List String).Nodup := by
  decide

/-- `editor/dialogs/quick_rules.rs`: its 3 public items have different names. -/
theorem editor_dialogs_quick_rules_public_items : ([
    "QuickRule", "SpreadsheetEditor::show_quick_rule", "SpreadsheetEditor::show_cell_style"] : List String).Nodup := by
  decide

/-- `editor/dialogs/review.rs`: its 5 public items have different names. -/
theorem editor_dialogs_review_public_items : ([
    "SpreadsheetEditor::show_note", "SpreadsheetEditor::show_protect_sheet",
    "SpreadsheetEditor::show_protect_workbook", "SpreadsheetEditor::show_encrypt",
    "SpreadsheetEditor::ask_for_password"] : List String).Nodup := by
  decide

/-- `editor/dialogs/sheets.rs`: its 2 public items have different names. -/
theorem editor_dialogs_sheets_public_items : ([
    "SpreadsheetEditor::show_move_sheet", "SpreadsheetEditor::show_unhide_sheet"] : List String).Nodup := by
  decide

/-- `editor/dialogs/tables.rs`: its 3 public items have different names. -/
theorem editor_dialogs_tables_public_items : ([
    "SpreadsheetEditor::show_insert_table", "SpreadsheetEditor::show_resize_table",
    "SpreadsheetEditor::show_rename_table"] : List String).Nodup := by
  decide

/-- `editor/dialogs/validation.rs`: its 2 public items have different names. -/
theorem editor_dialogs_validation_public_items : ([
    "has_second", "SpreadsheetEditor::show_validation"] : List String).Nodup := by
  decide

/-- `editor/files.rs`: its 10 public items have different names. -/
theorem editor_files_public_items : ([
    "SpreadsheetEditor::leave", "SpreadsheetEditor::new_workbook", "SpreadsheetEditor::open_path",
    "SpreadsheetEditor::open_file", "SpreadsheetEditor::save_file", "SpreadsheetEditor::print_options",
    "SpreadsheetEditor::set_print_options", "SpreadsheetEditor::export_pdf", "SpreadsheetEditor::print",
    "SpreadsheetEditor::insert_picture_files"] : List String).Nodup := by
  decide

/-- `editor/filter.rs`: its 22 public items have different names. -/
theorem editor_filter_public_items : ([
    "Row", "Choices", "Choices::new", "Choices::set_is_single", "Choices::rows", "Choices::state",
    "Choices::set", "Choices::search", "Choices::checked_values", "Choices::criteria",
    "SpreadsheetEditor::check_filter_row", "Accept", "FilterMenu", "Column", "flat", "item",
    "SpreadsheetEditor::close_filter_menu", "SpreadsheetEditor::is_filter_open",
    "SpreadsheetEditor::show_filter_menu", "SpreadsheetEditor::open_filter_menu",
    "SpreadsheetEditor::accept_filter", "SpreadsheetEditor::menu_row"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart01
