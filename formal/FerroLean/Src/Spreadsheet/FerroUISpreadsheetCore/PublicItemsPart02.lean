/-!
  # FerroUI.Spreadsheet.Core: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.Spreadsheet.FerroUISpreadsheetCore.PublicItemsPart02

/-- `calc/functions/text_patterns.rs`: its 4 items for its own crate have different names. -/
theorem calc_functions_text_patterns_public_items : ([
    "Expression", "test", "extract", "replace"] : List String).Nodup := by
  decide

/-- `calc/graph.rs`: its 17 public items have different names. -/
theorem calc_graph_public_items : ([
    "Graph::group", "Graph::group_of", "Graph::groups", "Graph::add", "Graph::remove",
    "Graph::remove_sheet", "Graph::resolve_names", "Graph::refresh", "Graph::for_each_reader",
    "CellSet::is_empty", "CellSet::insert", "CellSet::remove", "CellSet::contains", "CellSet::remove_sheet",
    "CellSet::sheets", "CellSet::cells", "CellSet::first_in"] : List String).Nodup := by
  decide

/-- `calc/mod.rs`: its 7 items have different names. -/
theorem calc_mod_public_items : ([
    "calculator", "criteria", "evaluate", "functions", "graph", "steps", "value"] : List String).Nodup := by
  decide

/-- `calc/steps.rs`: its 6 public items have different names. -/
theorem calc_steps_public_items : ([
    "EvaluationSteps", "EvaluationSteps::new", "EvaluationSteps::cell", "EvaluationSteps::text",
    "EvaluationSteps::next_cell", "EvaluationSteps::step"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `calc/value.rs`: its 37 public items have different names. -/
theorem calc_value_public_items : ([
    "AreaRef", "Array", "Array::new", "Array::with_tail", "Array::single", "Array::row", "Array::column",
    "Array::from_fn", "Array::rows", "Array::columns", "Array::len", "Array::is_empty",
    "Array::stored_rows", "Array::stored", "Array::tail", "Array::get", "Array::broadcast", "Array::iter",
    "Array::row_values", "Array::column_values", "Array::transposed", "Value", "Value::is_missing",
    "number", "text", "number_text", "boolean", "round_to_15_digits", "compare_numbers", "compare_texts",
    "texts_are_equal", "compare", "is_same", "Key", "Sum", "Sum::add", "Sum::total"] : List String).Nodup := by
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

/-- `edit/cells.rs`: its 12 public items have different names. -/
theorem edit_cells_public_items : ([
    "Entry", "Clear", "Merge", "Workbook::enter", "Workbook::enter_rich", "Workbook::enter_array",
    "Workbook::input_text", "Workbook::shown_text", "Workbook::clear", "Workbook::merge",
    "Workbook::set_hyperlink", "Workbook::remove_hyperlinks"] : List String).Nodup := by
  decide

/-- `edit/clipboard.rs`: its 11 public items have different names. -/
theorem edit_clipboard_public_items : ([
    "Clip", "PasteWhat", "PasteOperation", "PasteOptions", "Clip::new", "Clip::size", "Clip::is_from",
    "Clip::text", "Clip::source", "Workbook::paste", "Workbook::paste_text"] : List String).Nodup := by
  decide

/-- `edit/controls.rs`: its 8 public items have different names. -/
theorem edit_controls_public_items : ([
    "Worksheet::option_group", "Worksheet::control", "Workbook::control_link", "Workbook::control_value",
    "Workbook::use_control", "Workbook::link_control", "Workbook::insert_control",
    "Workbook::change_controls"] : List String).Nodup := by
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

/-- `edit/filters.rs`: its 8 public items have different names. -/
theorem edit_filters_public_items : ([
    "DateItem", "FilterItems", "Workbook::filter", "Workbook::toggle_filter", "Workbook::set_filter",
    "Workbook::clear_filter", "Workbook::apply_filter", "Workbook::filter_items"] : List String).Nodup := by
  decide

/-- `edit/find.rs`: its 7 public items have different names. -/
theorem edit_find_public_items : ([
    "LookIn", "FindOptions", "Found", "Workbook::find_all", "Workbook::find_next", "Workbook::replace_in",
    "Workbook::replace_all"] : List String).Nodup := by
  decide

/-- `edit/flash.rs`: it has one public item. -/
theorem edit_flash_public_items : ([
    "Workbook::flash_fill"] : List String).Nodup := by
  decide

/-- `edit/formats.rs`: its 5 public items have different names. -/
theorem edit_formats_public_items : ([
    "Workbook::format", "Workbook::apply_named_style", "Workbook::change_decimals", "Workbook::change_rows",
    "Workbook::change_columns"] : List String).Nodup := by
  decide

/-- `edit/groups.rs`: its 8 public items have different names. -/
theorem edit_groups_public_items : ([
    "Workbook::grouped_sheets", "Workbook::is_grouped", "Workbook::group_sheets",
    "Workbook::activate_sheet", "Workbook::for_group", "Workbook::move_sheets", "Workbook::copy_sheets",
    "Workbook::fill_across_sheets"] : List String).Nodup := by
  decide

/-- `edit/mod.rs`: its 25 public items have different names. -/
theorem edit_mod_public_items : ([
    "EditError", "Result", "Document", "Document::new", "Document::workbook", "Document::calculator",
    "Document::revision", "Document::edit", "Document::edit_joined", "Document::preview",
    "Document::change_view", "Document::group_sheets", "Document::activate", "Document::calculate",
    "Document::calculate_all", "Document::undo_names", "Document::redo_names", "Document::can_undo",
    "Document::can_redo", "Document::undo", "Document::redo", "Document::is_modified",
    "Document::mark_saved", "Document::mark_changed", "Workbook::is_open"] : List String).Nodup := by
  decide

/-- `edit/moves.rs`: its 4 public items have different names. -/
theorem edit_moves_public_items : ([
    "Shift", "Workbook::insert_cells", "Workbook::delete_cells", "Workbook::move_cells"] : List String).Nodup := by
  decide

/-- `edit/named.rs`: its 8 public items have different names. -/
theorem edit_named_public_items : ([
    "StyleGroup", "StyleGroup::name", "built_in_styles", "Workbook::named_style",
    "Workbook::set_named_style", "Workbook::remove_named_style", "Workbook::set_theme_colors",
    "Workbook::set_theme_fonts"] : List String).Nodup := by
  decide

/-- `edit/outline.rs`: its 7 public items have different names. -/
theorem edit_outline_public_items : ([
    "Group", "Axis::outline_depth", "Axis::groups", "Workbook::group", "Workbook::set_group_collapsed",
    "Workbook::show_outline_level", "Workbook::clear_outline"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `edit/pivots.rs`: its 34 public items have different names. -/
theorem edit_pivots_public_items : ([
    "Workbook::pivot_cache", "Workbook::pivot", "Workbook::pivot_at", "Workbook::check_pivot_source",
    "Workbook::create_pivot", "Workbook::change_pivot", "Workbook::remove_pivot",
    "Workbook::set_pivot_cache_options", "Workbook::set_pivot_style", "Workbook::move_pivot",
    "Workbook::refresh_pivot", "Workbook::refresh_pivots", "Workbook::refresh_pivots_on_open",
    "Workbook::set_pivot_source", "Workbook::group_pivot_dates", "Workbook::group_pivot_numbers",
    "Workbook::group_pivot_items", "Workbook::ungroup_pivot_field", "Workbook::add_calculated_field",
    "Workbook::remove_calculated_field", "Workbook::show_pivot_records", "rename_value", "rename_field",
    "PivotTable::set_function", "PivotTable::set_show_as", "PivotTable::set_filter",
    "PivotTable::show_items", "PivotTable::is_filtered", "PivotTable::is_field_filtered",
    "PivotTable::clear_filters", "PivotTable::clear_fields", "PivotTable::set_form",
    "PivotTable::set_collapsed", "PivotTable::move_item"] : List String).Nodup := by
  decide

/-- `edit/problems.rs`: its 6 public items have different names. -/
theorem edit_problems_public_items : ([
    "Fix", "Fix::name", "Workbook::fixes", "Workbook::fix_problem", "Workbook::ignore_problem",
    "Workbook::reset_ignored_problems"] : List String).Nodup := by
  decide

/-- `edit/ranged.rs`: its 6 items for its own crate have different names. -/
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

/-- `edit/slicers.rs`: its 13 public items have different names. -/
theorem edit_slicers_public_items : ([
    "SlicerTarget", "CopiedSlicer", "Workbook::slicer_cache", "Workbook::sliced_pivots",
    "Workbook::sliceable_pivots", "Workbook::slicer_items", "Workbook::slice", "Workbook::insert_slicer",
    "Workbook::copy_slicer", "Workbook::paste_slicer", "Workbook::connect_slicer",
    "Workbook::change_slicer_cache", "Workbook::tidy_slicers"] : List String).Nodup := by
  decide

/-- `edit/sort.rs`: its 3 public items have different names. -/
theorem edit_sort_public_items : ([
    "Workbook::sort", "Workbook::colors_in", "Workbook::has_headers"] : List String).Nodup := by
  decide

/-- `edit/special.rs`: its 5 public items have different names. -/
theorem edit_special_public_items : ([
    "ValueKinds", "CellKind", "Workbook::cells_like", "Goal", "Document::seek_goal"] : List String).Nodup := by
  decide

/-- `edit/tables.rs`: its 12 public items have different names. -/
theorem edit_tables_public_items : ([
    "Workbook::create_table", "Workbook::convert_to_range", "Workbook::resize_table",
    "Workbook::set_table_totals", "Workbook::set_totals_function", "Workbook::set_table_header",
    "Workbook::set_table_style", "Workbook::rename_table", "Workbook::table_style", "Workbook::table_look",
    "style_of_cell", "built_in_table_style"] : List String).Nodup := by
  decide

/-- `edit/tools.rs`: its 19 public items have different names. -/
theorem edit_tools_public_items : ([
    "Duplicates", "SelectionSummary", "SelectionSummary::average", "ColumnFormat", "TextColumns",
    "TextColumns::split", "Workbook::remove_duplicates", "Workbook::text_to_columns", "Workbook::summary",
    "Workbook::range_to_sum", "Workbook::sum_range", "Workbook::create_data_table",
    "Workbook::create_names", "Workbook::list_items", "Workbook::broken_validation",
    "Workbook::invalid_cells", "Workbook::insert_subtotals", "Workbook::consolidate",
    "Workbook::is_empty_range"] : List String).Nodup := by
  decide

/-- `edit/traces.rs`: its 5 public items have different names. -/
theorem edit_traces_public_items : ([
    "Trace", "Document::trace", "Document::untrace", "Document::trace_error", "Document::update_traces"] : List String).Nodup := by
  decide

/-- `formula/adjust.rs`: its 5 public items have different names. -/
theorem formula_adjust_public_items : ([
    "StructureChange", "StructureChange::apply_to_range", "Expression::is_copy_of", "Expression::copied_by",
    "Expression::after_change"] : List String).Nodup := by
  decide

/-- `formula/expression.rs`: its 19 public items have different names. -/
theorem formula_expression_public_items : ([
    "UnaryOperator", "BinaryOperator", "BinaryOperator::text", "CellPart", "Area", "Area::absolute",
    "Area::relative", "Area::moved_to", "Area::range", "SheetPrefix", "Reference", "Expression",
    "Expression::as_reference", "Expression::for_each_reference", "Expression::for_each_sheet",
    "Expression::visit", "Expression::map_sheets", "Expression::map", "Expression::to_file_text"] : List String).Nodup := by
  decide

/-- `formula/mod.rs`: its 9 public items have different names. -/
theorem formula_mod_public_items : ([
    "FormulaKind", "Formula", "Formula::parse", "Formula::new", "Formula::offset", "Formula::fixed_range",
    "Formula::at", "Formula::text", "Formula::with_spacing"] : List String).Nodup := by
  decide

/-- `formula/parser.rs`: its 2 public items have different names. -/
theorem formula_parser_public_items : ([
    "FormulaError", "parse_formula"] : List String).Nodup := by
  decide

/-- `formula/spacing.rs`: its 3 public items have different names. -/
theorem formula_spacing_public_items : ([
    "Spacing", "Spacing::of", "Spacing::apply"] : List String).Nodup := by
  decide

/-- `formula/table.rs`: its 2 public items have different names. -/
theorem formula_table_public_items : ([
    "TableRows", "TableReference"] : List String).Nodup := by
  decide

/-- `formula/tokens.rs`: its 7 public items have different names. -/
theorem formula_tokens_public_items : ([
    "TokenKind", "Token", "tokens", "reference_of", "takes_reference", "call_at", "cycle_absolute"] : List String).Nodup := by
  decide

/-- `pivot/aggregate.rs`: its 9 public items have different names. -/
theorem pivot_aggregate_public_items : ([
    "Tally::result", "Tree::find", "Tree::path", "PivotTable::is_sliced", "Aggregation::new",
    "Aggregation::records", "Aggregation::has_records", "Aggregation::tally", "Aggregation::tally_of_field"] : List String).Nodup := by
  decide

end FerroLean.Src.Spreadsheet.FerroUISpreadsheetCore.PublicItemsPart02
