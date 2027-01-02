/-!
  # FerroUI.Spreadsheet.Core: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.Spreadsheet.FerroUISpreadsheetCore.PublicItemsPart03

/-- `edit/tables.rs`: its 13 public items have different names. -/
theorem edit_tables_public_items : ([
    "Workbook::create_table", "Workbook::convert_to_range", "Workbook::resize_table",
    "Workbook::set_table_totals", "Workbook::set_totals_function", "Workbook::set_table_header",
    "Workbook::set_table_style", "Workbook::rename_table", "Workbook::complete_tables", "Workbook::table_style",
    "Workbook::table_look", "style_of_cell", "built_in_table_style"] : List String).Nodup := by
  decide

/-- `edit/tools.rs`: its 20 public items have different names. -/
theorem edit_tools_public_items : ([
    "Duplicates", "SelectionSummary", "SelectionSummary::average", "ColumnFormat", "TextColumns",
    "TextColumns::split", "Workbook::remove_duplicates", "Workbook::text_to_columns", "Workbook::summary",
    "Workbook::range_to_sum", "Workbook::sum_range", "Workbook::create_data_table", "Workbook::apply_names",
    "Workbook::create_names", "Workbook::list_items", "Workbook::broken_validation", "Workbook::invalid_cells",
    "Workbook::insert_subtotals", "Workbook::consolidate", "Workbook::is_empty_range"] : List String).Nodup := by
  decide

/-- `edit/traces.rs`: its 5 public items have different names. -/
theorem edit_traces_public_items : ([
    "Trace", "Document::trace", "Document::untrace", "Document::trace_error", "Document::update_traces"] : List String).Nodup := by
  decide

/-- `edit/values.rs`: its 2 public items have different names. -/
theorem edit_values_public_items : ([
    "Written", "Workbook::write_cells"] : List String).Nodup := by
  decide

/-- `formula/adjust.rs`: its 14 public items have different names. -/
theorem formula_adjust_public_items : ([
    "StructureChange", "StructureChange::follow", "StructureChange::apply_to_range",
    "StructureChange::apply_to_ranges", "Relocation", "Fate", "Relocation::area", "Relocation::cell", "band",
    "shifted_range", "moved_area", "Expression::is_copy_of", "Expression::copied_by", "Expression::after_change"] : List String).Nodup := by
  decide

/-- `formula/expression.rs`: its 23 public items have different names. -/
theorem formula_expression_public_items : ([
    "UnaryOperator", "BinaryOperator", "BinaryOperator::text", "BinaryOperator::precedence", "CellPart", "Area",
    "Area::absolute", "Area::relative", "Area::moved_to", "Area::range", "SheetPrefix", "Reference",
    "Expression", "Expression::as_reference", "Expression::for_each_reference", "Expression::for_each_sheet",
    "Expression::visit", "Expression::map_sheets", "Expression::map_references", "Expression::map", "R1C1Text",
    "Expression::to_file_text", "Expression::as_plain_name"] : List String).Nodup := by
  decide

/-- `formula/mod.rs`: its 10 public items have different names. -/
theorem formula_mod_public_items : ([
    "FormulaKind", "Formula", "Formula::parse", "Formula::new", "Formula::offset", "Formula::expression_at",
    "Formula::fixed_range", "Formula::at", "Formula::text", "Formula::with_spacing"] : List String).Nodup := by
  decide

/-- `formula/parser.rs`: its 6 public items have different names. -/
theorem formula_parser_public_items : ([
    "FormulaError", "parse_formula", "is_word", "parse_row_part", "parse_column_part", "parse_cell"] : List String).Nodup := by
  decide

/-- `formula/r1c1.rs`: its 4 public items have different names. -/
theorem formula_r1c1_public_items : ([
    "parse_r1c1", "r1c1_to_a1", "Area::to_r1c1", "Expression::to_r1c1"] : List String).Nodup := by
  decide

/-- `formula/spacing.rs`: its 3 public items have different names. -/
theorem formula_spacing_public_items : ([
    "Spacing", "Spacing::of", "Spacing::apply"] : List String).Nodup := by
  decide

/-- `formula/table.rs`: its 4 public items have different names. -/
theorem formula_table_public_items : ([
    "TableRows", "TableReference", "TableReference::parse", "TableReference::write"] : List String).Nodup := by
  decide

/-- `formula/tokens.rs`: its 7 public items have different names. -/
theorem formula_tokens_public_items : ([
    "TokenKind", "Token", "tokens", "reference_of", "takes_reference", "call_at", "cycle_absolute"] : List String).Nodup := by
  decide

/-- `pivot/aggregate.rs`: its 14 public items have different names. -/
theorem pivot_aggregate_public_items : ([
    "Tally", "Tally::result", "Node", "Tree", "Tree::find", "Tree::path", "Aggregation",
    "PivotTable::is_sliced", "PivotTable::item_states", "Aggregation::new", "Aggregation::records",
    "Aggregation::has_records", "Aggregation::tally", "Aggregation::tally_of_field"] : List String).Nodup := by
  decide

/-- `pivot/cache.rs`: its 18 public items have different names. -/
theorem pivot_cache_public_items : ([
    "DateUnit", "DateUnit::name", "GroupKind::items", "FieldGroup::places", "PivotValues", "PivotValues::new",
    "PivotValues::place", "PivotValues::len", "PivotValues::is_empty", "PivotValues::into_values",
    "Workbook::pivot_source", "Workbook::read_pivot_cache", "PivotCache::has_records", "PivotCache::places",
    "PivotCache::records_of", "PivotCache::field_named", "PivotCache::follow", "PivotTable::follow_cache"] : List String).Nodup := by
  decide

/-- `pivot/filter.rs`: its 5 public items have different names. -/
theorem pivot_filter_public_items : ([
    "Conditions", "PivotTable::item_text", "PivotTable::item_format", "Conditions::new", "excluded"] : List String).Nodup := by
  decide

/-- `pivot/layout.rs`: its 17 public items have different names. -/
theorem pivot_layout_public_items : ([
    "PivotPart", "PivotButton", "PivotCell", "PivotLayout", "PivotTable::axis", "PivotTable::label_place",
    "PivotTable::has_inner_field", "PivotTable::is_collapsed", "PivotTable::has_values", "common",
    "PivotTable::layout", "PivotTable::records", "PivotTable::part_at", "PivotTable::follow_captions",
    "PivotTable::button_at", "PivotTable::button_state", "PivotTable::button_fields"] : List String).Nodup := by
  decide

/-- `pivot/looks.rs`: its 8 public items have different names. -/
theorem pivot_looks_public_items : ([
    "TableLooks", "Workbook::pivot_style", "Workbook::table_looks", "TableLooks::is_empty", "TableLooks::at",
    "TableLooks::pivot_at", "PivotTable::style_of_cell", "built_in_pivot_style"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `pivot/mod.rs`: its 52 public items have different names. -/
theorem pivot_mod_public_items : ([
    "PivotValue", "PivotValue::number", "PivotValue::to_cell", "PivotValue::from_cell", "PivotValue::key",
    "PivotValue::compare", "PivotSource", "GroupKind", "FieldGroup", "CacheField", "FieldGroup::is_of_items",
    "CacheField::items", "PivotCache", "PivotFunction", "PivotFunction::name", "Subtotals", "PivotSort",
    "PivotItem", "PivotField", "PivotField::has_hidden_items", "AxisField", "PageField", "ShowAs", "BaseItem",
    "ValueField", "PivotCondition", "TopUnit", "PivotFilter", "PivotLineKind", "PivotLine", "PivotStyleInfo",
    "PivotOptions", "SlicedField", "PivotTable", "PivotTable::new", "PivotTable::field_name",
    "PivotTable::is_on_axis", "PivotTable::complete_items", "PivotTable::add_to_axis",
    "PivotTable::add_to_pages", "PivotTable::remove_from_axis", "PivotTable::add_value",
    "PivotTable::remove_value", "PivotTable::move_value", "PivotTable::place_values",
    "PivotTable::free_value_name", "PivotTable::page_places", "PivotTable::page_range",
    "PivotTable::whole_range", "PivotTable::is_empty", "PivotTable::contains", "PivotTable::change_structure"] : List String).Nodup := by
  decide

/-- `pivot/query.rs`: its 11 public items have different names. -/
theorem pivot_query_public_items : ([
    "PivotTarget", "FieldItems", "PivotTable::target_at", "PivotTable::result_at", "PivotTable::result_cell",
    "PivotTable::result_lines", "PivotTable::field_named", "PivotTable::item_named", "PivotTable::query",
    "PivotTable::query_of", "PivotTable::formula_of"] : List String).Nodup := by
  decide

/-- `pivot/show.rs`: its 9 public items have different names. -/
theorem pivot_show_public_items : ([
    "Number", "FieldFormula", "FieldFormula::new", "check_field_formula", "value", "shown",
    "ShowAs::is_percentage", "ShowAs::has_base_item", "ShowAs::has_base_field"] : List String).Nodup := by
  decide

end FerroLean.Src.Spreadsheet.FerroUISpreadsheetCore.PublicItemsPart03
