/-!
  # FerroUI.Controls.Spreadsheet: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart02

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

/-- `editor/dialogs/validation.rs`: its 2 public items have different names. -/
theorem editor_dialogs_validation_public_items : ([
    "has_second", "SpreadsheetEditor::show_validation"] : List String).Nodup := by
  decide

/-- `editor/files.rs`: its 11 public items have different names. -/
theorem editor_files_public_items : ([
    "SpreadsheetEditor::leave", "SpreadsheetEditor::new_workbook", "SpreadsheetEditor::open_path",
    "SpreadsheetEditor::open_file", "SpreadsheetEditor::save_file", "SpreadsheetEditor::print_options",
    "SpreadsheetEditor::set_print_options", "SpreadsheetEditor::export_pdf", "SpreadsheetEditor::print",
    "SpreadsheetEditor::pick_picture", "SpreadsheetEditor::insert_picture_files"] : List String).Nodup := by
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

/-- `editor/menus.rs`: its 9 public items have different names. -/
theorem editor_menus_public_items : ([
    "Entry", "Entry::other", "commands", "SpreadsheetEditor::items", "SpreadsheetEditor::show_menu",
    "SpreadsheetEditor::show_grid_menu", "SpreadsheetEditor::grid_menu", "SpreadsheetEditor::show_tab_menu",
    "SpreadsheetEditor::set_tab_color"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `editor/mod.rs`: its 31 public items have different names. -/
theorem editor_mod_public_items : ([
    "EditorRequest", "EditorRequest::handle", "EditorChrome", "SpreadsheetEditor",
    "SpreadsheetEditor::is_read_only_property", "SpreadsheetEditor::construct", "SpreadsheetEditor::new",
    "SpreadsheetEditor::grid", "SpreadsheetEditor::formula_box", "SpreadsheetEditor::sheet_tabs",
    "SpreadsheetEditor::search_bar", "SpreadsheetEditor::is_read_only", "SpreadsheetEditor::set_is_read_only",
    "SpreadsheetEditor::session", "SpreadsheetEditor::set_session", "SpreadsheetEditor::chrome",
    "SpreadsheetEditor::set_chrome", "SpreadsheetEditor::is_metric", "SpreadsheetEditor::set_is_metric",
    "SpreadsheetEditor::pivot_field_list", "SpreadsheetEditor::shows_pivot_fields",
    "SpreadsheetEditor::set_shows_pivot_fields", "SpreadsheetEditor::focus_cells",
    "SpreadsheetEditor::last_colors", "SpreadsheetEditor::last_functions", "SpreadsheetEditor::status",
    "SpreadsheetEditor::status_changed", "SpreadsheetEditor::post_status",
    "SpreadsheetEditor::command_requested", "SpreadsheetEditor::execute", "SpreadsheetEditor::execute_named"] : List String).Nodup := by
  decide

/-- `editor/numbers.rs`: its 10 public items have different names. -/
theorem editor_numbers_public_items : ([
    "EditorNumber", "EditorNumber::label", "EditorNumber::icon", "EditorNumber::unit", "EditorNumber::step",
    "EditorNumber::range", "SpreadsheetEditor::number", "SpreadsheetEditor::drawing_numbers",
    "SpreadsheetEditor::to_shown", "SpreadsheetEditor::set_number"] : List String).Nodup := by
  decide

/-- `editor/objects/characters.rs`: its 7 public items have different names. -/
theorem editor_objects_characters_public_items : ([
    "Objects::text", "Objects::has_text", "Objects::change_texts", "Objects::change_body",
    "Objects::characters", "Objects::cell_style", "Objects::format"] : List String).Nodup := by
  decide

/-- `editor/objects/diagram_pane.rs`: its 5 public items have different names. -/
theorem editor_objects_diagram_pane_public_items : ([
    "DiagramPane", "DiagramPane::new", "DiagramPane::control", "DiagramPane::update",
    "DiagramPane::go_to_selected"] : List String).Nodup := by
  decide

/-- `editor/objects/diagrams.rs`: its 11 public items have different names. -/
theorem editor_objects_diagrams_public_items : ([
    "Objects::has_diagram", "Objects::change_diagram", "Objects::node_shape", "Objects::diagram_look",
    "Objects::change_diagram_look", "Objects::diagram_text", "Objects::change_diagram_texts",
    "Objects::fill_node_with_image", "SpreadsheetEditor::insert_diagram", "SpreadsheetEditor::diagram_images",
    "SpreadsheetEditor::run_diagram"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `editor/objects/mod.rs`: its 27 public items have different names. -/
theorem editor_objects_mod_public_items : ([
    "SidePane", "Chosen", "Objects", "Objects::scope", "Objects::has_chart", "Objects::is_line",
    "Objects::change_effects", "Objects::look", "Objects::change_each", "Objects::fill", "Objects::outline",
    "ObjectScope", "ObjectScope::change", "ObjectSession", "ObjectSession::of", "SpreadsheetEditor::objects",
    "SpreadsheetEditor::change_objects", "ObjectPanes", "SpreadsheetEditor::shows_format_pane",
    "SpreadsheetEditor::set_shows_format_pane", "SpreadsheetEditor::shows_selection_pane",
    "SpreadsheetEditor::set_shows_selection_pane", "SpreadsheetEditor::shows_diagram_pane",
    "SpreadsheetEditor::set_shows_diagram_pane", "SpreadsheetEditor::write_in_diagram",
    "SpreadsheetEditor::update_side", "SpreadsheetEditor::preview_objects"] : List String).Nodup := by
  decide

/-- `editor/objects/pane.rs`: its 6 public items have different names. -/
theorem editor_objects_pane_public_items : ([
    "flat_button", "frame", "ObjectPane", "ObjectPane::new", "ObjectPane::control", "ObjectPane::update"] : List String).Nodup := by
  decide

/-- `editor/objects/selection.rs`: its 7 public items have different names. -/
theorem editor_objects_selection_public_items : ([
    "SelectionPane", "SelectionPane::new", "SelectionPane::control", "SelectionPane::list",
    "SelectionPane::update", "SpreadsheetEditor::hide_drawings", "SpreadsheetEditor::rename_drawing"] : List String).Nodup := by
  decide

/-- `editor/pivots/fields.rs`: its 13 public items have different names. -/
theorem editor_pivots_fields_public_items : ([
    "PivotFieldList", "PivotFieldList::construct", "PivotFieldList::new", "PivotFieldList::set_editor",
    "PivotFieldList::show", "PivotFieldList::check", "PivotFieldList::area_names",
    "PivotFieldList::field_places", "PivotFieldList::area_place", "PivotFieldList::defer_check",
    "PivotFieldList::run_update", "PivotFieldList::search_box", "SpreadsheetEditor::update_fields"] : List String).Nodup := by
  decide

/-- `editor/pivots/menus.rs`: its 8 public items have different names. -/
theorem editor_pivots_menus_public_items : ([
    "SpreadsheetEditor::show_pivot_filter", "SpreadsheetEditor::show_chart_filter",
    "SpreadsheetEditor::open_pivot_filter", "SpreadsheetEditor::show_label_filter",
    "SpreadsheetEditor::show_date_filter", "SpreadsheetEditor::show_value_filter",
    "SpreadsheetEditor::show_pivot_top", "show_when"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `editor/pivots/mod.rs`: its 25 public items have different names. -/
theorem editor_pivots_mod_public_items : ([
    "ActivePivot", "ActivePivot::current", "ActivePivot::table", "ActivePivot::field", "ActivePivot::value",
    "ActivePivot::target_name", "ActivePivot::has_inner_field", "SpreadsheetEditor::active_pivot",
    "SpreadsheetEditor::edit_covering", "SpreadsheetEditor::stay_in_pivot", "SpreadsheetEditor::change_pivot",
    "SpreadsheetEditor::change_pivot_style", "SpreadsheetEditor::toggle_pivot_item",
    "SpreadsheetEditor::sort_pivot", "SpreadsheetEditor::group_pivot", "SpreadsheetEditor::show_pivot_details",
    "SpreadsheetEditor::shows_chart_buttons", "SpreadsheetEditor::pivot_chart",
    "SpreadsheetEditor::insert_pivot_chart", "SpreadsheetEditor::run_for_pivot",
    "SpreadsheetEditor::summarize_menu", "SpreadsheetEditor::show_as_menu", "SpreadsheetEditor::pivot_menu",
    "SpreadsheetEditor::clear_field_filter", "SpreadsheetEditor::filter_pivot"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `editor/run.rs`: its 46 public items have different names. -/
theorem editor_run_public_items : ([
    "Preview", "lines_of", "SpreadsheetEditor::target", "SpreadsheetEditor::edit",
    "SpreadsheetEditor::edit_here", "SpreadsheetEditor::preview_with", "SpreadsheetEditor::format",
    "SpreadsheetEditor::preview_format", "SpreadsheetEditor::set_font_name", "SpreadsheetEditor::set_font_size",
    "SpreadsheetEditor::set_font_color", "SpreadsheetEditor::set_fill_color",
    "SpreadsheetEditor::set_number_format", "SpreadsheetEditor::border_line",
    "SpreadsheetEditor::set_border_line", "SpreadsheetEditor::apply_cell_style",
    "SpreadsheetEditor::preview_cell_style", "SpreadsheetEditor::change_lines", "SpreadsheetEditor::list_range",
    "SpreadsheetEditor::whole_list", "SpreadsheetEditor::sorted_range", "SpreadsheetEditor::select_like",
    "SpreadsheetEditor::change_page", "SpreadsheetEditor::set_page", "SpreadsheetEditor::with_table",
    "SpreadsheetEditor::change_table_style", "SpreadsheetEditor::apply_table_style",
    "SpreadsheetEditor::preview_table_style", "SpreadsheetEditor::add_rule", "SpreadsheetEditor::preview_rule",
    "SpreadsheetEditor::change_drawings", "SpreadsheetEditor::insert_object", "SpreadsheetEditor::insert_shape",
    "SpreadsheetEditor::draw_shape", "SpreadsheetEditor::draw_control", "SpreadsheetEditor::draw_text_box",
    "SpreadsheetEditor::chart_series", "SpreadsheetEditor::insert_chart", "SpreadsheetEditor::insert_chart_of",
    "SpreadsheetEditor::insert_chart_sheet", "SpreadsheetEditor::move_chart_to_new_sheet",
    "SpreadsheetEditor::move_chart_to", "SpreadsheetEditor::change_chart", "SpreadsheetEditor::run",
    "SpreadsheetEditor::paste", "SpreadsheetEditor::group_lines"] : List String).Nodup := by
  decide

/-- `editor/slicers.rs`: its 16 public items have different names. -/
theorem editor_slicers_public_items : ([
    "SlicerStatus", "SlicerStatus::of", "SpreadsheetEditor::slice", "SpreadsheetEditor::show_insert_slicers",
    "SpreadsheetEditor::insert_slicers", "SpreadsheetEditor::change_slicers",
    "SpreadsheetEditor::show_slicer_settings", "SpreadsheetEditor::show_slicer_connections",
    "SpreadsheetEditor::show_pivot_connections", "SpreadsheetEditor::add_as_slicer",
    "SpreadsheetEditor::toggle_slicer_adds", "SpreadsheetEditor::clear_slicer",
    "SpreadsheetEditor::slicer_numbers", "SpreadsheetEditor::set_slicer_columns",
    "SpreadsheetEditor::set_slicer_button_height", "SpreadsheetEditor::set_slicer_button_width"] : List String).Nodup := by
  decide

/-- `editor/status.rs`: its 10 public items have different names. -/
theorem editor_status_public_items : ([
    "EditorStatus", "DiagramStatus", "EditorContext", "number_category", "EditorStatus::new",
    "EditorStatus::is_toggle", "EditorStatus::is_checked", "EditorStatus::is_enabled", "EditorStatus::contexts",
    "EditorStatus::is_flyout_enabled"] : List String).Nodup := by
  decide

/-- `flyouts/cells.rs`: its 12 public items have different names. -/
theorem flyouts_cells_public_items : ([
    "number_gallery", "accounting_menu", "style_gallery", "table_gallery", "pivot_gallery", "quick_rules",
    "rule_gallery", "icon_gallery", "font_palette", "fill_palette", "tab_palette", "line_palette"] : List String).Nodup := by
  decide

/-- `flyouts/diagrams.rs`: its 6 public items have different names. -/
theorem flyouts_diagrams_public_items : ([
    "insert_gallery", "layout_gallery", "style_gallery", "color_gallery", "nodes", "branches"] : List String).Nodup := by
  decide

/-- `flyouts/drawings.rs`: its 18 public items have different names. -/
theorem flyouts_drawings_public_items : ([
    "shape_picker", "style_gallery", "effect_gallery", "apply_color", "fill_palette", "outline_flyout",
    "picture_style_gallery", "correction_gallery", "recolor_gallery", "transparency_gallery", "reset_pictures",
    "insert_gallery", "kind_gallery", "layout_gallery", "chart_style_gallery", "chart_color_gallery",
    "chart_element_menu", "chart_part_menu"] : List String).Nodup := by
  decide

/-- `flyouts/formulas.rs`: its 3 public items have different names. -/
theorem flyouts_formulas_public_items : ([
    "menu", "names", "SpreadsheetEditor::ask_function"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `flyouts/gallery.rs`: its 33 public items have different names. -/
theorem flyouts_gallery_public_items : ([
    "Act", "Run", "Choice", "Choice::new", "Choice::act", "Part", "Row", "Row::other", "Gallery",
    "Gallery::new", "Gallery::part", "Gallery::labels", "Gallery::selected", "Gallery::fitting_rows",
    "Gallery::rows", "Gallery::row", "Gallery::commands", "Gallery::control", "FlyoutRow", "FlyoutChoices",
    "FlyoutChoices::new", "FlyoutChoices::groups", "FlyoutChoices::count", "FlyoutChoices::tile_size",
    "FlyoutChoices::labels", "FlyoutChoices::selected", "FlyoutChoices::rows", "FlyoutChoices::pick_row",
    "FlyoutChoices::preview", "FlyoutChoices::pick", "add_rows", "SetColor", "palette"] : List String).Nodup := by
  decide

/-- `flyouts/menus.rs`: its 1 public item has a name. -/
theorem flyouts_menus_public_items : ([
    "SpreadsheetEditor::flyout_menu"] : List String).Nodup := by
  decide

/-- `flyouts/mod.rs`: its 15 public items have different names. -/
theorem flyouts_mod_public_items : ([
    "EditorFlyout", "EditorFlyout::name", "EditorFlyout::label", "EditorFlyout::icon",
    "EditorFlyout::from_name", "EditorFlyout::is_palette", "SpreadsheetEditor::flyout_choices",
    "SpreadsheetEditor::flyout_commands", "SpreadsheetEditor::flyout_content", "SpreadsheetEditor::flyout",
    "SpreadsheetEditor::show_flyout", "SpreadsheetEditor::last_color", "SpreadsheetEditor::last_color_shown",
    "SpreadsheetEditor::apply_last_color", "SpreadsheetEditor::reset_pictures"] : List String).Nodup := by
  decide

/-- `flyouts/page.rs`: its 7 public items have different names. -/
theorem flyouts_page_public_items : ([
    "theme_gallery", "color_gallery", "font_gallery", "margin_gallery", "paper_menu", "fit_menu",
    "orientation_menu"] : List String).Nodup := by
  decide

/-- `flyouts/sample.rs`: its 13 public items have different names. -/
theorem flyouts_sample_public_items : ([
    "workbook_tile", "Form", "CellSamples", "CellSamples::new", "CellSamples::tile", "drawing_of",
    "DrawingSamples", "DrawingSamples::new", "DrawingSamples::tile", "DrawingSamples::picture",
    "DrawingSamples::small_copy", "DrawingSamples::diagram", "DrawingSamples::chart"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart02
