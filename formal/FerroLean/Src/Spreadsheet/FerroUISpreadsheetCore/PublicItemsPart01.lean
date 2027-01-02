/-!
  # FerroUI.Spreadsheet.Core: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.Spreadsheet.FerroUISpreadsheetCore.PublicItemsPart01

/-- `conditional.rs`: its 17 public items have different names. -/
theorem conditional_public_items : ([
    "Threshold", "BarAxis", "BarDirection", "DataBar", "IconSetKind", "IconSetKind::name",
    "IconSetKind::from_name", "IconSetKind::icon_count", "Icon", "IconSet", "TextCondition", "TimePeriod",
    "ConditionKind", "ConditionalFormat", "ConditionalFormat::origin", "ConditionalFormat::contains",
    "ConditionalFormat::map_formulas"] : List String).Nodup := by
  decide

/-- `control.rs`: its 16 public items have different names. -/
theorem control_public_items : ([
    "ControlKind", "ControlKind::label", "ControlKind::name", "ControlKind::has_text", "ControlKind::has_link",
    "ControlKind::has_items", "ControlKind::has_depth", "ControlKind::has_limits", "CheckState",
    "ListSelection", "FormControl", "FormControl::new", "FormControl::clamp", "FormControl::formulas_mut",
    "ControlValue", "ControlInput"] : List String).Nodup := by
  decide

/-- `date.rs`: its 5 public items have different names. -/
theorem date_public_items : ([
    "DateSystem", "Date", "DateSystem::date", "DateSystem::day", "DateSystem::weekday"] : List String).Nodup := by
  decide

/-- `drawing.rs`: its 15 public items have different names. -/
theorem drawing_public_items : ([
    "Marker", "Anchor", "Anchor::between_cells", "AnchorBehavior", "DrawingPayload", "Picture",
    "DrawingContent", "Drawing", "Drawing::new", "Drawing::change_structure", "SparklineKind", "SparklineLimit",
    "EmptyCells", "SparklineGroup", "Sparkline"] : List String).Nodup := by
  decide

/-- `filter.rs`: its 20 public items have different names. -/
theorem filter_public_items : ([
    "FilterCondition", "DateGroup", "FilterCriteria", "FilterColumn", "SortBy", "SortKey", "SortState",
    "AutoFilter", "AutoFilter::new", "AutoFilter::change_range", "TotalsFunction", "TableColumn",
    "TableStyleInfo", "Table", "Table::data_range", "Table::column_named", "Table::free_column_name",
    "Table::change_structure", "TableStyleElement", "TableStyle"] : List String).Nodup := by
  decide

/-- `input.rs`: its 3 public items have different names. -/
theorem input_public_items : ([
    "TypedValue", "parse_input", "parse_number"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 22 items have different names. -/
theorem lib_items : ([
    "address", "calc", "conditional", "control", "date", "drawing", "edit", "filter", "formula", "input",
    "navigate", "number_format", "page", "pivot", "problems", "slicer", "store", "style", "validation", "value",
    "workbook", "worksheet"] : List String).Nodup := by
  decide

/-- `navigate.rs`: its 9 public items have different names. -/
theorem navigate_public_items : ([
    "Direction", "Direction::is_vertical", "Direction::is_forward", "Direction::step", "Workbook::place_named",
    "Worksheet::step_from", "Worksheet::edge_from", "Worksheet::last_cell", "Worksheet::next_in_selection"] : List String).Nodup := by
  decide

/-- `number_format.rs`: its 11 public items have different names. -/
theorem number_format_public_items : ([
    "FormatColor", "FormattedText", "NumberFormat", "built_in_format", "format_general", "NumberFormat::parse",
    "NumberFormat::code", "NumberFormat::is_date", "NumberFormat::is_text", "NumberFormat::format",
    "NumberFormat::rounded"] : List String).Nodup := by
  decide

/-- `page.rs`: its 9 public items have different names. -/
theorem page_public_items : ([
    "PrintErrors", "PrintComments", "HeaderFooter", "PageSetup", "paper_dimensions", "PrintTitles",
    "Workbook::ranges_of_name", "Workbook::print_areas", "Workbook::print_titles"] : List String).Nodup := by
  decide

/-- `problems.rs`: its 17 public items have different names. -/
theorem problems_public_items : ([
    "Problem", "Problem::name", "Problem::description", "Problem::rule_name", "ProblemSet", "ProblemSet::usual",
    "ProblemSet::contains", "ProblemSet::is_empty", "ProblemSet::with", "ProblemSet::covers", "IgnoredProblems",
    "ProblemFinder", "ProblemFinder::new", "ProblemFinder::for_each", "ProblemFinder::problem",
    "ProblemFinder::omitted", "Workbook::next_problem"] : List String).Nodup := by
  decide

/-- `slicer.rs`: its 7 public items have different names. -/
theorem slicer_public_items : ([
    "SlicerSource", "CrossFilter", "SlicerCache", "SlicerCache::new", "Slicer", "Slicer::new", "SlicerItem"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `store.rs`: its 38 public items have different names. -/
theorem store_public_items : ([
    "StyleId", "Cell", "Cell::is_empty", "ValueView", "ValueView::is_empty", "ValueView::to_value", "CellView",
    "CellStore", "CellStore::new", "CellStore::view", "CellStore::value", "CellStore::set_value",
    "CellStore::style", "CellStore::set_style", "CellStore::formula", "CellStore::set_formula",
    "CellStore::cell", "CellStore::set_cell", "CellStore::clear", "CellStore::clear_contents",
    "CellStore::map_styles", "CellStore::map_formulas", "CellStore::move_range", "CellStore::for_each",
    "CellStore::for_each_cell", "CellStore::for_each_formula", "CellStore::for_each_number",
    "CellStore::for_each_by_row", "CellStore::for_each_text", "CellStore::for_each_difference",
    "CellStore::for_each_change", "CellStore::next_in_row", "CellStore::nearest", "CellStore::is_same_in",
    "CellStore::used_range", "CellStore::used_range_in", "CellStore::formatted_range",
    "CellStore::range_with_styles"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `style.rs`: its 50 public items have different names. -/
theorem style_public_items : ([
    "Exact", "Color", "Color::rgb", "Color::theme", "Palette", "Palette::resolve", "Underline", "FontPosition",
    "FontScheme", "Font", "PatternType", "GradientFill", "Fill", "Fill::solid", "Fill::is_none", "BorderStyle",
    "Border", "Border::new", "Border::is_none", "Borders", "HorizontalAlignment", "VerticalAlignment",
    "ReadingOrder", "Alignment", "Protection", "CellStyle", "CellStyle::over", "StyleParts", "NamedStyle",
    "StyleChange", "StyleChange::is_empty", "StyleChange::all_of", "StyleChange::is_in", "StyleChange::apply",
    "StyleChange::or", "StyleTable", "StyleTable::new", "StyleTable::add", "StyleTable::push",
    "StyleTable::get", "StyleTable::number_format", "StyleTable::changed", "StyleTable::with_named",
    "StyleTable::is_same", "StyleTable::is_extended_by", "StyleTable::len", "StyleTable::is_empty",
    "StyleTable::iter", "StyleTable::change_all", "StyleTable::reset"] : List String).Nodup := by
  decide

/-- `validation.rs`: its 6 public items have different names. -/
theorem validation_public_items : ([
    "ValidationKind", "ComparisonOperator", "ComparisonOperator::compare", "ErrorStyle", "DataValidation",
    "DataValidation::map_formulas"] : List String).Nodup := by
  decide

/-- `value.rs`: its 10 public items have different names. -/
theorem value_public_items : ([
    "ErrorKind", "ErrorKind::text", "ErrorKind::type_number", "UnknownError", "CellValue", "CellValue::text",
    "CellValue::is_empty", "CellValue::as_number", "CellValue::as_text", "CellValue::as_error"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `workbook.rs`: its 48 public items have different names. -/
theorem workbook_public_items : ([
    "DefinedName", "DefinedName::shown_name", "DefinedName::is_built_in", "CalculationMode",
    "CalculationSettings", "WorkbookError", "WorkbookProtection", "Workbook", "ExternalWorkbook",
    "is_same_name", "Workbook::empty", "Workbook::sheets", "Workbook::sheet", "Workbook::sheet_mut",
    "Workbook::is_state_of", "Workbook::is_same_sheet", "Workbook::sheet_at", "Workbook::sheet_position",
    "Workbook::sheet_named", "Workbook::cells", "Workbook::external_sheet", "Workbook::active",
    "Workbook::check_sheet_name", "Workbook::free_sheet_name", "Workbook::push_sheet", "Workbook::insert_sheet",
    "Workbook::check_sheets_change", "Workbook::remove_sheet", "Workbook::move_sheet", "Workbook::copy_sheet",
    "Workbook::rename_sheet", "Workbook::map_pivot_sources", "Workbook::map_formulas",
    "Workbook::map_cell_formulas", "Workbook::check_structure", "Workbook::check_relocation",
    "Workbook::change_structure", "Workbook::follow", "Workbook::name_at", "Workbook::is_valid_name",
    "Workbook::set_name", "Workbook::remove_name", "Workbook::change_name", "Workbook::table_named",
    "Workbook::free_table_name", "Workbook::range_of", "Workbook::absolute_reference", "Workbook::with_sheets"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `worksheet.rs`: its 46 public items have different names. -/
theorem worksheet_public_items : ([
    "SheetId", "TextRun", "RichText", "RichText::replace", "AxisEntry", "DigitWidth",
    "DigitWidth::column_pixels", "DigitWidth::column_width", "DigitWidth::shown_width",
    "DigitWidth::width_of_shown", "Axis", "Axis::new", "Axis::get", "Axis::size", "Axis::change", "Axis::set",
    "Axis::spans", "Axis::spans_in", "Axis::next_visible", "Visibility", "SheetKind", "Hyperlink",
    "ThreadEntry", "Comment", "ViewMode", "Split", "SheetView", "SheetView::set_mode", "SheetProtection",
    "PasswordHash", "AllowedRange", "Scenario", "Worksheet", "Worksheet::new", "Worksheet::has_open_formulas",
    "Worksheet::style", "Worksheet::merge_at", "Worksheet::expanded_to_merges", "Worksheet::hyperlink_at",
    "Worksheet::validation_at", "Worksheet::table_at", "Worksheet::filters", "Worksheet::is_filtered_out",
    "Worksheet::spill_at", "Worksheet::region_at", "Worksheet::change_structure"] : List String).Nodup := by
  decide

/-- `calc/calculator.rs`: its 13 public items have different names. -/
theorem calc_calculator_public_items : ([
    "Recalculation", "Calculator", "Calculator::new", "Calculator::is_outdated", "Calculator::synchronize",
    "Calculator::recalculate", "Calculator::calculate", "Calculator::calculate_all",
    "Calculator::evaluate_with", "Calculator::seek_goal", "Calculator::precedents", "Calculator::dependents",
    "Calculator::mark_custom"] : List String).Nodup := by
  decide

/-- `calc/criteria.rs`: its 11 public items have different names. -/
theorem calc_criteria_public_items : ([
    "Pattern", "Pattern::new", "Pattern::exact", "Pattern::has_wildcards", "Pattern::matches", "Pattern::find",
    "Pattern::find_span", "Criteria", "Criteria::new", "Criteria::sought", "Criteria::matches"] : List String).Nodup := by
  decide

/-- `calc/custom.rs`: its 5 public items have different names. -/
theorem calc_custom_public_items : ([
    "CustomFunctions", "CustomCall", "FunctionSet", "FunctionSet::new", "FunctionSet::get"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `calc/evaluate.rs`: its 40 public items have different names. -/
theorem calc_evaluate_public_items : ([
    "CalculationEnvironment", "Lambda", "CalculationProgress", "Complete", "LookupIndex", "Shared",
    "Shared::new", "Shared::next_seed", "Shared::forget", "Evaluator", "evaluate", "evaluate_value",
    "call_function", "fitting_rows", "evaluate_area", "areas_of", "place_area", "sheets_of", "table_area",
    "Evaluator::new", "Evaluator::formula", "Evaluator::cell", "Evaluator::sheet", "Evaluator::dates",
    "Evaluator::random", "Evaluator::evaluate", "Evaluator::evaluate_moved", "Evaluator::format_of",
    "Evaluator::is_pending", "Evaluator::operand", "Evaluator::one", "Evaluator::first", "Evaluator::read",
    "Evaluator::array_of", "Evaluator::array", "Evaluator::invoke", "Evaluator::call_with_values",
    "Evaluator::lambda", "Evaluator::with_names", "areas"] : List String).Nodup := by
  decide

/-- `calc/functions/catalog.rs`: its 6 public items have different names. -/
theorem calc_functions_catalog_public_items : ([
    "FunctionHelp", "FunctionHelp::argument_names", "FunctionHelp::argument_at", "function_help", "help_of",
    "function_categories"] : List String).Nodup := by
  decide

/-- `calc/functions/database.rs`: its 1 public item has a name. -/
theorem calc_functions_database_public_items : ([
    "rows_that_fit"] : List String).Nodup := by
  decide

/-- `calc/functions/dates.rs`: its 7 public items have different names. -/
theorem calc_functions_dates_public_items : ([
    "this_year", "date_of", "days_in_month", "add_months", "days_360", "basis", "year_fraction"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `calc/functions/engineering.rs`: its 49 items have different names. -/
theorem calc_functions_engineering_items : ([
    "FUNCTIONS", "from_digits", "to_digits", "from_decimal", "bits", "shift", "ComplexNumber", "ONE",
    "ComplexNumber::parse", "ComplexNumber::shown", "ComplexNumber::size", "ComplexNumber::scaled",
    "ComplexNumber::plus", "ComplexNumber::times", "ComplexNumber::over", "ComplexNumber::exp",
    "ComplexNumber::ln", "ComplexNumber::sin", "ComplexNumber::cos", "ComplexNumber::sinh",
    "ComplexNumber::cosh", "same_unit", "two", "fold", "Unit", "Units", "INCH", "FOOT", "MILE", "NAUTICAL_MILE",
    "LIGHT_YEAR", "POINT", "GALLON", "UK_GALLON", "POUND", "GRAVITY", "BINARY", "UNITS", "PREFIXES",
    "BINARY_PREFIXES", "unit", "bessel_arguments", "bessel_series", "bessel_far", "bessel_j", "upwards",
    "bessel_y", "bessel_k", "STEP"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `calc/functions/financial.rs`: its 39 items have different names. -/
theorem calc_functions_financial_items : ([
    "FUNCTIONS", "day", "frequency", "fraction", "growth", "future_value", "Loan", "Loan::read", "Loan::new",
    "Loan::interest", "cumulative", "declining", "Asset", "Asset::read", "bill", "discount_terms",
    "maturity_terms", "Coupons", "Coupons::per_year", "Coupons::at", "Coupons::index", "Coupons::around",
    "Coupons::days", "Coupons::length", "Coupons::days_before", "Coupons::days_after", "Coupons::count",
    "Coupons::periods", "coupons", "Bond", "Bond::read", "Bond::price", "duration", "OddFirst",
    "OddFirst::read", "OddFirst::price", "odd_last", "dated_flows", "present_value"] : List String).Nodup := by
  decide

/-- `calc/functions/grouping.rs`: its 2 public items have different names. -/
theorem calc_functions_grouping_public_items : ([
    "group_by", "pivot_by"] : List String).Nodup := by
  decide

/-- `calc/functions/information.rs`: its 1 public item has a name. -/
theorem calc_functions_information_public_items : ([
    "address"] : List String).Nodup := by
  decide

/-- `calc/functions/logical.rs`: its 15 items have different names. -/
theorem calc_functions_logical_items : ([
    "FUNCTIONS", "truths", "argument", "choose_each", "if_function", "if_error", "ifs", "switch", "is_case",
    "lambda", "one_result", "by_line", "make_array", "map", "reduce"] : List String).Nodup := by
  decide

/-- `calc/functions/lookup.rs`: its 2 public items have different names. -/
theorem calc_functions_lookup_public_items : ([
    "sort_order", "sorted_by"] : List String).Nodup := by
  decide

/-- `calc/functions/math.rs`: its 6 public items have different names. -/
theorem calc_functions_math_public_items : ([
    "Rounding", "round", "combinations", "total", "check_size", "matching_sum"] : List String).Nodup := by
  decide

end FerroLean.Src.Spreadsheet.FerroUISpreadsheetCore.PublicItemsPart01
