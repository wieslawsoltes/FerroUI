/-!
  # FerroUI.Spreadsheet.Core: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.Spreadsheet.FerroUISpreadsheetCore.PublicItemsPart02

/-- `calc/functions/matrix.rs`: its 1 public item has a name. -/
theorem calc_functions_matrix_public_items : ([
    "Matrix"] : List String).Nodup := by
  decide

/-- `calc/functions/mod.rs`: its 19 public items have different names. -/
theorem calc_functions_mod_public_items : ([
    "Body", "Function", "Function::parameter", "Function::is_one_value", "Function::accepts", "find",
    "is_known_function", "function_names", "eta_reduced", "as_lambda_parameter", "is_volatile",
    "reads_visibility", "file_prefix", "can_be_array", "can_be_array_with", "with_intersections", "legacy_form",
    "power", "Line"] : List String).Nodup := by
  decide

/-- `calc/functions/special.rs`: its 12 public items have different names. -/
theorem calc_functions_special_public_items : ([
    "ln_gamma", "gamma", "gamma_parts", "beta", "erf", "erfc", "normal", "normal_density", "normal_inverse",
    "solve_monotonic", "bound_above", "find_zero"] : List String).Nodup := by
  decide

/-- `calc/functions/statistics.rs`: its 4 public items have different names. -/
theorem calc_functions_statistics_public_items : ([
    "numbers", "average", "variance", "summarize"] : List String).Nodup := by
  decide

/-- `calc/functions/text.rs`: its 1 public item has a name. -/
theorem calc_functions_text_public_items : ([
    "limited"] : List String).Nodup := by
  decide

/-- `calc/functions/text_patterns.rs`: its 4 public items have different names. -/
theorem calc_functions_text_patterns_public_items : ([
    "Expression", "test", "extract", "replace"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `calc/graph.rs`: its 25 public items have different names. -/
theorem calc_graph_public_items : ([
    "Dependency", "Traits", "Group", "Graph", "covering", "Graph::group", "Graph::group_of", "Graph::groups",
    "Graph::add", "Graph::remove", "Graph::remove_sheet", "Graph::resolve_names", "Graph::refresh",
    "Graph::for_each_reader", "CellSet", "CellSet::is_empty", "CellSet::insert", "CellSet::remove",
    "CellSet::contains", "CellSet::remove_sheet", "CellSet::sheets", "CellSet::cells", "CellSet::first_in",
    "sheet_names", "removed_sheets"] : List String).Nodup := by
  decide

/-- `calc/mod.rs`: its 8 items have different names. -/
theorem calc_mod_items : ([
    "calculator", "criteria", "custom", "evaluate", "functions", "graph", "steps", "value"] : List String).Nodup := by
  decide

/-- `calc/steps.rs`: its 6 public items have different names. -/
theorem calc_steps_public_items : ([
    "EvaluationSteps", "EvaluationSteps::new", "EvaluationSteps::cell", "EvaluationSteps::text",
    "EvaluationSteps::next_cell", "EvaluationSteps::step"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `calc/value.rs`: its 37 public items have different names. -/
theorem calc_value_public_items : ([
    "AreaRef", "Array", "Array::new", "Array::with_tail", "Array::single", "Array::row", "Array::column",
    "Array::from_fn", "Array::rows", "Array::columns", "Array::len", "Array::is_empty", "Array::stored_rows",
    "Array::stored", "Array::tail", "Array::get", "Array::broadcast", "Array::iter", "Array::row_values",
    "Array::column_values", "Array::transposed", "Value", "Value::is_missing", "number", "text", "number_text",
    "boolean", "round_to_15_digits", "compare_numbers", "compare_texts", "texts_are_equal", "compare",
    "is_same", "Key", "Sum", "Sum::add", "Sum::total"] : List String).Nodup := by
  decide

/-- `conditional/looks.rs`: its 10 public items have different names. -/
theorem conditional_looks_public_items : ([
    "Bar", "Look", "Look::fill_color", "Prepared", "Looks", "Looks::new", "Looks::with", "Looks::prepared",
    "Looks::is_empty", "Looks::at"] : List String).Nodup := by
  decide

/-- `edit/advanced.rs`: its 3 public items have different names. -/
theorem edit_advanced_public_items : ([
    "AdvancedFilter", "Workbook::advanced_filter", "Workbook::clear_advanced_filter"] : List String).Nodup := by
  decide

/-- `edit/cells.rs`: its 16 public items have different names. -/
theorem edit_cells_public_items : ([
    "Entry", "Clear", "Merge", "Workbook::year_of", "Workbook::enter", "Workbook::put", "Workbook::with_quote",
    "Workbook::enter_rich", "Workbook::enter_array", "Workbook::input_text", "Workbook::shown_text",
    "Workbook::clear", "Workbook::merge", "Workbook::set_hyperlink", "Workbook::remove_hyperlinks", "is_covered"] : List String).Nodup := by
  decide

/-- `edit/clipboard.rs`: its 15 public items have different names. -/
theorem edit_clipboard_public_items : ([
    "Clip", "PasteWhat", "PasteOperation", "PasteOptions", "Clip::new", "Clip::size", "Clip::is_from",
    "Clip::text", "Clip::source", "Styles", "Styles::new", "Styles::pasted", "Workbook::paste",
    "Workbook::paste_text", "split_text"] : List String).Nodup := by
  decide

/-- `edit/controls.rs`: its 8 public items have different names. -/
theorem edit_controls_public_items : ([
    "Worksheet::option_group", "Worksheet::control", "Workbook::control_link", "Workbook::control_value",
    "Workbook::use_control", "Workbook::link_control", "Workbook::insert_control", "Workbook::change_controls"] : List String).Nodup := by
  decide

/-- `edit/drawings.rs`: its 9 public items have different names. -/
theorem edit_drawings_public_items : ([
    "Arrange", "Workbook::move_to_chart_sheet", "Workbook::insert_chart_sheet", "Workbook::move_drawing",
    "Workbook::add_drawing", "Workbook::change_drawings", "Workbook::remove_drawings",
    "Workbook::replace_drawings", "Workbook::arrange_drawings"] : List String).Nodup := by
  decide

/-- `edit/fill.rs`: its 4 public items have different names. -/
theorem edit_fill_public_items : ([
    "FillMode", "Workbook::fill", "Workbook::fill_from_edge", "Workbook::fill_series"] : List String).Nodup := by
  decide

/-- `edit/filters.rs`: its 12 public items have different names. -/
theorem edit_filters_public_items : ([
    "DateItem", "FilterItems", "Workbook::filter", "Workbook::toggle_filter", "Workbook::set_filter",
    "Workbook::show_filter_button", "Workbook::clear_filter", "Workbook::apply_filter", "Workbook::show_rows",
    "Workbook::leave_rows", "Workbook::filter_items", "period"] : List String).Nodup := by
  decide

/-- `edit/find.rs`: its 7 public items have different names. -/
theorem edit_find_public_items : ([
    "LookIn", "FindOptions", "Found", "Workbook::find_all", "Workbook::find_next", "Workbook::replace_in",
    "Workbook::replace_all"] : List String).Nodup := by
  decide

/-- `edit/flash.rs`: its 1 public item has a name. -/
theorem edit_flash_public_items : ([
    "Workbook::flash_fill"] : List String).Nodup := by
  decide

/-- `edit/formats.rs`: its 7 public items have different names. -/
theorem edit_formats_public_items : ([
    "Workbook::format", "Workbook::format_cells", "Workbook::apply_named_style", "Workbook::change_decimals",
    "Workbook::change_rows", "Workbook::change_columns", "with_decimals"] : List String).Nodup := by
  decide

/-- `edit/groups.rs`: its 9 public items have different names. -/
theorem edit_groups_public_items : ([
    "Workbook::grouped_sheets", "Workbook::is_grouped", "Workbook::group_sheets", "Workbook::activate_sheet",
    "Workbook::tidy_group", "Workbook::for_group", "Workbook::move_sheets", "Workbook::copy_sheets",
    "Workbook::fill_across_sheets"] : List String).Nodup := by
  decide

/-- `edit/imports.rs`: its 1 public item has a name. -/
theorem edit_imports_public_items : ([
    "Workbook::import_sheets"] : List String).Nodup := by
  decide

/-- `edit/links.rs`: its 7 public items have different names. -/
theorem edit_links_public_items : ([
    "ExternalWorkbook::shown_target", "Workbook::link_to", "Workbook::link_formula",
    "Workbook::with_link_names", "Workbook::change_link", "Workbook::break_link", "Workbook::update_link"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/mod.rs`: its 44 public items have different names. -/
theorem edit_mod_public_items : ([
    "EditError", "Result", "Document", "Document::new", "Document::workbook", "Document::calculator",
    "Document::revision", "Document::edit", "Document::begin_step", "Document::has_open_step",
    "Document::change", "Document::workbook_mut", "Document::is_outdated", "Document::settle",
    "Document::end_step", "Document::set_functions", "Document::edit_joined", "Document::preview",
    "Document::change_view", "Document::group_sheets", "Document::activate", "Document::calculate",
    "Document::calculate_all", "Document::undo_names", "Document::redo_names", "Document::can_undo",
    "Document::can_redo", "Document::undo", "Document::redo", "Document::is_modified", "Document::mark_saved",
    "Document::mark_changed", "Workbook::editable", "Workbook::drop_pivots", "Workbook::is_open",
    "Workbook::allowed", "Workbook::style_id", "cell", "range", "document", "type_in", "shown", "shown_all",
    "typed"] : List String).Nodup := by
  decide

/-- `edit/moves.rs`: its 4 public items have different names. -/
theorem edit_moves_public_items : ([
    "Shift", "Workbook::insert_cells", "Workbook::delete_cells", "Workbook::move_cells"] : List String).Nodup := by
  decide

/-- `edit/named.rs`: its 9 public items have different names. -/
theorem edit_named_public_items : ([
    "StyleGroup", "StyleGroup::name", "built_in_styles", "Workbook::named_style", "Workbook::place_of_style",
    "Workbook::set_named_style", "Workbook::remove_named_style", "Workbook::set_theme_colors",
    "Workbook::set_theme_fonts"] : List String).Nodup := by
  decide

/-- `edit/outline.rs`: its 8 public items have different names. -/
theorem edit_outline_public_items : ([
    "Group", "Axis::outline_depth", "Axis::groups", "Workbook::group", "Workbook::set_group_collapsed",
    "Workbook::show_outline_level", "Workbook::auto_outline", "Workbook::clear_outline"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/pivots.rs`: its 35 public items have different names. -/
theorem edit_pivots_public_items : ([
    "Workbook::pivot_cache", "Workbook::pivot", "Workbook::pivot_at", "Workbook::check_pivot_source",
    "Workbook::create_pivot", "Workbook::change_pivot", "Workbook::remove_pivot",
    "Workbook::set_pivot_cache_options", "Workbook::set_pivot_style", "Workbook::move_pivot",
    "Workbook::refresh_pivot", "Workbook::refresh_pivots", "Workbook::refresh_pivots_on_open",
    "Workbook::set_pivot_source", "Workbook::group_pivot_dates", "Workbook::group_pivot_numbers",
    "Workbook::group_pivot_items", "Workbook::ungroup_pivot_field", "Workbook::add_calculated_field",
    "Workbook::remove_calculated_field", "Workbook::show_pivot_records", "Workbook::enter_in_pivot",
    "rename_value", "rename_field", "PivotTable::set_function", "PivotTable::set_show_as",
    "PivotTable::set_filter", "PivotTable::show_items", "PivotTable::is_filtered",
    "PivotTable::is_field_filtered", "PivotTable::clear_filters", "PivotTable::clear_fields",
    "PivotTable::set_form", "PivotTable::set_collapsed", "PivotTable::move_item"] : List String).Nodup := by
  decide

/-- `edit/problems.rs`: its 6 public items have different names. -/
theorem edit_problems_public_items : ([
    "Fix", "Fix::name", "Workbook::fixes", "Workbook::fix_problem", "Workbook::ignore_problem",
    "Workbook::reset_ignored_problems"] : List String).Nodup := by
  decide

/-- `edit/ranged.rs`: its 6 public items have different names. -/
theorem edit_ranged_public_items : ([
    "Ranged", "subtract", "cut_out", "part_of", "add", "append"] : List String).Nodup := by
  decide

/-- `edit/rules.rs`: its 13 public items have different names. -/
theorem edit_rules_public_items : ([
    "Workbook::add_conditional_format", "Workbook::set_conditional_formats",
    "Workbook::clear_conditional_formats", "Workbook::set_validation", "Workbook::set_comment",
    "Workbook::show_comments", "Workbook::set_sparklines", "Workbook::change_sparklines",
    "Workbook::remove_sparklines", "Workbook::set_visibility", "Workbook::change_page",
    "Workbook::set_sheet_name", "Workbook::protect_sheet"] : List String).Nodup := by
  decide

/-- `edit/scenarios.rs`: its 9 public items have different names. -/
theorem edit_scenarios_public_items : ([
    "ScenarioSummary", "ScenarioRow", "Workbook::scenario_cells", "Workbook::set_scenario",
    "Workbook::remove_scenario", "Workbook::show_scenario", "Workbook::merge_scenarios",
    "Workbook::insert_scenario_summary", "Document::summarize_scenarios"] : List String).Nodup := by
  decide

/-- `edit/slicers.rs`: its 15 public items have different names. -/
theorem edit_slicers_public_items : ([
    "SlicerTarget", "CopiedSlicer", "Workbook::slicer_cache", "Workbook::sliced_pivots",
    "Workbook::sliceable_pivots", "Workbook::slicer_items", "Workbook::slice", "Workbook::insert_slicer",
    "Workbook::copy_slicer", "Workbook::paste_slicer", "Workbook::free_slicer_name", "Workbook::connect_slicer",
    "Workbook::change_slicer_cache", "Workbook::copy_slicers", "Workbook::tidy_slicers"] : List String).Nodup := by
  decide

/-- `edit/sort.rs`: its 4 public items have different names. -/
theorem edit_sort_public_items : ([
    "Workbook::sort", "Workbook::fill_color", "Workbook::colors_in", "Workbook::has_headers"] : List String).Nodup := by
  decide

/-- `edit/special.rs`: its 5 public items have different names. -/
theorem edit_special_public_items : ([
    "ValueKinds", "CellKind", "Workbook::cells_like", "Goal", "Document::seek_goal"] : List String).Nodup := by
  decide

end FerroLean.Src.Spreadsheet.FerroUISpreadsheetCore.PublicItemsPart02
