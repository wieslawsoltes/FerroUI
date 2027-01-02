/-!
  # FerroUI.Spreadsheet.Core: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.Spreadsheet.FerroUISpreadsheetCore.PublicItemsPart03

/-- `pivot/cache.rs`: its 11 public items have different names. -/
theorem pivot_cache_public_items : ([
    "DateUnit", "DateUnit::name", "PivotValues", "PivotValues::new", "PivotValues::place",
    "PivotValues::len", "PivotValues::is_empty", "PivotValues::into_values", "Workbook::pivot_source",
    "PivotCache::has_records", "PivotCache::field_named"] : List String).Nodup := by
  decide

/-- `pivot/filter.rs`: its 2 public items have different names. -/
theorem pivot_filter_public_items : ([
    "PivotTable::item_text", "Conditions::new"] : List String).Nodup := by
  decide

/-- `pivot/layout.rs`: its 10 public items have different names. -/
theorem pivot_layout_public_items : ([
    "PivotPart", "PivotButton", "PivotCell", "PivotLayout", "PivotTable::layout", "PivotTable::part_at",
    "PivotTable::follow_captions", "PivotTable::button_at", "PivotTable::button_state",
    "PivotTable::button_fields"] : List String).Nodup := by
  decide

/-- `pivot/looks.rs`: its 8 public items have different names. -/
theorem pivot_looks_public_items : ([
    "TableLooks", "Workbook::pivot_style", "Workbook::table_looks", "TableLooks::is_empty",
    "TableLooks::at", "TableLooks::pivot_at", "PivotTable::style_of_cell", "built_in_pivot_style"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `pivot/mod.rs`: its 49 public items have different names. -/
theorem pivot_mod_public_items : ([
    "PivotValue", "PivotValue::number", "PivotValue::to_cell", "PivotValue::from_cell",
    "PivotValue::compare", "PivotSource", "GroupKind", "FieldGroup", "CacheField",
    "FieldGroup::is_of_items", "CacheField::items", "PivotCache", "PivotFunction", "PivotFunction::name",
    "Subtotals", "PivotSort", "PivotItem", "PivotField", "PivotField::has_hidden_items", "AxisField",
    "PageField", "ShowAs", "BaseItem", "ValueField", "PivotCondition", "TopUnit", "PivotFilter",
    "PivotLineKind", "PivotLine", "PivotStyleInfo", "PivotOptions", "SlicedField", "PivotTable",
    "PivotTable::new", "PivotTable::field_name", "PivotTable::is_on_axis", "PivotTable::complete_items",
    "PivotTable::add_to_axis", "PivotTable::add_to_pages", "PivotTable::remove_from_axis",
    "PivotTable::add_value", "PivotTable::remove_value", "PivotTable::move_value",
    "PivotTable::free_value_name", "PivotTable::page_places", "PivotTable::page_range",
    "PivotTable::whole_range", "PivotTable::is_empty", "PivotTable::contains"] : List String).Nodup := by
  decide

/-- `pivot/query.rs`: its 8 public items have different names. -/
theorem pivot_query_public_items : ([
    "PivotTarget", "FieldItems", "PivotTable::target_at", "PivotTable::result_at",
    "PivotTable::result_cell", "PivotTable::result_lines", "PivotTable::query_of", "PivotTable::formula_of"] : List String).Nodup := by
  decide

/-- `pivot/show.rs`: its 4 public items have different names. -/
theorem pivot_show_public_items : ([
    "FieldFormula::new", "ShowAs::is_percentage", "ShowAs::has_base_item", "ShowAs::has_base_field"] : List String).Nodup := by
  decide

end FerroLean.Src.Spreadsheet.FerroUISpreadsheetCore.PublicItemsPart03
